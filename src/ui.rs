use crate::render::*;
use eframe::egui::*;
pub fn rect(at: Pos2, w: f32, h: f32) -> Rect {
    Rect::from_min_size(at, vec2(w, h))
}
pub fn text(p: &Painter, at: Pos2, s: &str, size: f32, c: Color32) {
    p.text(at, Align2::LEFT_CENTER, s, font(size), c);
}
pub fn hit(ui: &mut Ui, r: Rect, id: impl std::hash::Hash) -> Response {
    ui.interact(r, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn box_fill(p: &Painter, r: Rect, selected: bool, hover: bool) {
    p.rect(
        r,
        RADIUS_TREE,
        if selected {
            SURFACE_SELECTED
        } else if hover {
            LIGHT_HOVER
        } else {
            SURFACE_CONTROL
        },
        Stroke::new(1_f32, if selected { LINE_SELECTED } else { LINE_BORDER }),
        StrokeKind::Inside,
    );
}
pub fn button(
    ui: &mut Ui,
    r: Rect,
    id: &str,
    label: &str,
    glyph: &'static str,
    selected: bool,
) -> Response {
    let resp = hit(ui, r, id);
    let p = ui.painter();
    box_fill(p, r, selected, resp.hovered() || resp.has_focus());
    let c = if selected { ACCENT } else { WHITE };
    if !glyph.is_empty() {
        icon(
            p,
            glyph,
            if label.is_empty() {
                r.center()
            } else {
                r.left_center() + vec2(21., 0.)
            },
            ICON_BUTTON,
            c,
        )
    }
    if !label.is_empty() {
        if glyph.is_empty() {
            p.text(r.center(), Align2::CENTER_CENTER, label, font(FONT_ROW), c);
        } else {
            text(p, r.left_center() + vec2(40., 0.), label, FONT_ROW, c)
        }
    }
    resp
}
pub fn input(ui: &mut Ui, r: Rect, id: Id, val: &mut String, hint: &str, select: bool) -> Response {
    let focus = ui.memory(|m| m.has_focus(id)) || select;
    box_fill(ui.painter(), r, focus, false);
    if select {
        ui.memory_mut(|m| m.request_focus(id))
    }
    let mut out = ui
        .scope_builder(
            UiBuilder::new()
                .max_rect(r.shrink2(vec2(9., 0.)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                TextEdit::singleline(val)
                    .id(id)
                    .font(font(FONT_ROW))
                    .frame(false)
                    .desired_width(ui.available_width())
                    .hint_text(RichText::new(hint).color(DIM))
                    .show(ui)
            },
        )
        .inner;
    if select {
        out.state
            .cursor
            .set_char_range(Some(eframe::egui::text::CCursorRange::two(
                eframe::egui::text::CCursor::new(0),
                eframe::egui::text::CCursor::new(val.chars().count()),
            )));
        out.state.store(ui.ctx(), id);
        out.response.scroll_to_me(None);
        ui.ctx().request_repaint();
    }
    out.response
}
