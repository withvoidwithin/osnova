use eframe::egui::*;
use resvg::{tiny_skia, usvg};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
};

pub fn format(p: &Path) -> Option<usize> {
    match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some(0),
        "jpg" | "jpeg" => Some(1),
        "webp" => Some(2),
        "svg" => Some(3),
        _ => None,
    }
}
fn decode(path: &Path, max: u32) -> Option<(ColorImage, Vec2)> {
    let len = path.metadata().ok()?.len();
    if len > 64 * 1024 * 1024 {
        return None;
    }
    if format(path)? == 3 {
        if len > 4 * 1024 * 1024 {
            return None;
        }
        let data = std::fs::read(path).ok()?;
        let mut options = usvg::Options::default();
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_str(std::str::from_utf8(&data).ok()?, &options).ok()?;
        let size = vec2(tree.size().width(), tree.size().height());
        let z = max as f32 / size.max_elem();
        let [w, h] = [
            (size.x * z).round().max(1.) as u32,
            (size.y * z).round().max(1.) as u32,
        ];
        let mut px = tiny_skia::Pixmap::new(w, h)?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(z, z),
            &mut px.as_mut(),
        );
        return Some((
            ColorImage::from_rgba_premultiplied([w as _, h as _], px.data()),
            size,
        ));
    }
    let mut reader = image::ImageReader::open(path).ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let src = reader.decode().ok()?;
    let size = vec2(src.width() as _, src.height() as _);
    let img = if size.max_elem() > max as f32 {
        src.thumbnail(max, max)
    } else {
        src
    }
    .into_rgba8();
    Some((
        ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img),
        size,
    ))
}
type Key = (PathBuf, u32);
type Job = (Key, Context);
type Pixels = Option<(ColorImage, Vec2)>;
pub struct Media {
    queue: SyncSender<Job>,
    done: Receiver<(Key, Pixels)>,
    pending: HashSet<Key>,
    cache: HashMap<Key, (Option<(TextureHandle, Vec2)>, u64)>,
    clock: u64,
}
impl Default for Media {
    fn default() -> Self {
        let (queue, rx) = mpsc::sync_channel::<Job>(16);
        let (tx, done) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok((key, ctx)) = rx.recv() {
                let img = decode(&key.0, key.1);
                if tx.send((key, img)).is_err() {
                    break;
                }
                ctx.request_repaint();
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
        Self {
            queue,
            done,
            pending: HashSet::new(),
            cache: HashMap::new(),
            clock: 0,
        }
    }
}
impl Media {
    pub fn paint(&mut self, ui: &Ui, r: Rect, path: &Path, large: bool) -> Option<Vec2> {
        if !ui.is_rect_visible(r) || !r.is_positive() {
            return None;
        }
        while let Ok((key, img)) = self.done.try_recv() {
            self.pending.remove(&key);
            let limit = if key.1 == 192 { 256 } else { 12 };
            if self.cache.keys().filter(|k| k.1 == key.1).count() >= limit
                && let Some(old) = self
                    .cache
                    .iter()
                    .filter(|(k, _)| k.1 == key.1)
                    .min_by_key(|(_, v)| v.1)
                    .map(|(k, _)| k.clone())
            {
                self.cache.remove(&old);
            }
            self.cache.insert(
                key,
                (
                    img.map(|(pixels, s)| {
                        (
                            ui.ctx()
                                .load_texture("asset", pixels, TextureOptions::LINEAR),
                            s,
                        )
                    }),
                    self.clock,
                ),
            );
        }
        self.clock += 1;
        let key = (path.to_owned(), if large { 1536 } else { 192 });
        let msg = if let Some((img, t)) = self.cache.get_mut(&key) {
            *t = self.clock;
            if let Some((tex, s)) = img {
                let size = *s * (r.size() / *s).min_elem();
                ui.painter().image(
                    tex.id(),
                    Rect::from_center_size(r.center(), size),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                return Some(*s);
            }
            "Unavailable"
        } else {
            if !self.pending.contains(&key)
                && self.queue.try_send((key.clone(), ui.ctx().clone())).is_ok()
            {
                self.pending.insert(key);
            }
            "…"
        };
        ui.painter().with_clip_rect(r).text(
            r.center(),
            Align2::CENTER_CENTER,
            msg,
            crate::render::font(11.),
            Color32::GRAY,
        );
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_and_aspect() {
        let tmp = tempfile::tempdir().unwrap();
        for ext in ["jpg", "png", "webp", "svg"] {
            let p = tmp.path().join(format!("sample.{ext}"));
            if ext == "svg" {
                std::fs::write(&p,r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16"/></svg>"#).unwrap()
            } else {
                image::RgbImage::new(32, 16).save(&p).unwrap()
            }
            let (img, size) = decode(&p, 16).unwrap();
            assert_eq!(size, vec2(32., 16.));
            assert_eq!(img.size, [16, 8]);
        }
    }
}
