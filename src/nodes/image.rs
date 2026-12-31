use super::*;
use crate::{
    media::{Media, image_bounds, image_layout},
    model::{ImageFit, ImageNode},
};
use emath::Rot2;
pub(crate) struct Images<'a> {
    pub media: &'a mut Media,
    pub insert: &'a mut Option<ImageNode>,
}
pub(super) fn bounds(n: &ImageNode) -> Rect {
    image_bounds(
        Rect::from_min_size(n.position.into(), n.size.into()),
        n.image_style.rotation,
    )
}

fn display_style(n: &ImageNode, cut: bool) -> crate::model::ImageStyle {
    let mut style = n.image_style;
    if cut {
        style.opacity *= 0.4;
    }
    style
}

#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Rotate,
    Radius(usize, [f32; 4]),
    Crop(usize),
    Resize(Vec2),
}

const INWARD: [Vec2; 4] = [
    Vec2::new(1., 1.),
    Vec2::new(-1., 1.),
    Vec2::new(-1., -1.),
    Vec2::new(1., -1.),
];

fn radius_handles(r: Rect, rot: Rot2, radii: [f32; 4], z: f32) -> [Pos2; 4] {
    let half = r.size().min_elem() * 0.5;
    let inset = (half * 0.52).min(16.);
    std::array::from_fn(|i| {
        let offset = inset + (radii[i] * z).min(half) * (1. - (inset + 6.) / half).max(0.);
        r.center() + rot * (INWARD[i] * (Vec2::splat(offset) - r.size() * 0.5))
    })
}

fn handle(r: Rect, angle: Rot2, pt: Pos2, ctrl: bool) -> Option<Handle> {
    let p = r.center() + angle.inverse() * (pt - r.center());
    let offset = p - r.center();
    let outside = offset.abs() - r.size() * 0.5;
    let sign = vec2(offset.x.signum(), offset.y.signum());
    let near = outside.abs();
    if ctrl {
        let edges = [
            (p.x - r.left()).abs(),
            (p.y - r.top()).abs(),
            (p.x - r.right()).abs(),
            (p.y - r.bottom()).abs(),
        ];
        let (edge, d) = edges.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1))?;
        return (outside.max_elem() <= 9. && *d <= 9.).then_some(Handle::Crop(edge));
    }
    if near.max_elem() <= 6. {
        return Some(Handle::Resize(sign));
    }
    if outside.min_elem() >= 0. && outside.length() <= 23. {
        return Some(Handle::Rotate);
    }
    if outside.y <= 0. && near.x <= 5. {
        return Some(Handle::Resize(vec2(sign.x, 0.)));
    }
    if outside.x <= 0. && near.y <= 5. {
        return Some(Handle::Resize(vec2(0., sign.y)));
    }
    None
}

pub(super) struct ImageDrag {
    id: KeyId,
    kind: Handle,
    press: Pos2,
    rect: Rect,
    degrees: f32,
    uv: Rect,
}
impl ImageDrag {
    fn apply(&self, n: &mut ImageNode, pt: Pos2, origin: Pos2, z: f32, modifiers: Modifiers) {
        let rot = Rot2::from_angle(self.degrees.to_radians());
        let delta = rot.inverse() * (pt - self.press);
        let r = self.rect;
        let mut next = r;
        match self.kind {
            Handle::Radius(i, start) => {
                let half = r.size().min_elem() * 0.5;
                let travel = (half - (half * 0.52).min(16.) - 6.).max(1.);
                let radius = (start[i].min(half / z)
                    + delta.dot(INWARD[i]) * 0.5 * half / travel / z)
                    .clamp(0., half / z);
                n.image_style.radii = if modifiers.alt {
                    let mut corners = start;
                    corners[i] = radius;
                    corners
                } else {
                    [radius; 4]
                };
                return;
            }
            Handle::Rotate => {
                let angle = (pt - r.center()).angle() - (self.press - r.center()).angle();
                let mut degrees = self.degrees + angle.to_degrees();
                if modifiers.shift {
                    degrees = (degrees / 15.).round() * 15.;
                }
                n.image_style.rotation = (degrees + 180.).rem_euclid(360.) - 180.;
                return;
            }
            Handle::Resize(dir) => {
                let centered = modifiers.alt;
                let change = delta * dir * if centered { 2. } else { 1. };
                let size = if modifiers.shift {
                    let span = r.size() * dir.abs();
                    let k = (1. + change.dot(span) / span.length_sq()).max(z / r.size().min_elem());
                    r.size() * k
                } else {
                    (r.size() + change).max(Vec2::splat(z))
                };
                let shift = if centered {
                    Vec2::ZERO
                } else {
                    (size - r.size()) * dir * 0.5
                };
                next = Rect::from_center_size(r.center() + shift, size);
            }
            Handle::Crop(edge) => {
                let axis = edge % 2;
                let extent = r.size()[axis];
                let limit = (extent - z).max(0.);
                let mut uv = self.uv;
                if edge < 2 {
                    let amount = delta[axis]
                        .clamp(-self.uv.min[axis] * extent / self.uv.size()[axis], limit);
                    next.min[axis] += amount;
                    uv.min[axis] += amount / extent * self.uv.size()[axis];
                } else {
                    let amount = (-delta[axis]).clamp(
                        -(1. - self.uv.max[axis]) * extent / self.uv.size()[axis],
                        limit,
                    );
                    next.max[axis] -= amount;
                    uv.max[axis] -= amount / extent * self.uv.size()[axis];
                }
                if !uv.is_positive() {
                    return;
                }
                n.image_style.crop =
                    [uv.left(), uv.top(), uv.right(), uv.bottom()].map(|v| v.clamp(0., 1.));
            }
        }
        // Move the center in local axes to keep the opposite edge stationary.
        let center = r.center() + rot * (next.center() - r.center());
        let size = (next.size() / z).max(Vec2::splat(1.));
        n.position = ((center - origin) / z - size * 0.5).into();
        n.size = size.into();
    }
}

fn outline(p: &Painter, r: Rect, rot: Rot2, color: Color32) {
    let corners = [r.min, r.right_top(), r.max, r.left_bottom()]
        .map(|pt| r.center() + rot * (pt - r.center()));
    p.add(Shape::closed_line(
        corners.to_vec(),
        Stroke::new(1_f32, color),
    ));
}

fn cursor(ctx: &Context, pt: Pos2, kind: Handle, rot: Rot2, center: Pos2) {
    if kind == Handle::Rotate {
        ctx.set_cursor_icon(CursorIcon::None);
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("rotate_cursor")));
        let angle = (pt - center).angle();
        let point = |a: f32| pt + Vec2::angled(angle + a) * 13. - Vec2::angled(angle) * 10.;
        let arc: Vec<_> = (-10..=10).map(|i| point(i as f32 * 0.075)).collect();
        for (width, color) in [(3.5_f32, Color32::BLACK), (1.6, Color32::WHITE)] {
            let stroke = Stroke::new(width, color);
            p.add(Shape::line(arc.clone(), stroke));
            for side in [-1., 1.] {
                let tip = point(side * 0.75);
                let normal = Vec2::angled(angle + side * 0.75);
                let base = tip + normal.rot90() * side * 4.;
                p.add(Shape::line(
                    vec![base - normal * 3., tip, base + normal * 3.],
                    stroke,
                ));
            }
        }
    } else {
        let dir = rot
            * match kind {
                Handle::Crop(0 | 2) => Vec2::X,
                Handle::Crop(_) => Vec2::Y,
                Handle::Resize(dir) => dir,
                Handle::Radius(i, _) => INWARD[i],
                Handle::Rotate => unreachable!(),
            };
        ctx.set_cursor_icon(
            match ((dir.angle() / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(4) {
                0 => CursorIcon::ResizeHorizontal,
                1 => CursorIcon::ResizeNwSe,
                2 => CursorIcon::ResizeVertical,
                _ => CursorIcon::ResizeNeSw,
            },
        );
    }
}

const TOOL_SIZE: f32 = 32.;
const GAP: f32 = 3.;
const DIVIDER: f32 = 12.;
const BAR_WIDTH: f32 = 6. * TOOL_SIZE + 6. * GAP + DIVIDER + 20.;

fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(DIVIDER, 20.), Sense::hover());
    ui.painter()
        .vline(r.center().x, r.y_range(), Stroke::new(1_f32, LINE_STRONG));
}

fn tool(ui: &mut Ui, name: &'static str, hint: &str, active: bool, enabled: bool) -> Response {
    let (_, response) = ui.allocate_exact_size(
        Vec2::splat(TOOL_SIZE),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let r = response.rect;
    let hover = enabled && response.hovered();
    let p = ui.painter();
    if active || hover {
        p.rect_filled(
            r,
            RADIUS_CONTROL,
            if active {
                SURFACE_SELECTED
            } else {
                SURFACE_HOVERED
            },
        );
    }
    let tint = if !enabled {
        DIM.gamma_multiply(0.5)
    } else if active {
        ACCENT
    } else if hover {
        WHITE
    } else {
        TEXT_TOOLBAR
    };
    icon(p, name, r.center(), 20., tint);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, hint));
    response
        .on_hover_cursor(if enabled {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        })
        .on_hover_text(hint)
}

fn pixels(value: f32) -> String {
    let number = format!("{value:.2}");
    number
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn radius_label(radius: f32, limit: f32) -> String {
    let px = radius.min(limit);
    format!("{} px ({:.0}%)", pixels(px), 100. * px / limit)
}

fn badge(p: &Painter, center: Pos2, label: String) {
    let g = p.layout_no_wrap(label, font(FONT_LABEL), WHITE);
    let r = Rect::from_center_size(center, g.size() + vec2(10., 4.));
    let clip = p.clip_rect();
    let offset = (clip.min - r.min).max(Vec2::ZERO) + (clip.max - r.max).min(Vec2::ZERO);
    let r = r.translate(offset);
    p.rect_filled(r, 4, SURFACE_SELECTION);
    p.galley(r.center() - g.size() * 0.5, g, WHITE);
}

fn opacity_rect(area: Rect, bounds: Rect) -> Rect {
    let size = vec2(40., 96.);
    let mut at = bounds.min - vec2(size.x + 11., 0.);
    if at.x < area.left() + 4. {
        at.x = bounds.left() + 25.;
        at.y += 26.;
    }
    at = at
        .min(area.max - size - Vec2::splat(4.))
        .max(area.min + Vec2::splat(4.));
    Rect::from_min_size(at, size)
}

fn opacity_control(ui: &mut Ui, r: Rect, n: &mut ImageNode) -> bool {
    let old = n.image_style.opacity;
    let mut percent = old * 100.;
    ui.push_id(("image_opacity", n.id), |ui| {
        let p = ui.painter().clone();
        p.rect_filled(
            r.translate(vec2(0., 2.)),
            RADIUS_CONTROL,
            SURFACE_BAR_SHADOW,
        );
        p.rect(
            r,
            RADIUS_CONTROL,
            SURFACE_FORMAT_BAR,
            Stroke::new(1_f32, LINE_STRONG),
            StrokeKind::Inside,
        );
        let value = Rect::from_min_size(r.min + vec2(2., 3.), vec2(36., 19.));
        ui.spacing_mut().interact_size = vec2(32., 18.);
        ui.spacing_mut().button_padding = vec2(1., 0.);
        ui.style_mut().drag_value_text_style = TextStyle::Small;
        ui.style_mut()
            .text_styles
            .insert(TextStyle::Small, font(11.));
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_HOVERED;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        let input = ui
            .put(
                value,
                DragValue::new(&mut percent)
                    .range(0.0..=100.)
                    .speed(1.)
                    .max_decimals(0)
                    .suffix("%"),
            )
            .on_hover_text("Opacity · Click to enter a value");
        let center = r.center().x;
        let top = r.top() + 29.;
        let bottom = r.bottom() - 10.;
        let rail = Rect::from_min_max(
            pos2(center - 14., top - 7.),
            pos2(center + 14., bottom + 7.),
        );
        let slider = ui
            .interact(rail, ui.id().with("rail"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeVertical);
        if (slider.is_pointer_button_down_on() || slider.clicked())
            && let Some(pt) = slider.interact_pointer_pos()
        {
            percent = (100. * ((bottom - pt.y) / (bottom - top)).clamp(0., 1.)).round();
            n.image_style.opacity = percent / 100.;
        } else if input.changed() {
            n.image_style.opacity = percent / 100.;
        }
        let y = bottom - (bottom - top) * n.image_style.opacity;
        p.vline(center, top..=bottom, Stroke::new(3_f32, LINE_STRONG));
        p.vline(center, y..=bottom, Stroke::new(3_f32, ACCENT));
        p.circle(
            pos2(center, y),
            if slider.hovered() || slider.dragged() {
                5.
            } else {
                4.
            },
            WHITE,
            Stroke::new(1.5_f32, ACCENT),
        );
    });
    old != n.image_style.opacity
}

fn options(
    ui: &mut Ui,
    n: &mut ImageNode,
    natural: Option<Vec2>,
    replacement: Option<&ImageNode>,
    reveal: &mut Option<(KeyId, String)>,
) -> bool {
    let before = (n.size, n.image_style);
    let mut replaced = false;
    ui.spacing_mut().item_spacing.x = GAP;
    for (name, hint, mode) in [
        ("image-fit", "Fit · Show the entire image", ImageFit::Fit),
        ("image-fill", "Fill · Cover the frame", ImageFit::Fill),
        (
            "stretch",
            "Stretch · Match the frame dimensions",
            ImageFit::Stretch,
        ),
    ] {
        if tool(ui, name, hint, n.image_style.fit == mode, true).clicked() {
            n.image_style.fit = mode;
        }
    }
    divider(ui);
    if tool(ui, "reset", "Reset image adjustments and size", false, true).clicked() {
        n.image_style = Default::default();
        if let Some(size) = natural {
            n.size = size.max(Vec2::splat(1.)).into();
        }
    }
    if tool(
        ui,
        "replace",
        "Replace with selection from Asset Browser",
        false,
        replacement.is_some(),
    )
    .clicked()
        && let Some(asset) = replacement
    {
        n.root = asset.root;
        n.path.clone_from(&asset.path);
        replaced = true;
    }
    if tool(ui, "folder", "Show in Asset Browser", false, true).clicked() {
        *reveal = Some((n.root, n.path.clone()));
    }
    replaced || before != (n.size, n.image_style)
}

impl Board {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn images(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        view: View,
        state: Images<'_>,
        project: &mut Project,
        index: usize,
        enabled: bool,
        marquee: Option<Rect>,
        delta: Vec2,
        op: &mut Option<Op>,
    ) -> bool {
        let origin = view.origin(area);
        let z = view.zoom;
        let nodes = &mut project.data.spaces[index].content.images;
        let mut changed = false;
        if enabled {
            let mut center = area.center();
            if let Some(pos) = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| area.contains(*p))
                && ui.input(|i| i.pointer.primary_released())
                && let Some(image) = DragAndDrop::take_payload::<ImageNode>(ui.ctx())
            {
                *state.insert = Some((*image).clone());
                center = pos;
            }
            let at = self.image_at.take();
            let incoming = if at.is_some() {
                self.asset.take()
            } else {
                state.insert.take()
            };
            if let Some(mut n) = incoming {
                n.position =
                    at.unwrap_or_else(|| ((center - origin) / z - Vec2::from(n.size) * 0.5).into());
                self.clear();
                self.selected.insert(n.id);
                nodes.push(n);
                changed = true;
            }
        }
        let mut active = None;
        for (i, n) in nodes.iter_mut().enumerate() {
            let id = n.id;
            let mut r =
                Rect::from_min_size(origin + Vec2::from(n.position) * z, Vec2::from(n.size) * z);
            if self.selected.contains(&id) {
                r = r.translate(delta);
            }
            let hit = image_bounds(r, n.image_style.rotation);
            if marquee.is_some_and(|m| m.contains_rect(hit)) {
                self.selected.insert(id);
            }
            if !ui.is_rect_visible(hit.expand(6.)) && !self.selected.contains(&id) {
                continue;
            }
            let single = self.selected.len() == 1 && self.selected.contains(&id);
            let rot = Rot2::from_angle(n.image_style.rotation.to_radians());
            let (pointer, ctrl) = ui.input(|i| (i.pointer.interact_pos(), i.modifiers.ctrl));
            // Keep the body interactive across frames, even when the pointer
            // jumps from another node. Extend only over an actual handle.
            let hit_area = if single && pointer.is_some_and(|pt| handle(r, rot, pt, ctrl).is_some())
            {
                image_bounds(r.expand(23.), n.image_style.rotation)
            } else {
                hit
            };
            let resp = ui.interact(hit_area, Id::new(("image", id)), Sense::click_and_drag());

            if enabled {
                self.context_actions(&resp, id, None, op);
            }
            if enabled && (resp.clicked() || resp.drag_started_by(PointerButton::Primary)) {
                self.editing = None;
                if resp.clicked() && ui.input(|i| i.modifiers.shift) {
                    if !self.selected.remove(&id) {
                        self.selected.insert(id);
                    }
                } else if resp.clicked() {
                    self.selected = HashSet::from([id]);
                } else {
                    self.include(id);
                }
                ui.ctx().request_repaint();
            }
            let natural = if let Some(root) = project.paths.get(&n.root) {
                state.media.paint_image(
                    ui,
                    r,
                    &root.join(&n.path),
                    true,
                    display_style(n, self.is_cut(id)),
                    z,
                )
            } else {
                text(
                    ui.painter(),
                    r.left_center(),
                    "Directory not mapped",
                    FONT_LABEL,
                    ERROR,
                );
                None
            };
            if self.selected.contains(&id) {
                active = Some((i, natural, hit));
            }
            if !self.selected.contains(&id) && !self.is_cut(id) {
                continue;
            }
            let (dest, uv) = image_layout(r, natural.unwrap_or(r.size()), n.image_style);
            let edge_rect = if ctrl && natural.is_some() { dest } else { r };
            let circles = radius_handles(dest, rot, n.image_style.radii, z);
            let show_radii = single && !ctrl && natural.is_some() && dest.size().min_elem() >= 40.;
            let pick = |pt: Pos2| {
                if show_radii && let Some(i) = circles.iter().position(|p| p.distance(pt) <= 6.) {
                    return Some(Handle::Radius(i, n.image_style.radii));
                }
                handle(edge_rect, rot, pt, ctrl)
                    .filter(|h| !matches!(h, Handle::Crop(_)) || natural.is_some())
            };
            let hover = pointer
                .filter(|_| enabled && single && resp.hovered())
                .and_then(pick);
            if enabled
                && resp.drag_started_by(PointerButton::Primary)
                && let Some(press) = ui.input(|i| i.pointer.press_origin())
            {
                if let Some(kind) = pick(press).filter(|_| single) {
                    self.image_drag = Some(ImageDrag {
                        id,
                        kind,
                        press,
                        rect: if matches!(kind, Handle::Radius(..)) {
                            dest
                        } else {
                            edge_rect
                        },
                        degrees: n.image_style.rotation,
                        uv,
                    });
                } else {
                    self.dragging = Some(Drag {
                        id,
                        press,
                        bounds: r,
                        edge: Vec2::ZERO,
                    });
                }
            }
            let drag = self.image_drag.as_ref().filter(|d| d.id == id);
            if enabled && let Some(pt) = pointer {
                if let Some(d) = drag {
                    d.apply(n, pt, origin, z, ui.input(|i| i.modifiers));
                    changed = true;
                    ui.ctx().request_repaint();
                }
                if let Some(kind) = drag.map(|d| d.kind).or(hover) {
                    cursor(ui.ctx(), pt, kind, rot, r.center());
                }
            }
            outline(
                ui.painter(),
                if single { edge_rect } else { r },
                rot,
                if self.is_cut(id) { DIM } else { ACCENT },
            );
            if single {
                if let Some(Handle::Crop(side)) = drag.map(|d| d.kind).or(hover) {
                    let corners = [dest.left_bottom(), dest.min, dest.right_top(), dest.max];
                    ui.painter().line_segment(
                        [corners[side], corners[(side + 1) % 4]]
                            .map(|pt| r.center() + rot * (pt - r.center())),
                        Stroke::new(3_f32, ACCENT),
                    );
                } else if !ctrl {
                    if show_radii
                        && (resp.hovered()
                            || matches!(drag.map(|d| d.kind), Some(Handle::Radius(..))))
                    {
                        for (i, p) in circles.into_iter().enumerate() {
                            let active = matches!(drag.map(|d|d.kind).or(hover),Some(Handle::Radius(k,_)) if k==i);
                            ui.painter().circle(
                                p,
                                4.,
                                if active { ACCENT } else { Color32::WHITE },
                                Stroke::new(1.5_f32, ACCENT),
                            );
                            if active {
                                badge(
                                    ui.painter(),
                                    p + vec2(0., -23.),
                                    radius_label(
                                        n.image_style.radii[i],
                                        dest.size().min_elem() / (2. * z),
                                    ),
                                );
                            }
                        }
                    }
                    for corner in [r.min, r.right_top(), r.max, r.left_bottom()] {
                        let grip = r.center() + rot * (corner - r.center());
                        ui.painter().rect(
                            Rect::from_center_size(grip, Vec2::splat(8.)),
                            0,
                            Color32::WHITE,
                            Stroke::new(1_f32, ACCENT),
                            StrokeKind::Inside,
                        );
                    }
                }
            }
        }
        if !enabled || !ui.input(|i| i.pointer.primary_down()) {
            self.image_drag = None;
        }
        if enabled
            && self.selected.len() == 1
            && self.editing.is_none()
            && self.marquee.is_none()
            && let Some((i, natural, hit)) = active
            && self.selected.contains(&nodes[i].id)
        {
            let n = &mut nodes[i];
            let bar = Rect::from_center_size(
                bar_rect(area).center(),
                vec2((area.width() - 16.).clamp(1., BAR_WIDTH), 46.),
            );
            if area.intersects(hit) {
                let mut at = hit.center_bottom() + vec2(0., 17.);
                if at.y > area.bottom() - 12. || bar.expand2(vec2(48., 12.)).contains(at) {
                    at.y = hit.bottom().min(bar.top()) - 17.;
                }
                badge(
                    ui.painter(),
                    at,
                    format!("{} × {}", pixels(n.size[0]), pixels(n.size[1])),
                );
                let control = opacity_rect(area, hit);
                changed |= opacity_control(ui, control, n);
            }
            Area::new(Id::new(("image_bar", n.id)))
                .order(Order::Foreground)
                .movable(false)
                .fixed_pos(bar.min)
                .default_size(bar.size())
                .show(ui.ctx(), |ui| {
                    let (r, _) = ui.allocate_exact_size(bar.size(), Sense::click());
                    paint_format_bar(ui.painter(), r);
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(r.shrink2(vec2(10., 6.)))
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ScrollArea::horizontal()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    changed |= options(
                                        ui,
                                        n,
                                        natural,
                                        self.asset.as_ref(),
                                        &mut self.reveal,
                                    );
                                });
                        },
                    );
                });
        }
        changed
    }
}

#[cfg(test)]
#[test]
fn image_drag_and_shift_selection() {
    use crate::model::Architecture;
    let d = tempfile::tempdir().unwrap();
    let a = tempfile::tempdir().unwrap();
    let mut p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
    let space = p.data.create(None);
    let root = p.data.assets[0].id;
    for x in [80., 260.] {
        p.data.spaces[0].content.images.push(ImageNode::new(
            root,
            "missing.png".into(),
            [x, 80.],
            [100., 80.],
        ));
    }
    let ctx = Context::default();
    setup(&ctx);
    let mut board = Board::default();
    let mut media = Media::default();
    let area = rect(Pos2::ZERO, 640., 480.);
    let ids = p.data.spaces[0]
        .content
        .images
        .iter()
        .map(|n| n.id)
        .collect::<Vec<_>>();
    let selected = std::cell::Cell::new(None);
    let centers = std::cell::RefCell::new(std::collections::HashMap::new());
    let labels = std::cell::RefCell::new(Vec::new());
    let duplicate = std::cell::Cell::new(None);
    let mouse = std::cell::Cell::new(PointerButton::Primary);
    let mut frame = |pos: Pos2, pressed: Option<bool>, shift: bool| {
        let modifiers = Modifiers {
            shift,
            ..Default::default()
        };
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: mouse.get(),
                pressed,
                modifiers,
            });
        }
        let output = ctx.run(
            RawInput {
                screen_rect: Some(area),
                events,
                modifiers,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    board.show(
                        ui,
                        area,
                        View::default(),
                        &mut p,
                        space,
                        !ctx.memory(|m| m.any_popup_open()),
                        Images {
                            media: &mut media,
                            insert: &mut None,
                        },
                    );
                });
            },
        );
        labels.borrow_mut().clear();
        for shape in output.shapes {
            match shape.shape {
                Shape::Text(t) => {
                    if t.galley.text() == "Duplicate Node" {
                        duplicate.set(Some(t.visual_bounding_rect().center()));
                    }
                    labels.borrow_mut().push(t.galley.text().to_owned());
                }
                Shape::Mesh(mesh) => {
                    for name in [
                        "image-fit",
                        "image-fill",
                        "stretch",
                        "reset",
                        "replace",
                        "folder",
                    ] {
                        if ctx.data(|d| {
                            d.get_temp::<TextureHandle>(Id::new(("svg", name)))
                                .is_some_and(|t| t.id() == mesh.texture_id)
                        }) {
                            let bounds = mesh.calc_bounds();
                            assert!(shape.clip_rect.contains_rect(bounds));
                            assert!((bounds.center().y - bar_rect(area).center().y).abs() < 4.);
                            centers.borrow_mut().insert(name, bounds.center());
                        }
                    }
                }
                _ => {}
            }
        }
        selected.set(board.selected.iter().next().copied());
        board.selected.len()
    };
    let first = pos2(105., 110.);
    let second = pos2(280., 110.);
    frame(first, None, false);
    frame(first, Some(true), false);
    assert_eq!(frame(first, Some(false), false), 1);
    frame(first, None, false);
    frame(first, None, false);
    assert_eq!(centers.borrow().len(), 6);
    assert!(labels.borrow().iter().any(|s| s == "100 × 80"));
    let slider = opacity_rect(area, Rect::from_min_size(pos2(80., 80.), vec2(100., 80.)));
    let top = slider.center_top() + vec2(0., 29.);
    let bottom = slider.center_bottom() - vec2(0., 10.);
    frame(top, None, false);
    frame(top, Some(true), false);
    frame(top.lerp(bottom, 0.5), None, false);
    assert_eq!(frame(top.lerp(bottom, 0.5), Some(false), false), 1);
    assert!(labels.borrow().iter().any(|s| s == "50%"));
    {
        let label = "Duplicate Node";
        let button = second;
        mouse.set(PointerButton::Secondary);
        frame(button, Some(true), false);
        frame(button, Some(false), false);
        mouse.set(PointerButton::Primary);
        frame(button, None, false);
        frame(button, None, false);
        assert_eq!(selected.get(), Some(ids[1]));
        assert!(
            labels.borrow().iter().any(|t| t == label),
            "Missing {label}"
        );
        assert!(!ctx.memory(|m| m.any_popup_open()));
        assert!(labels.borrow().iter().any(|t| t == "Ctrl+D"));
        frame(first, Some(true), false);
        assert_eq!(frame(first, Some(false), false), 1);
        frame(first, None, false);
        assert_eq!(selected.get(), Some(ids[0]));
        assert!(!labels.borrow().iter().any(|t| t == label));
    }
    let button = centers.borrow()["image-fill"];
    frame(button, Some(true), false);
    assert_eq!(frame(button, Some(false), false), 1);
    frame(second, Some(true), true);
    assert_eq!(frame(second, Some(false), true), 2);
    frame(first, Some(true), false);
    let to = first + vec2(20., 40.);
    frame(to, None, false);
    assert_eq!(frame(to, Some(false), false), 2);
    frame(to, Some(true), false);
    frame(to, Some(false), false);
    let edge = pos2(212., 108.);
    frame(edge, None, false);
    frame(edge, Some(true), false);
    let end = pos2(202., 222.);
    frame(end, None, false);
    frame(end, Some(false), false);
    let other = pos2(320., 160.);
    frame(other, Some(true), true);
    assert_eq!(frame(other, Some(false), true), 2);
    mouse.set(PointerButton::Secondary);
    frame(other, Some(true), false);
    assert_eq!(frame(other, Some(false), false), 2);
    mouse.set(PointerButton::Primary);
    frame(other, None, false);
    frame(other, None, false);
    let at = duplicate.get().unwrap();
    frame(at, Some(true), false);
    assert_eq!(frame(at, Some(false), false), 2);
    let images = &p.data.spaces[0].content.images;
    assert_eq!(images.len(), 4);
    assert!((images[0].image_style.rotation - 90.).abs() < 0.01);
    assert!(images[0].image_style.fit == ImageFit::Fill);
    assert_eq!(images[0].image_style.opacity, 0.5);
    assert_eq!(images[0].position, [100., 120.]);
    assert_eq!(images[1].position, [280., 120.]);
}

#[cfg(test)]
#[test]
fn cut_preview_preserves_image_opacity() {
    let mut n = ImageNode::new(KeyId::new_v4(), "test.png".into(), [0.; 2], [32.; 2]);
    n.image_style.opacity = 0.5;
    assert_eq!(display_style(&n, true).opacity, 0.2);
    assert_eq!(display_style(&n, false).opacity, 0.5);
}

#[cfg(test)]
#[test]
fn crop_keeps_opposite_edge_fixed() {
    let origin = pos2(58., 19.);
    for z in [0.5, 1., 2.] {
        for degrees in [0_f32, 37., 90., -135.] {
            let rot = Rot2::from_angle(degrees.to_radians());
            let center = pos2(250., 180.);
            let rect = Rect::from_center_size(center, vec2(200., 120.) * z);
            for (edge, inward) in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y]
                .into_iter()
                .enumerate()
            {
                let axis = edge % 2;
                let half = rect.size()[axis] * 0.5;
                let press = center - rot * inward * half;
                let mut n =
                    ImageNode::new(KeyId::new_v4(), "test.png".into(), [0.; 2], [200., 120.]);
                n.image_style.rotation = degrees;
                let kind = handle(rect, rot, press, true).unwrap();
                assert!(kind == Handle::Crop(edge));
                let drag = ImageDrag {
                    id: n.id,
                    kind,
                    press,
                    rect,
                    degrees,
                    uv: Rect::from_min_max(pos2(0.1, 0.1), pos2(0.9, 0.9)),
                };
                drag.apply(
                    &mut n,
                    press + rot * inward * half,
                    origin,
                    z,
                    Modifiers::NONE,
                );
                let next = Rect::from_min_size(
                    origin + Vec2::from(n.position) * z,
                    Vec2::from(n.size) * z,
                );
                assert!((n.image_style.crop[edge] - 0.5).abs() < 0.0001);
                drag.apply(
                    &mut n,
                    press - rot * inward * half,
                    origin,
                    z,
                    Modifiers::NONE,
                );
                assert!((n.image_style.crop[edge] - if edge < 2 { 0. } else { 1. }).abs() < 0.0001);
                assert!(
                    (next.center() + rot * inward * next.size()[axis] * 0.5
                        - (center + rot * inward * half))
                        .length()
                        < 0.001
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
fn image_transform_handles() {
    let r = Rect::from_min_size(Pos2::ZERO, vec2(200., 100.));
    for angle in [0_f32, 32., 90.] {
        let rot = Rot2::from_angle(angle.to_radians());
        let world = |p: Pos2| r.center() + rot * (p - r.center());
        for dir in [
            Vec2::X,
            -Vec2::X,
            Vec2::Y,
            -Vec2::Y,
            vec2(1., 1.),
            vec2(-1., 1.),
            vec2(-1., -1.),
            vec2(1., -1.),
        ] {
            let press = world(r.center() + r.size() * dir * 0.5);
            let kind = handle(r, rot, press, false).unwrap();
            assert!(kind == Handle::Resize(dir));
            let outside = press + rot * dir * 11.;
            if dir.x * dir.y != 0. {
                assert!(handle(r, rot, outside, false) == Some(Handle::Rotate));
            } else {
                assert!(handle(r, rot, outside, false).is_none());
            }
            let drag = ImageDrag {
                id: KeyId::new_v4(),
                kind,
                press,
                rect: r,
                degrees: angle,
                uv: Rect::NOTHING,
            };
            let mut n =
                ImageNode::new(KeyId::new_v4(), "test.png".into(), [0.; 2], r.size().into());
            drag.apply(&mut n, outside, Pos2::ZERO, 1., Modifiers::NONE);
            let size = Vec2::from(n.size);
            assert!((size - r.size() - dir.abs() * 11.).length() < 0.001);
            let center = Pos2::from(n.position) + size * 0.5;
            assert!(
                (center - rot * (size * dir * 0.5) - world(r.center() - r.size() * dir * 0.5))
                    .length()
                    < 0.001
            );
            drag.apply(
                &mut n,
                outside,
                Pos2::ZERO,
                1.,
                Modifiers::SHIFT | Modifiers::ALT,
            );
            assert!((n.size[0] - 2. * n.size[1]).abs() < 0.001);
            assert!(
                (Pos2::from(n.position) + Vec2::from(n.size) * 0.5 - r.center()).length() < 0.001
            );
        }
    }
}

#[cfg(test)]
#[test]
fn radius_drag_all_or_alt_one() {
    let mut n = ImageNode::new(KeyId::new_v4(), "test.png".into(), [0.; 2], [200., 120.]);
    let start = [3., 7., 13., 20.];
    for z in [0.5, 1., 2.] {
        let r = Rect::from_min_size(pos2(20., 36.), Vec2::from(n.size) * z);
        let rot = Rot2::from_angle(0.7);
        let circles = radius_handles(r, rot, start, z);
        for i in 0..4 {
            let drag = ImageDrag {
                id: n.id,
                kind: Handle::Radius(i, start),
                press: circles[i],
                rect: r,
                degrees: 0.7_f32.to_degrees(),
                uv: Rect::NOTHING,
            };
            let target = radius_handles(r, rot, [36.; 4], z)[i];
            drag.apply(&mut n, target, Pos2::ZERO, z, Modifiers::NONE);
            assert!(n.image_style.radii.iter().all(|v| (*v - 36.).abs() < 0.001));
            drag.apply(&mut n, target, Pos2::ZERO, z, Modifiers::ALT);
            for (j, prior) in start.iter().enumerate() {
                assert!((n.image_style.radii[j] - if i == j { 36. } else { *prior }).abs() < 0.001);
            }
            drag.apply(
                &mut n,
                circles[i] - rot * INWARD[i] * 100.,
                Pos2::ZERO,
                z,
                Modifiers::NONE,
            );
            assert_eq!(n.image_style.radii, [0.; 4]);
        }
    }
}

#[cfg(test)]
#[test]
fn canvas_measurements() {
    assert_eq!(pixels(1249.74), "1249.74");
    assert_eq!(pixels(100.), "100");
    assert_eq!(radius_label(12.5, 50.), "12.5 px (25%)");
    assert_eq!(radius_label(100., 50.), "50 px (100%)");
}
