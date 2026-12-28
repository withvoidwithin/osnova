mod text;
use crate::{
    canvas::View,
    model::{Id as KeyId, Sizing, TextNode},
    render::*,
    storage::Project,
    ui::*,
};
use eframe::egui::{text::CCursorRange, *};
use std::collections::HashSet;

#[derive(Default)]
pub struct Board {
    space: Option<KeyId>,
    home_id: Option<KeyId>,
    selected: Option<KeyId>,
    editing: Option<KeyId>,
    raw: HashSet<KeyId>,
    add_at: [f32; 2],
    dragging: Option<Drag>,
}
struct Drag {
    id: KeyId,
    press: Pos2,
    bounds: Rect,
    edge: Vec2,
}
enum Op {
    Add,
    Duplicate(KeyId),
    Delete(KeyId),
    Size(KeyId, Sizing),
}
fn menu(ui: &mut Ui, id: KeyId, current: Sizing, op: &mut Option<Op>) {
    ui.set_min_width(154.);
    ui.menu_button("Size", |ui| {
        for (label, size) in [
            ("Auto size", Sizing::Auto),
            ("Auto height", Sizing::AutoHeight),
            ("Fixed size", Sizing::Fixed),
        ] {
            if ui.selectable_label(current == size, label).clicked() {
                *op = Some(Op::Size(id, size));
                ui.close_menu();
            }
        }
    });
    if ui.button("Duplicate Node").clicked() {
        *op = Some(Op::Duplicate(id));
        ui.close_menu();
    }
    if ui
        .button(RichText::new("Delete Node").color(ERROR))
        .clicked()
    {
        *op = Some(Op::Delete(id));
        ui.close_menu();
    }
}

impl Board {
    #[cfg(test)]
    pub fn is_raw(&self, id: KeyId) -> bool {
        self.raw.contains(&id)
    }
    pub fn active(&self) -> bool {
        self.selected.is_some() || self.editing.is_some()
    }
    pub fn clear(&mut self) {
        self.editing = None;
        self.selected = None;
        self.dragging = None;
    }

    fn toggle_raw(&mut self, ctx: &Context, id: KeyId) {
        if !self.raw.remove(&id) {
            self.raw.insert(id);
            self.selected = Some(id);
            self.editing = Some(id);
            ctx.memory_mut(|m| m.request_focus(Id::new(("markdown", id))));
        }
        ctx.request_repaint();
    }
    fn layout(&self, ctx: &Context, id: KeyId, source: &str, wrap: f32, z: f32) -> MarkdownView {
        let editor = Id::new(("markdown", id));
        let raw = self.raw.contains(&id);
        let cursor = TextEdit::load_state(ctx, editor).and_then(|s| s.cursor.char_range());
        let active = (self.editing == Some(id))
            .then(|| cursor.map_or_else(|| source.chars().count(), |r| r.primary.index));
        let galley = text::galley(ctx, source, wrap, raw, active, z);
        let scroll_id = editor.with("world_scroll");
        let scroll_y = ctx.data(|d| d.get_temp::<f32>(scroll_id).unwrap_or_default()) * z;
        MarkdownView {
            id,
            editor,
            raw,
            wrap,
            z,
            galley,
            scroll_id,
            scroll_y,
            cursor,
            active,
        }
    }
    pub fn home(&mut self, ui: &mut Ui, area: Rect, project: &mut Project, enabled: bool) -> bool {
        if self.space.take().is_some() {
            self.clear();
        }
        let stored = project.data.home_text;
        let id = stored.unwrap_or_else(|| *self.home_id.get_or_insert_with(KeyId::new_v4));
        let mut draft = String::new();
        let source = if stored.is_some() {
            match project.read_text(id) {
                Ok(s) => s,
                Err(e) => {
                    text(
                        ui.painter(),
                        area.min + vec2(46., 150.),
                        &e,
                        FONT_ROW,
                        ACCENT_READ_ERROR,
                    );
                    return false;
                }
            }
        } else {
            &mut draft
        };
        let inner = Rect::from_min_max(area.min + vec2(46., 166.), area.max - vec2(46., 42.));
        let raw = self.raw.contains(&id);
        let toggle = rect(area.right_top() + vec2(-82., 78.), 36., 36.);
        if button(ui, toggle, "home_raw", "", "code", raw)
            .on_hover_text(if raw { "Live preview" } else { "Raw Markdown" })
            .clicked()
        {
            self.toggle_raw(ui.ctx(), id);
        }
        let layout = self.layout(ui.ctx(), id, source, inner.width(), 1.);
        let resp = ui.interact(
            inner,
            Id::new(("home", id)),
            if self.editing == Some(id) {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let editable = enabled && (layout.raw || ui.input(|i| i.modifiers.ctrl));
        if editable && resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if editable
            && resp.clicked()
            && let Some(pt) = resp.interact_pointer_pos()
        {
            self.editing = Some(id);
            layout.place_cursor(ui.ctx(), pt - inner.min);
            ui.ctx().request_repaint();
        }
        if self.editing == Some(id)
            && enabled
            && ui.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !inner.expand(12.).contains(p)
                            && !toggle.contains(p)
                            && !bar_rect(area).contains(p)
                    })
            })
        {
            self.clear();
            ui.memory_mut(|m| m.surrender_focus(layout.editor));
        }
        let editing = self.editing == Some(id);
        let mut changed = layout.draw(ui, area, inner, source, enabled, editing);
        if editing && enabled {
            changed |= format_bar(ui.ctx(), area, id, source);
        }
        if changed && stored.is_none() {
            project.data.home_text = Some(id);
            project.new_text(id, draft);
        }
        changed
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        view: View,
        project: &mut Project,
        space: KeyId,
        enabled: bool,
    ) -> bool {
        if self.space != Some(space) {
            self.clear();
            self.space = Some(space);
        }
        let ctx = ui.ctx().clone();
        let z = view.zoom;
        let origin = view.origin(area);
        let mut op = None;
        let mut changed = false;
        let bg = ui.interact(area, ui.id().with(("canvas", space)), Sense::click());
        if bg.secondary_clicked()
            && let Some(pt) = bg.interact_pointer_pos()
        {
            self.add_at = ((pt - origin) / z).into();
        }
        if bg.clicked() || bg.secondary_clicked() {
            self.clear();
        }
        bg.context_menu(|ui| {
            ui.menu_button("Add Node", |ui| {
                if ui.button("Text").clicked() {
                    op = Some(Op::Add);
                    ui.close_menu();
                }
            });
        });
        if enabled
            && let Some(id) = self.selected
            && self.editing.is_none()
            && !ctx.wants_keyboard_input()
        {
            if ui.input(|i| i.key_pressed(Key::Delete)) {
                op = Some(Op::Delete(id));
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::D)) {
                op = Some(Op::Duplicate(id));
            }
        }
        let index = project
            .data
            .spaces
            .iter()
            .position(|s| s.id == space)
            .unwrap();
        let count = project.data.spaces[index].content.texts.len();
        for n in 0..count {
            let node = &project.data.spaces[index].content.texts[n];
            let id = node.id;
            let pos = origin + Vec2::from(node.position) * z;
            if self.editing != Some(id)
                && self.dragging.as_ref().is_none_or(|d| d.id != id)
                && (pos.x > area.right() + 5.
                    || pos.y > area.bottom() + 34.
                    || (node.sizing == Sizing::Fixed
                        && !area.intersects(
                            Rect::from_min_size(pos, Vec2::from(node.size) * z).expand(34.),
                        )))
            {
                continue;
            }
            let result = project.read_text(id).map(|_| ());
            let node = &mut project.data.spaces[index].content.texts[n];

            if let Err(message) = result {
                let p = ui.painter().with_clip_rect(area);
                text(
                    &p,
                    pos + vec2(0., 14.),
                    &message,
                    FONT_LABEL,
                    ACCENT_READ_ERROR,
                );
                continue;
            }
            let source = &mut project.documents.get_mut(&id).unwrap().text;
            changed |= self.draw_node(ui, area, z, pos, node, source, &mut op, enabled);
        }
        if let Some(id) = self.editing
            && enabled
            && let Some(doc) = project.documents.get_mut(&id)
        {
            changed |= format_bar(&ctx, area, id, &mut doc.text);
        }
        if let Some(op) = op {
            let nodes = &mut project.data.spaces[index].content.texts;
            match op {
                Op::Add => {
                    let mut node = TextNode::new(self.add_at);
                    node.position[0] = node.position[0].min((area.right() - origin.x) / z - 90.);
                    node.position[1] = node.position[1].min((area.bottom() - origin.y) / z - 50.);
                    let id = node.id;
                    nodes.push(node);
                    project.new_text(id, String::new());
                    self.selected = Some(id);
                    self.editing = Some(id);
                }
                Op::Duplicate(id) => {
                    if let Some(b) = nodes.iter().find(|b| b.id == id)
                        && let Some(doc) = project.documents.get(&id)
                    {
                        let mut copy = b.clone();
                        let content = doc.text.clone();
                        copy.id = KeyId::new_v4();
                        copy.position = copy.position.map(|p| p + 28.);
                        self.selected = Some(copy.id);
                        self.editing = None;
                        nodes.push(copy);
                        project.new_text(self.selected.unwrap(), content);
                    }
                }
                Op::Delete(id) => {
                    nodes.retain(|b| b.id != id);
                    project.documents.remove(&id);
                    self.raw.remove(&id);
                    self.clear();
                }
                Op::Size(id, mode) => {
                    if let Some(b) = nodes.iter_mut().find(|b| b.id == id) {
                        b.sizing = mode;
                    }
                }
            }
            changed = true;
        }
        if changed {
            ctx.request_repaint();
        }
        changed
    }

    fn measure(
        &self,
        ctx: &Context,
        b: &TextNode,
        source: &str,
        z: f32,
    ) -> (MarkdownView, Vec2, Vec2) {
        const PAD: f32 = NODE_PADDING;
        let pad = PAD * z;
        // A stable inset keeps the first line accessible when the overlay appears.
        let top = if b.sizing == Sizing::Fixed {
            29_f32.min((b.size[1] - 38.).max(PAD))
        } else {
            29.
        };
        let inset = vec2(pad, top * z);
        let mut size = Vec2::from(b.size) * z;
        let wrap = if b.sizing == Sizing::Auto {
            768.
        } else {
            (b.size[0] - 2. * PAD).max(1.)
        };
        let layout = self.layout(ctx, b.id, source, wrap, z);
        let galley = &layout.galley;
        if b.sizing == Sizing::Auto {
            size.x = (galley.size().x + (2. * PAD + 2.) * z).max(230. * z);
        }
        if b.sizing != Sizing::Fixed {
            size.y = (galley.size().y + (top + PAD + 3.) * z).max(76. * z);
        }
        (layout, size, inset)
    }
    pub fn bounds(&self, ctx: &Context, project: &mut Project, space: KeyId) -> Rect {
        let mut bounds = Rect::NOTHING;
        let index = project
            .data
            .spaces
            .iter()
            .position(|s| s.id == space)
            .unwrap();
        for i in 0..project.data.spaces[index].content.texts.len() {
            let b = project.data.spaces[index].content.texts[i].clone();
            let mut size = Vec2::from(b.size);
            if b.sizing != Sizing::Fixed
                && let Ok(source) = project.read_text(b.id)
            {
                size = self.measure(ctx, &b, source, 1.).1;
            }
            bounds = bounds.union(Rect::from_min_size(b.position.into(), size));
        }
        bounds
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_node(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        z: f32,
        pos: Pos2,
        b: &mut TextNode,
        source: &mut String,
        op: &mut Option<Op>,
        enabled: bool,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let id = b.id;
        let mut editing = self.editing == Some(id);
        let mut selected = self.selected == Some(id);
        let mut changed = false;
        let (layout, size, inset) = self.measure(ui.ctx(), b, source, z);
        let pad = inset.x;
        let raw = layout.raw;
        let r = Rect::from_min_size(pos, size);
        let header = rect(
            r.min + vec2(2., 2.),
            (r.width() - 4.).max(0.),
            (inset.y - 3.).clamp(0., 26.),
        );
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| area.contains(*p));
        let over_bar =
            self.editing.is_some() && pointer.is_some_and(|p| bar_rect(area).contains(p));
        let hover = enabled && !over_bar && pointer.is_some_and(|p| r.contains(p));
        let ctrl = hover && ui.input(|i| i.modifiers.ctrl);
        let p = ui.painter().with_clip_rect(area);
        let over_header = hover && pointer.is_some_and(|pt| header.contains(pt));
        let editable = ctrl || (raw && hover && !over_header);
        if editing && ui.input(|i| i.pointer.primary_pressed()) && !hover && !over_bar && enabled {
            self.editing = None;
            editing = false;
            ctx.memory_mut(|m| m.surrender_focus(layout.editor));
        }
        let resp = ui.interact(
            r.expand(4.).intersect(area),
            Id::new(("node", id)),
            if editing {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );
        resp.context_menu(|ui| menu(ui, id, b.sizing, op));
        if matches!(op,Some(Op::Size(target,_)) if *target==id) {
            b.size = (size / z).into();
        }
        if !editing && enabled {
            let pt = ui
                .input(|i| i.pointer.press_origin())
                .or(pointer)
                .unwrap_or_default();
            let edges = |pt: Pos2| {
                let edge = |v: f32, min: f32, max: f32| {
                    if (v - min).abs() < 6. {
                        -1.
                    } else if (v - max).abs() < 6. {
                        1.
                    } else {
                        0.
                    }
                };
                vec2(
                    edge(pt.x, r.left(), r.right()),
                    edge(pt.y, r.top(), r.bottom()),
                )
            };
            if resp.hovered() && !over_header && !ui.input(|i| i.pointer.middle_down()) {
                let e = edges(pointer.unwrap_or_default());
                ctx.set_cursor_icon(if editable && e == Vec2::ZERO {
                    CursorIcon::Text
                } else if e.x * e.y > 0. {
                    CursorIcon::ResizeNwSe
                } else if e.x * e.y < 0. {
                    CursorIcon::ResizeNeSw
                } else if e.x != 0. {
                    CursorIcon::ResizeHorizontal
                } else if e.y != 0. {
                    CursorIcon::ResizeVertical
                } else {
                    CursorIcon::Grab
                });
            }
            if resp.clicked()
                || resp.secondary_clicked()
                || resp.drag_started_by(PointerButton::Primary)
            {
                self.selected = Some(id);
                selected = true;
                self.editing = None;
                if resp.clicked() && editable {
                    editing = true;
                    self.editing = Some(id);
                    layout.place_cursor(&ctx, pt - r.min - inset);
                    ctx.request_repaint();
                }
            }
            if resp.drag_started_by(PointerButton::Primary) {
                self.dragging = Some(Drag {
                    id,
                    press: pt,
                    bounds: r,
                    edge: edges(pt),
                });
            }
            if let Some(d) = &self.dragging
                && d.id == id
            {
                if let Some(at) = resp.interact_pointer_pos() {
                    let delta = at - d.press;
                    let mut next = d.bounds;
                    if d.edge == Vec2::ZERO {
                        next = next.translate(delta);
                        ctx.set_cursor_icon(CursorIcon::Grabbing);
                    } else {
                        for k in 0..2 {
                            let min = [190., 64.][k] * z;
                            if d.edge[k] < 0. {
                                next.min[k] = (next.min[k] + delta[k]).min(next.max[k] - min);
                            }
                            if d.edge[k] > 0. {
                                next.max[k] = (next.max[k] + delta[k]).max(next.min[k] + min);
                            }
                        }
                        b.size = (next.size() / z).into();
                        if d.edge.y != 0. {
                            b.sizing = Sizing::Fixed;
                        } else if b.sizing == Sizing::Auto {
                            b.sizing = Sizing::AutoHeight;
                        }
                    }
                    b.position = (Vec2::from(b.position) + (next.min - r.min) / z).into();
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.dragging = None;
                    changed = true;
                }
                ctx.request_repaint();
            }
        }
        let accent = selected || editing;
        p.rect(
            r,
            RADIUS_CONTROL,
            SURFACE_DIALOG,
            Stroke::new(
                if accent { 1.4_f32 } else { 1. },
                if accent {
                    ACCENT
                } else if hover {
                    LINE_NODE_HOVER
                } else {
                    LINE_NODE
                },
            ),
            StrokeKind::Inside,
        );
        let inner = Rect::from_min_max(r.min + inset, r.max - Vec2::splat(pad));
        if !area.intersects(r) && !editing {
            return changed;
        }
        changed |= layout.draw(ui, area, inner, source, enabled, editing);
        if (hover || editing) && header.intersects(area) {
            self.header(ui, header, id, b.sizing, op);
        }
        changed
    }

    fn header(&mut self, ui: &mut Ui, r: Rect, id: KeyId, sizing: Sizing, op: &mut Option<Op>) {
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let scale = (r.height() / 26.).min(r.width() / 184.);
        if scale <= 0. {
            return;
        }
        p.rect_filled(r, RADIUS_TAG, SURFACE_NODE_HEADER);
        text(
            &p,
            r.left_center() + vec2(11. * scale, 0.),
            "Text Node",
            FONT_LABEL * scale,
            DIM,
        );
        let raw = self.raw.contains(&id);
        for (i, (glyph, hint, active)) in [
            ("auto-height", "Auto height", sizing == Sizing::AutoHeight),
            (
                "code",
                if raw { "Live preview" } else { "Raw Markdown" },
                raw,
            ),
            ("x", "Delete Node", false),
        ]
        .into_iter()
        .enumerate()
        {
            let center = r.right_center() - vec2((18. + (2 - i) as f32 * 30.) * scale, 0.);
            let cell = Rect::from_center_size(center, Vec2::splat(26. * scale));
            let btn = hit(ui, cell, (id, glyph)).on_hover_text(hint);
            if btn.hovered() || active {
                p.rect_filled(
                    cell,
                    RADIUS_COMPACT,
                    if btn.hovered() {
                        LINE_BORDER
                    } else {
                        LIGHT_ACTIVE
                    },
                );
            }
            let color = if i == 2 && btn.hovered() {
                ERROR
            } else if active {
                ACCENT
            } else if btn.hovered() {
                WHITE
            } else {
                DIM
            };
            icon(&p, glyph, center, 18. * scale, color);
            if btn.clicked() {
                match i {
                    0 => *op = Some(Op::Size(id, Sizing::AutoHeight)),
                    1 => {
                        self.toggle_raw(ui.ctx(), id);
                    }
                    _ => *op = Some(Op::Delete(id)),
                }
            }
        }
    }
}

fn bar_rect(area: Rect) -> Rect {
    Rect::from_center_size(area.center_bottom() - vec2(0., 43.), vec2(172., 46.))
}
fn format_bar(ctx: &Context, area: Rect, id: KeyId, source: &mut String) -> bool {
    let editor = Id::new(("markdown", id));
    let bar = bar_rect(area);
    let mut changed = false;
    Area::new(editor.with("format"))
        .order(Order::Foreground)
        .movable(false)
        .fixed_pos(bar.min)
        .default_size(bar.size())
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(bar.size(), Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(
                r.translate(vec2(0., 4.)).expand(2.),
                RADIUS_TOOLBAR,
                SURFACE_BAR_SHADOW,
            );
            p.rect(
                r,
                RADIUS_TOOLBAR.saturating_sub(2),
                SURFACE_FORMAT_BAR,
                Stroke::new(1_f32, LINE_STRONG),
                StrokeKind::Inside,
            );
            for (i, (label, token, hint)) in [
                ("B", "**", "Bold"),
                ("I", "*", "Italic"),
                ("S", "~~", "Strikethrough"),
                ("</>", "`", "Inline code"),
            ]
            .into_iter()
            .enumerate()
            {
                let cell = rect(r.min + vec2(8. + 40. * i as f32, 6.), 36., 34.);
                let btn = hit(ui, cell, (id, "format", i)).on_hover_text(hint);
                if btn.hovered() {
                    p.rect_filled(cell, RADIUS_TAG, LINE_DIVIDER);
                }
                let color = if btn.hovered() { ACCENT } else { WHITE };
                if i == 3 {
                    icon(&p, "code", cell.center(), 18., color);
                } else {
                    let mut fmt = TextFormat {
                        font_id: if i == 0 {
                            font(FONT_SECTION)
                        } else {
                            FontId::proportional(FONT_SECTION)
                        },
                        color,
                        italics: i == 1,
                        ..Default::default()
                    };
                    if i == 2 {
                        fmt.strikethrough = Stroke::new(1_f32, color);
                    }
                    let g = ui.fonts(|f| {
                        f.layout_job(eframe::egui::text::LayoutJob::single_section(
                            label.to_string(),
                            fmt,
                        ))
                    });
                    p.galley(cell.center() - g.size() * 0.5, g, color);
                }
                if btn.clicked()
                    && let Some(mut state) = TextEdit::load_state(ctx, editor)
                    && let Some(sel) = state.cursor.char_range()
                {
                    let [a, b] = sel.sorted();
                    source.insert_text(token, b.index);
                    source.insert_text(token, a.index);
                    let n = token.len();
                    state.cursor.set_char_range(Some(CCursorRange::two(
                        eframe::egui::text::CCursor::new(a.index + n),
                        eframe::egui::text::CCursor::new(b.index + n),
                    )));
                    state.store(ctx, editor);
                    ctx.memory_mut(|m| m.request_focus(editor));
                    changed = true;
                }
            }
        });
    changed
}

struct MarkdownView {
    id: KeyId,
    editor: Id,
    raw: bool,
    wrap: f32,
    z: f32,
    galley: std::sync::Arc<Galley>,
    scroll_id: Id,
    scroll_y: f32,
    cursor: Option<CCursorRange>,
    active: Option<usize>,
}
impl MarkdownView {
    fn place_cursor(&self, ctx: &Context, point: Vec2) {
        let c = self
            .galley
            .cursor_from_pos(point + vec2(0., self.scroll_y))
            .ccursor;
        let mut state = TextEdit::load_state(ctx, self.editor).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::one(c)));
        state.store(ctx, self.editor);
    }
    fn draw(
        self,
        ui: &mut Ui,
        area: Rect,
        inner: Rect,
        source: &mut String,
        enabled: bool,
        editing: bool,
    ) -> bool {
        let Self {
            id,
            editor,
            raw,
            wrap,
            z,
            galley,
            scroll_id,
            scroll_y,
            cursor,
            active,
        } = self;
        let ctx = ui.ctx().clone();
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let ctrl = enabled && ui.input(|i| i.modifiers.ctrl);
        let mut changed = false;
        let p = ui.painter().with_clip_rect(inner.intersect(area));
        if source.is_empty() && !editing {
            text(
                &p,
                inner.min + vec2(0., 10. * z),
                if raw {
                    "Click to edit"
                } else {
                    "Ctrl + click to edit"
                },
                FONT_ROW * z,
                DIM,
            );
        }
        let overflow = galley.size().y > inner.height() + 0.5;
        let mut viewport = inner;
        if overflow {
            viewport.max.x += 10. * z.min(1.);
        }
        ui.scope_builder(UiBuilder::new().id_salt(id).max_rect(viewport), |ui| {
            ui.set_clip_rect(viewport.intersect(area));
            let style = &mut ui.spacing_mut().scroll;
            style.floating = false;
            style.bar_width = 6. * z.min(1.);
            style.bar_inner_margin = 4. * z.min(1.);
            style.bar_outer_margin = 0.;
            style.foreground_color = true;
            ui.spacing_mut().interact_size = Vec2::ZERO;
            let scroll = ScrollArea::vertical()
                .drag_to_scroll(false)
                .vertical_scroll_offset(scroll_y)
                .id_salt(id)
                .max_height(inner.height())
                .auto_shrink([false, false])
                .scroll_bar_visibility(if overflow {
                    scroll_area::ScrollBarVisibility::AlwaysVisible
                } else {
                    scroll_area::ScrollBarVisibility::AlwaysHidden
                });
            let scrolled = scroll.show(ui, |ui| {
                if editing {
                    if enabled {
                        ui.memory_mut(|m| m.request_focus(editor));
                    }
                    // TextEdit asks for the existing layout first, then for any edits.
                    let mut initial = Some(galley.clone());
                    let mut layouter = |ui: &Ui, s: &str, _: f32| {
                        initial
                            .take()
                            .unwrap_or_else(|| text::galley(ui.ctx(), s, wrap, raw, active, z))
                    };
                    let output = TextEdit::multiline(source)
                        .id(editor)
                        .desired_rows(1)
                        .desired_width(inner.width())
                        .margin(0.)
                        .font(FontId::proportional(FONT_BODY * z))
                        .frame(false)
                        .layouter(&mut layouter)
                        .hint_text("Write Markdown…")
                        .show(ui);
                    text::rules(
                        ui.painter(),
                        &output.galley,
                        output.galley_pos,
                        inner.width(),
                        z,
                    );
                    changed |= output.response.changed();
                    if output.cursor_range.map(|c| c.as_ccursor_range()) != cursor {
                        ctx.request_repaint();
                    }
                } else {
                    let origin = ui.min_rect().min;
                    if ctrl
                        && !raw
                        && let Some(pt) = pointer
                        && inner.contains(pt)
                        && let Some(bounds) =
                            text::hovered_element(source, &galley, pt - origin.to_vec2())
                    {
                        ui.painter().rect_filled(
                            bounds.translate(origin.to_vec2()).expand2(vec2(3. * z, 0.)),
                            4,
                            edit_highlight(),
                        );
                    }
                    text::rules(ui.painter(), &galley, origin, inner.width(), z);
                    ui.painter().galley(origin, galley.clone(), WHITE);
                    ui.allocate_space(galley.size());
                }
            });
            ctx.data_mut(|d| d.insert_temp(scroll_id, scrolled.state.offset.y / z));
        });

        changed
    }
}
