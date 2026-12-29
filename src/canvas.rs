use crate::render::{GRID_RADIUS, GRID_STEP, LINE_GRID};
use eframe::egui::*;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct View {
    offset: [f32; 2],
    pub zoom: f32,
}
impl Default for View {
    fn default() -> Self {
        Self {
            offset: [0.; 2],
            zoom: 1.,
        }
    }
}
impl View {
    pub fn fit(area: Rect, bounds: Rect) -> Self {
        if !bounds.is_positive() {
            return Self::default();
        }
        let available = area.size() - Vec2::splat(120.);
        let zoom = (available.x / bounds.width())
            .min(available.y / bounds.height())
            .clamp(0.1, 1.);
        Self {
            zoom,
            offset: (area.size() * 0.5 - bounds.center().to_vec2() * zoom).into(),
        }
    }
    pub fn valid(&self) -> bool {
        (0.1..=4.).contains(&self.zoom) && self.offset.iter().all(|n| n.is_finite())
    }
    pub fn origin(self, area: Rect) -> Pos2 {
        area.min + Vec2::from(self.offset)
    }
    fn scale(&mut self, anchor: Vec2, zoom: f32) {
        self.offset = (anchor + (Vec2::from(self.offset) - anchor) * (zoom / self.zoom)).into();
        self.zoom = zoom;
    }
    pub fn grid(self, p: &Painter, area: Rect) {
        let p = p.with_clip_rect(area);
        // Fade alternate rows and columns before doubling the world grid interval.
        let base = GRID_STEP * self.zoom;
        let mut step = base;
        while step < 14. {
            step *= 2.;
        }
        let fade = ((step - 14.) / 6.).min(1.);
        let first = Vec2::from(self.offset) + Vec2::splat(base * 0.5);
        let phase = |v: f32| v.rem_euclid(2. * step) - 2. * step;
        let start = vec2(phase(first.x), phase(first.y));
        for x in 0..=(area.width() / step) as usize + 2 {
            for y in 0..=(area.height() / step) as usize + 2 {
                let strength = if (x | y) & 1 == 0 { 1. } else { fade };
                let pt = area.min + start + vec2(x as f32, y as f32) * step;
                p.circle_filled(pt, GRID_RADIUS, LINE_GRID.gamma_multiply(strength));
            }
        }
    }
}

pub struct Camera {
    pub view: View,
    focus: Option<View>,
    target: f32,
    anchor: Vec2,
    drag: Option<Pos2>,
}
impl Camera {
    pub fn new(view: View) -> Self {
        Self {
            view,
            target: view.zoom,
            focus: None,
            anchor: Vec2::ZERO,
            drag: None,
        }
    }
    pub fn focus(&mut self, view: View) {
        self.focus = Some(view);
    }
    fn advance(&mut self, dt: f32) -> bool {
        if let Some(goal) = self.focus {
            let delta = Vec2::from(goal.offset) - Vec2::from(self.view.offset);
            let dz = goal.zoom - self.view.zoom;
            if delta.length() < 0.25 && dz.abs() < 0.0001 {
                self.view = goal;
                self.focus = None;
            } else {
                let t = 1. - (-22. * dt.min(0.05)).exp();
                self.view.offset = (Vec2::from(self.view.offset) + delta * t).into();
                self.view.zoom += dz * t;
            }
            self.target = self.view.zoom;
            return true;
        }
        if self.target == self.view.zoom {
            return false;
        }
        let remaining = (self.target / self.view.zoom).ln() * (-22. * dt.min(0.05)).exp();
        let zoom = if remaining.abs() < 0.0005 {
            self.target
        } else {
            self.target / remaining.exp()
        };
        self.view.scale(self.anchor, zoom);
        true
    }
    pub fn update(&mut self, ctx: &Context, area: Rect, enabled: bool) -> bool {
        let mut changed = false;
        if !enabled {
            self.drag = None;
        }
        ctx.input(|i| {
            if enabled {
                if i.pointer.any_pressed() || i.raw_scroll_delta != Vec2::ZERO {
                    self.focus = None;
                }
                for event in &i.events {
                    match *event {
                        Event::PointerButton {
                            button: PointerButton::Middle,
                            pressed,
                            pos,
                            ..
                        } => {
                            self.drag = (pressed && area.contains(pos)).then_some(pos);
                        }
                        Event::PointerMoved(pos) => {
                            if let Some(last) = self.drag {
                                self.drag = Some(pos);
                                let delta = pos - last;
                                self.view.offset = (Vec2::from(self.view.offset) + delta).into();
                                self.anchor += delta;
                                changed = true;
                            }
                        }
                        Event::PointerGone | Event::WindowFocused(false) => self.drag = None,
                        Event::MouseWheel {
                            unit,
                            delta,
                            modifiers,
                        } if modifiers.ctrl && delta.y != 0. => {
                            if let Some(pt) = i.pointer.hover_pos().filter(|pt| area.contains(*pt))
                            {
                                let lines = match unit {
                                    MouseWheelUnit::Point => delta.y / 40.,
                                    MouseWheelUnit::Line => delta.y,
                                    MouseWheelUnit::Page => delta.y * 8.,
                                };
                                self.target = (self.target * 1.15_f32.powf(lines)).clamp(0.1, 4.);
                                self.anchor = pt - area.min;
                            }
                        }
                        _ => {}
                    }
                }
            }
            changed |= self.advance(i.stable_dt);
        });
        if self.drag.is_some() {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }
        if self.focus.is_some() || self.target != self.view.zoom {
            ctx.request_repaint();
        }
        changed
    }
}
