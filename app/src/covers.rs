//! Carátulas: se decodifican al tamaño que se ven y la caché se limita por memoria.
use adw::prelude::*;
use gtk::{gdk, gdk_pixbuf::Pixbuf, gio, glib};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::{rc::Rc, sync::mpsc};
use wavescopia_core::covers::cover;

/// Tope de las miniaturas guardadas.
const LIMIT: usize = 24 * 1024 * 1024;

pub(crate) type Pixels = Option<(glib::Bytes, i32, i32, i32, bool)>;
/// Archivo y lado en píxeles.
pub(crate) type Key = (PathBuf, i32);

#[cfg(target_env = "gnu")]
unsafe extern "C" {
    safe fn malloc_trim(pad: usize) -> std::ffi::c_int;
}

/// Devuelve al sistema la memoria libre que el asignador se había quedado.
pub(crate) fn release_memory() {
    #[cfg(target_env = "gnu")]
    malloc_trim(0);
}

pub(crate) fn thumbnail(file: &Path, size: i32) -> Pixels {
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(cover(file)?));
    let p = Pixbuf::from_stream_at_scale(&stream, size, size, true, gio::Cancellable::NONE).ok()?;
    Some((
        p.read_pixel_bytes(),
        p.width(),
        p.height(),
        p.rowstride(),
        p.has_alpha(),
    ))
}

#[derive(Default)]
struct Cache {
    ready: HashMap<Key, Option<gdk::Texture>>,
    order: VecDeque<Key>,
    bytes: usize,
    waiting: HashMap<Key, Vec<glib::WeakRef<gtk::Image>>>,
}

fn weight(texture: Option<&gdk::Texture>) -> usize {
    texture.map_or(0, |t| (t.width() * t.height() * 4) as usize)
}

/// Identifica qué carátula está esperando cada widget.
fn name((file, size): &Key) -> String {
    format!("{size}:{}", file.to_string_lossy())
}

fn show(image: &gtk::Image, texture: Option<&gdk::Texture>) {
    match texture {
        Some(t) => image.set_paintable(Some(t)),
        None => image.set_icon_name(Some("media-optical-symbolic")),
    }
}

fn upload((bytes, w, h, stride, alpha): (glib::Bytes, i32, i32, i32, bool)) -> gdk::Texture {
    let format = if alpha {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    gdk::MemoryTexture::new(w, h, format, &bytes, stride as usize).upcast()
}

pub(crate) struct Covers {
    cache: RefCell<Cache>,
    want: mpsc::Sender<Key>,
}

impl Covers {
    pub fn new() -> (Rc<Self>, mpsc::Receiver<Key>) {
        let (want, wanted) = mpsc::channel();
        (
            Rc::new(Self {
                cache: Default::default(),
                want,
            }),
            wanted,
        )
    }

    pub fn clear(&self) {
        *self.cache.borrow_mut() = Cache::default();
    }

    /// Suelta las miniaturas guardadas, sin olvidar las que están pendientes.
    pub fn trim(&self) {
        let mut c = self.cache.borrow_mut();
        c.ready.clear();
        c.order.clear();
        c.bytes = 0;
        drop(c);
        release_memory();
    }

    pub fn request(&self, image: &gtk::Image, file: &Path) {
        let size = image.pixel_size().max(16) * image.scale_factor();
        let key = (file.to_path_buf(), size);
        image.set_widget_name(&name(&key));
        let mut c = self.cache.borrow_mut();
        show(image, c.ready.get(&key).and_then(Option::as_ref));
        if !c.ready.contains_key(&key) {
            let list = c.waiting.entry(key.clone()).or_default();
            if list.is_empty() {
                let _ = self.want.send(key);
            }
            list.push(image.downgrade());
        }
    }

    /// Carátula grande para el reproductor, sin pasar por la caché.
    pub fn large(&self, image: &gtk::Image, file: &Path) {
        let size = image.pixel_size().max(48) * image.scale_factor();
        let key = name(&(file.to_path_buf(), size));
        if image.widget_name().as_str() == key {
            return;
        }
        image.set_widget_name(&key);
        let (weak, file) = (image.downgrade(), file.to_path_buf());
        glib::spawn_future_local(async move {
            let pixels = gio::spawn_blocking(move || thumbnail(&file, size))
                .await
                .ok()
                .flatten();
            if let Some(image) = weak.upgrade()
                && image.widget_name().as_str() == key
            {
                show(&image, pixels.map(upload).as_ref());
            }
            release_memory();
        });
    }

    pub fn deliver(&self, key: Key, pixels: Pixels) {
        let texture = pixels.map(upload);
        let mut c = self.cache.borrow_mut();
        for image in c
            .waiting
            .remove(&key)
            .unwrap_or_default()
            .iter()
            .filter_map(|w| w.upgrade())
        {
            if image.widget_name().as_str() == name(&key) {
                show(&image, texture.as_ref());
            }
        }
        c.bytes += weight(texture.as_ref());
        c.ready.insert(key.clone(), texture);
        c.order.push_back(key);
        while c.bytes > LIMIT
            && let Some(old) = c.order.pop_front()
        {
            let freed = c.ready.remove(&old).flatten();
            c.bytes -= weight(freed.as_ref());
        }
        // Al terminar una tanda, se devuelve lo usado para decodificar.
        if c.waiting.is_empty() {
            release_memory();
        }
    }
}
