mod controls;
mod mpris;
mod queue_view;
mod session;
pub(crate) use controls::round;

use crate::covers::Covers;
use crate::library::Row;
use crate::settings::Style;
use gtk::glib;
use std::collections::VecDeque;
use std::{cell::Cell, cell::RefCell, path::PathBuf, rc::Rc, time::Duration};
use wavescopia_core::playback::{Event, Player, Queue, Repeat};

fn monotonic_position(pos: f64, previous: Option<f64>) -> f64 {
    // Solo se ignora el temblor; un retroceso mayor es real.
    previous.map_or(pos, |previous| {
        if previous - pos < 0.5 {
            pos.max(previous)
        } else {
            pos
        }
    })
}

pub(crate) struct Item {
    file: PathBuf,
    art: PathBuf,
    title: String,
    subtitle: String,
}

impl From<&Row> for Item {
    fn from(r: &Row) -> Self {
        Self {
            file: r.file.clone(),
            art: r.art.clone(),
            title: r.title.clone(),
            subtitle: r.subtitle.clone(),
        }
    }
}

pub(crate) struct Controller {
    player: Rc<Player>,
    covers: Rc<Covers>,
    queue: RefCell<Queue<Item>>,
    playing: Cell<bool>,
    saver: session::Saver,
    position: Cell<Option<(f64, f64)>>,
    /// Pasos del temporizador pendientes de refrescar la barra tras restaurar.
    settling: Cell<u32>,
    /// Lo que suena ahora, por bandas de frecuencia.
    bands: RefCell<Vec<f32>>,
    /// De 0 a 1.
    volume: Cell<f64>,
    /// Análisis que aún no toca mostrar: llega antes de que se oiga.
    frames: RefCell<VecDeque<(f64, Vec<f32>)>>,
    ticks: Cell<u32>,
    /// Aviso para mostrar el reproductor cuando hay una canción.
    loaded: RefCell<Option<Box<dyn Fn()>>>,
    /// La barra inferior y el panel lateral.
    displays: RefCell<Vec<controls::Display>>,
}

impl Controller {
    pub fn new(player: Rc<Player>, covers: Rc<Covers>) -> Rc<Self> {
        let this = Rc::new(Self {
            player,
            covers,
            queue: Default::default(),
            playing: Cell::new(false),
            saver: session::Saver::new(),
            position: Cell::new(None),
            settling: Default::default(),
            bands: Default::default(),
            volume: Cell::new(1.0),
            frames: Default::default(),
            ticks: Default::default(),
            loaded: Default::default(),
            displays: Default::default(),
        });
        let weak = Rc::downgrade(&this);
        glib::timeout_add_local(Duration::from_millis(50), move || {
            let Some(c) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            while let Some(event) = c.player.poll() {
                match event {
                    Event::Spectrum(time, bands) => c.frames.borrow_mut().push_back((time, bands)),
                    Event::Failed(e) => {
                        eprintln!("Audio error: {e}");
                        c.finished();
                    }
                    Event::Finished => c.finished(),
                    Event::Advanced => c.advanced(),
                }
            }
            c.animate();
            // Guarda la posición cada cinco segundos mientras suena.
            c.ticks.set(c.ticks.get().wrapping_add(1));
            if c.playing.get() && c.ticks.get().is_multiple_of(100) {
                c.save_position();
            }
            glib::ControlFlow::Continue
        });
        let weak = Rc::downgrade(&this);
        glib::timeout_add_local(Duration::from_millis(250), move || {
            let Some(c) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let settling = c.settling.get();
            if c.playing.get() || settling > 0 {
                c.settling.set(settling.saturating_sub(1));
                c.refresh_position();
            }
            glib::ControlFlow::Continue
        });
        this.recall();
        mpris::serve(&this);
        this
    }

    pub fn play_from(&self, items: Vec<Item>, index: usize) {
        let paths = items.iter().map(|i| i.file.clone()).collect();
        self.saver.queue(paths);
        self.queue.borrow_mut().set(items, index);
        self.start();
    }

    fn start(&self) {
        self.frames.borrow_mut().clear();
        self.position.set(None);
        let ok = self
            .queue
            .borrow()
            .current()
            .is_some_and(|i| self.player.play(&i.file).is_ok());
        self.playing.set(ok);
        self.queue_next();
        self.refresh();
        self.save_position();
        self.announce();
    }

    pub fn step(&self, delta: isize) {
        let moved = self.queue.borrow_mut().step(delta);
        if moved {
            self.start();
        }
    }

    /// El audio ya cambió de canción; se pone al día la cola y la interfaz.
    fn advanced(&self) {
        self.queue.borrow_mut().advance();
        self.frames.borrow_mut().clear();
        self.position.set(None);
        self.queue_next();
        self.refresh();
        self.save_position();
    }

    fn queue_next(&self) {
        let queue = self.queue.borrow();
        self.player.set_album_gain(!queue.shuffle);
        self.player
            .set_next(queue.following().map(|i| i.file.as_path()));
    }

    fn finished(&self) {
        let more = self.queue.borrow_mut().advance();
        if more {
            self.start();
        } else {
            self.player.stop();
            self.playing.set(false);
            self.position.set(None);
            self.refresh();
        }
    }

    pub fn toggle_shuffle(&self) {
        let on = !self.queue.borrow().shuffle;
        self.queue.borrow_mut().set_shuffle(on);
        self.queue_next();
        self.remember();
        self.refresh();
    }

    pub fn cycle_repeat(&self) {
        let next = match self.queue.borrow().repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.queue.borrow_mut().repeat = next;
        self.queue_next();
        self.remember();
        self.refresh();
    }

    pub fn set_volume(&self, value: f64) {
        self.volume.set(value);
        self.player.set_volume(value);
        self.remember();
    }

    /// Recupera aleatorio, repetir y volumen de la última vez.
    fn recall(&self) {
        let saved = Style::load();
        let mut queue = self.queue.borrow_mut();
        queue.shuffle = saved.shuffle;
        queue.repeat = match saved.repeat {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        };
        self.volume.set(saved.volume as f64 / 100.0);
        self.player.set_volume(self.volume.get());
    }

    fn remember(&self) {
        let mut saved = Style::load();
        let queue = self.queue.borrow();
        saved.shuffle = queue.shuffle;
        saved.repeat = queue.repeat as u32;
        saved.volume = (self.volume.get() * 100.0).round() as i32;
        saved.save();
    }

    fn jump(&self, at: usize) {
        let moved = self.queue.borrow_mut().jump(at);
        if moved {
            self.start();
        }
    }

    fn remove(&self, at: usize) {
        self.queue.borrow_mut().remove(at);
        let paths = self
            .queue
            .borrow()
            .items()
            .iter()
            .map(|i| i.file.clone())
            .collect();
        self.saver.queue(paths);
        self.save_position();
        self.queue_next();
        self.refresh();
    }

    pub fn toggle(&self) {
        if self.queue.borrow().current().is_none() {
            return;
        }
        // Si la cola terminó o falló, vuelve a cargar la canción.
        if !self.playing.get() && self.player.position().is_none() {
            return self.start();
        }
        self.playing.set(self.player.toggle());
        self.refresh();
        self.save_position();
    }

    pub fn has_track(&self) -> bool {
        self.queue.borrow().current().is_some()
    }

    pub fn on_loaded(&self, show: impl Fn() + 'static) {
        *self.loaded.borrow_mut() = Some(Box::new(show));
    }

    fn announce(&self) {
        if let Some(show) = self.loaded.borrow().as_ref() {
            show();
        }
    }

    /// Recupera la cola anterior, en pausa. No hace nada si ya se está usando.
    pub fn restore(&self, items: Vec<Item>, index: usize, seconds: f64) {
        if self.has_track() || items.is_empty() {
            return;
        }
        self.queue.borrow_mut().set(items, index);
        let loaded = self
            .queue
            .borrow()
            .current()
            .is_some_and(|i| self.player.load(&i.file, seconds).is_ok());
        if loaded {
            self.queue_next();
            self.settling.set(18);
        }
        self.refresh();
        self.announce();
    }

    fn snapshot(&self) -> mpris::Snapshot {
        let queue = self.queue.borrow();
        let Some(item) = queue.current() else {
            return Default::default();
        };
        let (artist, album) = item
            .subtitle
            .rsplit_once(" · ")
            .unwrap_or((&item.subtitle, ""));
        mpris::Snapshot {
            playing: self.playing.get(),
            title: item.title.clone(),
            artist: artist.into(),
            album: album.into(),
            file: item.file.clone(),
            length: self.player.position().map_or(0.0, |p| p.1),
        }
    }

    fn animate(&self) {
        let playing = self.playing.get();
        if playing && let Some((now, _)) = self.position.get() {
            let mut frames = self.frames.borrow_mut();
            while frames.front().is_some_and(|f| f.0 <= now) {
                let bands = frames.pop_front().unwrap_or_default().1;
                *self.bands.borrow_mut() = bands;
            }
        }
        for d in self.displays.borrow().iter() {
            d.wave(playing);
        }
    }

    pub fn seek(&self, seconds: f64) {
        self.frames.borrow_mut().clear();
        self.position.set(None);
        self.player.seek(seconds.max(0.0), self.playing.get());
        self.settling.set(6);
    }

    fn save_position(&self) {
        let seconds = self.player.position().map_or(0.0, |p| p.0);
        self.saver.position(self.queue.borrow().index(), seconds);
    }

    /// Último guardado antes de cerrar.
    pub fn close(&self) {
        // Sin posición disponible se conserva la guardada.
        if let Some((seconds, _)) = self.player.position() {
            self.saver.position(self.queue.borrow().index(), seconds);
        }
        self.saver.finish();
    }

    fn refresh(&self) {
        let queue = self.queue.borrow();
        for d in self.displays.borrow().iter() {
            d.set_playing(self.playing.get());
            d.set_modes(queue.shuffle, queue.repeat);
            if let Some(item) = queue.current() {
                d.set_track(
                    &item.title,
                    &item.subtitle,
                    queue.upcoming().map(|n| n.title.as_str()),
                );
                d.format(&item.file);
                self.covers.large(&d.image, &item.art);
            }
        }
    }

    fn refresh_position(&self) {
        if let Some((pos, len)) = self.player.position() {
            let previous = self.position.get();
            // También al pausar, que es cuando la lectura suele quedar un poco atrás.
            let pos = monotonic_position(pos, previous.map(|p| p.0));
            // La duración estimada de algunos archivos oscila y mueve el punto.
            let len = match previous {
                Some((_, known)) if (len - known).abs() < 1.0 => known,
                _ => len,
            };
            self.position.set(Some((pos, len)));
            for d in self.displays.borrow().iter() {
                d.set_position(pos, len);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::monotonic_position;

    #[test]
    fn playback_position_ignores_small_backward_jitter() {
        assert_eq!(monotonic_position(10.0, Some(10.01)), 10.01);
        assert_eq!(monotonic_position(10.2, Some(10.01)), 10.2);
        assert_eq!(monotonic_position(10.0, None), 10.0);
    }
}
