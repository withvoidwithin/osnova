use crate::model::{Architecture, AssetRoot, Id, Workspace};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const MARKDOWN: &str = "content/markdown";
const LOCAL: &str = ".osnova/local.json";
type Paths = BTreeMap<Id, PathBuf>;

fn manifest(dir: &Path) -> Result<Option<PathBuf>, String> {
    let mut found = None;
    for entry in fs::read_dir(dir).map_err(err)? {
        let path = entry.map_err(err)?.path();
        if path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("osnova"))
            && path.is_file()
            && found.replace(path).is_some()
        {
            return Err("Multiple workspace files in one folder.".into());
        }
    }
    Ok(found)
}
fn safe(path: &Path) -> Result<(), String> {
    if fs::canonicalize(path).map_err(err)? != path {
        return Err(format!("Invalid workspace path: {}", path.display()));
    }
    Ok(())
}
fn ensure(dir: &Path, relative: &str) -> Result<(), String> {
    let mut path = dir.to_owned();
    for part in Path::new(relative) {
        path.push(part);
        if !path.try_exists().map_err(err)? {
            fs::create_dir(&path).map_err(err)?;
        }
        safe(&path)?;
    }
    Ok(())
}
fn ignore_local_files(dir: &Path) -> Result<(), String> {
    let path = dir.join(".gitignore");
    let old = if path.try_exists().map_err(err)? {
        safe(&path)?;
        Some(fs::read(&path).map_err(err)?)
    } else {
        None
    };
    let mut bytes = old.clone().unwrap_or_default();
    if bytes
        .split(|&v| v == b'\n')
        .any(|line| line == b"/.osnova/" || line == b"/.osnova/\r")
    {
        return Ok(());
    }
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(b"/.osnova/\n");
    write_checked(&path, &bytes, old.as_deref())
}
#[derive(Default)]
struct Revisions(BTreeMap<PathBuf, (Vec<u8>, Vec<u8>)>);
impl Revisions {
    fn read<T: serde::de::DeserializeOwned + serde::Serialize>(
        &mut self,
        path: PathBuf,
    ) -> Result<T, String> {
        safe(&path)?;
        let raw = fs::read(&path).map_err(err)?;
        let value: T = serde_json::from_slice(&raw).map_err(err)?;
        self.0
            .insert(path, (raw, serde_json::to_vec_pretty(&value).map_err(err)?));
        Ok(value)
    }
    fn write(&mut self, path: PathBuf, value: &impl serde::Serialize) -> Result<(), String> {
        self.write_bytes(path, serde_json::to_vec_pretty(value).map_err(err)?)
    }
    fn write_bytes(&mut self, path: PathBuf, bytes: Vec<u8>) -> Result<(), String> {
        let old = self.0.get(&path);
        if old.is_some_and(|(_, original)| *original == bytes) {
            return Ok(());
        }
        if old.is_some() {
            safe(&path)?;
        }
        write_checked(&path, &bytes, old.map(|(raw, _)| raw.as_slice()))?;
        self.0.insert(path, (bytes.clone(), bytes));
        Ok(())
    }
}
#[derive(Default)]
pub struct Document {
    pub text: String,
    revision: Option<String>,
}
pub struct Project {
    pub(crate) documents: HashMap<Id, Document>,
    pub data: Workspace,
    pub dir: PathBuf,
    pub file: PathBuf,
    pub paths: Paths,
    revisions: Revisions,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn folder(path: &Path) -> Result<PathBuf, String> {
    if !path.is_dir() {
        return Err(format!("Select an existing folder: {}", path.display()));
    }
    fs::canonicalize(path).map_err(err)
}
impl Project {
    #[cfg(test)]
    pub(crate) fn in_memory() -> Self {
        Self {
            data: Workspace::new("Test".into(), vec![], Architecture::Ecs),
            documents: HashMap::new(),
            dir: PathBuf::new(),
            file: PathBuf::new(),
            paths: Paths::new(),
            revisions: Revisions::default(),
        }
    }

    pub fn create(
        name: &str,
        design: &Path,
        assets: &Path,
        architecture: Architecture,
    ) -> Result<Self, String> {
        if name.trim().is_empty() {
            return Err("Enter a workspace name.".into());
        }
        let dir = folder(design)?;
        let assets = folder(assets)?;
        if dir == assets {
            return Err("Choose separate design and assets folders.".into());
        }

        let name = name.trim();
        if name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
            || name.ends_with('.')
            || name.chars().any(char::is_control)
        {
            return Err("Choose a valid workspace filename.".into());
        }
        let root = AssetRoot::new("Game".into());
        let paths = Paths::from([(root.id, assets)]);
        let mut p = Self {
            file: dir.join(format!("{name}.osnova")),
            data: Workspace::new(name.into(), vec![root], architecture),
            dir,
            paths,
            revisions: Revisions::default(),
            documents: HashMap::new(),
        };
        p.save()?;
        Ok(p)
    }
    pub fn open(input: &Path) -> Result<Self, String> {
        let input = fs::canonicalize(input).map_err(err)?;
        let dir = if input.is_dir() {
            input.clone()
        } else {
            input.parent().ok_or("Missing workspace folder")?.to_owned()
        };
        let file = manifest(&dir)?.ok_or("Select a folder containing a .osnova file.")?;
        if input != dir && input != file {
            return Err("Select a .osnova file.".into());
        }
        let mut revisions = Revisions::default();
        let mut data: Workspace = revisions.read(file.clone())?;
        data.validate()?;
        for space in &mut data.spaces {
            space.content = revisions.read(dir.join(format!("spaces/{}.json", space.id)))?;
        }
        data.validate()?;
        let local = dir.join(LOCAL);
        let paths = if local.try_exists().map_err(err)? {
            revisions.read(local)?
        } else {
            Paths::new()
        };
        Ok(Self {
            data,
            file,
            dir,
            paths,
            revisions,
            documents: HashMap::new(),
        })
    }
    pub fn read_text(&mut self, id: Id) -> Result<&mut String, String> {
        use std::collections::hash_map::Entry;
        let doc = match self.documents.entry(id) {
            Entry::Occupied(o) => o.into_mut(),
            Entry::Vacant(v) => {
                let path = self.dir.join(MARKDOWN).join(format!("{id}.md"));
                if fs::canonicalize(&path).map_err(err)? != path {
                    return Err("Invalid Markdown file path.".into());
                }
                let text =
                    fs::read_to_string(path).map_err(|e| format!("Cannot read {id}.md: {e}"))?;
                v.insert(Document {
                    text: text.clone(),
                    revision: Some(text),
                })
            }
        };
        Ok(&mut doc.text)
    }
    pub fn new_text(&mut self, id: Id, text: String) {
        self.documents.insert(
            id,
            Document {
                text,
                revision: None,
            },
        );
    }
    fn text_ids(&self) -> Vec<Id> {
        self.data
            .spaces
            .iter()
            .flat_map(|s| s.content.texts.iter().map(|b| b.id))
            .chain(self.data.home_text)
            .collect()
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.data.validate()?;

        let fresh = !self.revisions.0.contains_key(&self.file);
        if fresh
            && (manifest(&self.dir)?.is_some()
                || self.dir.join("osnova.json").try_exists().map_err(err)?)
        {
            return Err("Workspace already exists. Choose a separate folder.".into());
        }
        ensure(&self.dir, ".osnova")?;
        let _guard = {
            let handle = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(self.dir.join(".osnova/write.lock"))
                .map_err(err)?;
            fs2::FileExt::try_lock_exclusive(&handle)
                .map_err(|_| "Workspace busy. Retry saving.".to_string())?;
            handle
        };

        if let Some((old, _)) = self.revisions.0.get(&self.file) {
            if fs::read(&self.file).map_err(err)? != *old {
                return Err("File changed on disk. Save a copy in another folder.".into());
            }
        } else {
            if manifest(&self.dir)?.is_some() {
                return Err("Workspace already exists.".into());
            }
        }
        if fresh
            || (!self.paths.is_empty() && !self.revisions.0.contains_key(&self.dir.join(LOCAL)))
        {
            ignore_local_files(&self.dir)?;
        }
        ensure(&self.dir, "spaces")?;
        ensure(&self.dir, MARKDOWN)?;
        if fresh || !self.paths.is_empty() || self.revisions.0.contains_key(&self.dir.join(LOCAL)) {
            self.revisions.write(self.dir.join(LOCAL), &self.paths)?;
        }
        let folder = self.dir.join(MARKDOWN);
        for id in self.text_ids() {
            let dest = folder.join(format!("{id}.md"));
            let Some(doc) = self.documents.get_mut(&id) else {
                if fresh && !dest.is_file() {
                    return Err(format!("Missing {id}.md"));
                }
                continue;
            };
            let old = doc.revision.as_deref();
            if old == Some(&doc.text) {
                continue;
            }
            if old.is_some() && fs::canonicalize(&dest).map_err(err)? != dest {
                return Err("Invalid Markdown file path.".into());
            }
            write_checked(&dest, doc.text.as_bytes(), old.map(str::as_bytes))?;
            doc.revision = Some(doc.text.clone());
        }

        // A move changes two spaces. Check both revisions before removing any source IDs.
        let mut pending = Vec::new();
        for space in &self.data.spaces {
            let path = self.dir.join(format!("spaces/{}.json", space.id));
            let bytes = serde_json::to_vec_pretty(&space.content).map_err(err)?;
            if let Some((old, original)) = self.revisions.0.get(&path) {
                if *original == bytes {
                    continue;
                }
                safe(&path)?;
                if fs::read(&path).map_err(err)? != *old {
                    return Err(format!(
                        "{}.json changed on disk. Save a copy in another folder.",
                        space.id
                    ));
                }
            } else if path.try_exists().map_err(err)? {
                return Err(format!("{}.json already exists.", space.id));
            }
            pending.push((path, bytes));
        }
        for (path, bytes) in pending {
            self.revisions.write_bytes(path, bytes)?;
        }
        self.revisions.write(self.file.clone(), &self.data)?;
        Ok(())
    }
    pub fn save_copy(&mut self, dir: &Path) -> Result<(), String> {
        let dir = folder(dir)?;
        if self.paths.values().any(|path| *path == dir) {
            return Err("Choose a separate design folder.".into());
        }
        let mut copy = HashMap::new();
        for id in self.text_ids() {
            copy.insert(
                id,
                Document {
                    text: self.read_text(id)?.clone(),
                    revision: None,
                },
            );
        }
        let docs = std::mem::replace(&mut self.documents, copy);
        let old = std::mem::replace(&mut self.dir, dir);
        let rev = std::mem::take(&mut self.revisions);
        let file = self.file.clone();
        self.file = self.dir.join(file.file_name().unwrap());
        if let Err(e) = self.save() {
            self.documents = docs;
            self.dir = old;
            self.revisions = rev;
            self.file = file;
            return Err(e);
        }
        Ok(())
    }
}

fn write_checked(file: &Path, bytes: &[u8], revision: Option<&[u8]>) -> Result<(), String> {
    let mut temp = tempfile::NamedTempFile::new_in(file.parent().unwrap()).map_err(err)?;
    temp.write_all(bytes).map_err(err)?;
    temp.as_file().sync_all().map_err(err)?;
    if let Some(old) = revision {
        if fs::read(file).map_err(err)? != old {
            return Err(format!(
                "{} changed on disk. Save a copy in another folder.",
                file.file_name().unwrap().to_string_lossy()
            ));
        }
        temp.persist(file).map_err(err)?;
    } else {
        temp.persist_noclobber(file).map_err(err)?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn home_markdown_roundtrip_and_external_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Project::in_memory();
    p.dir = dir.path().canonicalize().unwrap();
    let id = Id::new_v4();
    assert!(p.text_ids().is_empty());
    assert!(
        serde_json::to_value(&p.data)
            .unwrap()
            .get("home_text")
            .is_none()
    );
    p.data.home_text = Some(id);
    p.data = serde_json::from_slice(&serde_json::to_vec(&p.data).unwrap()).unwrap();
    assert_eq!(p.text_ids(), vec![id]);
    let folder = p.dir.join(MARKDOWN);
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{id}.md"));
    let md = "# Home\n---\nText";
    write_checked(&file, md.as_bytes(), None).unwrap();
    assert_eq!(p.read_text(id).unwrap(), md);
    fs::write(&file, "external").unwrap();
    assert!(write_checked(&file, b"local", Some(md.as_bytes())).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "external");
}
