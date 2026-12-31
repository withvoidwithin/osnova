use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

use uuid::Uuid;
pub type Id = Uuid;
type Extra = BTreeMap<String, serde_json::Value>;
#[derive(Serialize, Deserialize, PartialEq, Clone, Copy, Debug)]
#[serde(rename_all = "UPPERCASE")]
pub enum Architecture {
    Ecs,
    Oop,
}
impl Architecture {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ecs => "ECS",
            Self::Oop => "OOP",
        }
    }
}
#[derive(Serialize, Deserialize)]
pub enum Kind {
    Canvas,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct AssetRoot {
    pub id: Id,
    pub name: String,
    #[serde(flatten)]
    extra: Extra,
}
impl AssetRoot {
    pub fn new(name: String) -> Self {
        Self {
            id: Id::new_v4(),
            name,
            extra: Extra::new(),
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFit {
    #[default]
    Fit,
    Fill,
    Stretch,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageStyle {
    pub fit: ImageFit,
    pub rotation: f32,
    pub opacity: f32,
    /// Clockwise from top left, in canvas units.
    pub radii: [f32; 4],
    /// Normalized left, top, right and bottom source coordinates.
    pub crop: [f32; 4],
}
impl Default for ImageStyle {
    fn default() -> Self {
        Self {
            fit: ImageFit::Fit,
            rotation: 0.,
            opacity: 1.,
            radii: [0.; 4],
            crop: [0., 0., 1., 1.],
        }
    }
}
impl ImageStyle {
    fn unchanged(&self) -> bool {
        self == &Self::default()
    }
    fn valid(&self) -> bool {
        let [l, t, r, b] = self.crop;
        self.rotation.is_finite()
            && (0.0..=1.).contains(&self.opacity)
            && self.radii.iter().all(|v| v.is_finite() && *v >= 0.)
            && self.crop.iter().all(|v| (0.0..=1.).contains(v))
            && l < r
            && t < b
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct ImageNode {
    #[serde(default, skip_serializing_if = "ImageStyle::unchanged")]
    pub image_style: ImageStyle,
    pub id: Id,
    pub root: Id,
    pub path: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    #[serde(flatten)]
    extra: Extra,
}
impl ImageNode {
    pub fn new(root: Id, path: String, position: [f32; 2], size: [f32; 2]) -> Self {
        Self {
            id: Id::new_v4(),
            image_style: ImageStyle::default(),
            root,
            path,
            position,
            size,
            extra: Extra::new(),
        }
    }
}
pub fn relative_asset(path: &str) -> bool {
    !path.contains(['\\', ':', '\0'])
        && path
            .split('/')
            .all(|c| !matches!(c, "" | "." | "..") && !c.ends_with(['.', ' ']))
}
#[derive(Default, Serialize, Deserialize)]
pub struct Content {
    /// Text nodes on this canvas, stored under the Format 1 key "texts".
    pub texts: Vec<TextNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageNode>,
    #[serde(flatten)]
    extra: Extra,
}
#[derive(Serialize, Deserialize)]
pub struct Space {
    #[serde(skip)]
    pub content: Content,
    pub id: Id,
    pub parent: Option<Id>,
    pub name: String,
    pub kind: Kind,
    #[serde(flatten)]
    extra: Extra,
}
#[derive(Serialize, Deserialize)]
pub struct Workspace {
    format: String,
    pub id: Id,
    pub name: String,
    pub assets: Vec<AssetRoot>,
    pub architecture: Architecture,
    pub spaces: Vec<Space>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_text: Option<Id>,
    #[serde(flatten)]
    extra: Extra,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpaceDrop {
    Before(Id),
    After(Id),
    Inside(Id),
    Root,
}

impl Workspace {
    pub fn new(name: String, assets: Vec<AssetRoot>, architecture: Architecture) -> Self {
        Self {
            format: "osnova/1".into(),
            id: Id::new_v4(),
            name,
            assets,
            architecture,
            spaces: vec![],
            home_text: None,
            extra: Extra::new(),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.format != "osnova/1" || self.name.trim().is_empty() {
            return Err("Unsupported or incomplete OSNOVA workspace.".into());
        }
        let mut roots = HashSet::new();
        let mut names = HashSet::new();
        for root in &self.assets {
            if root.name.trim().is_empty()
                || !roots.insert(root.id)
                || !names.insert(root.name.trim().to_lowercase())
            {
                return Err("Asset directory names and IDs must be unique and non-empty.".into());
            }
        }
        let mut text_ids: HashSet<_> = self.home_text.into_iter().collect();
        let mut seen = HashSet::new();
        for s in &self.spaces {
            for image in &s.content.images {
                if !roots.contains(&image.root) {
                    return Err("This directory is used by an Image Node.".into());
                }
                if !text_ids.insert(image.id)
                    || !image.image_style.valid()
                    || !relative_asset(&image.path)
                    || !image.position.iter().all(|v| v.is_finite())
                    || image.size.iter().any(|v| !v.is_finite() || *v < 1.)
                {
                    return Err("Invalid image reference, geometry or duplicate ID.".into());
                }
            }
            for b in &s.content.texts {
                if !text_ids.insert(b.id)
                    || !b.position.iter().all(|v| v.is_finite())
                    || b.size.iter().any(|v| !v.is_finite() || *v < 1.)
                {
                    return Err("Invalid text node geometry or duplicate ID.".into());
                }
            }
            if s.name.trim().is_empty()
                || s.parent.is_some_and(|p| !seen.contains(&p))
                || !seen.insert(s.id)
            {
                return Err(
                    "Invalid space. IDs must be unique and parents must precede children.".into(),
                );
            }
        }
        Ok(())
    }
    pub fn get(&self, id: Id) -> Option<&Space> {
        self.spaces.iter().find(|s| s.id == id)
    }
    pub fn create(&mut self, parent: Option<Id>) -> Id {
        let id = Id::new_v4();
        let names: HashSet<_> = self
            .spaces
            .iter()
            .filter(|s| s.parent == parent)
            .map(|s| s.name.as_str())
            .collect();
        let mut name = "New Space".to_owned();
        for i in 2.. {
            if !names.contains(name.as_str()) {
                break;
            }
            name = format!("New Space {i}")
        }
        self.spaces.push(Space {
            id,
            parent,
            name,
            kind: Kind::Canvas,
            content: Content::default(),
            extra: Extra::new(),
        });
        id
    }
    // The validated file order always places each parent before its children.
    pub fn branch(&self, root: Id) -> HashSet<Id> {
        let mut ids = HashSet::new();
        for space in &self.spaces {
            if space.id == root || space.parent.is_some_and(|parent| ids.contains(&parent)) {
                ids.insert(space.id);
            }
        }
        ids
    }
    pub fn move_space(&mut self, id: Id, destination: SpaceDrop) -> bool {
        let Some(source) = self.get(id) else {
            return false;
        };
        let branch = self.branch(id);
        let (parent, anchor) = match destination {
            SpaceDrop::Root => (None, None),
            SpaceDrop::Inside(target)
                if !branch.contains(&target) && self.get(target).is_some() =>
            {
                (Some(target), None)
            }
            SpaceDrop::Before(target) | SpaceDrop::After(target) if !branch.contains(&target) => {
                let Some(row) = self.get(target) else {
                    return false;
                };
                (row.parent, Some(target))
            }
            _ => return false,
        };
        // Compare sibling positions before touching the manifest. Descendants need
        // not be adjacent to their parent in a valid Format 1 workspace.
        if source.parent == parent {
            let mut siblings = self
                .spaces
                .iter()
                .filter(|s| s.parent == parent)
                .map(|s| s.id);
            let previous = siblings.by_ref().take_while(|&s| s != id).last();
            let next = siblings.next();
            if match destination {
                SpaceDrop::Before(target) => next == Some(target),
                SpaceDrop::After(target) => previous == Some(target),
                _ => next.is_none(),
            } {
                return false;
            }
        }
        let (mut moved, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.spaces)
            .into_iter()
            .partition(|s| branch.contains(&s.id));
        moved[0].parent = parent;
        let index = anchor.map_or(rest.len(), |target| {
            rest.iter().position(|s| s.id == target).unwrap()
                + usize::from(matches!(destination, SpaceDrop::After(_)))
        });
        rest.splice(index..index, moved);
        self.spaces = rest;
        true
    }
    pub fn remove_branch(&mut self, root: Id) -> HashSet<Id> {
        let ids = self.branch(root);
        self.spaces.retain(|s| !ids.contains(&s.id));
        ids
    }
    pub fn rename(&mut self, id: Id, text: &str) {
        if !text.trim().is_empty()
            && let Some(s) = self.spaces.iter_mut().find(|s| s.id == id)
        {
            s.name = text.trim().to_owned()
        }
    }
    pub fn rows(&self, closed: &HashSet<Id>) -> Vec<(&Space, usize, bool)> {
        let mut children = BTreeMap::new();
        for s in self.spaces.iter().rev() {
            children.entry(s.parent).or_insert_with(Vec::new).push(s)
        }
        let mut stack: Vec<_> = children
            .remove(&None)
            .unwrap_or_default()
            .into_iter()
            .map(|s| (s, 0))
            .collect();
        let mut rows = vec![];
        while let Some((s, d)) = stack.pop() {
            let list = children.remove(&Some(s.id));
            rows.push((s, d, list.is_some()));
            if !closed.contains(&s.id) {
                stack.extend(list.into_iter().flatten().map(|c| (c, d + 1)))
            }
        }
        rows
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Sizing {
    Auto,
    AutoHeight,
    Fixed,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct TextNode {
    pub id: Id,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub sizing: Sizing,
    #[serde(flatten)]
    extra: Extra,
}
impl TextNode {
    pub fn new(position: [f32; 2]) -> Self {
        Self {
            id: Id::new_v4(),
            position,
            size: [360., 132.],
            sizing: Sizing::AutoHeight,
            extra: Extra::new(),
        }
    }
}
