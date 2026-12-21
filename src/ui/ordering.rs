use super::Ui;
use adw::{gtk, prelude::*};
use gtk::{gdk, graphene, gsk};
use std::rc::Rc;

fn drag_preview(row: &gtk::Widget) -> Option<gdk::Paintable> {
    let width = row.width() as f32;
    let height = row.height() as f32;
    let bounds = graphene::Rect::new(0., 0., width, height);
    let snapshot = gtk::Snapshot::new();
    snapshot.push_opacity(0.9);
    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, 10.));
    if let Some(color) = row.style_context().lookup_color("window_bg_color") {
        snapshot.append_color(&color, &bounds);
    }
    gtk::WidgetPaintable::new(Some(row)).snapshot(&snapshot, width.into(), height.into());
    snapshot.pop();
    snapshot.pop();
    snapshot.to_paintable(Some(&graphene::Size::new(width, height)))
}

impl Ui {
    pub(super) fn bind_background_click(self: &Rc<Self>, content: &gtk::ScrolledWindow) {
        let click = gtk::GestureClick::new();
        click.set_name(Some("clear-profile-selection"));
        click.set_button(gdk::BUTTON_PRIMARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(target) = gesture
                .widget()
                .and_then(|content| content.pick(x, y, gtk::PickFlags::DEFAULT))
            else {
                return;
            };
            let controls = [
                gtk::ListBoxRow::static_type(),
                gtk::Button::static_type(),
                gtk::MenuButton::static_type(),
                gtk::SearchEntry::static_type(),
                gtk::Scrollbar::static_type(),
                gtk::Popover::static_type(),
            ];
            if controls
                .iter()
                .any(|&kind| target.type_().is_a(kind) || target.ancestor(kind).is_some())
            {
                return;
            }
            ui.rows.unselect_all();
            ui.selection_anchor.set(None);
        });
        content.add_controller(click);
    }

    pub(super) fn bind_selection(self: &Rc<Self>, row: &adw::ActionRow) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(|gesture, _, x, y| {
            let Some(widget) = gesture
                .widget()
                .and_then(|row| row.pick(x, y, gtk::PickFlags::DEFAULT))
            else {
                return;
            };
            if widget.is::<gtk::Button>()
                || widget.ancestor(gtk::Button::static_type()).is_some()
                || widget.is::<gtk::MenuButton>()
                || widget.ancestor(gtk::MenuButton::static_type()).is_some()
            {
                gesture.set_state(gtk::EventSequenceState::Denied);
            }
        });
        let weak = Rc::downgrade(self);
        click.connect_released(move |gesture, _, _, _| {
            if let Some(ui) = weak.upgrade()
                && let Some(row) = gesture.widget().and_downcast::<gtk::ListBoxRow>()
            {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                ui.select_profile(&row, gesture.current_event_state());
            }
        });
        row.add_controller(click);
    }

    pub(super) fn select_profile(&self, row: &gtk::ListBoxRow, state: gdk::ModifierType) {
        let ids = self.row_ids.borrow();
        let index = row.index() as usize;
        let Some(&id) = ids.get(index) else { return };
        let multi = self.rows.selection_mode() == gtk::SelectionMode::Multiple;
        let extend = multi && state.contains(gdk::ModifierType::CONTROL_MASK);
        if multi
            && state.contains(gdk::ModifierType::SHIFT_MASK)
            && let Some(anchor) = self.selection_anchor.get()
            && let Some(start) = ids.iter().position(|&item| item == anchor)
            && self
                .rows
                .row_at_index(start as i32)
                .is_some_and(|item| item.is_child_visible())
        {
            if !extend {
                self.rows.unselect_all();
            }
            for i in start.min(index)..=start.max(index) {
                if let Some(item) = self.rows.row_at_index(i as i32)
                    && item.is_child_visible()
                {
                    self.rows.select_row(Some(&item));
                }
            }
            return;
        }
        if row.is_selected() {
            self.rows.unselect_row(row);
            self.selection_anchor
                .set(self.selected_ids().last().copied());
        } else {
            if !extend {
                self.rows.unselect_all();
            }
            self.rows.select_row(Some(row));
            self.selection_anchor.set(Some(id));
        }
    }

    pub(super) fn selected_ids(&self) -> Vec<i64> {
        let ids = self.row_ids.borrow();
        self.rows
            .selected_rows()
            .iter()
            .filter(|row| row.is_child_visible())
            .filter_map(|row| ids.get(row.index() as usize).copied())
            .collect()
    }

    pub(super) fn moving_ids(&self, id: i64) -> Vec<i64> {
        let selected = self.selected_ids();
        if selected.contains(&id) {
            selected
        } else {
            vec![id]
        }
    }

    fn visible_ids(&self) -> Vec<i64> {
        self.row_ids
            .borrow()
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                self.rows
                    .row_at_index(*index as i32)
                    .is_some_and(|row| row.is_child_visible())
            })
            .map(|(_, id)| *id)
            .collect()
    }

    fn move_profiles(self: &Rc<Self>, source: i64, target: i64, after: bool) -> bool {
        let moving = self.moving_ids(source);
        let mut order = self.visible_ids();
        if moving.contains(&target) || !order.contains(&source) {
            return false;
        }
        let moved: Vec<_> = order
            .iter()
            .filter(|id| moving.contains(id))
            .copied()
            .collect();
        order.retain(|id| !moving.contains(id));
        let Some(index) = order.iter().position(|id| *id == target) else {
            return false;
        };
        let insert = index + usize::from(after);
        order.splice(insert..insert, moved);
        if let Err(error) = self.db.reorder(&order) {
            self.error(&error.to_string());
            return false;
        }
        super::Level::Info.log(format!(
            "Moved profiles {moving:?} to position {} in the visible list.",
            insert + 1
        ));
        self.refresh();
        true
    }

    pub(super) fn bind_reordering(self: &Rc<Self>, id: i64, row: &adw::ActionRow) {
        let drag = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        drag.connect_prepare(move |source, x, y| {
            let row = source.widget()?;
            let preview = drag_preview(&row);
            source.set_icon(preview.as_ref(), x.round() as i32, y.round() as i32);
            Some(gdk::ContentProvider::for_value(&id.to_value()))
        });
        row.add_controller(drag);
        let target = gtk::DropTarget::new(i64::static_type(), gdk::DragAction::MOVE);
        target.connect_motion(|target, _, y| {
            if let Some(row) = target.widget() {
                let after = y > f64::from(row.height()) / 2.;
                let (active, inactive) = if after {
                    ("insert-after", "insert-before")
                } else {
                    ("insert-before", "insert-after")
                };
                row.remove_css_class(inactive);
                row.add_css_class(active);
            }
            gdk::DragAction::MOVE
        });
        target.connect_leave(|target| {
            if let Some(row) = target.widget() {
                row.remove_css_class("insert-before");
                row.remove_css_class("insert-after");
            }
        });
        let weak = Rc::downgrade(self);
        target.connect_drop(move |target, value, _, y| {
            let (Some(ui), Ok(source), Some(row)) =
                (weak.upgrade(), value.get::<i64>(), target.widget())
            else {
                return false;
            };
            ui.move_profiles(source, id, y > f64::from(row.height()) / 2.)
        });
        row.add_controller(target);
    }
}
