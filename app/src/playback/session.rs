//! Guarda la cola y la posición desde un hilo propio.
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

enum Save {
    Queue(Vec<PathBuf>),
    Position(usize, f64),
}

pub(super) struct Saver(RefCell<Option<(mpsc::Sender<Save>, JoinHandle<()>)>>);

impl Saver {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut library = None;
            for save in rx {
                if library.is_none() {
                    library = crate::library::open().ok();
                }
                let Some(lib) = library.as_mut() else {
                    continue;
                };
                let result = match save {
                    Save::Queue(queue) => lib.save_queue(&queue),
                    Save::Position(index, seconds) => lib.save_position(index, seconds),
                };
                if let Err(e) = result {
                    eprintln!("Could not save the session: {e}");
                }
            }
        });
        Self(RefCell::new(Some((tx, thread))))
    }

    fn send(&self, save: Save) {
        if let Some((tx, _)) = self.0.borrow().as_ref() {
            let _ = tx.send(save);
        }
    }

    pub fn queue(&self, queue: Vec<PathBuf>) {
        self.send(Save::Queue(queue));
    }

    pub fn position(&self, index: usize, seconds: f64) {
        self.send(Save::Position(index, seconds));
    }

    /// Espera a que todo quede escrito.
    pub fn finish(&self) {
        if let Some((tx, thread)) = self.0.borrow_mut().take() {
            drop(tx);
            let _ = thread.join();
        }
    }
}
