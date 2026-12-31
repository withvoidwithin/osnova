use super::*;
pub(crate) const MARKER: &str = "OSNOVA node selection";

#[derive(Clone)]
pub(super) struct Selection {
    texts: Vec<(TextNode, String)>,
    images: Vec<crate::model::ImageNode>,
}
pub(super) enum Clipboard {
    Copy(Selection),
    Cut(KeyId, HashSet<KeyId>),
}

fn free_center(center: Pos2, size: Vec2, obstacles: &[Rect]) -> Pos2 {
    let mut at = center;
    // Search along four axes. Each collision advances past the blocking edge.
    let mut best = f32::INFINITY;
    for dir in [Vec2::Y, Vec2::X, -Vec2::Y, -Vec2::X] {
        let mut distance = 0.;
        loop {
            let candidate = center + dir * distance;
            let group = Rect::from_center_size(candidate, size);
            let mut next = distance;
            for r in obstacles.iter().filter(|r| r.intersects(group)) {
                let extent = (r.size() + size) * 0.5;
                next = next.max((r.center() - center).dot(dir) + extent.dot(dir.abs()) + 28.);
            }
            if next == distance {
                if distance < best {
                    at = candidate;
                    best = distance;
                }
                break;
            }
            if next >= best {
                break;
            }
            distance = next;
        }
    }
    at
}

impl Board {
    pub(super) fn translate_selection(&self, content: &mut crate::model::Content, offset: Vec2) {
        for (id, pos) in content
            .texts
            .iter_mut()
            .map(|n| (n.id, &mut n.position))
            .chain(content.images.iter_mut().map(|n| (n.id, &mut n.position)))
        {
            if self.selected.contains(&id) {
                *pos = (Vec2::from(*pos) + offset).into();
            }
        }
    }
    pub fn moving(&self) -> bool {
        self.dragging.as_ref().is_some_and(|d| d.edge == Vec2::ZERO)
    }
    pub fn cancel_cut(&mut self) {
        if self.cutting() {
            self.clipboard = None;
        }
    }
    pub(super) fn cutting(&self) -> bool {
        matches!(self.clipboard, Some(Clipboard::Cut(..)))
    }
    pub(super) fn is_cut(&self, id: KeyId) -> bool {
        matches!(&self.clipboard,Some(Clipboard::Cut(_,ids)) if ids.contains(&id))
    }
    pub(super) fn include(&mut self, id: KeyId) {
        if !self.selected.contains(&id) {
            self.selected = HashSet::from([id]);
        }
    }
    fn snapshot(
        &self,
        p: &mut Project,
        space: KeyId,
        ids: &HashSet<KeyId>,
    ) -> Result<Selection, String> {
        let nodes: Vec<_> = p
            .data
            .get(space)
            .ok_or("Missing source space")?
            .content
            .texts
            .iter()
            .filter(|n| ids.contains(&n.id))
            .cloned()
            .collect();
        let images: Vec<_> = p
            .data
            .get(space)
            .unwrap()
            .content
            .images
            .iter()
            .filter(|n| ids.contains(&n.id))
            .cloned()
            .collect();
        if ids.is_empty() || nodes.len() + images.len() != ids.len() {
            return Err("Selection no longer exists.".into());
        }
        let texts = nodes
            .into_iter()
            .map(|n| {
                let text = p.read_text(n.id)?.clone();
                Ok((n, text))
            })
            .collect::<Result<_, String>>()?;
        Ok(Selection { texts, images })
    }
    pub(super) fn capture(&mut self, ctx: &Context, p: &mut Project, space: KeyId, cut: bool) {
        match self.snapshot(p, space, &self.selected) {
            Ok(items) => {
                // Native paste events require nonempty clipboard text. Keep node data private.
                ctx.copy_text(MARKER.to_owned());
                self.clipboard = Some(if cut {
                    Clipboard::Cut(space, self.selected.clone())
                } else {
                    Clipboard::Copy(items)
                });
                ctx.request_repaint();
            }
            Err(e) => self.transfer_error = Some(e),
        }
    }
    fn group(&self, ctx: &Context, items: &Selection) -> Rect {
        items.texts.iter().fold(
            items
                .images
                .iter()
                .map(super::image::bounds)
                .fold(Rect::NOTHING, Rect::union),
            |r, (n, t)| {
                r.union(Rect::from_min_size(
                    n.position.into(),
                    self.measure(ctx, n, t, 1.).1,
                ))
            },
        )
    }
    fn place(
        &mut self,
        p: &mut Project,
        target: KeyId,
        items: Selection,
        offset: Vec2,
        source: Option<KeyId>,
    ) {
        self.clear();
        self.space = Some(target);
        self.selected = items
            .texts
            .iter()
            .map(|(n, _)| n.id)
            .chain(items.images.iter().map(|n| n.id))
            .collect();
        if let Some(from) = source {
            self.cancel_cut();
            let content = &mut p
                .data
                .spaces
                .iter_mut()
                .find(|s| s.id == from)
                .unwrap()
                .content;
            if from == target {
                self.translate_selection(content, offset);
                return;
            }
            content.texts.retain(|n| !self.selected.contains(&n.id));
            content.images.retain(|n| !self.selected.contains(&n.id));
        } else {
            self.selected.clear();
        }
        let index = p.data.spaces.iter().position(|s| s.id == target).unwrap();
        for mut node in items.images {
            node.position = (Vec2::from(node.position) + offset).into();
            if source.is_none() {
                node.id = KeyId::new_v4();
                self.selected.insert(node.id);
            }
            p.data.spaces[index].content.images.push(node);
        }
        for (mut node, text) in items.texts {
            node.position = (Vec2::from(node.position) + offset).into();
            if source.is_none() {
                node.id = KeyId::new_v4();
                self.selected.insert(node.id);
                p.new_text(node.id, text);
            }
            p.data.spaces[index].content.texts.push(node);
        }
    }
    pub(super) fn duplicate(&mut self, ctx: &Context, p: &mut Project, space: KeyId) -> bool {
        match self.snapshot(p, space, &self.selected) {
            Ok(items) => {
                self.place(p, space, items, Vec2::splat(28.), None);
                ctx.request_repaint();
                true
            }
            Err(e) => {
                self.transfer_error = Some(e);
                false
            }
        }
    }
    pub(super) fn paste(
        &mut self,
        ctx: &Context,
        p: &mut Project,
        target: KeyId,
        at: Pos2,
    ) -> bool {
        let (items, source) = match &self.clipboard {
            Some(Clipboard::Copy(items)) => (items.clone(), None),
            Some(Clipboard::Cut(space, ids)) => match self.snapshot(p, *space, ids) {
                Ok(items) => (items, Some(*space)),
                Err(e) => {
                    self.transfer_error = Some(e);
                    return false;
                }
            },
            None => return false,
        };
        if items
            .images
            .iter()
            .any(|n| !p.data.assets.iter().any(|root| root.id == n.root))
        {
            self.transfer_error = Some("The copied image directory is no longer connected.".into());
            return false;
        }
        let offset = at - self.group(ctx, &items).center();
        self.place(p, target, items, offset, source);
        ctx.request_repaint();
        true
    }
    pub fn drop_on(
        &mut self,
        ctx: &Context,
        p: &mut Project,
        target: KeyId,
        center: Pos2,
    ) -> Result<Rect, String> {
        self.dragging = None;
        let source = self.space.ok_or("Missing source space")?;
        let items = self.snapshot(p, source, &self.selected)?;
        let bounds = self.group(ctx, &items);
        let mut obstacles: Vec<_> = p
            .data
            .get(target)
            .ok_or("Missing destination")?
            .content
            .images
            .iter()
            .map(super::image::bounds)
            .collect();
        for n in p
            .data
            .get(target)
            .ok_or("Missing destination")?
            .content
            .texts
            .clone()
        {
            let size = if n.sizing == Sizing::Fixed {
                n.size.into()
            } else {
                self.measure(ctx, &n, p.read_text(n.id)?, 1.).1
            };
            obstacles.push(Rect::from_min_size(n.position.into(), size));
        }
        let offset = free_center(center, bounds.size(), &obstacles) - bounds.center();
        self.place(p, target, items, offset, Some(source));
        Ok(bounds.translate(offset))
    }
}

#[cfg(test)]
#[test]
fn placement_avoids_occupied_center() {
    let center = pos2(100., 230.);
    let size = vec2(260., 320.);
    let obstacles = [
        Rect::from_center_size(center, vec2(200., 120.)),
        Rect::from_center_size(center + vec2(0., 260.), size),
    ];
    let at = free_center(center, size, &obstacles);
    assert!(
        obstacles
            .iter()
            .all(|r| !r.intersects(Rect::from_center_size(at, size)))
    );
    assert_eq!(free_center(center, size, &[]), center);
}

#[cfg(test)]
#[test]
fn mixed_image_transfer_round_trip() {
    use crate::model::{Architecture, ImageFit, ImageNode};
    let d = tempfile::tempdir().unwrap();
    let a = tempfile::tempdir().unwrap();
    let mut p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
    let space = p.data.create(None);
    let target = p.data.create(None);
    let mut image = ImageNode::new(p.data.assets[0].id, "art.png".into(), [8., 9.], [100., 80.]);
    let id = image.id;
    assert!(
        serde_json::to_value(&image)
            .unwrap()
            .get("image_style")
            .is_none()
    );
    image.image_style.fit = ImageFit::Fill;
    image.image_style.opacity = 0.4;
    image.image_style.radii = [4., 0., 12., 16.];
    image.image_style.crop = [0.1, 0., 0.9, 1.];
    image.image_style.rotation = 45.;
    let style = image.image_style;
    let mut text = TextNode::new([50., 50.]);
    text.sizing = Sizing::Fixed;
    let tid = text.id;
    p.new_text(tid, "Caption".into());
    p.data.spaces[0].content.images.push(image);
    p.data.spaces[0].content.texts.push(text);
    let mut board = Board {
        selected: HashSet::from([tid, id]),
        space: Some(space),
        ..Default::default()
    };
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |ctx| {
        assert!(board.duplicate(ctx, &mut p, space));
        assert!(!board.selected.contains(&id));
        assert_eq!(p.data.spaces[0].content.images[1].position, [36., 37.]);
        board.selected = HashSet::from([tid, id]);
        board.capture(ctx, &mut p, space, true);
        assert!(board.paste(ctx, &mut p, target, pos2(120., 120.)));
    });
    p.save().unwrap();
    let mut p = Project::open(&p.file).unwrap();
    let placed = &p.data.get(target).unwrap().content.images[0];
    assert_eq!(placed.id, id);
    assert!(placed.image_style == style);
    assert_eq!(p.data.get(space).unwrap().content.images.len(), 1);
    assert_eq!(p.read_text(tid).unwrap(), "Caption");
    p.data.spaces[0].content.images[0].image_style.crop = [0.9, 0., 0.1, 1.];
    assert!(p.save().is_err());
}
