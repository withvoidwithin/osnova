use super::*;
use crate::canvas::{Camera, View};
use std::{collections::HashMap, path::PathBuf, time::Duration};

#[derive(Default)]
pub(super) struct Cameras {
    path: Option<PathBuf>,
    views: HashMap<SpaceId, View>,
    active: Option<(SpaceId, Camera)>,
    deadline: Option<f64>,
}
impl Cameras {
    pub fn load(path: Option<PathBuf>) -> Self {
        let views = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            views,
            ..Default::default()
        }
    }
    fn select(&mut self, id: Option<SpaceId>) {
        if self.active.as_ref().map(|a| a.0) != id {
            self.active = id.map(|id| {
                let view = self
                    .views
                    .get(&id)
                    .copied()
                    .filter(View::valid)
                    .unwrap_or_default();
                (id, Camera::new(view))
            });
        }
    }
    pub fn frame(&mut self, ctx: &Context, id: Option<SpaceId>, area: Rect, enabled: bool) -> View {
        self.select(id);
        let Some((id, camera)) = &mut self.active else {
            return View::default();
        };
        if camera.update(ctx, area, enabled) {
            self.views.insert(*id, camera.view);
            self.deadline = Some(ctx.input(|i| i.time) + 0.4);
        }
        camera.view
    }
    pub fn saved(&self, id: SpaceId) -> View {
        self.views
            .get(&id)
            .copied()
            .filter(View::valid)
            .unwrap_or_default()
    }
    pub fn focus(&mut self, id: SpaceId, area: Rect, bounds: Rect) {
        let mut camera = Camera::new(self.saved(id));
        camera.focus(View::fit(area, bounds));
        self.active = Some((id, camera));
    }
    pub fn fit(&mut self, id: SpaceId, area: Rect, bounds: Rect) {
        let view = View::fit(area, bounds);
        self.active = Some((id, Camera::new(view)));
        self.views.insert(id, view);
        self.deadline = Some(0.);
    }
    pub fn remove(&mut self, removed: &HashSet<SpaceId>) {
        let len = self.views.len();
        self.views.retain(|id, _| !removed.contains(id));
        if self.views.len() != len {
            self.deadline = Some(0.);
        }
    }
    pub fn tick(&mut self, ctx: &Context) {
        if let Some(deadline) = self.deadline {
            let wait = deadline - ctx.input(|i| i.time);
            if wait > 0. {
                ctx.request_repaint_after(Duration::from_secs_f64(wait));
            } else {
                self.flush();
            }
        }
    }
    pub fn flush(&mut self) {
        if self.deadline.take().is_some()
            && let Some(path) = &self.path
            && let Err(e) = write_profile(path, &self.views)
        {
            eprintln!("Could not save camera settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_recovers_distant_content_and_persists_only_this_camera() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().join("view.json"));
        let mut cams = Cameras::load(path.clone());
        let id = SpaceId::new_v4();
        let area = rect(pos2(270., 48.), 800., 600.);
        let bounds = rect(pos2(-12500., 7900.), 1700., 300.);
        cams.fit(id, area, bounds);
        cams.flush();
        let loaded = Cameras::load(path);
        let view = loaded.views[&id];
        assert!((view.zoom - 0.4).abs() < 0.001);
        assert!(
            area.center()
                .distance(view.origin(area) + bounds.center().to_vec2() * view.zoom)
                < 0.01
        );
        assert_eq!(loaded.views.len(), 1);
        cams.fit(id, area, Rect::NOTHING);
        assert_eq!(cams.views[&id].origin(area), area.min);
        assert_eq!(cams.views[&id].zoom, 1.);
    }
    #[test]
    fn gestures_and_independent_views_survive_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().join("test.json"));
        let mut cams = Cameras::load(path.clone());
        let ctx = Context::default();
        let area = rect(pos2(270., 48.), 800., 600.);
        let a = SpaceId::new_v4();
        let b = SpaceId::new_v4();
        let frame = |cams: &mut Cameras, id, events| {
            let mut view = View::default();
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| view = cams.frame(ctx, Some(id), area, true),
            );
            view
        };
        let pt = pos2(520., 300.);
        let end = pt + vec2(-47., 80.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Middle,
            modifiers: Modifiers::NONE,
        };
        let wheel = |modifiers, dy| Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0., dy),
            modifiers,
        };
        let v = frame(
            &mut cams,
            a,
            vec![
                Event::PointerMoved(pt),
                button(pt, true),
                Event::PointerMoved(end),
                button(end, false),
                wheel(Modifiers::NONE, 1.),
            ],
        );
        assert_eq!(v.origin(area), area.min + (end - pt));
        assert_eq!(v.zoom, 1.);
        let world = end - v.origin(area);
        let mut v = frame(&mut cams, a, vec![wheel(Modifiers::CTRL, 1.)]);
        assert!(v.zoom > 1. && v.zoom < 1.15);
        for _ in 0..40 {
            assert!((v.origin(area) + world * v.zoom - end).length() < 0.001);
            v = frame(&mut cams, a, vec![]);
        }
        assert_eq!(v.zoom, 1.15);
        let outside = frame(
            &mut cams,
            b,
            vec![
                Event::PointerMoved(pos2(10., 10.)),
                wheel(Modifiers::CTRL, 1.),
            ],
        );
        assert_eq!(outside.zoom, 1.);
        assert_eq!(outside.origin(area), area.min);
        frame(
            &mut cams,
            b,
            vec![Event::PointerMoved(pt), wheel(Modifiers::CTRL, -2.)],
        );
        let second = frame(&mut cams, b, vec![]);
        assert!(second.zoom < 1.);
        cams.flush();
        let mut reopened = Cameras::load(path);
        for (id, expected) in [(a, v), (b, second), (a, v)] {
            let actual = frame(&mut reopened, id, vec![]);
            assert_eq!(actual.zoom, expected.zoom);
            assert_eq!(actual.origin(area), expected.origin(area));
        }
    }
}
