use super::*;
pub(crate) const MARKER: &str = "OSNOVA node selection";

pub(super) enum Clipboard {
    Copy(Vec<(TextNode, String)>),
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
    ) -> Result<Vec<(TextNode, String)>, String> {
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
        if nodes.is_empty() || nodes.len() != ids.len() {
            return Err("Selection no longer exists.".into());
        }
        nodes
            .into_iter()
            .map(|n| {
                let text = p.read_text(n.id)?.clone();
                Ok((n, text))
            })
            .collect()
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
    fn group(&self, ctx: &Context, items: &[(TextNode, String)]) -> Rect {
        items.iter().fold(Rect::NOTHING, |r, (n, t)| {
            r.union(Rect::from_min_size(
                n.position.into(),
                self.measure(ctx, n, t, 1.).1,
            ))
        })
    }
    fn place(
        &mut self,
        p: &mut Project,
        target: KeyId,
        items: Vec<(TextNode, String)>,
        offset: Vec2,
        source: Option<KeyId>,
    ) {
        self.clear();
        self.space = Some(target);
        self.selected = items.iter().map(|(n, _)| n.id).collect();
        if let Some(from) = source {
            self.cancel_cut();
            let nodes = &mut p
                .data
                .spaces
                .iter_mut()
                .find(|s| s.id == from)
                .unwrap()
                .content
                .texts;
            if from == target {
                for n in nodes.iter_mut().filter(|n| self.selected.contains(&n.id)) {
                    n.position = (Vec2::from(n.position) + offset).into();
                }
                return;
            }
            nodes.retain(|n| !self.selected.contains(&n.id));
        } else {
            self.selected.clear();
        }
        let index = p.data.spaces.iter().position(|s| s.id == target).unwrap();
        for (mut node, text) in items {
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
        let mut obstacles = Vec::new();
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
