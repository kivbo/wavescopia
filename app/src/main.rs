mod covers;
mod library;
mod menu;
mod playback;
mod settings;
mod tint;
mod window;

use adw::prelude::*;
use gtk::glib;

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("io.github.kivbo.Wavescopia")
        .build();
    app.connect_startup(|_| {
        let css = gtk::CssProvider::new();
        css.load_from_string(
            ".cover { border-radius: 10px; }
             /* Fondo un 30 % mayor que la ventana; lo que sobra se recorta. */
             picture.backdrop { transform: scale(1.3); }
             .up-next { padding: 8px 12px; }
             /* Líneas claras en vez de negras, y sin el borde donde algo se desplaza. */
             list.boxed-list.results > row { border-bottom-color: alpha(currentColor, 0.12); }
             window.app undershoot.top, window.app undershoot.bottom
               { background: none; box-shadow: none; }
             window.app separator { background-color: alpha(currentColor, 0.12); }
             window.app overlay-split-view > widget.sidebar-pane
               { border-color: alpha(currentColor, 0.12); box-shadow: none; }
             .card.up-next { background-color: alpha(currentColor, 0.05); box-shadow: none; }
             list.boxed-list.results { background-color: alpha(currentColor, 0.1); box-shadow: none; }
             list.boxed-list.results > row { background-color: transparent; }
             .badge { font-size: 0.75em; padding: 1px 6px; border-radius: 5px;
               background-color: alpha(currentColor, 0.12); }
             scale.wave trough, scale.wave trough highlight
               { background: transparent; box-shadow: none; outline: none; }
             scale.wave slider { background-color: @accent_bg_color; opacity: 0; }
             scale.wave:hover slider, scale.wave:active slider,
             scale.wave:focus-within slider { opacity: 1; }
             .miniplayer button.circular { min-width: 44px; min-height: 44px; }
             .miniplayer button.suggested-action { min-width: 60px; min-height: 60px; }
             gridview label.heading { font-weight: 900; font-size: 1.05em; }
             .cover.disc, .artists .cover { border-radius: 50%; }
             window.tinted .veil { background-color: alpha(@window_bg_color, 0.35); }
             window.app .veil widget, window.app .veil toolbarview,
             window.app .veil headerbar, window.app .veil scrolledwindow,
             window.app .veil viewport, window.app .veil gridview,
             window.app .veil listview, window.app .veil actionbar,
             window.app .veil revealer > box
               { background-color: transparent; background-image: none; box-shadow: none; }",
        );
        if let Some(display) = gtk::gdk::Display::default() {
            let priority = gtk::STYLE_PROVIDER_PRIORITY_USER + 1;
            gtk::style_context_add_provider_for_display(&display, &css, priority);
        }
    });
    app.connect_activate(|app| match app.active_window() {
        Some(window) => window.present(),
        None => window::build(app),
    });
    app.run()
}
