mod seek_bar;
mod styles;

use super::Controller;
use adw::prelude::*;
use gtk::{gio, glib};
use seek_bar::SeekBar;
use std::{path::Path, rc::Rc};
use wavescopia_core::{covers::format_info, playback::Repeat};

pub(super) struct Display {
    bar: SeekBar,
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
    time: gtk::Label,
    total: gtk::Label,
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
    pub fn wave(&self, playing: bool) {
        self.bar.animate(playing);
    }

    pub fn set_position(&self, pos: f64, len: f64) {
        let pos = self.bar.set_position(pos, len);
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

        let c = self.clone();
        let bar = SeekBar::new(mini, move |seconds| c.seek(seconds));
        let seek = row(8);
        for l in [&time, &total] {
            l.set_valign(gtk::Align::End);
            l.set_margin_bottom(8);
        }
        seek.append(&time);
        seek.append(&bar.root);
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
        self.displays.borrow_mut().push(Display {
            bar,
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
            time,
            total,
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
