//! La barra de reproducción: posición, arrastre y teclado. No sabe cómo se ve.
use super::styles::{self, Frame, Motion};
use adw::prelude::*;
use std::{cell::Cell, rc::Rc};

pub(super) struct SeekBar {
    pub root: gtk::Overlay,
    track: gtk::DrawingArea,
    wave: gtk::DrawingArea,
    /// Invisible: solo aporta ratón, teclado y accesibilidad.
    input: gtk::Scale,
    dragging: Rc<Cell<bool>>,
    motion: Rc<Cell<Motion>>,
}

impl SeekBar {
    pub fn new(mini: bool, seek: impl Fn(f64) + 'static) -> Self {
        let input = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        input.set_opacity(0.0);
        input.set_valign(gtk::Align::End);
        let size = if mini {
            styles::PANEL_WAVE
        } else {
            styles::BAR_WAVE
        };
        let motion = Rc::new(Cell::new(Motion::default()));
        let layer = || {
            let area = gtk::DrawingArea::builder()
                .content_height(size.height)
                .build();
            area.add_css_class("accent");
            area
        };
        let (track, wave) = (layer(), layer());
        crate::settings::watch_bar(&track);
        crate::settings::watch_bar(&wave);
        for (area, is_wave) in [(&track, false), (&wave, true)] {
            let (input, motion) = (input.clone(), motion.clone());
            area.set_draw_func(move |area, cr, width, height| {
                let adjustment = input.adjustment();
                let touched = gtk::StateFlags::PRELIGHT | gtk::StateFlags::ACTIVE;
                let frame = Frame::new(
                    width as f64,
                    height as f64,
                    adjustment.value() / adjustment.upper().max(1.0),
                    input.state_flags().intersects(touched) || input.has_visible_focus(),
                    motion.get(),
                    area.color(),
                );
                if is_wave {
                    styles::wave(cr, &frame, size);
                } else {
                    styles::track(cr, &frame, crate::settings::bar_style());
                }
            });
        }
        let root = gtk::Overlay::builder().child(&track).hexpand(true).build();
        root.add_overlay(&wave);
        root.add_overlay(&input);
        // La onda no recibe clics: llegan a la entrada.
        wave.set_can_target(false);

        let redraw = {
            let (track, wave) = (track.clone(), wave.clone());
            move || {
                track.queue_draw();
                wave.queue_draw();
            }
        };
        let r = redraw.clone();
        input.connect_value_changed(move |_| r());
        input.connect_state_flags_changed(move |_, _| redraw());

        // Mientras se arrastra la música sigue; se salta una vez, al soltar.
        let dragging = Rc::new(Cell::new(false));
        let seek = Rc::new(seek);
        let pointer = gtk::EventControllerLegacy::new();
        pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (d, s, value) = (dragging.clone(), seek.clone(), input.clone());
        pointer.connect_event(move |_, event| {
            use gtk::gdk::EventType as E;
            match event.event_type() {
                E::ButtonPress | E::TouchBegin => d.set(true),
                E::ButtonRelease | E::TouchEnd if d.replace(false) => s(value.value()),
                E::GrabBroken | E::TouchCancel => d.set(false),
                _ => {}
            }
            gtk::glib::Propagation::Proceed
        });
        input.add_controller(pointer);
        let d = dragging.clone();
        input.connect_change_value(move |_, _, value| {
            if !d.get() {
                seek(value);
            }
            gtk::glib::Propagation::Proceed
        });
        Self {
            root,
            track,
            wave,
            input,
            dragging,
            motion,
        }
    }

    /// Devuelve el segundo que se muestra: al arrastrar, el destino.
    pub fn set_position(&self, pos: f64, len: f64) -> f64 {
        self.input.set_range(0.0, len.max(1.0));
        if self.dragging.get() {
            return self.input.value();
        }
        self.input.set_value(pos);
        pos
    }

    /// Un paso de animación; se llama desde el temporizador del reproductor.
    pub fn animate(&self, playing: bool) {
        let mut motion = self.motion.get();
        let enabled = self.track.settings().is_gtk_enable_animations();
        if motion.step(playing && enabled) {
            self.motion.set(motion);
            match crate::settings::bar_style() {
                0 => self.wave.queue_draw(),
                3 => self.track.queue_draw(),
                _ => {}
            }
        }
    }
}
