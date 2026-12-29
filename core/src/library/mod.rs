mod albums;
mod session;
pub use albums::{Album, albums};
use lofty::prelude::*;
use lofty::tag::ItemKey;
use rusqlite::{Connection, Result, params};
pub use session::Session;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone)]
pub struct Track {
    pub id: i64,
    pub album_artist: String,
    pub disc_no: u32,
    pub track_no: u32,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub added: usize,
    pub updated: usize,
    pub missing: usize,
}

pub struct Library(Connection);

impl Library {
    pub fn open(db: &Path) -> Result<Self> {
        let conn = Connection::open(db)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS queue(position INTEGER PRIMARY KEY, path BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS position(id INTEGER PRIMARY KEY, idx INTEGER, seconds REAL);
             CREATE TABLE IF NOT EXISTS roots(id INTEGER PRIMARY KEY, path BLOB NOT NULL UNIQUE);
             CREATE TABLE IF NOT EXISTS tracks(
               id INTEGER PRIMARY KEY, root_id INTEGER NOT NULL REFERENCES roots(id),
               rel_path BLOB NOT NULL, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
               title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL,
               disc_no INTEGER, track_no INTEGER, missing INTEGER NOT NULL DEFAULT 0,
               UNIQUE(root_id, rel_path));",
        )?;
        if conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 2 {
            // mtime_ns=-1 obliga a releer las etiquetas una sola vez.
            conn.execute_batch(
                "BEGIN IMMEDIATE;
                 ALTER TABLE tracks ADD COLUMN album_artist TEXT NOT NULL DEFAULT '';
                 UPDATE tracks SET mtime_ns=-1;
                 CREATE VIRTUAL TABLE search USING fts5(title, artist, album, content='tracks',
                   content_rowid='id', tokenize='unicode61 remove_diacritics 2', prefix='2 3');
                 INSERT INTO search(search) VALUES('rebuild');
                 CREATE TRIGGER search_ai AFTER INSERT ON tracks BEGIN
                   INSERT INTO search(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
                 CREATE TRIGGER search_au AFTER UPDATE ON tracks BEGIN
                   INSERT INTO search(search,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album);
                   INSERT INTO search(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
                 PRAGMA user_version=2;
                 COMMIT;",
            )?;
        }
        if conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 3 {
            // El índice pasa a incluir el artista del álbum.
            conn.execute_batch(
                "BEGIN IMMEDIATE;
                 DROP TRIGGER search_ai; DROP TRIGGER search_au; DROP TABLE search;
                 CREATE VIRTUAL TABLE search USING fts5(title, artist, album, album_artist, content='tracks',
                   content_rowid='id', tokenize='unicode61 remove_diacritics 2', prefix='2 3');
                 INSERT INTO search(search) VALUES('rebuild');
                 CREATE TRIGGER search_ai AFTER INSERT ON tracks BEGIN
                   INSERT INTO search(rowid,title,artist,album,album_artist)
                   VALUES(new.id,new.title,new.artist,new.album,new.album_artist); END;
                 CREATE TRIGGER search_au AFTER UPDATE ON tracks BEGIN
                   INSERT INTO search(search,rowid,title,artist,album,album_artist)
                   VALUES('delete',old.id,old.title,old.artist,old.album,old.album_artist);
                   INSERT INTO search(rowid,title,artist,album,album_artist)
                   VALUES(new.id,new.title,new.artist,new.album,new.album_artist); END;
                 PRAGMA user_version=3;
                 COMMIT;",
            )?;
        }
        Ok(Self(conn))
    }

    /// Ignora carpetas que ya están cubiertas por otra, para no duplicar canciones.
    pub fn add_root(&self, path: &Path) -> Result<()> {
        if !self
            .roots()?
            .iter()
            .any(|(_, r)| path.starts_with(r) || r.starts_with(path))
        {
            self.0.execute(
                "INSERT INTO roots(path) VALUES (?1)",
                [path.as_os_str().as_bytes()],
            )?;
        }
        Ok(())
    }

    fn roots(&self) -> Result<Vec<(i64, PathBuf)>> {
        let mut q = self.0.prepare("SELECT id, path FROM roots")?;
        q.query_map([], |r| Ok((r.get(0)?, path_from(r.get(1)?))))?
            .collect()
    }

    /// Solo lee etiquetas de archivos nuevos o cuyo tamaño o fecha cambió.
    pub fn scan(&mut self) -> Result<Stats> {
        let mut stats = Stats::default();
        for (root_id, root) in self.roots()? {
            // Disco desconectado o sin permiso: no se toca nada.
            if std::fs::read_dir(&root).is_err() {
                continue;
            }
            let mut files = Vec::new();
            let complete = walk(&root, &mut files);
            let tx = self.0.transaction()?;
            let mut known: HashMap<Vec<u8>, (i64, i64, bool)> = tx
                .prepare("SELECT rel_path, size, mtime_ns, missing FROM tracks WHERE root_id=?1")?
                .query_map([root_id], |r| {
                    Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))
                })?
                .collect::<Result<_>>()?;
            for (path, size, mtime) in files {
                let rel = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .as_os_str()
                    .as_bytes()
                    .to_vec();
                match known.remove(&rel) {
                    Some((s, m, false)) if s == size && m == mtime => continue,
                    Some(_) => stats.updated += 1,
                    None => stats.added += 1,
                }
                let tagged = lofty::read_from_path(&path).ok();
                let tag = tagged
                    .as_ref()
                    .and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
                let title = tag
                    .and_then(|t| t.title())
                    .map(|s| s.into_owned())
                    .unwrap_or_else(|| {
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    });
                let artist = tag
                    .and_then(|t| t.artist())
                    .map(|s| s.into_owned())
                    .unwrap_or_default();
                let album = tag
                    .and_then(|t| t.album())
                    .map(|s| s.into_owned())
                    .unwrap_or_default();
                let album_artist = tag
                    .and_then(|t| t.get_string(ItemKey::AlbumArtist))
                    .unwrap_or_default()
                    .to_string();
                tx.execute(
                    "INSERT INTO tracks(root_id,rel_path,size,mtime_ns,title,artist,album,disc_no,track_no,album_artist)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                     ON CONFLICT(root_id,rel_path) DO UPDATE SET size=?3, mtime_ns=?4, title=?5,
                       artist=?6, album=?7, disc_no=?8, track_no=?9, album_artist=?10, missing=0",
                    params![root_id, rel, size, mtime, title, artist, album,
                        tag.and_then(|t| t.disk()), tag.and_then(|t| t.track()), album_artist],
                )?;
            }
            if complete {
                for (rel, (_, _, missing)) in known {
                    if !missing {
                        stats.missing += tx.execute(
                            "UPDATE tracks SET missing=1 WHERE root_id=?1 AND rel_path=?2",
                            params![root_id, rel],
                        )?;
                    }
                }
            }
            tx.commit()?;
        }
        Ok(stats)
    }

    pub fn tracks(&self) -> Result<Vec<Track>> {
        let mut q = self.0.prepare(
            "SELECT r.path, t.rel_path, title, artist, album, t.id, album_artist, disc_no, track_no FROM tracks t
             JOIN roots r ON r.id=t.root_id WHERE missing=0
             ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE, disc_no, track_no, title",
        )?;
        q.query_map([], |r| {
            Ok(Track {
                path: path_from(r.get(0)?).join(OsStr::from_bytes(&r.get::<_, Vec<u8>>(1)?)),
                title: r.get(2)?,
                artist: r.get(3)?,
                album: r.get(4)?,
                id: r.get(5)?,
                album_artist: r.get(6)?,
                disc_no: r.get::<_, Option<u32>>(7)?.unwrap_or(0),
                track_no: r.get::<_, Option<u32>>(8)?.unwrap_or(0),
            })
        })?
        .collect()
    }

    /// Cada palabra se busca como prefijo en título, artista y álbum.
    pub fn search(&self, text: &str) -> Result<Vec<i64>> {
        let query: Vec<String> = text
            .split_whitespace()
            .map(|w| format!("\"{}\"*", w.replace('"', "\"\"")))
            .collect();
        let mut q = self
            .0
            .prepare("SELECT rowid FROM search WHERE search MATCH ?1 ORDER BY bm25(search, 10.0, 4.0, 2.0, 3.0)")?;
        q.query_map([query.join(" ")], |r| r.get(0))?.collect()
    }
}

fn path_from(bytes: Vec<u8>) -> PathBuf {
    std::ffi::OsString::from_vec(bytes).into()
}

/// Devuelve `false` si algo no se pudo leer. No sigue enlaces a carpetas (evita ciclos).
fn walk(dir: &Path, out: &mut Vec<(PathBuf, i64, i64)>) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut complete = true;
    for entry in entries {
        let Ok((path, kind)) = entry.and_then(|e| Ok((e.path(), e.file_type()?))) else {
            complete = false;
            continue;
        };
        if kind.is_dir() {
            complete &= walk(&path, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(OsStr::to_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if !["flac", "mp3", "m4a", "ogg", "opus", "wav"].contains(&ext.as_str()) {
            continue;
        }
        match std::fs::metadata(&path).and_then(|m| Ok((m.len(), m.modified()?))) {
            Ok((len, time)) => {
                let ns = time
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as i64);
                out.push((path, len as i64, ns));
            }
            Err(_) => complete = false,
        }
    }
    complete
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_is_incremental() {
        let dir = std::env::temp_dir().join(format!("wavescopia-{}", std::process::id()));
        let music = dir.join("music");
        std::fs::create_dir_all(&music).unwrap();
        let song = music.join("Canción.wav");
        std::fs::write(&song, b"no es audio real").unwrap();
        let mut lib = Library::open(&dir.join("db")).unwrap();
        lib.add_root(&music).unwrap();
        assert_eq!(
            lib.scan().unwrap(),
            Stats {
                added: 1,
                ..Default::default()
            }
        );
        assert_eq!(lib.scan().unwrap(), Stats::default());
        std::fs::write(&song, b"cambiado").unwrap();
        assert_eq!(
            lib.scan().unwrap(),
            Stats {
                updated: 1,
                ..Default::default()
            }
        );
        assert_eq!(lib.tracks().unwrap()[0].title, "Canción");
        lib.save_queue(std::slice::from_ref(&song)).unwrap();
        lib.save_position(0, 12.5).unwrap();
        let saved = lib.session().unwrap();
        assert_eq!((saved.queue, saved.seconds), (vec![song.clone()], 12.5));
        assert_eq!(lib.search("cancion").unwrap().len(), 1);
        assert_eq!(albums(lib.tracks().unwrap()).len(), 1);
        std::fs::remove_file(&song).unwrap();
        assert_eq!(
            lib.scan().unwrap(),
            Stats {
                missing: 1,
                ..Default::default()
            }
        );
        assert!(lib.tracks().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
