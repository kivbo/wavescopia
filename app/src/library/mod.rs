mod fade;
mod results;
pub(crate) use results::{Kind, Results};
mod views;
pub(crate) use views::{Ids, fill, filtered, view};

use gtk::glib;
use std::path::PathBuf;
use wavescopia_core::library::{Album, Library, Stats, albums};

/// Una fila de cualquier vista: canción, álbum o artista.
pub(crate) struct Row {
    pub title: String,
    pub subtitle: String,
    pub ids: Vec<i64>,
    pub file: PathBuf,
    /// Archivo del que se toma la carátula (uno por álbum).
    pub art: PathBuf,
}

pub(crate) enum Msg {
    Library(Vec<Album>),
    Session(wavescopia_core::library::Session),
    Found(String, Option<Vec<i64>>),
    Cover(crate::covers::Key, crate::covers::Pixels),
    Done(Result<(), String>),
}

pub(crate) fn open() -> Result<Library, Box<dyn std::error::Error>> {
    let dir = glib::user_data_dir().join("wavescopia");
    std::fs::create_dir_all(&dir)?;
    Ok(Library::open(&dir.join("library.db"))?)
}

/// Todo el acceso a disco y base de datos ocurre fuera del hilo principal.
pub(crate) fn scan(tx: async_channel::Sender<Msg>, new_root: Option<PathBuf>) {
    std::thread::spawn(move || {
        let run = || -> Result<(), Box<dyn std::error::Error>> {
            let mut lib = open()?;
            if let Some(root) = new_root {
                lib.add_root(&root)?;
            }
            tx.send_blocking(Msg::Library(albums(lib.tracks()?)))?; // lo guardado, al instante
            tx.send_blocking(Msg::Session(lib.session()?))?;
            let stats = lib.scan()?;
            if stats != Stats::default() {
                tx.send_blocking(Msg::Library(albums(lib.tracks()?)))?;
            }
            Ok(())
        };
        let result = run().map_err(|e| e.to_string());
        let _ = tx.send_blocking(Msg::Done(result));
    });
}
