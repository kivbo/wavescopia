//! Resultados de la búsqueda: canciones primero, luego álbumes y artistas.
use super::Row;
use crate::covers::Covers;
use adw::prelude::*;
use gtk::{gio, glib};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Song,
    Album,
    Artist,
}

pub(crate) struct Results {
    pub root: super::fade::Fade,
    content: gtk::Box,
    covers: Rc<Covers>,
    open: Rc<dyn Fn(Kind, Vec<glib::BoxedAnyObject>, usize)>,
}

/// Filas que coinciden, ordenadas por la mejor posición de sus canciones.
fn best(
    store: &gio::ListStore,
    rank: &HashMap<i64, usize>,
    limit: usize,
) -> Vec<glib::BoxedAnyObject> {
    let mut found: Vec<(usize, glib::BoxedAnyObject)> = (0..store.n_items())
        .filter_map(|i| store.item(i).and_downcast::<glib::BoxedAnyObject>())
        .filter_map(|o| {
            let at = o
                .borrow::<Row>()
                .ids
                .iter()
                .filter_map(|id| rank.get(id))
                .min()
                .copied();
            at.map(|at| (at, o))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().take(limit).map(|f| f.1).collect()
}

impl Results {
    pub fn new(
        covers: Rc<Covers>,
        open: impl Fn(Kind, Vec<glib::BoxedAnyObject>, usize) + 'static,
    ) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_margin_top(8);
        content.set_margin_bottom(16);
        let clamp = adw::Clamp::builder()
            .child(&content)
            .margin_start(12)
            .margin_end(12)
            .build();
        let root = gtk::ScrolledWindow::builder()
            .child(&clamp)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        Self {
            root: super::fade::Fade::new(&root),
            content,
            covers,
            open: Rc::new(open),
        }
    }

    /// Muestra los resultados; `stores` son álbumes, artistas y canciones.
    pub fn show(&self, ids: &[i64], stores: &[gio::ListStore; 3]) {
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
        }
        let rank: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let sections = [
            ("Songs", Kind::Song, best(&stores[2], &rank, 30)),
            ("Albums", Kind::Album, best(&stores[0], &rank, 6)),
            ("Artists", Kind::Artist, best(&stores[1], &rank, 5)),
        ];
        for (name, kind, rows) in sections {
            if rows.is_empty() {
                continue;
            }
            let heading = gtk::Label::builder()
                .label(name)
                .xalign(0.0)
                .margin_top(8)
                .build();
            heading.add_css_class("heading");
            let list = gtk::ListBox::new();
            list.add_css_class("boxed-list");
            list.add_css_class("results");
            list.set_selection_mode(gtk::SelectionMode::None);
            for object in &rows {
                let row = object.borrow::<Row>();
                let item = adw::ActionRow::builder()
                    .use_markup(false)
                    .activatable(true)
                    .title_lines(1)
                    .subtitle_lines(1)
                    .build();
                item.set_title(&row.title);
                item.set_subtitle(&row.subtitle);
                let image = gtk::Image::builder().pixel_size(40).build();
                crate::playback::round(&image);
                self.covers.request(&image, &row.art);
                item.add_prefix(&image);
                list.append(&item);
            }
            let open = self.open.clone();
            list.connect_row_activated(move |_, item| {
                open(kind, rows.clone(), item.index() as usize)
            });
            self.content.append(&heading);
            self.content.append(&list);
        }
        if self.content.first_child().is_none() {
            self.content.append(
                &adw::StatusPage::builder()
                    .title("No results")
                    .icon_name("system-search-symbolic")
                    .build(),
            );
        }
    }

    /// Enter abre el primer resultado.
    pub fn activate_first(&self) {
        let mut child = self.content.first_child();
        while let Some(widget) = child {
            if let Some(list) = widget.downcast_ref::<gtk::ListBox>()
                && let Some(row) = list.row_at_index(0)
            {
                row.activate();
                return;
            }
            child = widget.next_sibling();
        }
    }
}
