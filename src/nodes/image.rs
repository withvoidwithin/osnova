use super::*;
use crate::{media::Media, model::ImageNode};
pub(crate) struct Images<'a> {
    pub project: &'a mut Project,
    pub space: KeyId,
    pub media: &'a mut Media,
    pub insert: &'a mut Option<ImageNode>,
}
impl Board {
    pub(crate) fn images(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        view: View,
        state: &mut Images<'_>,
        enabled: bool,
    ) -> bool {
        let origin = view.origin(area);
        let z = view.zoom;
        let Some(space) = state
            .project
            .data
            .spaces
            .iter_mut()
            .find(|s| s.id == state.space)
        else {
            return false;
        };
        let nodes = &mut space.content.images;
        let mut changed = false;
        let mut remove = None;
        if let Some(pos) = self.image_at.take()
            && let Some(mut n) = self.asset.take()
        {
            n.position = pos;
            self.clear();
            self.image = Some(n.id);
            nodes.push(n);
            changed = true;
        }
        if enabled {
            let mouse = ui.input(|i| i.pointer.interact_pos());
            let mut center = area.center();
            if let Some(pos) = mouse.filter(|p| area.contains(*p))
                && ui.input(|i| i.pointer.primary_released())
                && let Some(image) = DragAndDrop::take_payload::<ImageNode>(ui.ctx())
            {
                *state.insert = Some((*image).clone());
                center = pos;
            }
            if let Some(mut n) = state.insert.take() {
                n.position = ((center - origin) / z - Vec2::from(n.size) * 0.5).into();
                self.clear();
                self.image = Some(n.id);
                nodes.push(n);
                changed = true;
            }
            if !self.selected.is_empty() || self.editing.is_some() {
                self.image = None
            }
            if !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Delete)) {
                remove = self.image
            }
        }
        for n in nodes.iter_mut() {
            let r =
                Rect::from_min_size(origin + Vec2::from(n.position) * z, Vec2::from(n.size) * z);
            if !ui.is_rect_visible(r) && self.image != Some(n.id) {
                continue;
            }
            let resp = ui.interact(r, Id::new(("image", n.id)), Sense::click_and_drag());
            if enabled && (resp.clicked() || resp.secondary_clicked() || resp.drag_started()) {
                self.clear();
                self.image = Some(n.id)
            }
            if enabled && resp.dragged() {
                n.position = (Vec2::from(n.position) + resp.drag_delta() / z).into();
                changed = true;
            }
            if enabled {
                resp.context_menu(|ui| {
                    if ui.button("Delete Node").clicked() {
                        remove = Some(n.id);
                        ui.close_menu()
                    }
                });
            }
            if let Some(root) = state.project.paths.get(&n.root) {
                state.media.paint(ui, r, &root.join(&n.path), true);
            } else {
                text(
                    ui.painter(),
                    r.left_center(),
                    "Directory not mapped",
                    FONT_LABEL,
                    ERROR,
                )
            }
            if self.image == Some(n.id) {
                ui.painter()
                    .rect_stroke(r, 2, Stroke::new(1_f32, ACCENT), StrokeKind::Inside);
                let grip = Rect::from_center_size(r.max, Vec2::splat(11.));
                ui.painter().rect_filled(grip, 2, ACCENT);
                let resize = ui
                    .interact(grip, Id::new(("image_resize", n.id)), Sense::drag())
                    .on_hover_cursor(CursorIcon::ResizeNwSe);
                if enabled && resize.dragged() {
                    let s = Vec2::from(n.size);
                    n.size = (s * ((s.x + resize.drag_delta().x / z).max(16.) / s.x))
                        .max(Vec2::splat(1.))
                        .into();
                    changed = true;
                }
            }
        }
        if let Some(id) = remove {
            nodes.retain(|n| n.id != id);
            self.image = None;
            changed = true
        }
        changed
    }
}
