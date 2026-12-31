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

pub fn context_style(ui: &mut Ui) {
    ui.set_width(206.);
    ui.spacing_mut().item_spacing.y = 2.;
    ui.spacing_mut().interact_size.y = 29.;
    ui.spacing_mut().button_padding.x = 9.;
    ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_HOVERED;
}

pub fn context_item(
    ui: &mut Ui,
    glyph: &'static str,
    label: &str,
    key: &str,
    enabled: bool,
) -> Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 29.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let danger = glyph == "trash";
    let p = ui.painter();
    let hover = enabled && (response.hovered() || response.has_focus());
    if hover {
        p.rect_filled(
            r,
            RADIUS_COMPACT,
            if danger {
                ERROR.gamma_multiply(0.13)
            } else {
                SURFACE_HOVERED
            },
        );
    }
    let tint = if !enabled {
        DIM.gamma_multiply(0.52)
    } else if danger {
        ERROR
    } else if hover {
        WHITE
    } else {
        TEXT_TOOLBAR
    };
    icon(
        p,
        glyph,
        r.left_center() + vec2(17., 0.),
        16.,
        if hover && !danger { ACCENT } else { tint },
    );
    text(
        p,
        r.left_center() + vec2(34., 0.),
        label,
        FONT_ROW,
        if enabled && !danger { WHITE } else { tint },
    );
    if !key.is_empty() {
        p.text(
            r.right_center() - vec2(10., 0.),
            Align2::RIGHT_CENTER,
            key,
            font(FONT_LABEL),
            if enabled { DIM } else { tint },
        );
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn tree_indent(depth: usize, width: f32) -> f32 {
    (depth.min(8) as f32 * 12.).min((width - 98.).max(0.))
}
pub fn tree_row(
    p: &Painter,
    r: Rect,
    active: bool,
    hot: bool,
    ancestor: bool,
    guide: Option<f32>,
) -> (Color32, Color32) {
    if active || hot {
        p.rect_filled(
            r,
            RADIUS_COMPACT,
            if active {
                SURFACE_SELECTED
            } else {
                LIGHT_HOVER
            },
        );
    }
    if active {
        p.rect_filled(
            Rect::from_center_size(r.right_center() - vec2(7., 0.), vec2(3., 12.)),
            2,
            ACCENT,
        );
    }
    let branch = active || ancestor;
    if let Some(x) = guide {
        p.with_clip_rect(r).vline(
            x,
            r.y_range(),
            Stroke::new(1_f32, if branch { ACCENT } else { LINE_DIVIDER }),
        );
    }
    let glyph = if branch {
        ACCENT
    } else if hot {
        WHITE
    } else {
        DIM
    };
    let label = if branch || hot { WHITE } else { TEXT_EXPLORER };
    (glyph, label)
}
pub fn tree_label(p: &Painter, r: Rect, name: &str, size: f32, color: Color32) {
    if !r.is_positive() {
        return;
    }
    let mut job =
        eframe::egui::text::LayoutJob::simple_singleline(name.to_owned(), font(size), color);
    job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(r.width());
    let galley = p.layout_job(job);
    p.with_clip_rect(r).galley(
        r.left_center() - vec2(0., galley.size().y / 2.),
        galley,
        color,
    );
}
