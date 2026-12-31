use gst::prelude::*;
use gstreamer as gst;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub enum Event {
    Finished,
    /// La siguiente canción empezó sola, sin pausa.
    Advanced,
    Failed(String),
    /// Segundo de la canción y energía (0 a 1) de las bandas graves y medias.
    Spectrum(f64, Vec<f32>),
}

/// El segundo campo es la posición pendiente de restaurar.
pub struct Player(gst::Element, std::cell::Cell<Option<f64>>, Arc<Gapless>);

#[derive(Default)]
struct Gapless {
    /// Duración de la canción que se está oyendo.
    length: Mutex<Option<gst::ClockTime>>,
    next: Mutex<Option<String>>,
    switching: AtomicBool,
}

impl Player {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        gst::init()?;
        let bin = gst::ElementFactory::make("playbin3").build()?;
        // Solo audio: así las carátulas incrustadas no abren una ventana de video.
        bin.set_property_from_str("flags", "audio+soft-volume");
        // ReplayGain según las etiquetas (con limitador) y análisis para la onda.
        // Si falta algún plugin, se reproduce igual, sin esos extras.
        match gst::parse::bin_from_description(
            "audioconvert ! rgvolume name=rg ! rglimiter ! audioconvert ! \
             spectrum bands=96 threshold=-70 interval=33000000",
            true,
        ) {
            Ok(filter) => bin.set_property("audio-filter", &filter),
            Err(e) => eprintln!("Audio filters unavailable: {e}"),
        }
        // Se llama desde un hilo de GStreamer poco antes de acabar la canción.
        let gapless = Arc::new(Gapless::default());
        let shared = gapless.clone();
        bin.connect("about-to-finish", false, move |values| {
            let bin = values[0].get::<gst::Element>().ok()?;
            if let Some(uri) = shared.next.lock().ok()?.take() {
                shared.switching.store(true, Ordering::SeqCst);
                bin.set_property("uri", uri);
            }
            None
        });
        Ok(Self(bin, Default::default(), gapless))
    }

    /// Carga en pausa en el segundo indicado.
    pub fn load(&self, path: &Path, seconds: f64) -> Result<(), Box<dyn std::error::Error>> {
        self.stop();
        let uri = gst::glib::filename_to_uri(path, None)?;
        self.0.set_property("uri", uri.as_str());
        self.1.set(Some(seconds));
        self.0.set_state(gst::State::Paused)?;
        Ok(())
    }

    pub fn play(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        self.stop();
        let uri = gst::glib::filename_to_uri(path, None)?;
        self.0.set_property("uri", uri.as_str());
        self.0.set_state(gst::State::Playing)?;
        Ok(())
    }

    /// Alterna pausa y devuelve `true` si queda sonando.
    pub fn toggle(&self) -> bool {
        let playing = self.0.current_state() == gst::State::Playing;
        let next = if playing {
            gst::State::Paused
        } else {
            gst::State::Playing
        };
        self.0.set_state(next).is_ok() && !playing
    }

    pub fn position(&self) -> Option<(f64, f64)> {
        let pos = self.0.query_position::<gst::ClockTime>()?;
        // Al preparar la siguiente, GStreamer ya informa su duración aunque todavía
        // suene la actual: mientras dura el cambio se conserva la anterior.
        let mut known = self.2.length.lock().ok()?;
        if !self.2.switching.load(Ordering::SeqCst) {
            *known = self.0.query_duration::<gst::ClockTime>();
        }
        let len = (*known)?;
        Some((
            pos.mseconds() as f64 / 1000.0,
            len.mseconds() as f64 / 1000.0,
        ))
    }

    pub fn seek(&self, seconds: f64, playing: bool) {
        let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE;
        let target = gst::ClockTime::from_mseconds((seconds * 1000.0) as u64);
        if self.0.seek_simple(flags, target).is_ok() && playing {
            // Por si la salida de audio se quedó detenida tras vaciar el búfer.
            let _ = self.0.set_state(gst::State::Playing);
        }
    }

    /// Volumen percibido de 0 a 1.
    pub fn set_volume(&self, value: f64) {
        self.0.set_property("volume", value.clamp(0.0, 1.0).powi(3));
    }

    /// Canción que seguirá sin pausa a la actual.
    pub fn set_next(&self, path: Option<&Path>) {
        if let Ok(mut next) = self.2.next.lock() {
            *next = path
                .and_then(|p| gst::glib::filename_to_uri(p, None).ok())
                .map(Into::into);
        }
    }

    /// Ganancia de álbum (al escuchar en orden) o de pista (en aleatorio).
    pub fn set_album_gain(&self, album: bool) {
        let filter = self.0.property::<Option<gst::Element>>("audio-filter");
        if let Some(rg) = filter
            .and_downcast::<gst::Bin>()
            .and_then(|b| b.by_name("rg"))
        {
            rg.set_property("album-mode", album);
        }
    }

    pub fn stop(&self) {
        self.set_next(None);
        self.2.switching.store(false, Ordering::SeqCst);
        self.1.set(None);
        let _ = self.0.set_state(gst::State::Null);
    }

    /// Fin de la canción o error pendiente, si lo hay.
    pub fn poll(&self) -> Option<Event> {
        let bus = self.0.bus()?;
        while let Some(msg) = bus.pop() {
            match msg.view() {
                gst::MessageView::StreamStart(_) => {
                    if self.2.switching.swap(false, Ordering::SeqCst) {
                        return Some(Event::Advanced);
                    }
                }
                gst::MessageView::Element(e) => {
                    let data = e.structure().filter(|s| s.name() == "spectrum");
                    if let Some(s) = data
                        && let Ok(time) = s.get::<gst::ClockTime>("stream-time")
                        && let Ok(list) = s.get::<gst::List>("magnitude")
                    {
                        let bands = list
                            .iter()
                            .take(32)
                            .map(|v| {
                                ((v.get::<f32>().unwrap_or(-70.0) + 70.0) / 55.0).clamp(0.0, 1.0)
                            })
                            .collect();
                        return Some(Event::Spectrum(time.mseconds() as f64 / 1000.0, bands));
                    }
                }
                // Solo se puede saltar cuando el archivo ya está preparado.
                gst::MessageView::AsyncDone(_) => {
                    if let Some(s) = self.1.take() {
                        let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE;
                        let _ = self
                            .0
                            .seek_simple(flags, gst::ClockTime::from_mseconds((s * 1000.0) as u64));
                    }
                }
                gst::MessageView::Eos(_) => return Some(Event::Finished),
                gst::MessageView::Error(e) => return Some(Event::Failed(e.error().to_string())),
                _ => {}
            }
        }
        None
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}
