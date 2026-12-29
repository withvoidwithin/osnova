mod layouts;
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Panel {
    Explorer,
    Viewport,
    Assets,
    Preview,
}
use Panel::*;
impl Panel {
    fn glyph(self) -> &'static str {
        match self {
            Explorer => "tree",
            Viewport => "box",
            Assets => "folder",
            Preview => "image",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Explorer => "Explorer",
            Viewport => "Viewport",
            Assets => "Asset Browser",
            Preview => "Preview",
        }
    }
}
const ALL: [Panel; 4] = [Explorer, Viewport, Assets, Preview];
#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Tree {
    Leaf(Panel),
    Split(usize, f32, Box<[Tree; 2]>),
}
use Tree::*;
fn split(axis: usize, f: f32, a: Tree, b: Tree) -> Tree {
    Split(axis, f, Box::new([a, b]))
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Layout {
    tree: Tree,
    hidden: HashSet<Panel>,
    #[serde(default)]
    preset: Option<layouts::Entry>,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    windows: std::collections::HashMap<Panel, Placement>,
}
impl Layout {
    fn off(&self) -> HashSet<Panel> {
        self.hidden
            .iter()
            .chain(self.windows.keys())
            .copied()
            .collect()
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Placement {
    // Desktop pixels keep the monitor origin independent of the window's DPI.
    origin: Option<[i32; 2]>,
    size: [f32; 2],
    maximized: bool,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            origin: None,
            size: [740., 580.],
            maximized: false,
        }
    }
}
fn on_screen([x, y]: [i32; 2]) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MonitorFromRect(rect: *const [i32; 4], flags: u32) -> isize;
        }
        let title = [
            x.saturating_add(12),
            y.saturating_add(8),
            x.saturating_add(140),
            y.saturating_add(30),
        ];
        // SAFETY: RECT consists of four consecutive LONGs. The call only reads them.
        unsafe { MonitorFromRect(&title, 0) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        true
    }
}
impl Dock {
    pub fn window(&self, k: Panel, scale: f32) -> Option<(ViewportId, ViewportBuilder)> {
        let w = self.current.windows.get(&k)?;
        let locked = self.current.locked;
        let mut builder = ViewportBuilder::default()
            .with_title(k.title())
            .with_inner_size(w.size)
            .with_min_inner_size([360., 320.])
            .with_maximized(w.maximized)
            .with_resizable(!locked)
            .with_maximize_button(!locked)
            .with_close_button(!locked);
        if let Some([x, y]) = w.origin.filter(|p| on_screen(*p)) {
            builder = builder.with_position(pos2(x as f32 / scale, y as f32 / scale));
        }
        Some((ViewportId::from_hash_of((k, self.generation)), builder))
    }
    pub fn observe_window(&mut self, k: Panel, ctx: &Context) -> bool {
        let v = ctx.input(|i| i.viewport().clone());
        if v.close_requested() {
            if self.current.locked {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            } else {
                self.current.windows.remove(&k);
                self.save();
                ctx.request_repaint_of(ViewportId::ROOT);
                return false;
            }
        }
        if v.minimized == Some(true) || self.manager.is_some() {
            return true;
        }
        let Some(w) = self.current.windows.get_mut(&k) else {
            return false;
        };
        let mut next = w.clone();
        next.maximized = v.maximized.unwrap_or(w.maximized);
        if !next.maximized
            && let (Some(inner), Some(outer)) = (v.inner_rect, v.outer_rect)
            && inner.width() >= 360.
            && inner.height() >= 320.
        {
            let scale = ctx.pixels_per_point();
            let origin = [
                (outer.left() * scale).round() as i32,
                (outer.top() * scale).round() as i32,
            ];
            if self.current.locked
                && let Some([x, y]) = w.origin.filter(|p| on_screen(*p))
                && origin != [x, y]
            {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(
                    x as f32 / scale,
                    y as f32 / scale,
                )));
                return true;
            }
            next.origin = Some(origin);
            next.size = inner.size().into();
        }
        if *w != next {
            *w = next;
            self.save();
        }
        true
    }
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            tree: split(
                1,
                0.59,
                split(0, 0.15, Leaf(Explorer), Leaf(Viewport)),
                split(0, 0.7, Leaf(Assets), Leaf(Preview)),
            ),
            hidden: HashSet::new(),
            preset: None,
            locked: false,
            windows: Default::default(),
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Dock {
    current: Layout,
    #[serde(default)]
    active: Option<layouts::Entry>,
    saved: BTreeMap<String, Layout>,
    #[serde(skip)]
    generation: u64,
    #[serde(skip)]
    manager: Option<layouts::Manager>,
    #[serde(default)]
    order: Vec<layouts::Entry>,
    #[serde(skip)]
    moving: Option<Panel>,
    #[serde(skip)]
    path: Option<std::path::PathBuf>,
}
type Slots = Vec<(Panel, Rect)>;
struct Bar {
    route: Vec<usize>,
    area: Rect,
    axis: usize,
    at: f32,
}
impl Tree {
    fn without(self, k: Panel) -> Option<Self> {
        match self {
            Leaf(p) => (p != k).then_some(self),
            Split(i, r, pair) => {
                let [a, b] = *pair;
                match (a.without(k), b.without(k)) {
                    (Some(a), Some(b)) => Some(split(i, r, a, b)),
                    (a, b) => a.or(b),
                }
            }
        }
    }
    fn insert(&mut self, target: Option<Panel>, k: Panel, edge: usize) {
        if target.is_none() || matches!(self,Leaf(p) if Some(*p)==target) {
            let f = if target.is_none() { 0.3 } else { 0.5 };
            *self = if edge.is_multiple_of(2) {
                split(edge / 2, f, Leaf(k), self.clone())
            } else {
                split(edge / 2, 1. - f, self.clone(), Leaf(k))
            };
        } else if let Split(_, _, pair) = self {
            for n in pair.iter_mut() {
                n.insert(target, k, edge)
            }
        }
    }
    fn minimum(&self, off: &HashSet<Panel>) -> Vec2 {
        match self {
            Leaf(p) if off.contains(p) => Vec2::ZERO,
            Leaf(p) => match p {
                Explorer => vec2(180., 225.),
                Viewport => vec2(240., 160.),
                Assets => vec2(330., 200.),
                Preview => vec2(170., 145.),
            },
            Split(axis, _, children) => {
                let [a, b] = children.each_ref().map(|n| n.minimum(off));
                let mut m = a.max(b);
                m[*axis] = a[*axis] + b[*axis];
                m
            }
        }
    }
    fn partition(
        &self,
        r: Rect,
        off: &HashSet<Panel>,
        slots: &mut Slots,
        bars: &mut Vec<Bar>,
        route: &mut Vec<usize>,
    ) {
        match self {
            Leaf(p) => {
                if !off.contains(p) {
                    slots.push((*p, r))
                }
            }
            Split(axis, ratio, pair) => {
                let i = *axis;
                let [a, b] = pair.each_ref().map(|n| n.minimum(off)[i]);
                let len = r.size()[i];
                let cut = if a == 0. {
                    0.
                } else if b == 0. {
                    len
                } else if a + b > len {
                    len * a / (a + b)
                } else {
                    (ratio * len).clamp(a, len - b)
                };
                let at = r.min[i] + cut;
                if a * b > 0. {
                    bars.push(Bar {
                        route: route.clone(),
                        axis: i,
                        area: r,
                        at,
                    });
                }
                let mut parts = [r, r];
                parts[0].max[i] = at;
                parts[1].min[i] = at;
                for j in 0..2 {
                    route.push(j);
                    pair[j].partition(parts[j], off, slots, bars, route);
                    route.pop();
                }
            }
        }
    }
}
fn edge(r: Rect, p: Pos2) -> (usize, f32) {
    let mut best = (0, f32::INFINITY);
    for i in 0..2 {
        for j in 0..2 {
            let d = if j == 0 {
                p[i] - r.min[i]
            } else {
                r.max[i] - p[i]
            };
            if d / r.size()[i] < best.1 {
                best = (i * 2 + j, d / r.size()[i])
            }
        }
    }
    best
}
impl Dock {
    #[cfg(test)]
    pub fn canvas_fixture() -> Self {
        let mut d = Self::default();
        d.current.hidden.extend([Assets, Preview]);
        if let Split(_, _, pair) = &mut d.current.tree
            && let Split(_, ratio, _) = &mut pair[0]
        {
            *ratio = SIDE / 1280.;
        }
        d
    }
    pub fn load(id: SpaceId) -> Self {
        let path = profile_path(&format!("layouts/{id}.json"));
        let mut dock: Self = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        fn valid(tree: &Tree, seen: &mut HashSet<Panel>) -> bool {
            match tree {
                Leaf(p) => seen.insert(*p),
                Split(axis, ratio, parts) => {
                    *axis < 2 && (0.0..=1.0).contains(ratio) && parts.iter().all(|t| valid(t, seen))
                }
            }
        }
        let complete = |l: &Layout| {
            let mut seen = HashSet::new();
            valid(&l.tree, &mut seen) && seen.len() == ALL.len()
        };
        if !complete(&dock.current) {
            dock.current = Layout::default()
        }
        dock.saved.retain(|_, l| complete(l));
        dock.prepare_layouts();
        dock.path = path;
        dock
    }
    fn save(&mut self) {
        if let Some(layouts::Entry::Custom(name)) = &self.active
            && let Some(layout) = self.saved.get_mut(name)
        {
            layout.clone_from(&self.current);
        }
        if let Some(p) = &self.path {
            let _ = write_profile(p, self);
        }
    }
    pub fn visible(&self, k: Panel) -> bool {
        !self.current.hidden.contains(&k)
    }
    pub fn menu(&mut self, ui: &mut Ui) {
        ui.menu_image_button(menu_icon(ui, "panel"), |ui| {
            if self.current.locked {
                ui.disable();
            }
            for k in ALL {
                let mut visible = !self.current.hidden.contains(&k);
                if ui.checkbox(&mut visible, k.title()).changed() {
                    self.current.windows.remove(&k);
                    if visible {
                        self.current.hidden.remove(&k);
                    } else {
                        self.current.hidden.insert(k);
                    }
                    self.save();
                }
            }
        })
        .response
        .on_hover_text("Panels");
        if ui
            .add(Button::image(menu_icon(ui, "layers")))
            .on_hover_text("Layouts")
            .clicked()
        {
            self.open_manager();
        }
    }
    pub fn slots(&mut self, ui: &mut Ui, r: Rect) -> Slots {
        let off = self.current.off();
        let locked = self.current.locked;
        let mut slots = vec![];
        let mut bars = vec![];
        self.current
            .tree
            .partition(r, &off, &mut slots, &mut bars, &mut vec![]);
        for bar in bars {
            let i = bar.axis;
            let mut line = bar.area;
            line.min[i] = bar.at - 3.;
            line.max[i] = bar.at + 3.;
            if locked {
                line.min[i] += 2.;
                line.max[i] -= 2.;
                ui.painter().rect_filled(line, 0, LINE_DIVIDER);
                continue;
            }
            let handle = ui
                .interact(line, Id::new(("split", &bar.route)), Sense::drag())
                .on_hover_cursor(if i == 0 {
                    CursorIcon::ResizeHorizontal
                } else {
                    CursorIcon::ResizeVertical
                });
            let mut node = &mut self.current.tree;
            for j in bar.route {
                if let Split(_, _, pair) = node {
                    node = &mut pair[j]
                }
            }
            if handle.dragged()
                && let Some(p) = handle.interact_pointer_pos()
                && let Split(_, ratio, _) = node
            {
                *ratio = ((p[i] - bar.area.min[i]) / bar.area.size()[i]).clamp(0.01, 0.99);
            }
            if handle.drag_stopped() {
                self.save()
            }
            line.min[i] += 2.;
            line.max[i] -= 2.;
            ui.painter().rect_filled(
                line,
                0,
                if handle.hovered() || handle.dragged() {
                    ACCENT
                } else {
                    LINE_DIVIDER
                },
            );
        }
        for &(k, a) in &slots {
            let mut head = rect(a.min + vec2(1., 1.), a.width() - 2., PANEL_HEADER - 2.);
            ui.painter().rect_filled(head, 0, SURFACE_TOOLBAR);
            let close =
                Rect::from_center_size(head.right_center() - vec2(12., 0.), Vec2::splat(22.));
            head.max.x -= 24.;
            let h = ui
                .interact(
                    head,
                    Id::new(("panel", k)),
                    if locked {
                        Sense::hover()
                    } else {
                        Sense::drag()
                    },
                )
                .on_hover_cursor(if locked {
                    CursorIcon::Default
                } else {
                    CursorIcon::Grab
                });
            if !locked && h.drag_started() {
                self.moving = Some(k)
            }
            icon(
                ui.painter(),
                k.glyph(),
                head.left_center() + vec2(16., 0.),
                15.,
                ACCENT,
            );
            text(
                ui.painter(),
                head.left_center() + vec2(30., 0.),
                k.title(),
                FONT_LABEL,
                if h.hovered() { WHITE } else { TEXT_EXPLORER },
            );
            if locked {
                continue;
            }
            let x = hit(ui, close, ("hide", k));
            if x.hovered() {
                ui.painter()
                    .rect_filled(close.shrink(2.), RADIUS_COMPACT, SURFACE_HOVERED);
            }
            icon(
                ui.painter(),
                "x",
                close.center(),
                14.,
                if x.hovered() { WHITE } else { DIM },
            );
            if x.clicked() {
                self.current.hidden.insert(k);
                self.save();
                ui.ctx().request_repaint();
            }
        }
        if locked || ui.input(|i| i.key_pressed(Key::Escape) || !i.focused) {
            self.moving = None
        }
        if let Some(k) = self.moving {
            let release = ui.input(|i| i.pointer.primary_released());
            let painter = ui
                .ctx()
                .layer_painter(LayerId::new(Order::Tooltip, Id::new("dock_hint")));
            let center = Rect::from_center_size(r.center(), Vec2::splat(136.));
            let cursor = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| r.contains(*p));
            let pop = cursor.is_some_and(|p| center.contains(p));
            if pop && release {
                self.current.windows.insert(k, Placement::default());
                self.save();
            } else if !pop
                && let Some(p) = cursor
                && let Some(&(target, t)) = slots.iter().find(|(_, a)| a.contains(p))
            {
                let outer = !r.shrink(24.).contains(p);
                if outer || target != k {
                    let mut tree = self.current.tree.clone().without(k).unwrap();
                    tree.insert(
                        (!outer).then_some(target),
                        k,
                        edge(if outer { r } else { t }, p).0,
                    );
                    let mut proposed = vec![];
                    tree.partition(r, &off, &mut proposed, &mut vec![], &mut vec![]);
                    if let Some((_, area)) = proposed.iter().find(|(id, _)| *id == k) {
                        painter.rect_filled(*area, 2, ACCENT.gamma_multiply(0.25));
                        painter.rect_stroke(
                            *area,
                            2,
                            Stroke::new(2_f32, ACCENT),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            area.center(),
                            Align2::CENTER_CENTER,
                            k.title(),
                            font(FONT_ROW),
                            WHITE,
                        );
                        if release {
                            self.current.tree = tree;
                            self.save()
                        }
                    }
                }
            }
            painter.rect_filled(
                center,
                6,
                if pop {
                    SURFACE_SELECTION
                } else {
                    SURFACE_DIALOG
                },
            );
            painter.rect_stroke(center, 6, Stroke::new(1_f32, ACCENT), StrokeKind::Inside);
            painter.text(
                center.center(),
                Align2::CENTER_CENTER,
                "Open in a\nseparate window",
                font(FONT_ROW),
                WHITE,
            );
            if !ui.input(|i| i.pointer.primary_down()) {
                self.moving = None;
                ui.ctx().request_repaint()
            }
        }
        slots
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_and_drop() {
        let l = Layout::default();
        let r = rect(Pos2::ZERO, 2000., 1000.);
        let slots = |tree: &Tree| {
            let mut s = vec![];
            tree.partition(r, &HashSet::new(), &mut s, &mut vec![], &mut vec![]);
            s
        };
        let s = slots(&l.tree);
        assert_eq!(s[2].1.width(), 1400.);
        assert_eq!(s[3].1.width(), 600.);
        let mut t = l.tree.without(Viewport).unwrap();
        t.insert(Some(Assets), Viewport, 2);
        let s = slots(&t);
        assert_eq!(s.len(), 4);
        assert_eq!(s[1].0, Viewport);
        assert_eq!(s[1].1.bottom(), s[2].1.top())
    }
}
