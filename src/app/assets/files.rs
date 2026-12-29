use super::*;
use crate::model::relative_asset;
use std::fs;
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub root: SpaceId,
    pub name: String,
    pub base: PathBuf,
    pub rel: PathBuf,
    pub bytes: u64,
    pub kind: Option<usize>,
    pub modified: Option<std::time::SystemTime>,
}
impl Entry {
    pub fn path(&self) -> PathBuf {
        self.base.join(&self.rel)
    }
    pub fn label(&self) -> String {
        if self.rel.as_os_str().is_empty() {
            self.name.clone()
        } else {
            format!("{} / {}", self.name, self.rel.display())
        }
    }
    pub fn file(&self) -> String {
        self.rel
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub fn reference(&self) -> String {
        self.rel.to_string_lossy().replace('\\', "/")
    }
}
#[derive(Default)]
pub(super) struct Index {
    pub dirs: Vec<Entry>,
    pub files: Vec<Entry>,
    pub errors: Vec<String>,
}
fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
pub(super) fn roots(p: &Project) -> Vec<Entry> {
    p.data
        .assets
        .iter()
        .filter_map(|a| {
            Some(Entry {
                root: a.id,
                name: a.name.clone(),
                base: p.paths.get(&a.id)?.clone(),
                rel: PathBuf::new(),
                kind: None,
                bytes: 0,
                modified: None,
            })
        })
        .collect()
}
pub(super) fn scan(mut stack: Vec<Entry>, design: &Path) -> Index {
    let mut out = Index::default();
    while let Some(mut dir) = stack.pop() {
        let path = dir.path();
        if path.starts_with(design) || path.file_name().is_some_and(|x| x == ".git") {
            continue;
        }
        let Ok(entries) = fs::read_dir(&path) else {
            out.errors.push(dir.label());
            continue;
        };
        // On NTFS, the parent directory listing can lag behind the directory's own timestamp.
        if !dir.rel.as_os_str().is_empty() {
            dir.modified = path
                .symlink_metadata()
                .and_then(|m| m.modified())
                .ok()
                .or(dir.modified);
        }
        for item in entries.flatten() {
            let Ok(info) = item.metadata() else { continue };
            if link(&info) {
                continue;
            }
            let mut entry = dir.clone();
            entry.rel.push(item.file_name());
            if entry.rel.to_str().is_none() || !relative_asset(&entry.reference()) {
                continue;
            }
            entry.modified = info.modified().ok();
            entry.bytes = info.len();
            if info.is_dir() {
                stack.push(entry)
            } else if info.is_file()
                && let Some(i) = crate::media::format(&entry.rel)
            {
                entry.kind = Some(i);
                out.files.push(entry)
            }
        }
        out.dirs.push(dir);
    }
    out.dirs
        .sort_by(|a, b| (&a.name, &a.rel).cmp(&(&b.name, &b.rel)));
    out.files.sort_by_cached_key(|f| f.file().to_lowercase());
    out
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    New,
    Rename,
    Move,
    Delete,
}
pub(super) struct Task {
    pub action: Action,
    pub source: Entry,
    pub dest: usize,
    pub name: String,
}
fn checked(p: &Project, e: &Entry) -> Result<PathBuf, String> {
    let path = e.path();
    if p.paths.get(&e.root) != Some(&e.base)
        || path.starts_with(&p.dir)
        || path.canonicalize().ok().as_ref() != Some(&path)
    {
        return Err("Directory changed. Refresh first.".into());
    }
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if link(&meta)
        || meta.is_file() != e.kind.is_some()
        || e.modified.is_some() && meta.modified().ok() != e.modified
    {
        return Err("Item changed. Refresh first.".into());
    }
    Ok(path)
}
impl Task {
    pub fn run(&self, p: &Project, idx: &Index) -> Result<(), String> {
        let source = checked(p, &self.source)?;
        if self.action != Action::New {
            if self.source.rel.as_os_str().is_empty()
                || p.dir.starts_with(&source)
                || p.paths.values().any(|r| r.starts_with(&source))
            {
                return Err("Cannot modify a workspace or directory root.".into());
            }
            for node in p.data.spaces.iter().flat_map(|s| &s.content.images) {
                if let Some(base) = p.paths.get(&node.root) {
                    let file = base.join(&node.path);
                    if file.starts_with(&source)
                        || file.canonicalize().is_ok_and(|f| f.starts_with(&source))
                    {
                        return Err("Used by an Image Node. Remove the reference first.".into());
                    }
                }
            }
        }
        if self.action == Action::Delete {
            return trash::delete(source).map_err(|e| e.to_string());
        }
        if matches!(self.action, Action::New | Action::Rename) {
            let name = self.name.trim();
            if !relative_asset(name) || name.contains('/') || name.eq_ignore_ascii_case(".git") {
                return Err("Choose a valid name.".into());
            }
            if self.action == Action::New {
                return fs::create_dir(checked(p, &idx.dirs[self.dest])?.join(name))
                    .map_err(|e| e.to_string());
            }
            let dest = source.with_file_name(name);
            if dest == source {
                return Ok(());
            }
            if self.source.kind.is_some() && crate::media::format(&dest) != self.source.kind {
                return Err("Keep the original file extension.".into());
            }
            if dest.symlink_metadata().is_ok() || dest.try_exists().map_err(|e| e.to_string())? {
                return Err("Name already in use.".into());
            }
            return fs::rename(source, dest).map_err(|e| e.to_string());
        }
        let dir = checked(p, &idx.dirs[self.dest])?;
        let dest = dir.join(self.source.file());
        if dest.starts_with(&source)
            || dest.try_exists().map_err(|e| e.to_string())?
            || dest.symlink_metadata().is_ok()
        {
            return Err("Choose a different destination without a name conflict.".into());
        }
        fs::rename(source, dest).map_err(|e| e.to_string())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes_and_references() {
        let d = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let mut p =
            Project::create("Test", d.path(), a.path(), crate::model::Architecture::Ecs).unwrap();
        let file = a.path().join("a.png");
        fs::write(&file, b"test").unwrap();
        let scan_now = |p: &Project| scan(roots(p), &p.dir);
        let idx = scan_now(&p);
        let mut t = Task {
            action: Action::New,
            source: idx.dirs[0].clone(),
            dest: 0,
            name: "../outside".into(),
        };
        assert!(t.run(&p, &idx).is_err());
        t.name = "Art".into();
        t.run(&p, &idx).unwrap();
        let idx = scan_now(&p);
        t.action = Action::Move;
        t.source = idx.files[0].clone();
        t.dest = 1;
        t.run(&p, &idx).unwrap();
        let idx = scan_now(&p);
        t.source = idx.files[0].clone();
        t.dest = 0;
        p.data.create(None);
        p.data.spaces[0]
            .content
            .images
            .push(crate::model::ImageNode::new(
                t.source.root,
                t.source.reference(),
                [0.; 2],
                [10.; 2],
            ));
        p.save().unwrap();
        let p = Project::open(d.path()).unwrap();
        assert_eq!(p.data.spaces[0].content.images[0].path, "Art/a.png");
        assert!(t.run(&p, &idx).unwrap_err().contains("Image Node"));
        assert!(t.source.path().exists());
        t.action = Action::Rename;
        t.name = "other.png".into();
        assert!(t.run(&p, &idx).unwrap_err().contains("Image Node"));
        t.source = idx.dirs[1].clone();
        t.name = "Other".into();
        assert!(t.run(&p, &idx).unwrap_err().contains("Image Node"));
    }
}
