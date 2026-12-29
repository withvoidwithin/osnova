use osnova::model::{Architecture, Workspace};
use osnova::storage::Project;
use serde_json::Value;
use std::{collections::HashSet, fs};
use tempfile::tempdir;

#[test]
fn hierarchy_round_trip_and_fold() {
    for mode in [Architecture::Ecs, Architecture::Oop] {
        let dir = tempdir().unwrap();
        // Include a Cyrillic character in both paths to test Unicode handling.
        let design = dir.path().join("Game Design \u{0416}");
        let assets = dir.path().join("My Assets \u{0416}");
        fs::create_dir(&design).unwrap();
        fs::create_dir(&assets).unwrap();
        let mut p = Project::create("North \u{0416}", &design, &assets, mode).unwrap();
        let root = p.data.create(None);
        p.data.rename(root, "Combat");
        let other = p.data.create(None);
        let child = p.data.create(Some(root));
        p.data.rename(child, " Strike ");
        let leaf = p.data.create(Some(child));
        p.save().unwrap();
        let file = design.join("North \u{0416}.osnova");
        let original = fs::read(&file).unwrap();
        let reopened = Project::open(&design).unwrap();
        assert_eq!(original, fs::read(&file).unwrap());
        assert_eq!(
            reopened.paths[&reopened.data.assets[0].id],
            assets.canonicalize().unwrap()
        );
        let w = reopened.data;
        assert_eq!(w.architecture, mode);
        assert_eq!(w.id, p.data.id);
        assert_eq!(w.assets[0].name, "Game");
        assert_eq!(w.get(child).unwrap().name, "Strike");
        assert_eq!(w.get(leaf).unwrap().parent, Some(child));
        assert_eq!(
            w.rows(&HashSet::new())
                .iter()
                .map(|(s, d, _)| (s.id, *d))
                .collect::<Vec<_>>(),
            [(root, 0), (child, 1), (leaf, 2), (other, 0)]
        );
        assert_eq!(w.rows(&HashSet::from([root])).len(), 2);
        assert_eq!(fs::read_dir(assets).unwrap().count(), 0);
    }
}
#[test]
fn conflict_keeps_changes_and_copy() {
    let d = tempdir().unwrap();
    let a = tempdir().unwrap();
    let copy = tempdir().unwrap();
    let mut p = Project::create("A", d.path(), a.path(), Architecture::Ecs).unwrap();
    assert!(Project::create("B", d.path(), a.path(), Architecture::Oop).is_err());
    let mut concurrent = Project::open(d.path()).unwrap();
    let id = p.data.create(None);
    p.save().unwrap();
    let other = concurrent.data.create(None);
    assert!(concurrent.save().is_err());
    assert!(concurrent.save_copy(d.path()).is_err());
    concurrent.save_copy(copy.path()).unwrap();
    assert_eq!(Project::open(d.path()).unwrap().data.spaces[0].id, id);
    assert_eq!(Project::open(copy.path()).unwrap().data.spaces[0].id, other);
}
#[test]
fn preserve_extensions_and_fail_safely() {
    let d = tempdir().unwrap();
    let a = tempdir().unwrap();
    let mut p = Project::create("A", d.path(), a.path(), Architecture::Ecs).unwrap();
    let id = p.data.create(None);
    p.save().unwrap();
    let file = d.path().join("A.osnova");
    let mut value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    value["test"] = Value::from(9007199254740993_u64);
    value["spaces"][0]["other"] = Value::from("extra");
    fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.data.rename(id, "test");
    p.save().unwrap();
    let saved = fs::read(&file).unwrap();
    let after: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(after["test"], value["test"]);
    assert_eq!(after["spaces"][0]["other"], "extra");
    fs::remove_file(d.path().join(".osnova/write.lock")).unwrap();
    fs::create_dir(d.path().join(".osnova/write.lock")).unwrap();
    p.data.rename(id, "new");
    assert!(p.save().is_err());
    assert_eq!(fs::read(file).unwrap(), saved);
    assert_eq!(p.data.get(id).unwrap().name, "new");
}
#[test]
fn invalid_inputs_and_cycles() {
    let d = tempdir().unwrap();
    assert!(Project::create("A", d.path(), d.path(), Architecture::Oop).is_err());
    let mut w = Workspace::new("A".into(), vec![], Architecture::Ecs);
    let id = w.create(None);
    let second = w.create(None);
    assert_eq!(w.get(second).unwrap().name, "New Space 2");
    w.spaces[0].parent = Some(id);
    assert!(w.validate().is_err());
}

#[test]
fn format_one_contract() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format1");
    let mut project = Project::open(&base.join("valid/North.osnova")).unwrap();
    assert!(project.paths.is_empty());
    assert_eq!(project.data.assets.len(), 2);
    let id = project.data.spaces[0].content.texts[0].id;
    assert!(project.read_text(id).unwrap().contains("Sprint"));
    assert!(Project::open(&base.join("cycle")).is_err());
    project.data.spaces[0].content =
        serde_json::from_slice(&fs::read(base.join("bad-size.json")).unwrap()).unwrap();
    assert!(project.data.validate().is_err());
}

#[test]
fn local_mapping_and_layout_do_not_rewrite_shared_data() {
    use osnova::model::{AssetRoot, TextNode};
    let dir = tempdir().unwrap();
    let game = tempdir().unwrap();
    let audio = tempdir().unwrap();
    fs::write(dir.path().join(".gitignore"), "existing").unwrap();
    let mut p = Project::create("My Project", dir.path(), game.path(), Architecture::Oop).unwrap();
    let root = AssetRoot::new("Audio".into());
    let id = root.id;
    p.data.assets.push(root);
    let space = p.data.create(None);
    let b = TextNode::new([0., 0.]);
    p.new_text(b.id, "abc".into());
    p.data.spaces[0].content.texts.push(b);
    p.save().unwrap();
    let file = p.file.clone();
    let json = fs::read(&file).unwrap();
    let layout = dir.path().join(format!("spaces/{space}.json"));
    let bytes = fs::read(&layout).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join(".gitignore")).unwrap(),
        "existing\n/.osnova/\n"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&json).unwrap()["assets"][0]
            .as_object()
            .unwrap()
            .len(),
        2
    );
    let local = dir.path().join(".osnova/local.json");
    fs::remove_file(&local).unwrap();
    let mut p = Project::open(&file).unwrap();
    assert!(p.paths.is_empty());
    p.paths.insert(id, audio.path().canonicalize().unwrap());
    p.save().unwrap();
    assert_eq!(fs::read(&file).unwrap(), json);
    assert_eq!(fs::read(&layout).unwrap(), bytes);
    let mut p = Project::open(&file).unwrap();
    assert_eq!(p.paths[&id], audio.path().canonicalize().unwrap());
    p.data.spaces[0].content.texts[0].position[0] = 42.;
    p.save().unwrap();
    assert_ne!(fs::read(&layout).unwrap(), bytes);
    assert_eq!(fs::read(&file).unwrap(), json);
    let mut other = Project::open(&file).unwrap();
    p.data.spaces[0].content.texts[0].position[0] = 65.;
    p.save().unwrap();
    other.data.spaces[0].content.texts[0].position[0] = 12.;
    assert!(other.save().is_err());
    assert_eq!(
        Project::open(&file).unwrap().data.spaces[0].content.texts[0].position[0],
        65.
    );
}

#[test]
fn move_interleaved_branch_and_reopen() {
    use osnova::model::SpaceDrop::*;
    let dir = tempdir().unwrap();
    let assets = tempdir().unwrap();
    let mut p = Project::create("North", dir.path(), assets.path(), Architecture::Ecs).unwrap();
    let w = &mut p.data;
    let a = w.create(None);
    let b = w.create(None);
    let c = w.create(Some(a));
    let d = w.create(Some(b));
    let e = w.create(Some(c));
    let original = serde_json::to_value(&*w).unwrap();
    for invalid in [Inside(c), Before(e), After(a), Inside(e), Before(b)] {
        assert!(!w.move_space(a, invalid));
    }
    assert_eq!(serde_json::to_value(&*w).unwrap(), original);
    assert!(w.move_space(a, Inside(b)));
    assert!(w.move_space(a, Before(d)));
    assert_eq!(w.get(a).unwrap().parent, Some(b));
    assert!(w.move_space(a, After(d)));
    assert!(w.move_space(c, Root));
    assert!(w.move_space(c, Before(b)));
    w.validate().unwrap();
    p.save().unwrap();
    let w = Project::open(dir.path()).unwrap().data;
    assert_eq!(
        w.rows(&HashSet::new())
            .into_iter()
            .map(|(s, depth, _)| (s.id, depth))
            .collect::<Vec<_>>(),
        [(c, 0), (e, 1), (b, 0), (d, 1), (a, 1)]
    );
}
