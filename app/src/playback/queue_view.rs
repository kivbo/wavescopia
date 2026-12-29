//! La cola: lo que sigue, para saltar a una canción o quitarla.
use super::Controller;
use adw::prelude::*;
use std::rc::Rc;

/// Las canciones siguientes que se listan como máximo.
const SHOWN: usize = 100;

fn fill(list: &gtk::ListBox, controller: &Rc<Controller>) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    let upcoming: Vec<(usize, String, String)> = controller
        .queue
        .borrow()
        .after(SHOWN)
        .map(|(at, item)| (at, item.title.clone(), item.subtitle.clone()))
        .collect();
    for (at, title, subtitle) in upcoming {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .activatable(true)
            .title_lines(1)
            .subtitle_lines(1)
            .build();
        row.set_title(&title);
        row.set_subtitle(&subtitle);
        let remove = gtk::Button::from_icon_name("list-remove-symbolic");
        remove.set_tooltip_text(Some("Remove from queue"));
        remove.set_valign(gtk::Align::Center);
        remove.add_css_class("flat");
        let (c, l) = (controller.clone(), list.downgrade());
        remove.connect_clicked(move |_| {
            c.remove(at);
            if let Some(list) = l.upgrade() {
                fill(&list, &c);
            }
        });
        row.add_suffix(&remove);
        let c = controller.clone();
        row.connect_activated(move |_| c.jump(at));
        list.append(&row);
    }
}

pub(super) fn button(controller: &Rc<Controller>) -> gtk::MenuButton {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_placeholder(Some(
        &gtk::Label::builder()
            .label("Nothing up next")
            .margin_top(24)
            .margin_bottom(24)
            .build(),
    ));
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .width_request(320)
        .height_request(360)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let popover = gtk::Popover::builder().child(&scrolled).build();
    let c = controller.clone();
    // La lista se arma al abrir, así siempre está al día.
    popover.connect_show(move |_| fill(&list, &c));
    let button = gtk::MenuButton::builder()
        .icon_name("view-list-symbolic")
        .tooltip_text("Queue")
        .popover(&popover)
        .build();
    button.add_css_class("flat");
    button
}
