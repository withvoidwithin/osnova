use osnova::{
    model::{Architecture, Sizing, TextNode},
    storage::Project,
};
use std::fs;
use tempfile::tempdir;
#[test]
fn separate_documents_conflict_and_copy() {
    let d = tempdir().unwrap();
    let a = tempdir().unwrap();
    let out = tempdir().unwrap();
    let mut project = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
    project.data.create(None);
    project.save().unwrap();
    let mut p = Project::open(d.path()).unwrap();
    let mut node = TextNode::new([-20., 30.]);
    node.sizing = Sizing::Fixed;
    let first = node.id;
    let other = TextNode::new([50., 60.]);
    let second = other.id;
    let content = "# Action\n\n**Damage** — 20";
    p.data.spaces[0].content.texts.extend([node, other]);
    let home = uuid::Uuid::new_v4();
    p.data.home_text = Some(home);
    p.new_text(home, "# Home".into());
    p.new_text(first, content.into());
    p.new_text(second, content.into());
    p.save().unwrap();
    let mut p = Project::open(d.path()).unwrap();
    assert_eq!(p.data.spaces[0].content.texts[0].sizing, Sizing::Fixed);
    assert_eq!(p.read_text(first).unwrap(), content);
    let path = d.path().join(format!("content/markdown/{first}.md"));
    let index = d.path().join("Test.osnova");
    let original = fs::read(&index).unwrap();
    *p.read_text(first).unwrap() = "replacement".into();
    p.save().unwrap();
    assert_eq!(fs::read(&index).unwrap(), original);
    assert_eq!(fs::read_to_string(&path).unwrap(), "replacement");
    fs::write(&path, "external").unwrap();
    *p.read_text(first).unwrap() = "unsaved".into();
    assert!(p.save().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "external");
    p.save_copy(out.path()).unwrap();
    let mut copied = Project::open(out.path()).unwrap();
    assert_eq!(copied.data.home_text, Some(home));
    assert_eq!(copied.read_text(home).unwrap(), "# Home");
    assert_eq!(copied.read_text(first).unwrap(), "unsaved");
    assert_eq!(copied.read_text(second).unwrap(), content);
    copied.data.spaces[0].content.texts.remove(0);
    copied.save().unwrap();
    let mut reopened = Project::open(out.path()).unwrap();
    assert_eq!(reopened.data.spaces[0].content.texts.len(), 1);
    assert_eq!(reopened.read_text(second).unwrap(), content);
}
