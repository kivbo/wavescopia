//! Fondo de la ventana: la carátula reducida a 32×32, desenfocada y extendida.
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::Cell;

const SIDE: usize = 64;

thread_local! {
    static RADIUS: Cell<usize> = const { Cell::new(8) };
    static SOURCE: glib::WeakRef<gtk::Image> = glib::WeakRef::new();
}

/// Cambia la intensidad y vuelve a dibujar el fondo si hace falta.
pub(crate) fn set_blur(radius: usize) {
    if RADIUS.replace(radius) != radius
        && let Some(image) = SOURCE.with(|s| s.upgrade())
    {
        image.notify("paintable");
    }
}

/// Reduce por promedio y suaviza con dos pasadas de caja. Trabaja sobre BGRA.
fn blur(data: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let mut small = vec![0u8; SIDE * SIDE * 4];
    for (i, pixel) in small.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % SIDE, i / SIDE);
        let xs = x * w / SIDE..((x + 1) * w / SIDE).max(x * w / SIDE + 1);
        let ys = y * h / SIDE..((y + 1) * h / SIDE).max(y * h / SIDE + 1);
        let count = (xs.len() * ys.len()) as u32;
        for (c, value) in pixel.iter_mut().enumerate() {
            let sum: u32 = ys
                .clone()
                .flat_map(|sy| xs.clone().map(move |sx| data[(sy * w + sx) * 4 + c] as u32))
                .sum();
            *value = (sum / count) as u8;
        }
    }
    let radius = radius.div_ceil(2);
    // Cada pasada: primero en horizontal (paso 1) y luego en vertical (paso SIDE).
    for (step, line) in [
        (1, SIDE),
        (SIDE, 1),
        (1, SIDE),
        (SIDE, 1),
        (1, SIDE),
        (SIDE, 1),
    ] {
        let source = small.clone();
        for i in 0..SIDE * SIDE {
            let (pos, start) = match step {
                1 => (i % SIDE, i / SIDE * line),
                _ => (i / SIDE, i % SIDE * line),
            };
            let (from, to) = (pos.saturating_sub(radius), (pos + radius).min(SIDE - 1));
            for c in 0..4 {
                let sum: u32 = (from..=to)
                    .map(|p| source[(start + p * step) * 4 + c] as u32)
                    .sum();
                small[i * 4 + c] = (sum / (to - from + 1) as u32) as u8;
            }
        }
    }
    // Promediar apaga los colores; se les devuelve viveza.
    for pixel in small.as_chunks_mut::<4>().0.iter_mut() {
        let gray = (pixel[0] as i32 + pixel[1] as i32 + pixel[2] as i32) / 3;
        for c in &mut pixel[..3] {
            *c = (gray + (*c as i32 - gray) * 3 / 2).clamp(0, 255) as u8;
        }
    }
    small
}

fn background(cover: &gdk::Texture, radius: usize) -> gdk::Texture {
    let (w, h) = (cover.width() as usize, cover.height() as usize);
    let mut data = vec![0; w * h * 4];
    cover.download(&mut data, w * 4);
    let bytes = glib::Bytes::from_owned(blur(&data, w, h, radius));
    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
    gdk::MemoryTexture::new(SIDE as i32, SIDE as i32, format, &bytes, SIDE * 4).upcast()
}

/// Actualiza el fondo cada vez que cambia la carátula del reproductor.
pub(crate) fn follow(image: &gtk::Image) {
    SOURCE.with(|s| s.set(Some(image)));
    image.connect_paintable_notify(move |image| {
        let Some(window) = image.root().and_downcast::<adw::ApplicationWindow>() else {
            return;
        };
        let picture = window
            .content()
            .and_downcast::<gtk::Overlay>()
            .and_then(|o| o.child())
            .and_downcast::<gtk::Picture>();
        let Some(picture) = picture else { return };
        let texture = image.paintable().and_downcast::<gdk::Texture>();
        let radius = RADIUS.get();
        let blurred = texture.as_ref().map(|t| background(t, radius));
        picture.set_paintable(blurred.as_ref());
        if texture.is_some() {
            window.add_css_class("tinted");
        } else {
            window.remove_css_class("tinted");
        }
    });
}
