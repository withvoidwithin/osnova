use super::*;
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Settings {
    pub size: [f32; 2],
    pub maximized: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            size: [1280., 820.],
            maximized: false,
        }
    }
}
impl Settings {
    pub fn load() -> Self {
        profile_path("window.json")
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|s| Self::valid(s.size))
            .unwrap_or_default()
    }
    fn valid([w, h]: [f32; 2]) -> bool {
        (900.0..=32768.).contains(&w) && (650.0..=32768.).contains(&h)
    }
    pub fn observe(&mut self, v: &ViewportInfo) {
        if v.minimized == Some(true) || v.fullscreen == Some(true) {
            return;
        }
        self.maximized = v.maximized.unwrap_or(self.maximized);
        if !self.maximized
            && let Some(r) = v.inner_rect
            && Self::valid(r.size().into())
        {
            self.size = r.size().into();
        }
    }
    pub fn save(&self) {
        if let Some(path) = profile_path("window.json")
            && let Err(e) = write_profile(&path, self)
        {
            eprintln!("Could not save window size: {e}");
        }
    }
}
