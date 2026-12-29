//! Ajustes de apariencia: se guardan en un archivo y se aplican como CSS.
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};

/// El índice es lo que se guarda.
pub(crate) const THEMES: [(&str, adw::ColorScheme); 3] = [
    ("Follow system", adw::ColorScheme::Default),
    ("Light", adw::ColorScheme::ForceLight),
    ("Dark", adw::ColorScheme::ForceDark),
];
pub(crate) const BARS: [&str; 5] = ["Wave", "Apple Music", "Classic", "Squiggly", "Material"];
const REPEAT_WORDS: [&str; 3] = ["off", "all", "one"];
const BAR_WORDS: [&str; 5] = ["wave", "apple", "classic", "squiggly", "material"];

thread_local! {
    static BAR: Cell<u32> = const { Cell::new(0) };
    static BAR_AREAS: RefCell<Vec<glib::WeakRef<gtk::DrawingArea>>> = Default::default();
}

pub(crate) fn bar_style() -> u32 {
    BAR.get()
}

/// Las barras registradas se redibujan al cambiar de estilo.
pub(crate) fn watch_bar(area: &gtk::DrawingArea) {
    BAR_AREAS.with_borrow_mut(|areas| areas.push(area.downgrade()));
}

pub(crate) const BACKGROUNDS: [&str; 4] =
    ["Blurred cover", "Solid color", "Follow system", "Glass"];
/// Nombre y `border-radius` de la carátula del reproductor.
pub(crate) const SHAPES: [(&str, &str); 5] = [
    ("Circle", "50%"),
    ("Rounded", "12px"),
    ("Square", "0"),
    ("Squircle", "30%"),
    ("Leaf", "50% 8px"),
];

#[derive(Clone)]
pub(crate) struct Style {
    pub theme: u32,
    pub bar: u32,
    pub shuffle: bool,
    /// 0 sin repetir, 1 toda la cola, 2 una canción.
    pub repeat: u32,
    /// De 0 a 100.
    pub volume: i32,
    pub background: u32,
    pub color: String,
    pub shape: u32,
    /// Radio del desenfoque de la carátula, de 1 a 16.
    pub blur: i32,
}

/// Todos los ajustes viven en `~/.config/wavescopia/config.ini`.
fn file(name: &str) -> std::path::PathBuf {
    glib::user_config_dir().join("wavescopia").join(name)
}

/// Versiones anteriores guardaban el tema aparte, en inglés o en español.
fn old_theme() -> u32 {
    match std::fs::read_to_string(file("tema"))
        .unwrap_or_default()
        .as_str()
    {
        "Light" | "Claro" => 1,
        "Dark" | "Oscuro" => 2,
        _ => 0,
    }
}

/// Cómo se escribe cada opción en el archivo.
const THEME_WORDS: [&str; 3] = ["system", "light", "dark"];
const BACKGROUND_WORDS: [&str; 4] = ["blurred", "solid", "system", "glass"];
const SHAPE_WORDS: [&str; 5] = ["circle", "rounded", "square", "squircle", "leaf"];

/// Solo `#RRGGBB`, para que nada más llegue a la hoja de estilos.
pub(crate) fn valid_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Texto claro u oscuro según lo luminoso que sea el color elegido.
fn text_color(color: &str) -> &'static str {
    let c = gdk::RGBA::parse(color).unwrap_or(gdk::RGBA::BLACK);
    if 0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue() > 0.55 {
        "#1a1a1a"
    } else {
        "#ffffff"
    }
}

/// Pinta una zona de color sólido; el texto se indica widget a widget.
fn solid(areas: &[&str], color: &str) -> String {
    let text = text_color(color);
    let mut css = String::new();
    for area in areas {
        css += &format!("{area} {{ background-color: {color}; color: {text}; }}");
        for part in ["label", "image", "button", "text", "scale trough"] {
            css += &format!("{area} {part} {{ color: {text}; }}");
        }
        css += &format!("{area} .suggested-action image {{ color: white; }}");
    }
    css
}

impl Style {
    pub fn load() -> Self {
        let ini = glib::KeyFile::new();
        let flags = glib::KeyFileFlags::NONE;
        if ini.load_from_file(file("config.ini"), flags).is_err() {
            let _ = ini.load_from_file(file("style.ini"), flags);
        }
        let int = |key, default| ini.integer("style", key).unwrap_or(default);
        // También acepta los números que guardaban versiones anteriores.
        let word = |key, words: &[&str]| {
            let text = ini.string("style", key).ok()?;
            let by_name = words.iter().position(|w| *w == text.as_str());
            let index = by_name.or_else(|| text.parse().ok().filter(|i| *i < words.len()))?;
            Some(index as u32)
        };
        let color = |key| {
            let text = ini
                .string("style", key)
                .map(String::from)
                .unwrap_or_default();
            if valid_color(&text) {
                text
            } else {
                "#1e1e2e".into()
            }
        };
        Self {
            shuffle: ini.boolean("style", "shuffle").unwrap_or(false),
            repeat: word("repeat", &REPEAT_WORDS).unwrap_or(0),
            volume: int("volume", 100).clamp(0, 100),
            bar: word("bar", &BAR_WORDS).unwrap_or(0),
            theme: word("theme", &THEME_WORDS).unwrap_or_else(old_theme),
            blur: int("blur", 8).clamp(1, 16),
            background: word("background", &BACKGROUND_WORDS).unwrap_or(0),
            color: color("color"),
            shape: word("shape", &SHAPE_WORDS).unwrap_or(0),
        }
    }

    pub fn save(&self) {
        let ini = glib::KeyFile::new();
        ini.set_integer("style", "blur", self.blur);
        ini.set_string("style", "color", &self.color);
        ini.set_integer("style", "volume", self.volume);
        ini.set_boolean("style", "shuffle", self.shuffle);
        for (key, words, index) in [
            ("theme", &THEME_WORDS[..], self.theme),
            ("bar", &BAR_WORDS[..], self.bar),
            ("repeat", &REPEAT_WORDS[..], self.repeat),
            ("background", &BACKGROUND_WORDS[..], self.background),
            ("shape", &SHAPE_WORDS[..], self.shape),
        ] {
            ini.set_string("style", key, words[index as usize]);
        }
        let path = file("config.ini");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match ini.save_to_file(path) {
            // Ya migrados, los archivos antiguos sobran.
            Ok(()) => {
                for old in ["style.ini", "tema", "floating"] {
                    let _ = std::fs::remove_file(file(old));
                }
            }
            Err(e) => eprintln!("Could not save the preferences: {e}"),
        }
    }

    fn css(&self) -> String {
        let mut css = format!(
            ".cover.disc {{ border-radius: {}; }}",
            SHAPES[self.shape as usize].1
        );
        if self.background != 0 {
            css += "window.app.plain picture.backdrop { opacity: 0; }
                    window.app.plain .veil { background-color: transparent; }";
            match self.background {
                1 => css += &solid(&["window.app.plain"], &self.color),
                // GTK pide el desenfoque del escritorio desde 20 px (GTK 4.24, GNOME 51).
                3 => {
                    css += &format!(
                        "window.app.plain {{ backdrop-filter: blur({}px);
                    background-color: alpha(@window_bg_color, 0.65); }}",
                        20 + self.blur * 2
                    )
                }
                _ => css += "window.app.plain { background-color: @window_bg_color; }",
            }
        }
        // El tirador: siempre en la clásica; en la de onda, al pasar el ratón; en las demás, nunca.
        match self.bar {
            0 => {}
            2 => css += "scale.wave slider { opacity: 1; }",
            _ => {
                css += "scale.wave slider, scale.wave:hover slider, scale.wave:active slider,
                         scale.wave:focus-within slider { opacity: 0; }"
            }
        }
        css
    }

    pub fn apply(&self, window: &adw::ApplicationWindow) {
        adw::StyleManager::default().set_color_scheme(THEMES[self.theme as usize].1);
        BAR.set(self.bar);
        BAR_AREAS.with_borrow_mut(|areas| {
            areas.retain(|a| a.upgrade().inspect(|a| a.queue_draw()).is_some());
        });
        crate::tint::set_blur(self.blur as usize);
        thread_local!(static PROVIDER: gtk::CssProvider = gtk::CssProvider::new());
        PROVIDER.with(|provider| {
            provider.load_from_string(&self.css());
            if let Some(display) = gdk::Display::default() {
                let priority = gtk::STYLE_PROVIDER_PRIORITY_USER + 2;
                gtk::style_context_add_provider_for_display(&display, provider, priority);
            }
        });
        if self.background == 0 {
            window.remove_css_class("plain");
        } else {
            window.add_css_class("plain");
        }
    }
}
