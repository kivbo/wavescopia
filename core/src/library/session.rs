use super::{Library, path_from};
use rusqlite::{Result, params};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Session {
    pub queue: Vec<PathBuf>,
    pub index: usize,
    pub seconds: f64,
}

impl Library {
    pub fn save_queue(&mut self, queue: &[PathBuf]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM queue", [])?;
        for (i, path) in queue.iter().enumerate() {
            tx.execute(
                "INSERT INTO queue VALUES (?1,?2)",
                params![i as i64, path.as_os_str().as_bytes()],
            )?;
        }
        tx.commit()
    }

    pub fn save_position(&self, index: usize, seconds: f64) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO position VALUES (1,?1,?2)",
            params![index as i64, seconds],
        )?;
        Ok(())
    }

    pub fn session(&self) -> Result<Session> {
        let mut q = self.0.prepare("SELECT path FROM queue ORDER BY position")?;
        let queue = q
            .query_map([], |r| Ok(path_from(r.get(0)?)))?
            .collect::<Result<_>>()?;
        let saved = self
            .0
            .query_row("SELECT idx, seconds FROM position", [], |r| {
                Ok((r.get::<_, i64>(0)? as usize, r.get::<_, f64>(1)?))
            });
        let (index, seconds) = saved.unwrap_or_default();
        Ok(Session {
            queue,
            index,
            seconds,
        })
    }
}
