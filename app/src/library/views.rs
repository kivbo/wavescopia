use super::Row;
use crate::covers::Covers;
use adw::prelude::*;
use gtk::{gio, glib};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

/// Lista (o cuadrícula, si hay `covers`) que solo crea los widgets visibles.
pub(crate) fn view(
    model: &impl IsA<gio::ListModel>,
    covers: Option<Rc<Covers>>,
    grid: bool,
) -> (super::fade::Fade, gtk::ListBase) {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        cell.set_margin_top(8);
        cell.set_margin_bottom(8);
        cell.set_margin_start(8);
        cell.set_margin_end(8);
        if grid {
            let image = gtk::Image::builder().pixel_size(160).build();
            crate::playback::round(&image);
            image.set_halign(gtk::Align::Center);
            image.set_valign(gtk::Align::Center);
            cell.append(&image);
        } else {
            cell.set_orientation(gtk::Orientation::Horizontal);
            cell.set_spacing(12);
            let image = gtk::Image::builder().pixel_size(40).build();
            crate::playback::round(&image);
            image.set_halign(gtk::Align::Center);
            image.set_valign(gtk::Align::Center);
            cell.append(&image);
        }
        for class in ["heading", "dim-label"] {
            let label = gtk::Label::builder()
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(if grid { 18 } else { -1 })
                .xalign(if grid { 0.5 } else { 0.0 })
                .build();
            label.add_css_class(class);
            text.append(&label);
        }
        cell.append(&text);
        item.downcast_ref::<gtk::ListItem>()
            .unwrap()
            .set_child(Some(&cell));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let object = item.item().and_downcast::<glib::BoxedAnyObject>().unwrap();
        let row = object.borrow::<Row>();
        let mut child = item.child().unwrap().first_child().unwrap();
        if let Some(covers) = &covers {
            covers.request(child.downcast_ref::<gtk::Image>().unwrap(), &row.art);
        }
        // Con carátula, el texto es el hermano de la imagen.
        let text = child.next_sibling().unwrap();
        child = text.first_child().unwrap();
        child
            .downcast_ref::<gtk::Label>()
            .unwrap()
            .set_text(&row.title);
        child
            .next_sibling()
            .and_downcast::<gtk::Label>()
            .unwrap()
            .set_text(&row.subtitle);
    });
    let selection = gtk::NoSelection::new(Some(model.clone().upcast()));
    let list: gtk::ListBase = if grid {
        let g = gtk::GridView::new(Some(selection), Some(factory));
        g.set_max_columns(12);
        g.set_single_click_activate(true);
        g.upcast()
    } else {
        let l = gtk::ListView::new(Some(selection), Some(factory));
        l.set_single_click_activate(true);
        l.add_css_class("navigation-sidebar");
        l.upcast()
    };
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    (super::fade::Fade::new(&scrolled), list)
}

pub(crate) type Ids = Rc<RefCell<Option<HashSet<i64>>>>;

/// Muestra las filas que coinciden con la búsqueda y con el álbum o artista elegido.
pub(crate) fn filtered(
    store: &gio::ListStore,
    scope: Ids,
) -> (gtk::FilterListModel, gtk::CustomFilter) {
    let filter = gtk::CustomFilter::new(move |object| {
        let row = object
            .downcast_ref::<glib::BoxedAnyObject>()
            .unwrap()
            .borrow::<Row>();
        scope
            .borrow()
            .as_ref()
            .is_none_or(|s| row.ids.iter().any(|id| s.contains(id)))
    });
    (
        gtk::FilterListModel::new(Some(store.clone()), Some(filter.clone())),
        filter,
    )
}

pub(crate) fn fill(store: &gio::ListStore, rows: Vec<Row>) {
    let objects: Vec<_> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
    store.splice(0, store.n_items(), &objects);
}
