use crate::covers::{Covers, thumbnail};
use crate::library::*;
use crate::menu;
use crate::playback::{Controller, Item};
use adw::prelude::*;
use gtk::{gio, glib};
use std::collections::{BTreeMap, HashMap};
use std::{path::PathBuf, rc::Rc, sync::mpsc};
use wavescopia_core::playback::Player;

pub(crate) fn build(app: &adw::Application) {
    let player = Rc::new(Player::new().expect("could not start GStreamer"));
    let (tx, rx) = async_channel::unbounded();
    let (covers, wanted) = Covers::new();
    let (ask, asked) = mpsc::channel::<String>();
    let t = tx.clone();
    std::thread::spawn(move || {
        for key in wanted {
            let pixels = thumbnail(&key.0, key.1);
            let _ = t.send_blocking(Msg::Cover(key, pixels));
        }
    });
    let t = tx.clone();
    std::thread::spawn(move || {
        let lib = open().ok();
        for text in asked {
            let ids = (!text.trim().is_empty()).then(|| {
                lib.as_ref()
                    .and_then(|l| l.search(&text).ok())
                    .unwrap_or_default()
            });
            let _ = t.send_blocking(Msg::Found(text, ids));
        }
    });

    let (scope, all): (Ids, Ids) = Default::default();
    let stores: [gio::ListStore; 3] =
        std::array::from_fn(|_| gio::ListStore::new::<glib::BoxedAnyObject>());
    let (m0, _) = filtered(&stores[0], all.clone());
    let (m1, _) = filtered(&stores[1], all);
    let (m2, f2) = filtered(&stores[2], scope.clone());
    let controller = Controller::new(player, covers.clone());
    let (albums_page, albums_list) = view(&m0, Some(covers.clone()), true);
    let (artists_page, artists_list) = view(&m1, Some(covers.clone()), true);
    artists_list.add_css_class("artists");
    let (songs_page, songs_list) = view(&m2, Some(covers.clone()), false);
    let clear = gtk::Button::builder()
        .visible(false)
        .margin_top(6)
        .margin_bottom(6)
        .halign(gtk::Align::Center)
        .build();
    let songs_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    songs_box.append(&clear);
    songs_page.set_vexpand(true);
    songs_box.append(&songs_page);

    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &albums_page,
        Some("albums"),
        "Albums",
        "media-optical-symbolic",
    );
    stack.add_titled_with_icon(
        &artists_page,
        Some("artists"),
        "Artists",
        "avatar-default-symbolic",
    );
    stack.add_titled_with_icon(
        &songs_box,
        Some("songs"),
        "Songs",
        "audio-x-generic-symbolic",
    );

    let add = gtk::Button::from_icon_name("list-add-symbolic");
    add.set_tooltip_text(Some("Add folder"));
    let rescan = gio::SimpleAction::new("refresh", None);
    let header = adw::HeaderBar::new();
    header.pack_start(&add);
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search songs, artists or albums")
        .hexpand(true)
        .build();
    let search_bar = adw::Clamp::builder()
        .child(&search)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(6)
        .build();

    let status = gtk::Label::builder()
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    status.add_css_class("dim-label");
    let bottom = adw::ViewSwitcherBar::builder()
        .stack(&stack)
        .reveal(true)
        .build();
    let page = adw::ToolbarView::new();
    page.add_top_bar(&header);
    page.add_top_bar(&search_bar);
    // Al buscar, los resultados sustituyen a las vistas, en cualquier pestaña.
    let body = gtk::Stack::new();
    let results = {
        let (c, scope, f2, clear, stack, search) = (
            controller.clone(),
            scope.clone(),
            f2.clone(),
            clear.clone(),
            stack.clone(),
            search.clone(),
        );
        Rc::new(Results::new(
            covers.clone(),
            move |kind, rows, at| match kind {
                Kind::Song => c.play_from(
                    rows.iter()
                        .map(|o| Item::from(&*o.borrow::<Row>()))
                        .collect(),
                    at,
                ),
                Kind::Album | Kind::Artist => {
                    let row = rows[at].borrow::<Row>();
                    *scope.borrow_mut() = Some(row.ids.iter().copied().collect());
                    f2.changed(gtk::FilterChange::Different);
                    clear.set_label(&format!("Show all (only {})", row.title));
                    clear.set_visible(true);
                    stack.set_visible_child_name("songs");
                    search.set_text("");
                }
            },
        ))
    };
    body.add_named(&stack, Some("browse"));
    body.add_named(&results.root, Some("results"));
    page.set_content(Some(&body));
    let r = results.clone();
    search.connect_activate(move |_| r.activate_first());
    search.connect_stop_search(|s| s.set_text(""));
    page.add_bottom_bar(&status);
    let bar = controller.controls(false);
    page.add_bottom_bar(&bar);
    page.add_bottom_bar(&bottom);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Wavescopia")
        .default_width(900)
        .default_height(650)
        .width_request(360)
        .height_request(540)
        .build();
    let menu = menu::primary(&window, &rescan);
    header.pack_end(&menu);

    // Panel de reproducción a un lado; en ventanas estrechas se superpone.
    // Con su propia cabecera, los botones de la ventana quedan en la esquina derecha.
    let side = adw::ToolbarView::new();
    side.add_css_class("miniplayer");
    let side_header = adw::HeaderBar::builder().show_title(false).build();
    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    back.set_tooltip_text(Some("Library"));
    back.set_action_name(Some("win.panel"));
    side_header.pack_start(&back);
    side.add_top_bar(&side_header);
    side.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .child(&controller.controls(true))
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build(),
    ));
    let split = adw::OverlaySplitView::builder()
        .sidebar(&side)
        .sidebar_position(gtk::PackType::End)
        .min_sidebar_width(300.0)
        .content(&page)
        .show_sidebar(false)
        .build();
    // El fondo va detrás de todo; el tamaño lo sigue marcando la interfaz.
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Fill)
        .can_shrink(true)
        .css_classes(["backdrop"])
        .build();
    let layers = gtk::Overlay::builder().child(&picture).build();
    split.add_css_class("veil");
    layers.add_overlay(&split);
    layers.set_measure_overlay(&split, true);
    window.set_content(Some(&layers));
    window.add_css_class("app");
    // Minimizada u oculta: no hace falta guardar miniaturas.
    let cache = covers.clone();
    window.connect_suspended_notify(move |w| {
        if w.is_suspended() {
            cache.trim();
        }
    });
    let style = crate::settings::Style::load();
    style.apply(&window);
    style.save();
    // El menú acompaña a los botones de la ventana: cambia de cabecera con el panel.
    let (content_header, panel_header) = (header.clone(), side_header.clone());
    split.connect_show_sidebar_notify(move |s| {
        let (from, to) = match s.shows_sidebar() {
            true => (&content_header, &panel_header),
            false => (&panel_header, &content_header),
        };
        if menu.is_ancestor(from) {
            from.remove(&menu);
            to.pack_end(&menu);
        }
    });
    // Con el panel a pantalla completa, la biblioteca no debe verse por detrás.
    let library = page.clone();
    let hide = move |s: &adw::OverlaySplitView| {
        let covered = s.is_collapsed() && s.shows_sidebar();
        library.set_opacity(if covered { 0.0 } else { 1.0 });
    };
    split.connect_collapsed_notify(hide.clone());
    split.connect_show_sidebar_notify(hide);
    back.set_tooltip_text(Some("Close panel"));
    // Sin canción no hay reproductor, ni abajo ni al lado.
    bar.set_visible(false);
    let (c, b, sp) = (controller.clone(), bar.clone(), split.clone());
    let update = Rc::new(move || b.set_visible(c.has_track() && !sp.shows_sidebar()));
    let u = update.clone();
    split.connect_show_sidebar_notify(move |_| u());
    let (sp, u, first) = (split.clone(), update.clone(), std::cell::Cell::new(true));
    controller.on_loaded(move || {
        if first.replace(false) {
            // Esperar a que la ventana tenga tamaño evita medidas negativas al arrancar.
            let sp = sp.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
                sp.set_show_sidebar(true)
            });
        }
        u();
    });
    let c = controller.clone();
    window.connect_close_request(move |_| {
        c.close();
        glib::Propagation::Proceed
    });
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 650sp").unwrap());
    narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
    // En estrecho, el panel ocupa toda la ventana.
    narrow.add_setter(&split, "sidebar-width-fraction", Some(&1.0.to_value()));
    narrow.add_setter(&split, "max-sidebar-width", Some(&650.0.to_value()));
    // Al hacerse pequeña la ventana, pasa a primer plano el reproductor.
    let sp = split.clone();
    let c = controller.clone();
    narrow.connect_apply(move |_| {
        sp.set_show_sidebar(c.has_track());
    });
    let sp = split.clone();
    let c = controller.clone();
    narrow.connect_unapply(move |_| {
        sp.set_show_sidebar(c.has_track());
    });
    window.add_breakpoint(narrow);
    let panel = gio::SimpleAction::new("panel", None);
    let c = controller.clone();
    panel.connect_activate(move |_, _| {
        split.set_show_sidebar(c.has_track() && !split.shows_sidebar())
    });
    window.add_action(&panel);

    search.set_key_capture_widget(Some(&window));
    // El foco pasa al buscador desde la primera letra; si no, se pierden los espacios.
    let grab = move |s: &gtk::SearchEntry| {
        if !s.has_focus() && !s.text().is_empty() {
            s.grab_focus();
            s.set_position(-1);
        }
    };
    search.connect_changed(grab);
    let entry = search.clone();
    stack.connect_visible_child_notify(move |_| entry.set_text(""));
    search.connect_search_changed(move |e| {
        let _ = ask.send(e.text().to_string());
    });
    // Elegir un álbum o artista abre sus canciones.
    for (list, model) in [(albums_list, m0), (artists_list, m1)] {
        let (scope, f2, clear, stack) = (scope.clone(), f2.clone(), clear.clone(), stack.clone());
        list.connect_local("activate", false, move |args| {
            let position: u32 = args[1].get().unwrap();
            let object = model
                .item(position)
                .and_downcast::<glib::BoxedAnyObject>()?;
            let row = object.borrow::<Row>();
            *scope.borrow_mut() = Some(row.ids.iter().copied().collect());
            f2.changed(gtk::FilterChange::Different);
            clear.set_label(&format!("Show all (only {})", row.title));
            clear.set_visible(true);
            // Un título largo no debe ensanchar la ventana.
            if let Some(label) = clear.child().and_downcast::<gtk::Label>() {
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            stack.set_visible_child_name("songs");
            None
        });
    }
    let (sc, f) = (scope.clone(), f2.clone());
    clear.connect_clicked(move |b| {
        *sc.borrow_mut() = None;
        f.changed(gtk::FilterChange::Different);
        b.set_visible(false);
    });

    let start = {
        let (tx, add, rescan, status) = (tx, add.clone(), rescan.clone(), status.clone());
        Rc::new(move |root: Option<PathBuf>| {
            add.set_sensitive(false);
            rescan.set_enabled(false);
            status.set_text("Looking for changes…");
            scan(tx.clone(), root);
        })
    };
    let s = start.clone();
    rescan.connect_activate(move |_, _| s(None));
    let (s, w) = (start.clone(), window.clone());
    add.connect_clicked(move |_| {
        let s = s.clone();
        gtk::FileDialog::new().select_folder(Some(&w), gio::Cancellable::NONE, move |folder| {
            if let Some(path) = folder.ok().and_then(|f| f.path()) {
                s(Some(path));
            }
        });
    });
    let (c, items) = (controller.clone(), m2.clone());
    songs_list.connect_local("activate", false, move |args| {
        let position: u32 = args[1].get().unwrap();
        // La cola es la lista tal como se ve en este momento.
        let queue = (0..items.n_items())
            .filter_map(|i| items.item(i).and_downcast::<glib::BoxedAnyObject>())
            .map(|o| Item::from(&*o.borrow::<Row>()))
            .collect();
        c.play_from(queue, position as usize);
        None
    });
    let search_text = search.clone();
    glib::spawn_future_local(async move {
        while let Ok(msg) = rx.recv().await {
            match msg {
                Msg::Library(list) => {
                    let (mut albums, mut songs) = (Vec::new(), Vec::new());
                    let mut artists: BTreeMap<String, Row> = BTreeMap::new();
                    for a in list {
                        let title = if a.title.is_empty() {
                            "No album".to_string()
                        } else {
                            a.title
                        };
                        let file = a.tracks[0].path.clone();
                        let art = file.clone();
                        let ids: Vec<i64> = a.tracks.iter().map(|t| t.id).collect();
                        artists
                            .entry(a.artist.to_lowercase())
                            .or_insert_with(|| Row {
                                title: a.artist.clone(),
                                subtitle: String::new(),
                                ids: Vec::new(),
                                file: file.clone(),
                                art: art.clone(),
                            })
                            .ids
                            .extend(&ids);
                        albums.push(Row {
                            title: title.clone(),
                            subtitle: a.artist,
                            ids,
                            file,
                            art: art.clone(),
                        });
                        songs.extend(a.tracks.into_iter().map(|t| Row {
                            title: t.title,
                            subtitle: format!("{} · {title}", t.artist),
                            ids: vec![t.id],
                            file: t.path,
                            art: art.clone(),
                        }));
                    }
                    let artists = artists
                        .into_values()
                        .map(|mut r| {
                            r.subtitle = format!("Songs: {}", r.ids.len());
                            r
                        })
                        .collect();
                    covers.clear();
                    fill(&stores[0], albums);
                    fill(&stores[1], artists);
                    fill(&stores[2], songs);
                    // La biblioteca cambió: repetir la búsqueda activa.
                    search_text.emit_by_name::<()>("search-changed", &[]);
                }
                Msg::Session(saved) => {
                    let mut rows = HashMap::new();
                    for object in (0..stores[2].n_items())
                        .filter_map(|i| stores[2].item(i).and_downcast::<glib::BoxedAnyObject>())
                    {
                        let item = Item::from(&*object.borrow::<Row>());
                        rows.insert(object.borrow::<Row>().file.clone(), item);
                    }
                    // Las canciones que ya no existen se saltan.
                    let current = saved.queue.get(saved.index).cloned();
                    let items: Vec<(bool, Item)> = saved
                        .queue
                        .iter()
                        .filter_map(|p| rows.remove(p).map(|i| (Some(p) == current.as_ref(), i)))
                        .collect();
                    let found = items.iter().position(|i| i.0);
                    let seconds = if found.is_some() { saved.seconds } else { 0.0 };
                    let items = items.into_iter().map(|i| i.1).collect();
                    controller.restore(items, found.unwrap_or(0), seconds);
                }
                Msg::Found(text, ids) if text == search_text.text() => match ids {
                    Some(ids) => {
                        results.show(&ids, &stores);
                        body.set_visible_child_name("results");
                    }
                    None => body.set_visible_child_name("browse"),
                },
                Msg::Found(..) => {}
                Msg::Cover(file, pixels) => covers.deliver(file, pixels),
                Msg::Done(result) => {
                    add.set_sensitive(true);
                    rescan.set_enabled(true);
                    match result {
                        Ok(()) => status.set_text(&format!("{} songs", stores[2].n_items())),
                        Err(e) => status.set_text(&format!("Error: {e}")),
                    }
                }
            }
        }
    });
    start(None);
    window.present();
}
