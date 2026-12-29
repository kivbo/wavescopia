use crate::settings::{BACKGROUNDS, BARS, SHAPES, Style, THEMES, valid_color};
use adw::prelude::*;
use gtk::gio;
use std::{cell::RefCell, rc::Rc};

/// Aplica y guarda cada cambio al momento.
type Change = Rc<dyn Fn(&dyn Fn(&mut Style))>;

fn combo(title: &str, options: &[&str], selected: u32) -> adw::ComboRow {
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(options))
        .selected(selected)
        .build()
}

fn slider(
    title: &str,
    range: (i32, i32),
    value: i32,
    change: impl Fn(i32) + 'static,
) -> adw::ActionRow {
    let scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        range.0 as f64,
        range.1 as f64,
        1.0,
    );
    scale.set_value(value as f64);
    scale.set_width_request(200);
    scale.connect_value_changed(move |s| change(s.value().round() as i32));
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&scale);
    row
}

fn group(title: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(title).build()
}

fn preferences(parent: &adw::ApplicationWindow) {
    let style = Rc::new(RefCell::new(Style::load()));
    let change: Change = {
        let (style, window) = (style.clone(), parent.clone());
        Rc::new(move |edit| {
            edit(&mut style.borrow_mut());
            style.borrow().apply(&window);
            style.borrow().save();
        })
    };
    let now = style.borrow().clone();

    let theme = group("Theme");
    let names: Vec<&str> = THEMES.iter().map(|t| t.0).collect();
    let row = combo("Color scheme", &names, now.theme);
    let c = change.clone();
    row.connect_selected_notify(move |row| {
        let selected = row.selected();
        c(&|s| s.theme = selected);
    });
    theme.add(&row);

    // Un grupo para la ventana y otro igual para el minireproductor.
    type Set<T> = fn(&mut Style, T);
    let surface = |title: &str,
                   options: &[&str],
                   selected: u32,
                   value: &str,
                   set: Set<u32>,
                   set_color: Set<String>| {
        let group = group(title);
        let mode = combo("Style", options, selected);
        let color = adw::EntryRow::builder()
            .title("Color (#RRGGBB)")
            .text(value)
            .show_apply_button(true)
            .build();
        color.set_visible(selected == 1);
        let (c, entry) = (change.clone(), color.clone());
        mode.connect_selected_notify(move |m| {
            let selected = m.selected();
            entry.set_visible(selected == 1);
            c(&|s| set(s, selected));
        });
        let c = change.clone();
        color.connect_apply(move |entry| {
            let text = entry.text().to_string();
            if valid_color(&text) {
                entry.remove_css_class("error");
                c(&|s| set_color(s, text.clone()));
            } else {
                entry.add_css_class("error");
            }
        });
        group.add(&mode);
        group.add(&color);
        group
    };
    let background = surface(
        "Window background",
        &BACKGROUNDS,
        now.background,
        &now.color,
        |s, v| s.background = v,
        |s, v| s.color = v,
    );

    let blur = group("Blur amount");
    let c = change.clone();
    blur.add(&slider("Window", (1, 16), now.blur, move |v| {
        c(&|s| s.blur = v)
    }));

    let progress = group("Progress bar");
    let bar = combo("Style", &BARS, now.bar);
    let c = change.clone();
    bar.connect_selected_notify(move |row| {
        let selected = row.selected();
        c(&|s| s.bar = selected);
    });
    progress.add(&bar);

    let cover = group("Player cover");
    let shapes: Vec<&str> = SHAPES.iter().map(|s| s.0).collect();
    let shape = combo("Shape", &shapes, now.shape);
    let c = change.clone();
    shape.connect_selected_notify(move |row| {
        let selected = row.selected();
        c(&|s| s.shape = selected);
    });
    cover.add(&shape);

    let appearance = adw::PreferencesPage::builder()
        .title("Appearance")
        .icon_name("applications-graphics-symbolic")
        .build();
    for g in [&theme, &background, &progress, &blur, &cover] {
        appearance.add(g);
    }
    let window = adw::PreferencesWindow::builder()
        .transient_for(parent)
        .modal(true)
        .search_enabled(false)
        .default_height(620)
        .build();
    window.add(&appearance);
    window.present();
}

fn about(parent: &adw::ApplicationWindow) {
    adw::AboutWindow::builder()
        .transient_for(parent)
        .modal(true)
        .application_name("Wavescopia")
        .application_icon("audio-x-generic")
        .developer_name("kivbo")
        .version(env!("CARGO_PKG_VERSION"))
        .license_type(gtk::License::MitX11)
        .website("https://github.com/kivbo/wavescopia")
        .build()
        .present();
}

/// Menú principal; `refresh` lo conecta la ventana, que sabe escanear.
pub(crate) fn primary(
    window: &adw::ApplicationWindow,
    refresh: &gio::SimpleAction,
) -> gtk::MenuButton {
    window.add_action(refresh);
    for (name, open) in [
        ("preferences", preferences as fn(&adw::ApplicationWindow)),
        ("about", about),
    ] {
        let action = gio::SimpleAction::new(name, None);
        let parent = window.clone();
        action.connect_activate(move |_, _| open(&parent));
        window.add_action(&action);
    }
    let menu = gio::Menu::new();
    menu.append(Some("Check for changes"), Some("win.refresh"));
    menu.append(Some("Preferences"), Some("win.preferences"));
    menu.append(Some("About Wavescopia"), Some("win.about"));
    gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Main menu")
        .menu_model(&menu)
        .primary(true)
        .build()
}
