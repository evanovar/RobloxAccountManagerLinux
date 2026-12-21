use super::{Level, button};
use crate::logging;
use adw::{glib, gtk, prelude::*};
use std::time::Duration;

pub(super) fn page() -> gtk::Box {
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_start(14)
        .margin_end(14)
        .margin_top(6)
        .margin_bottom(14)
        .spacing(6)
        .build();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let title = gtk::Label::builder()
        .label("Session output")
        .hexpand(true)
        .xalign(0.)
        .css_classes(["heading"])
        .build();
    let copy = button("edit-copy-symbolic", "Copy output");
    let clear = button("edit-clear-all-symbolic", "Clear output");
    bar.append(&title);
    bar.append(&copy);
    bar.append(&clear);
    page.append(&bar);
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .monospace(true)
        .top_margin(10)
        .bottom_margin(10)
        .left_margin(12)
        .right_margin(12)
        .pixels_below_lines(4)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .child(&view)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .css_classes(["card"])
        .build();
    page.append(&scroll);
    let buffer = view.buffer();
    let dark = adw::StyleManager::default().is_dark();
    let gray = if dark { "#a8a8a8" } else { "#666666" };
    buffer.create_tag(Some("timestamp"), &[("foreground", &gray)]);
    for (level, light_color, dark_color) in [
        (Level::Info, "#1a5fb4", "#62a0ea"),
        (Level::Warning, "#995500", "#f9c440"),
        (Level::Error, "#c01c28", "#ff7b70"),
        (Level::Success, "#15743c", "#57e389"),
    ] {
        let color = if dark { dark_color } else { light_color };
        buffer.create_tag(
            Some(level.label()),
            &[("foreground", &color), ("weight", &700i32)],
        );
    }
    copy.connect_clicked(glib::clone!(
        #[weak]
        buffer,
        move |button| {
            button.clipboard().set_text(&buffer.text(
                &buffer.start_iter(),
                &buffer.end_iter(),
                false,
            ));
        }
    ));
    clear.connect_clicked(glib::clone!(
        #[weak]
        buffer,
        move |_| {
            logging::clear();
            buffer.set_text("");
        }
    ));
    let mut last = 0;
    let weak = view.downgrade();
    glib::timeout_add_local(Duration::from_millis(200), move || {
        let Some(view) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if view.is_mapped() {
            append_output(&view, &mut last);
        }
        glib::ControlFlow::Continue
    });
    page
}

fn append_output(view: &gtk::TextView, last: &mut u64) {
    let entries = logging::since(*last);
    if entries.is_empty() {
        return;
    }
    let buffer = view.buffer();
    let follow = view
        .vadjustment()
        .is_none_or(|a| a.value() + a.page_size() >= a.upper() - 4.);
    let mut end = buffer.end_iter();
    for entry in entries {
        buffer.insert_with_tags_by_name(&mut end, &entry.timestamp, &["timestamp"]);
        buffer.insert(&mut end, " ");
        let label = entry.level.label();
        buffer.insert_with_tags_by_name(&mut end, label, &[label]);
        buffer.insert(&mut end, &format!(" {}\n", entry.message));
        *last = entry.id;
    }
    let excess = buffer.line_count() - 1 - logging::LIMIT as i32;
    if excess > 0
        && let Some(mut cutoff) = buffer.iter_at_line(excess)
    {
        buffer.delete(&mut buffer.start_iter(), &mut cutoff);
    }
    if follow {
        view.scroll_to_iter(&mut buffer.end_iter(), 0., true, 0., 1.);
    }
}
