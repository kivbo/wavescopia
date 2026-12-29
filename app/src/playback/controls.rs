use super::Controller;
use adw::prelude::*;
use gtk::{gio, glib};
use std::{cell::Cell, path::Path, rc::Rc};
use wavescopia_core::{covers::format_info, playback::Repeat};

pub(super) struct Display {
    pub image: gtk::Image,
    title: gtk::Label,
    artist: gtk::Label,
    album: gtk::Label,
    badge: gtk::Label,
    next: gtk::Label,
    next_card: gtk::Box,
    play: gtk::Button,
    shuffle: gtk::Button,
    repeat: gtk::Button,
    scale: gtk::Scale,
    time: gtk::Label,
    total: gtk::Label,
    dragging: Rc<Cell<bool>>,
    area: gtk::DrawingArea,
    motion: Rc<Cell<Motion>>,
    /// En el panel, artista y álbum van en líneas separadas.
    mini: bool,
}

fn clock(seconds: f64) -> String {
    format!("{}:{:02}", seconds as u64 / 60, seconds as u64 % 60)
}

fn highlight(button: &gtk::Button, on: bool) {
    if on {
        button.add_css_class("accent");
    } else {
        button.remove_css_class("accent");
    }
}

impl Display {
    pub fn set_playing(&self, playing: bool) {
        let icon = if playing { "pause" } else { "start" };
        self.play
            .set_icon_name(&format!("media-playback-{icon}-symbolic"));
    }

    pub fn set_modes(&self, shuffle: bool, repeat: Repeat) {
        highlight(&self.shuffle, shuffle);
        highlight(&self.repeat, repeat != Repeat::Off);
        self.repeat.set_icon_name(match repeat {
            Repeat::One => "media-playlist-repeat-song-symbolic",
            _ => "media-playlist-repeat-symbolic",
        });
    }

    pub fn set_track(&self, title: &str, subtitle: &str, next: Option<&str>) {
        self.title.set_text(title);
        match subtitle.rsplit_once(" · ").filter(|_| self.mini) {
            Some((artist, album)) => {
                self.album.set_text(album);
                self.artist.set_text(artist);
            }
            None => self.artist.set_text(subtitle),
        }
        self.next.set_text(next.unwrap_or_default());
        self.next_card.set_visible(self.mini && next.is_some());
    }

    /// La cabecera del archivo se lee fuera del hilo principal.
    pub fn format(&self, file: &Path) {
        if !self.mini {
            return;
        }
        let key = file.to_string_lossy().into_owned();
        if self.badge.widget_name().as_str() == key {
            return;
        }
        self.badge.set_widget_name(&key);
        self.badge.set_visible(false);
        let (badge, file) = (self.badge.clone(), file.to_path_buf());
        glib::spawn_future_local(async move {
            let info = gio::spawn_blocking(move || format_info(&file))
                .await
                .ok()
                .flatten();
            if let Some(info) = info.filter(|_| badge.widget_name().as_str() == key) {
                badge.set_text(&info);
                badge.set_visible(true);
            }
        });
    }

    /// Un paso de la animación: la onda crece al sonar y se aplana despacio al pausar.
    pub fn wave(&self, playing: bool, bands: &[f32]) {
        let mut m = self.motion.get();
        let target = if playing && self.area.settings().is_gtk_enable_animations() {
            1.0
        } else {
            0.0
        };
        if target == 0.0 && m.amplitude == 0.0 {
            return;
        }
        m.amplitude += (target - m.amplitude) * 0.1;
        if m.amplitude < 0.01 {
            m.amplitude = 0.0;
        }
        // Los graves y medios se reparten por toda la barra, y cada hueso se compara
        // con lo más fuerte que le llegó hace poco: así se mueven todos.
        for i in 0..BONES {
            let raw = bands.get((i * 5) % 14).copied().unwrap_or(0.0);
            m.peak[i] = raw.max(m.peak[i] * 0.985).max(0.2);
            let level = raw / m.peak[i];
            let want = ((level - 0.45) / 0.55).max(0.0);
            // Resorte: el hilo sube con ganas y suelta despacio.
            let pull = if want > m.height[i] { 0.18 } else { 0.11 };
            m.speed[i] = (m.speed[i] + (want - m.height[i]) * pull) * 0.62;
            m.height[i] = (m.height[i] + m.speed[i]).clamp(0.0, 1.0);
        }
        m.phase = (m.phase + 0.105) % (std::f64::consts::TAU * 10.0);
        self.motion.set(m);
        self.area.queue_draw();
    }

    pub fn set_position(&self, pos: f64, len: f64) {
        self.scale.set_range(0.0, len.max(1.0));
        // Al arrastrar no se le quita la barra al ratón; el tiempo muestra el destino.
        let pos = if self.dragging.get() {
            self.scale.value()
        } else {
            self.scale.set_value(pos);
            pos
        };
        self.time.set_text(&clock(pos));
        self.total.set_text(&clock(len));
    }
}

impl Controller {
    /// Barra inferior o, con `mini`, el panel lateral.
    pub fn controls(self: &Rc<Self>, mini: bool) -> gtk::Box {
        let column = |spacing| gtk::Box::new(gtk::Orientation::Vertical, spacing);
        let row = |spacing| gtk::Box::new(gtk::Orientation::Horizontal, spacing);
        let root = column(if mini { 14 } else { 6 });
        root.set_margin_top(6);
        root.set_margin_bottom(10);
        root.set_margin_start(16);
        root.set_margin_end(16);
        let label = |class: &str| {
            let l = gtk::Label::builder()
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(28)
                .xalign(if mini { 0.5 } else { 0.0 })
                .build();
            l.add_css_class(class);
            l
        };
        let (title, artist, album) = (
            label(if mini { "title-2" } else { "heading" }),
            label("dim-label"),
            label("dim-label"),
        );
        let (time, total, badge) = (label("numeric"), label("numeric"), label("badge"));
        badge.set_halign(gtk::Align::Center);
        badge.set_visible(false);

        let image = gtk::Image::builder()
            .pixel_size(if mini { 230 } else { 48 })
            .icon_name("media-optical-symbolic")
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        round(&image);
        image.add_css_class("disc");
        let names = column(2);
        names.set_hexpand(true);
        names.set_valign(gtk::Align::Center);
        names.append(&title);
        if mini {
            names.append(&album);
        }
        names.append(&artist);

        let buttons = row(if mini { 12 } else { 6 });
        buttons.set_halign(gtk::Align::Center);
        let button = |icon: &str, tip: &str| {
            let b = gtk::Button::from_icon_name(icon);
            b.set_tooltip_text(Some(tip));
            b.set_valign(gtk::Align::Center);
            b.add_css_class("circular");
            b.add_css_class("flat");
            buttons.append(&b);
            b
        };
        let shuffle = button("media-playlist-shuffle-symbolic", "Shuffle");
        let prev = button("media-skip-backward-symbolic", "Previous");
        let play = button("media-playback-start-symbolic", "Play or pause");
        play.remove_css_class("flat");
        play.add_css_class("suggested-action");
        let skip = button("media-skip-forward-symbolic", "Next");
        let repeat = button("media-playlist-repeat-symbolic", "Repeat");
        if !mini {
            button("sidebar-show-right-symbolic", "Now playing panel")
                .set_action_name(Some("win.panel"));
        }

        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        scale.add_css_class("wave");
        let motion = Rc::new(Cell::new(Motion::default()));
        let area = wave_area(
            &scale,
            motion.clone(),
            if mini { PANEL_WAVE } else { BAR_WAVE },
        );
        let track = gtk::Overlay::builder().child(&area).hexpand(true).build();
        scale.set_valign(gtk::Align::End);
        track.add_overlay(&scale);
        let seek = row(8);
        for l in [&time, &total] {
            l.set_valign(gtk::Align::End);
            l.set_margin_bottom(8);
        }
        seek.append(&time);
        seek.append(&track);
        seek.append(&total);

        let next = label("caption");
        next.set_xalign(0.0);
        let next_card = column(2);
        next_card.add_css_class("card");
        next_card.add_css_class("up-next");
        let caption = gtk::Label::builder().label("UP NEXT").xalign(0.0).build();
        caption.add_css_class("caption-heading");
        caption.add_css_class("dim-label");
        next_card.append(&caption);
        next_card.append(&next);
        next_card.set_visible(false);

        if mini {
            root.set_valign(gtk::Align::Center);
            crate::tint::follow(&image);
            for w in [
                image.upcast_ref::<gtk::Widget>(),
                names.upcast_ref(),
                badge.upcast_ref(),
                seek.upcast_ref(),
                buttons.upcast_ref(),
            ] {
                root.append(w);
            }
            let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.05);
            volume.set_value(self.volume.get());
            volume.set_width_request(140);
            let c = self.clone();
            volume.connect_value_changed(move |s| c.set_volume(s.value()));
            let loud = row(8);
            loud.set_halign(gtk::Align::Center);
            loud.append(&gtk::Image::from_icon_name("audio-volume-high-symbolic"));
            loud.append(&volume);
            loud.append(&super::queue_view::button(self));
            root.append(&loud);
            root.append(&next_card);
        } else {
            let info = row(12);
            info.append(&image);
            info.append(&names);
            info.append(&buttons);
            root.append(&info);
            root.append(&seek);
            // Clic en la carátula: abre el panel.
            image.set_cursor_from_name(Some("pointer"));
            let click = gtk::GestureClick::new();
            click.connect_released(|gesture, _, _, _| {
                if let Some(widget) = gesture.widget() {
                    let _ = gtk::prelude::WidgetExt::activate_action(&widget, "win.panel", None);
                }
            });
            image.add_controller(click);
        }

        let c = self.clone();
        shuffle.connect_clicked(move |_| c.toggle_shuffle());
        let c = self.clone();
        prev.connect_clicked(move |_| c.step(-1));
        let c = self.clone();
        play.connect_clicked(move |_| c.toggle());
        let c = self.clone();
        skip.connect_clicked(move |_| c.step(1));
        let c = self.clone();
        repeat.connect_clicked(move |_| c.cycle_repeat());
        // Mientras se arrastra, la música sigue igual; se salta una sola vez al soltar.
        let dragging = Rc::new(Cell::new(false));
        let pointer = gtk::EventControllerLegacy::new();
        pointer.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (c, d, bar) = (self.clone(), dragging.clone(), scale.clone());
        pointer.connect_event(move |_, event| {
            use gtk::gdk::EventType as E;
            match event.event_type() {
                E::ButtonPress | E::TouchBegin => d.set(true),
                E::ButtonRelease | E::TouchEnd if d.replace(false) => c.seek(bar.value()),
                E::GrabBroken | E::TouchCancel => d.set(false),
                _ => {}
            }
            gtk::glib::Propagation::Proceed
        });
        scale.add_controller(pointer);
        // Teclado y rueda del ratón: saltan al momento.
        let (c, d) = (self.clone(), dragging.clone());
        scale.connect_change_value(move |_, _, value| {
            if !d.get() {
                c.seek(value);
            }
            gtk::glib::Propagation::Proceed
        });
        self.displays.borrow_mut().push(Display {
            image,
            title,
            artist,
            album,
            badge,
            next,
            next_card,
            play,
            shuffle,
            repeat,
            scale,
            time,
            total,
            dragging,
            area,
            motion,
            mini,
        });
        self.refresh();
        root
    }
}

/// Recorta la imagen con las esquinas de la clase `cover`.
pub(crate) fn round(image: &gtk::Image) {
    image.add_css_class("cover");
    image.set_overflow(gtk::Overflow::Hidden);
}

/// Medidas de la onda de cada reproductor, en píxeles.
#[derive(Clone, Copy)]
struct Wave {
    height: i32,
    /// Distancia entre huesos.
    gap: f64,
}

/// Panel: barra corta. Franja inferior: barra ancha, con crestas más largas.
const PANEL_WAVE: Wave = Wave {
    height: 52,
    gap: 36.0,
};
const BAR_WAVE: Wave = Wave {
    height: 46,
    gap: 52.0,
};

/// Arcos disponibles; cada uno cuelga de su propio hilo.
const BONES: usize = 32;

#[derive(Clone, Copy, Default)]
struct Motion {
    amplitude: f64,
    height: [f32; BONES],
    speed: [f32; BONES],
    peak: [f32; BONES],
    /// Solo lo usa el estilo Squiggly.
    phase: f64,
}

/// Dibuja la barra y su onda; la escala va encima, invisible salvo el tirador.
fn wave_area(scale: &gtk::Scale, motion: Rc<Cell<Motion>>, wave: Wave) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_height(wave.height)
        .build();
    crate::settings::watch_bar(&area);
    let redraw = area.clone();
    scale.connect_state_flags_changed(move |_, _| redraw.queue_draw());
    area.add_css_class("accent");
    let redraw = area.clone();
    scale.connect_value_changed(move |_| redraw.queue_draw());
    let scale = scale.clone();
    area.set_draw_func(move |area, cr, width, height| {
        const PAD: f64 = 12.0;
        let adjustment = scale.adjustment();
        let fraction = adjustment.value() / adjustment.upper().max(1.0);
        let end = PAD + (width as f64 - 2.0 * PAD) * fraction;
        // La línea pasa justo por el centro del tirador.
        let y = scale
            .compute_bounds(area)
            .map_or(height as f64 - 10.0, |b| (b.y() + b.height() / 2.0) as f64);
        let c = area.color();
        let paint =
            |alpha| cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, alpha);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        let right = width as f64 - PAD;
        let line = |from: (f64, f64), to: (f64, f64), thick: f64, alpha: f64| {
            paint(alpha);
            cr.set_line_width(thick);
            cr.move_to(from.0, from.1);
            cr.line_to(to.0, to.1);
            let _ = cr.stroke();
        };
        // La pista completa tenue y encima lo ya reproducido.
        let flat = |thick: f64| {
            line((PAD, y), (right, y), thick, 0.28);
            line((PAD, y), (end, y), thick, 1.0);
        };
        match crate::settings::bar_style() {
            // Apple Music: sin tirador y engorda al tocarla.
            1 => {
                let touched = gtk::StateFlags::PRELIGHT | gtk::StateFlags::ACTIVE;
                return flat(if scale.state_flags().intersects(touched) {
                    15.0
                } else {
                    8.0
                });
            }
            2 => return flat(4.0),
            // Android 13: lo reproducido serpentea y se alisa al pausar.
            3 => {
                line((end, y), (right, y), 4.0, 0.28);
                paint(1.0);
                let mut x = PAD;
                cr.move_to(x, y);
                let amplitude = 4.0 * motion.get().amplitude;
                while x < end {
                    x = (x + 2.0).min(end);
                    let angle = x / 28.0 * std::f64::consts::TAU - motion.get().phase * 3.0;
                    cr.line_to(x, y + amplitude * angle.sin());
                }
                let _ = cr.stroke();
                return line((end, y - 9.0), (end, y + 9.0), 5.0, 1.0);
            }
            // Material 3: pista gruesa, hueco y tirador vertical.
            4 => {
                line((PAD, y), ((end - 14.0).max(PAD), y), 12.0, 1.0);
                line(((end + 14.0).min(right), y), (right, y), 12.0, 0.28);
                return line((end, y - 13.0), (end, y + 13.0), 5.0, 1.0);
            }
            _ => flat(11.0),
        }
        let m = motion.get();
        // Conforme avanza la canción, los arcos crecen un poco.
        let grow = fraction.clamp(0.0, 1.0);
        let top = (y - 2.0) * m.amplitude * (0.55 + 0.35 * grow);
        if top < 0.5 || end - PAD < 8.0 {
            return;
        }
        // Huesos a distancia fija; el arco siempre tiene el mismo radio, así no hay picos.
        let gap = wave.gap;
        let half = gap * (0.8 + 0.35 * grow);
        // Detrás, una onda ancha que se desliza; delante, los arcos.
        let length = gap * 5.0;
        cr.move_to(PAD, y);
        let mut x = PAD;
        while x <= end {
            let angle = (x / length) * std::f64::consts::TAU - m.phase;
            let level = 0.6 + 0.32 * angle.sin() + 0.08 * (angle * 1.3 + m.phase).sin();
            let edge = ((x - PAD) / 40.0).min((end - x) / 30.0).clamp(0.0, 1.0);
            cr.line_to(x, y - top * level * edge * edge * (3.0 - 2.0 * edge));
            x += 4.0;
        }
        cr.line_to(end, y);
        cr.close_path();
        paint(0.35);
        let _ = cr.fill();
        for (offset, scale, alpha) in [(0.0, 0.9, 0.9)] {
            cr.move_to(PAD, y);
            let mut x = PAD;
            while x <= end {
                let from = ((x - PAD - offset - half) / gap).ceil().max(0.0) as usize;
                let to = ((x - PAD - offset + half) / gap).floor().max(0.0) as usize;
                // Donde dos arcos se cruzan se mezclan sin sumarse.
                let mut mix = 0.0;
                for i in from..=to {
                    let d = (x - PAD - offset - i as f64 * gap) / half;
                    if d.abs() < 1.0 {
                        let arc = 0.5 + 0.5 * (d * std::f64::consts::PI).cos();
                        let bone = m.height[(i + (offset > 0.0) as usize * 3) % BONES] as f64;
                        mix += (arc * bone).powi(4);
                    }
                }
                let edge = ((x - PAD) / 40.0).min((end - x) / 30.0).clamp(0.0, 1.0);
                let smooth = edge * edge * (3.0 - 2.0 * edge);
                cr.line_to(x, y - top * scale * mix.powf(0.25).min(1.0) * smooth);
                x += 4.0;
            }
            cr.line_to(end, y);
            cr.close_path();
            paint(alpha);
            let _ = cr.fill();
        }
    });
    area
}
