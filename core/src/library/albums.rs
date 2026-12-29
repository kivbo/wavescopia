use super::Track;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Album {
    pub title: String,
    pub artist: String,
    pub tracks: Vec<Track>,
}

/// Agrupa por artista de álbum y título; si falta el artista, por título y carpeta.
pub fn albums(tracks: Vec<Track>) -> Vec<Album> {
    let mut groups: HashMap<(String, String, PathBuf), Vec<Track>> = HashMap::new();
    for t in tracks {
        let dir = match t.album_artist.is_empty() {
            true => t.path.parent().map(Path::to_path_buf).unwrap_or_default(),
            false => PathBuf::new(),
        };
        groups
            .entry((t.album_artist.clone(), t.album.clone(), dir))
            .or_default()
            .push(t);
    }
    let mut out: Vec<Album> = groups
        .into_iter()
        .map(|((album_artist, title, _), mut tracks)| {
            tracks.sort_by(|a, b| {
                (a.disc_no, a.track_no, &a.title).cmp(&(b.disc_no, b.track_no, &b.title))
            });
            let artist = if !album_artist.is_empty() {
                album_artist
            } else if tracks.iter().all(|t| t.artist == tracks[0].artist) {
                tracks[0].artist.clone()
            } else {
                "Various artists".into()
            };
            Album {
                title,
                artist,
                tracks,
            }
        })
        .collect();
    out.sort_by_cached_key(|a| (a.artist.to_lowercase(), a.title.to_lowercase()));
    out
}
