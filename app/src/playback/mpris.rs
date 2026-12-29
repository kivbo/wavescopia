//! MPRIS: teclas multimedia, playerctl, barras del escritorio y letras externas.
use super::Controller;
use gtk::glib;
use mpris_server::{Metadata, PlaybackStatus, Player, Time};
use std::{rc::Rc, time::Duration};

/// Lo que se anuncia al escritorio.
#[derive(PartialEq, Default)]
pub(super) struct Snapshot {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub file: std::path::PathBuf,
    pub length: f64,
}

fn time(seconds: f64) -> Time {
    Time::from_micros((seconds * 1_000_000.0) as i64)
}

pub(super) fn serve(controller: &Rc<Controller>) {
    let weak = Rc::downgrade(controller);
    glib::spawn_future_local(async move {
        let built = Player::builder("io.github.kivbo.Wavescopia")
            .identity("Wavescopia")
            .desktop_entry("io.github.kivbo.Wavescopia")
            .can_play(true)
            .can_pause(true)
            .can_go_next(true)
            .can_go_previous(true)
            .can_seek(true)
            .build()
            .await;
        let player = match built {
            Ok(player) => Rc::new(player),
            Err(e) => return eprintln!("MPRIS is not available: {e}"),
        };
        let w = weak.clone();
        player.connect_play_pause(move |_| {
            if let Some(c) = w.upgrade() {
                c.toggle();
            }
        });
        for play in [true, false] {
            let w = weak.clone();
            let set = move |_: &Player| {
                if let Some(c) = w.upgrade()
                    && c.playing.get() != play
                {
                    c.toggle();
                }
            };
            if play {
                player.connect_play(set);
            } else {
                player.connect_pause(set.clone());
                player.connect_stop(set);
            }
        }
        let w = weak.clone();
        player.connect_next(move |_| {
            if let Some(c) = w.upgrade() {
                c.step(1);
            }
        });
        let w = weak.clone();
        player.connect_previous(move |_| {
            if let Some(c) = w.upgrade() {
                c.step(-1);
            }
        });
        let w = weak.clone();
        player.connect_seek(move |_, offset| {
            if let Some(c) = w.upgrade()
                && let Some((now, _)) = c.player.position()
            {
                c.seek(now + offset.as_micros() as f64 / 1e6);
            }
        });
        let w = weak.clone();
        player.connect_set_position(move |_, _, position| {
            if let Some(c) = w.upgrade() {
                c.seek(position.as_micros() as f64 / 1e6);
            }
        });
        glib::spawn_future_local(player.run());

        let mut last = Snapshot::default();
        let mut position = 0.0;
        while let Some(c) = weak.upgrade() {
            let now = c.snapshot();
            let at = c.player.position().map_or(0.0, |p| p.0);
            drop(c);
            player.set_position(time(at));
            // Un salto se avisa aparte, para que las letras se recoloquen.
            if (at - position).abs() > 1.5 {
                let _ = player.seeked(time(at)).await;
            }
            position = at;
            if now != last {
                let mut metadata = Metadata::builder()
                    .title(now.title.clone())
                    .artist([now.artist.clone()])
                    .album(now.album.clone())
                    .length(time(now.length));
                if let Ok(uri) = glib::filename_to_uri(&now.file, None) {
                    metadata = metadata.url(uri);
                }
                let cover = wavescopia_core::covers::folder_cover(&now.file);
                if let Some(uri) = cover.and_then(|p| glib::filename_to_uri(p, None).ok()) {
                    metadata = metadata.art_url(uri);
                }
                let status = match (now.title.is_empty(), now.playing) {
                    (true, _) => PlaybackStatus::Stopped,
                    (_, true) => PlaybackStatus::Playing,
                    _ => PlaybackStatus::Paused,
                };
                let _ = player.set_metadata(metadata.build()).await;
                let _ = player.set_playback_status(status).await;
                last = now;
            }
            glib::timeout_future(Duration::from_millis(250)).await;
        }
    });
}
