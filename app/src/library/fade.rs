//! Desvanece los bordes de una lista cuando queda contenido por ver.
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

const HEIGHT: f32 = 32.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Fade;

    #[glib::object_subclass]
    impl ObjectSubclass for Fade {
        const NAME: &'static str = "WavescopiaFade";
        type Type = super::Fade;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Fade {
        fn dispose(&self) {
            if let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Fade {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(child) = widget.first_child().and_downcast::<gtk::ScrolledWindow>() else {
                return;
            };
            let (w, h) = (widget.width() as f32, widget.height() as f32);
            let adj = child.vadjustment();
            let above = adj.value() - adj.lower() > 1.0;
            let below = adj.upper() - adj.page_size() - adj.value() > 1.0;
            if h <= HEIGHT * 2.0 || !(above || below) {
                widget.snapshot_child(&child, snapshot);
                return;
            }
            let alpha = |a| gdk::RGBA::new(0.0, 0.0, 0.0, a);
            let edge = HEIGHT / h;
            snapshot.push_mask(gsk::MaskMode::Alpha);
            snapshot.append_linear_gradient(
                &graphene::Rect::new(0.0, 0.0, w, h),
                &graphene::Point::new(0.0, 0.0),
                &graphene::Point::new(0.0, h),
                &[
                    gsk::ColorStop::new(0.0, alpha(if above { 0.0 } else { 1.0 })),
                    gsk::ColorStop::new(edge, alpha(1.0)),
                    gsk::ColorStop::new(1.0 - edge, alpha(1.0)),
                    gsk::ColorStop::new(1.0, alpha(if below { 0.0 } else { 1.0 })),
                ],
            );
            snapshot.pop();
            widget.snapshot_child(&child, snapshot);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct Fade(ObjectSubclass<imp::Fade>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Fade {
    pub fn new(child: &gtk::ScrolledWindow) -> Self {
        let fade: Self = glib::Object::new();
        child.set_parent(&fade);
        let adj = child.vadjustment();
        let weak = fade.downgrade();
        adj.connect_value_changed(move |_| {
            if let Some(f) = weak.upgrade() {
                f.queue_draw();
            }
        });
        let weak = fade.downgrade();
        adj.connect_changed(move |_| {
            if let Some(f) = weak.upgrade() {
                f.queue_draw();
            }
        });
        fade
    }
}
