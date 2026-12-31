mod files;
use super::*;
use crate::media::Media;
use files::{Action, Entry, Index, Task};
use std::{path::PathBuf, sync::mpsc};
type Folder = (Option<SpaceId>, PathBuf);

fn folder_ancestor(key: &Folder, selected: &Folder) -> bool {
    key.0 == selected.0
        && !(key.0.is_none() && key.1.as_os_str().is_empty())
        && key.1 != selected.1
        && selected.1.starts_with(&key.1)
}

const TYPES: [&str; 4] = ["PNG", "JPG", "WebP", "SVG"];
struct Rename {
    entry: Entry,
    name: String,
    focus: bool,
    finish: bool,
    drawn: bool,
}
impl Rename {
    fn new(entry: Entry) -> Self {
        let name = if entry.kind.is_some() {
            entry
                .rel
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            entry.file()
        };
        Self {
            entry,
            name,
            focus: true,
            finish: false,
            drawn: false,
        }
    }
    fn field(&mut self, ui: &mut Ui, r: Rect) {
        let response = input(
            ui,
            r,
            ui.id()
                .with(("rename_asset", self.entry.root, &self.entry.rel)),
            &mut self.name,
            "Name",
            std::mem::take(&mut self.focus),
        );
        self.finish = response.lost_focus();
        self.drawn = true;
    }
}
#[derive(Default)]
pub(super) struct Browser {
    index: Index,
    loading: Option<mpsc::Receiver<Index>>,
    pub merged: bool,
    folder: Folder,
    folded: HashSet<Folder>,
    rows: Vec<(Folder, Vec<usize>, bool)>,
    rebuild: bool,
    can_insert: bool,
    sizes: std::collections::HashMap<usize, Vec2>,
    keyboard: bool,
    query: String,
    excluded: [bool; 4],
    visible: Vec<usize>,
    scroll_to_selection: bool,
    selected: Option<usize>,
    list: bool,
    size: f32,
    hide_tree: bool,
    tree_width: Option<f32>,
    light: bool,
    task: Option<Task>,
    rename: Option<Rename>,
    reselect: Option<(SpaceId, PathBuf)>,
    error: String,
    solid: bool,
    pub insert: Option<crate::model::ImageNode>,
}
pub(super) fn preference(id: SpaceId) -> Option<PathBuf> {
    profile_path(&format!("asset-browser/{id}.json"))
}
impl Browser {
    pub fn reveal_image(&mut self, root: SpaceId, path: &str) -> bool {
        let Some((i, e)) = self
            .index
            .files
            .iter()
            .enumerate()
            .find(|(_, e)| e.root == root && e.rel == std::path::Path::new(path))
        else {
            return false;
        };
        let key = (!self.merged).then_some(root);
        self.folder = (key, e.rel.parent().map(PathBuf::from).unwrap_or_default());
        self.folded
            .retain(|(id, p)| *id != key || !e.rel.starts_with(p));
        self.rebuild = true;
        self.query.clear();
        self.excluded[e.kind.unwrap()] = false;
        self.selected = Some(i);
        self.filter();
        self.scroll_to_selection = true;
        true
    }
    pub fn chosen(&self) -> Option<crate::model::ImageNode> {
        let f = self.index.files.get(self.selected?)?;
        Some(f.node(self.sizes.get(&self.selected?).copied()))
    }
    pub fn load(&mut self, p: &Project) {
        self.merged = preference(p.data.id)
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        self.refresh(p)
    }
    pub fn refresh(&mut self, p: &Project) {
        let roots = files::roots(p);
        let design = p.dir.clone();
        self.folded.clear();
        self.sizes.clear();
        self.rows.clear();
        self.rebuild = true;
        self.index = Index::default();
        self.folder = Folder::default();
        self.selected = None;
        self.visible.clear();
        self.task = None;
        self.rename = None;
        self.reselect = None;
        self.insert = None;
        self.light = false;
        self.error.clear();
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(files::scan(roots, &design));
        });
    }
    fn filter(&mut self) {
        let q = self.query.to_lowercase();
        self.visible = self
            .index
            .files
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                self.folder.0.is_none_or(|id| e.root == id)
                    && e.rel.starts_with(&self.folder.1)
                    && !self.excluded[e.kind.unwrap()]
                    && (q.is_empty() || e.file().to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
        if !self.selected.is_some_and(|s| self.visible.contains(&s)) {
            self.selected = self.visible.first().copied()
        }
    }
    fn step(&mut self, n: isize) {
        if let Some(i) = self.visible.iter().position(|&i| Some(i) == self.selected) {
            self.selected = Some(
                self.visible[(i as isize + n).rem_euclid(self.visible.len() as isize) as usize],
            )
        }
    }
    pub fn focus(&mut self, ui: &Ui, active: bool) {
        if ui.input(|i| i.pointer.any_pressed()) {
            self.keyboard = active
        }
    }
    pub fn busy(&self) -> bool {
        self.light || self.task.is_some() || self.rename.is_some()
    }
    fn start(&mut self, action: Action, source: Entry, dest: usize) {
        self.task = Some(Task {
            action,
            source,
            dest,
            name: String::new(),
        });
        self.error.clear()
    }
    fn create_folder(&mut self, p: &Project, mut t: Task) -> Result<(), String> {
        let parent = &self.index.dirs[t.dest];
        let mut entry = parent.clone();
        for n in 1.. {
            t.name = if n == 1 {
                "New folder".into()
            } else {
                format!("New folder ({n})")
            };
            let rel = parent.rel.join(&t.name);
            if !parent
                .base
                .join(&rel)
                .try_exists()
                .map_err(|e| e.to_string())?
                && !(self.merged && self.index.dirs.iter().any(|e| e.rel == rel))
            {
                entry.rel = rel;
                break;
            }
        }
        t.run(p, &self.index)?;
        let key = (!self.merged).then_some(entry.root);
        self.folded
            .retain(|(id, path)| *id != key || !entry.rel.starts_with(path));
        self.index.dirs[t.dest].modified = parent.path().metadata().and_then(|m| m.modified()).ok();
        entry.modified = entry.path().metadata().and_then(|m| m.modified()).ok();
        self.index.dirs.push(entry.clone());
        self.folder = (key, entry.rel.clone());
        self.hide_tree = false;
        self.rebuild = true;
        self.filter();
        self.rename = Some(Rename::new(entry));
        Ok(())
    }
    fn rename_entry(&mut self, p: &Project, edit: &Rename) -> Result<(), String> {
        let e = &edit.entry;
        let mut name = edit.name.trim().to_owned();
        if name.is_empty() {
            return Err("Enter a name.".into());
        }
        if e.kind.is_some()
            && let Some(ext) = e.rel.extension()
        {
            name.push('.');
            name.push_str(&ext.to_string_lossy());
        }
        if name == e.file() {
            return Ok(());
        }
        let rel = e.rel.with_file_name(&name);
        Task {
            action: Action::Rename,
            source: e.clone(),
            dest: 0,
            name,
        }
        .run(p, &self.index)?;
        let folder = if e.kind.is_none() {
            ((!self.merged).then_some(e.root), rel.clone())
        } else {
            self.folder.clone()
        };
        let folded = std::mem::take(&mut self.folded);
        self.refresh(p);
        self.folded = folded;
        self.folder = folder;
        if e.kind.is_some() {
            self.reselect = Some((e.root, rel));
        }
        Ok(())
    }
    fn rebuild_tree(&mut self) {
        self.rows.clear();
        self.rebuild = false;
        let mut parents = HashSet::new();
        let mut groups = std::collections::BTreeMap::<Folder, Vec<usize>>::new();
        for (i, e) in self.index.dirs.iter().enumerate() {
            let key = ((!self.merged).then_some(e.root), e.rel.clone());
            if self.merged && e.rel.as_os_str().is_empty() {
                continue;
            }
            if let Some(parent) = key.1.parent() {
                parents.insert((key.0, parent.to_owned()));
            }
            if e.rel
                .ancestors()
                .skip(1)
                .any(|p| self.folded.contains(&(key.0, p.to_owned())))
            {
                continue;
            }
            groups.entry(key).or_default().push(i);
        }
        self.rows = groups
            .into_iter()
            .map(|(key, sources)| {
                let parent = parents.contains(&key);
                (key, sources, parent)
            })
            .collect();
    }
    fn folders(&mut self, ui: &mut Ui) {
        if self.rebuild {
            self.rebuild_tree()
        }
        let mut next = None;
        let viewport = ui.max_rect();
        ui.spacing_mut().item_spacing.y = 0.;
        let mut scroll = ScrollArea::both().id_salt("folders");
        if let Some(edit) = &self.rename
            && edit.focus
            && edit.entry.kind.is_none()
            && let Some(i) = self.rows.iter().position(|(key, _, _)| {
                key.1 == edit.entry.rel && key.0.is_none_or(|id| id == edit.entry.root)
            })
        {
            scroll = scroll.scroll_offset(vec2(
                0.,
                ((i + 1) as f32 * ROW_HEIGHT - viewport.height() * 0.4).max(0.),
            ));
        }
        scroll.show_rows(ui, ROW_HEIGHT, self.rows.len() + 1, |ui, range| {
            for i in range {
                let (key, sources, parent) = if i == 0 {
                    (Folder::default(), Vec::new(), false)
                } else {
                    self.rows[i - 1].clone()
                };
                let first = sources.first().map(|&index| &self.index.dirs[index]);
                let name = match first {
                    None => "All Assets".to_owned(),
                    Some(dir) if key.1.as_os_str().is_empty() => dir.name.clone(),
                    Some(dir) => dir.file(),
                };
                let active = self.folder == key;
                let depth = key
                    .1
                    .components()
                    .count()
                    .saturating_sub(self.merged as usize);
                let indent = tree_indent(depth, viewport.width().max(134.));
                let offset = if i == 0 { 28. } else { indent + 41. };
                let label = ui.painter().layout_no_wrap(name, font(12.), WHITE);
                let width = viewport.width().max(offset + label.size().x + 16.);
                let (_, content) = ui.allocate_space(vec2(width, ROW_HEIGHT));
                // Scroll the content horizontally while keeping the highlight inside the tree.
                let r = rect(
                    pos2(viewport.left(), content.top()),
                    viewport.width() - 3.,
                    ROW_HEIGHT,
                );
                let row = hit(ui, r, ("asset_folder", &key));
                let arrow = rect(content.min + vec2(indent, 0.), 20., ROW_HEIGHT);
                let toggle = parent
                    && row.contains_pointer()
                    && ui.input(|s| s.pointer.hover_pos().is_some_and(|p| arrow.contains(p)));
                let hot = row.hovered();
                let p = ui.painter();
                let (glyph_color, label_color) = tree_row(
                    p,
                    r,
                    active,
                    hot,
                    folder_ancestor(&key, &self.folder),
                    (depth > 0).then_some(content.left() + indent - 2.),
                );
                let closed = self.folded.contains(&key);
                if parent {
                    icon(
                        p,
                        if closed { "chev" } else { "down" },
                        arrow.center(),
                        14.,
                        if toggle { WHITE } else { DIM },
                    );
                }
                let inner = p.with_clip_rect(Rect::from_min_max(
                    r.min,
                    r.max - vec2(if active { 12. } else { 3. }, 0.),
                ));
                let at = content.left_center() + vec2(offset, 0.);
                icon(
                    &inner,
                    if i == 0 { "layers" } else { "folder" },
                    at - vec2(14., 0.),
                    15.,
                    glyph_color,
                );
                let editable = !key.1.as_os_str().is_empty() && sources.len() == 1;
                let ctrl = editable && hot && !toggle && ui.input(|i| i.modifiers.ctrl);
                if ctrl {
                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                }
                if ctrl && row.clicked() {
                    self.rename = first.cloned().map(Rename::new);
                    self.error.clear();
                }
                if let Some(edit) = self.rename.as_mut().filter(|edit| {
                    edit.entry.kind.is_none()
                        && edit.entry.rel == key.1
                        && key.0.is_none_or(|id| id == edit.entry.root)
                }) {
                    let left = at.x.min(r.right() - 84.).max(r.left());
                    edit.field(ui, rect(pos2(left, r.top()), r.right() - left, ROW_HEIGHT));
                    continue;
                }
                let bounds =
                    Rect::from_min_max(pos2(at.x, r.top()), pos2(r.right() - 13., r.bottom()));
                if bounds.is_positive() {
                    if ctrl {
                        inner.rect_filled(bounds, 5, edit_highlight());
                    }
                    if label.size().x > bounds.width() {
                        tree_label(&inner, bounds, label.text(), 12., label_color);
                    } else {
                        inner.galley_with_override_text_color(
                            at - vec2(0., label.size().y * 0.5),
                            label,
                            label_color,
                        );
                    }
                }
                if row.clicked() {
                    if row.hovered()
                        && !toggle
                        && sources.len() > 1
                        && ui.input(|i| i.modifiers.ctrl)
                    {
                        self.error = "Multiple sources. Right-click to choose one.".into();
                    } else if toggle {
                        self.rebuild = true;
                        if closed {
                            self.folded.remove(&key);
                        } else {
                            self.folded.insert(key.clone());
                        }
                    } else {
                        next = Some(key);
                    }
                }
                let Some(first) = first else {
                    continue;
                };
                let row = row.on_hover_text(first.label());
                row.context_menu(|ui| {
                    context_style(ui);
                    for i in sources {
                        let e = self.index.dirs[i].clone();
                        ui.label(RichText::new(&e.name).color(DIM));
                        if !e.rel.as_os_str().is_empty()
                            && context_item(ui, "rename", "Rename", "", true).clicked()
                        {
                            self.rename = Some(Rename::new(e.clone()));
                            ui.close_menu();
                        }
                        for (a, glyph, label) in [
                            (Action::New, "plus", "New folder"),
                            (Action::Move, "arrow", "Move…"),
                            (Action::Delete, "trash", "Delete…"),
                        ] {
                            if a == Action::Delete && !e.rel.as_os_str().is_empty() {
                                ui.separator();
                            }
                            if (a == Action::New || !e.rel.as_os_str().is_empty())
                                && context_item(ui, glyph, label, "", true).clicked()
                            {
                                self.start(a, e.clone(), i);
                                ui.close_menu()
                            }
                        }
                    }
                });
            }
        });
        if let Some(folder) = next {
            self.folder = folder;
            self.filter()
        }
    }
    fn folder_toggle(&mut self, ui: &mut Ui) {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(22.), Sense::click());
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if self.hide_tree {
                "Show folders"
            } else {
                "Hide folders"
            });
        if response.clicked() {
            self.hide_tree = !self.hide_tree;
        }
        let p = ui.painter();
        if response.hovered() {
            p.rect_filled(r, RADIUS_COMPACT, SURFACE_HOVERED);
        }
        let c = r.center();
        let stroke = Stroke::new(1.25_f32, if response.hovered() { WHITE } else { DIM });
        let frame = Rect::from_center_size(c, vec2(17., 14.));
        p.rect_stroke(frame, 2, stroke, StrokeKind::Inside);
        p.vline(c.x - 3., frame.y_range(), stroke);
        if !self.hide_tree {
            p.rect_filled(rect(frame.min + vec2(1.5, 1.5), 3.5, 11.), 1, ACCENT);
        }
        let dir = if self.hide_tree { 1. } else { -1. };
        let tip = c + vec2(3. + dir * 1.5, 0.);
        for y in [-3., 3.] {
            p.line_segment([tip, tip + vec2(-dir * 3., y)], stroke);
        }
    }

    fn folder_split(&mut self, ui: &mut Ui, body: Rect) -> Rect {
        let max = (body.width() - 152.).max(0.);
        let min = 96_f32.min(max);
        let mut width = self
            .tree_width
            .unwrap_or_else(|| (body.width() * 0.26).clamp(112., 210.))
            .clamp(min, max);
        let grip = rect(body.min + vec2(width + 1., 0.), 10., body.height());
        let handle = ui
            .interact(grip, ui.id().with("folder_split"), Sense::drag())
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if handle.dragged()
            && let Some(pos) = handle.interact_pointer_pos()
        {
            width = (pos.x - body.left() - 6.).clamp(min, max);
            self.tree_width = Some(width);
        }
        let hot = handle.hovered() || handle.dragged();
        ui.painter().vline(
            body.left() + width + 6.,
            body.y_range(),
            if hot {
                Stroke::new(2_f32, ACCENT)
            } else {
                Stroke::new(1_f32, LINE_DIVIDER)
            },
        );
        rect(body.min, width, body.height())
    }
    fn type_filter(&mut self, ui: &mut Ui) {
        use eframe::egui::popup::{PopupCloseBehavior, popup_above_or_below_widget};
        let count = self.excluded.iter().filter(|&&b| !b).count();
        let id = ui.make_persistent_id("asset_types");
        let (r, button) = ui.allocate_exact_size(vec2(82., 26.), Sense::click());
        let button = button.on_hover_cursor(CursorIcon::PointingHand);
        if button.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        let open = ui.memory(|m| m.is_popup_open(id));
        let p = ui.painter();
        let tint = if count < 4 || open {
            ACCENT
        } else if button.hovered() {
            WHITE
        } else {
            TEXT_EXPLORER
        };
        p.rect_filled(
            r,
            RADIUS_COMPACT,
            if open || count < 4 {
                SURFACE_SELECTED
            } else if button.hovered() {
                SURFACE_HOVERED
            } else {
                SURFACE_INPUT
            },
        );
        let c = r.left_center();
        for (dy, len) in [(-4., 7.), (0., 4.5), (4., 2.)] {
            p.hline(
                c.x + 14. - len..=c.x + 14. + len,
                c.y + dy,
                Stroke::new(1.5_f32, tint),
            );
        }
        let title = if count == 4 {
            "All".to_owned()
        } else {
            format!("{count} / 4")
        };
        text(p, c + vec2(27., 0.), &title, 12., tint);
        icon(p, "down", r.right_center() - vec2(11., 0.), 13., tint);
        popup_above_or_below_widget(
            ui,
            id,
            &button,
            AboveOrBelow::Below,
            PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_width(178.);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    for (i, label) in std::iter::once("All types").chain(TYPES).enumerate() {
                        if i == 1 {
                            ui.add_space(2.);
                            ui.separator();
                            ui.add_space(2.);
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(178., 29.), Sense::hover());
                        let mut area = r;
                        if i > 0 {
                            area.max.x -= 30.;
                        }
                        let row = hit(ui, area, ("type_row", i));
                        let yes = if i == 0 {
                            count == 4
                        } else {
                            !self.excluded[i - 1]
                        };
                        let mixed = i == 0 && count > 0 && count < 4;
                        let p = ui.painter();
                        if row.hovered() {
                            p.rect_filled(area, RADIUS_COMPACT, LIGHT_HOVER);
                        }
                        let c = r.left_center() + vec2(15., 0.);
                        p.rect(
                            Rect::from_center_size(c, Vec2::splat(14.)),
                            3,
                            if yes || mixed { ACCENT } else { SURFACE_INPUT },
                            Stroke::new(1_f32, if yes || mixed { ACCENT } else { DIM }),
                            StrokeKind::Inside,
                        );
                        if yes {
                            icon(p, "check", c, 13., SURFACE_INPUT);
                        }
                        if mixed {
                            p.hline(c.x - 4.0..=c.x + 4., c.y, Stroke::new(2_f32, SURFACE_INPUT));
                        }
                        text(
                            p,
                            r.left_center() + vec2(32., 0.),
                            label,
                            12.,
                            if yes || mixed || row.hovered() {
                                WHITE
                            } else {
                                DIM
                            },
                        );
                        if row.clicked() {
                            if i == 0 {
                                self.excluded = [yes; 4];
                            } else {
                                self.excluded[i - 1] = yes;
                            }
                            self.filter();
                        }
                        if i == 0 {
                            continue;
                        }
                        let only_rect = Rect::from_center_size(
                            r.right_center() - vec2(14., 0.),
                            Vec2::splat(26.),
                        );
                        let only = hit(ui, only_rect, ("type_only", i))
                            .on_hover_text(format!("Only {label}"));
                        let solo = yes && count == 1;
                        let tint = if solo || only.hovered() { ACCENT } else { DIM };
                        let p = ui.painter();
                        if solo || only.hovered() {
                            p.rect_filled(only_rect, RADIUS_COMPACT, SURFACE_SELECTED);
                        }
                        p.circle_stroke(only_rect.center(), 6., Stroke::new(1.25_f32, tint));
                        p.circle_filled(only_rect.center(), 2.5, tint);
                        if only.clicked() {
                            self.excluded = [true; 4];
                            self.excluded[i - 1] = false;
                            self.filter();
                        }
                    }
                });
            },
        );
    }
    fn new_folder_button(&mut self, ui: &mut Ui) {
        let target =
            self.index.dirs.iter().position(|d| {
                d.rel == self.folder.1 && self.folder.0.is_none_or(|id| d.root == id)
            });
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
        let p = ui.painter();
        let hot = resp.hovered() && target.is_some();
        if hot {
            p.rect_filled(r, RADIUS_COMPACT, SURFACE_SELECTED);
        }
        let tint = if hot {
            ACCENT
        } else if target.is_some() {
            TEXT_EXPLORER
        } else {
            DIM.gamma_multiply(0.5)
        };
        icon(p, "folder", r.center() - vec2(1., 1.), 18., tint);
        let c = r.center() + vec2(6., 5.);
        p.circle_filled(
            c,
            5.,
            if hot {
                SURFACE_SELECTED
            } else {
                SURFACE_TOOLBAR
            },
        );
        let stroke = Stroke::new(1.5_f32, tint);
        p.hline(c.x - 3.5..=c.x + 3.5, c.y, stroke);
        p.vline(c.x, c.y - 3.5..=c.y + 3.5, stroke);
        if let Some(i) = target {
            let dir = &self.index.dirs[i];
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("New folder in {}", dir.label()))
                .clicked()
            {
                self.start(Action::New, dir.clone(), i);
            }
        } else {
            resp.on_hover_text("Connect an asset directory first");
        }
    }
    pub fn show(&mut self, ui: &mut Ui, p: &Project, media: &mut Media, can_insert: bool) {
        self.can_insert = can_insert;
        if self.rename.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.rename = None;
            self.error.clear();
        }
        ui.visuals_mut().extreme_bg_color = SURFACE_INPUT;
        ui.visuals_mut().widgets.inactive.weak_bg_fill = SURFACE_TOOLBAR;
        ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_HOVERED;
        ui.spacing_mut().interact_size.y = 26.;
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(idx) => {
                    self.loading = None;
                    self.index = idx;
                    if let Some((id, path)) = self.reselect.take() {
                        self.selected = self
                            .index
                            .files
                            .iter()
                            .position(|e| e.root == id && e.rel == path);
                    }
                    self.rebuild = true;
                    self.filter();
                    ui.ctx().request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                }
                Err(_) => {
                    self.loading = None;
                    self.error = "Scan failed".into()
                }
            }
        }
        if self.size == 0. {
            self.size = 96.
        }
        ui.spacing_mut().item_spacing = vec2(6., 6.);
        ui.visuals_mut().selection.bg_fill = SURFACE_SELECTED;
        ui.visuals_mut().selection.stroke = Stroke::new(1_f32, ACCENT);
        ui.horizontal(|ui| {
            self.folder_toggle(ui);
            let width = (ui.available_width() - 148.).max(60.);
            let (field, _) = ui.allocate_exact_size(vec2(width, 26.), Sense::hover());
            ui.painter()
                .rect_filled(field, RADIUS_COMPACT, SURFACE_INPUT);
            icon(
                ui.painter(),
                "search",
                field.left_center() + vec2(14., 0.),
                15.,
                DIM,
            );
            let input = ui.put(
                Rect::from_min_max(field.min + vec2(26., 0.), field.max - vec2(4., 0.)),
                TextEdit::singleline(&mut self.query)
                    .font(font(FONT_LABEL))
                    .frame(false)
                    .vertical_align(Align::Center)
                    .hint_text(RichText::new("Search assets").color(DIM)),
            );
            ui.painter().rect_stroke(
                field,
                RADIUS_COMPACT,
                Stroke::new(
                    1_f32,
                    if input.has_focus() {
                        ACCENT
                    } else {
                        LINE_BORDER
                    },
                ),
                StrokeKind::Inside,
            );
            if input.changed() {
                self.filter()
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.new_folder_button(ui);
                if glyph(ui, "history", "Refresh").clicked() {
                    self.refresh(p);
                    *media = Media::default()
                }
                self.type_filter(ui);
            });
        });
        let r = ui.available_rect_before_wrap();
        let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - 25.), r.max);
        ui.painter().hline(
            r.x_range(),
            bar.top() - 1.,
            Stroke::new(1_f32, LINE_DIVIDER),
        );
        ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| {
            ui.horizontal(|ui| {
                let status = if self.loading.is_some() {
                    "Scanning…".into()
                } else if !self.error.is_empty() {
                    self.error.clone()
                } else {
                    format!("{} assets", self.visible.len())
                };
                if self.error.is_empty() {
                    ui.label(RichText::new(status).size(12.).color(DIM));
                } else {
                    ui.add_sized(
                        vec2((ui.available_width() - 155.).max(40.), 22.),
                        Label::new(RichText::new(&status).size(12.).color(ERROR)).truncate(),
                    )
                    .on_hover_text(status);
                }
                if self.index.dirs.len() < p.data.assets.len()
                    || !self.index.errors.is_empty()
                    || p.data.assets.iter().any(|a| !p.paths.contains_key(&a.id))
                {
                    ui.label(RichText::new("!").color(ERROR)).on_hover_text(
                        "Some directories are unavailable. Check Workspace Settings.",
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().interact_size.y = 14.;
                    ui.spacing_mut().slider_rail_height = 3.;
                    ui.visuals_mut().widgets.inactive.bg_fill = ACCENT;
                    ui.add_enabled(
                        !self.list,
                        Slider::new(&mut self.size, 56.0..=200.).show_value(false),
                    );
                    if glyph(ui, if self.list { "grid" } else { "table" }, "Grid / List").clicked()
                    {
                        self.list = !self.list
                    }
                });
            });
        });
        let mut body = r;
        body.max.y = bar.top() - 6.;
        if !self.hide_tree && body.width() > 152. && body.is_positive() {
            let tree = self.folder_split(ui, body);
            ui.scope_builder(UiBuilder::new().max_rect(tree), |ui| {
                ui.set_clip_rect(tree);
                self.folders(ui);
            });
            body.min.x = tree.right() + 12.;
        }
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body);
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 22.;
                let crumb = |ui: &mut Ui, name: &str| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.), Sense::hover());
                    icon(ui.painter(), "chev", r.center(), 12., DIM);
                    ui.add(
                        Label::new(RichText::new(name).color(TEXT_EXPLORER).size(12.))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                };
                if ui
                    .add(
                        Label::new(RichText::new("All Assets").color(DIM).size(12.))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.folder = Folder::default();
                    self.filter()
                }
                if let Some(root) = self.folder.0
                    && let Some(e) = p.data.assets.iter().find(|e| e.id == root)
                    && crumb(ui, &e.name)
                {
                    self.folder.1.clear();
                    self.filter()
                }
                let mut path = PathBuf::new();
                for c in self.folder.1.clone().components() {
                    path.push(c);
                    if crumb(ui, &c.as_os_str().to_string_lossy()) {
                        self.folder.1 = path.clone();
                        self.filter()
                    }
                }
            });
            self.results(ui, media);
        });
    }
    fn results(&mut self, ui: &mut Ui, media: &mut Media) {
        let width = (ui.available_width() - 5.).max(1.);
        let cols = if self.list {
            1
        } else {
            ((width / self.size) as usize).max(1)
        };
        let w = width / cols as f32;
        let h = if self.list { 36. } else { w + 18. };
        if self.list {
            let (_, r) = ui.allocate_space(vec2(width, 20.));
            columns(ui, r, "Name", "Directory", "Size", DIM);
        }
        if self.visible.is_empty() && self.loading.is_none() {
            ui.label("No assets found");
        }
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut scroll = ScrollArea::vertical().id_salt(("files", self.list));
        if std::mem::take(&mut self.scroll_to_selection)
            && let Some(i) = self.visible.iter().position(|&i| Some(i) == self.selected)
        {
            scroll = scroll.vertical_scroll_offset((i / cols) as f32 * h);
        }
        scroll.show_rows(ui, h, self.visible.len().div_ceil(cols), |ui, range| {
            for row in range {
                let (_, line) = ui.allocate_space(vec2(width, h));
                for col in 0..cols {
                    let Some(&i) = self.visible.get(row * cols + col) else {
                        break;
                    };
                    let e = self.index.files[i].clone();
                    let r = rect(line.min + vec2(w * col as f32, 0.), w, h).shrink(2.);
                    let resp = ui
                        .interact(r, ui.id().with(("asset", i)), Sense::click_and_drag())
                        .on_hover_text(e.label());
                    if resp.clicked() || resp.secondary_clicked() || resp.drag_started() {
                        self.selected = Some(i);
                        ui.ctx().request_repaint()
                    }
                    let ctrl = resp.hovered() && ui.input(|i| i.modifiers.ctrl);
                    if ctrl {
                        ui.ctx().set_cursor_icon(CursorIcon::Text);
                        if resp.clicked() {
                            self.rename = Some(Rename::new(e.clone()));
                            self.error.clear();
                        }
                    } else if resp.double_clicked() {
                        self.light = true
                    }
                    let active = self.selected == Some(i);
                    let fill = if ctrl {
                        edit_highlight()
                    } else if active {
                        SURFACE_SELECTED
                    } else if resp.hovered() {
                        SURFACE_HOVERED
                    } else {
                        SURFACE_CARD
                    };
                    ui.painter().rect(
                        r,
                        RADIUS_COMPACT,
                        fill,
                        Stroke::new(1_f32, if active { ACCENT } else { LINE_BORDER }),
                        StrokeKind::Inside,
                    );
                    let pic = if self.list {
                        rect(r.min + vec2(2., 2.), 28., 28.)
                    } else {
                        Rect::from_min_max(r.min + vec2(3., 3.), r.max - vec2(3., 21.))
                    };
                    if let Some(size) = media.paint(ui, pic, &e.path(), false) {
                        self.sizes.insert(i, size);
                    }
                    if let Some(edit) = self
                        .rename
                        .as_mut()
                        .filter(|edit| edit.entry.root == e.root && edit.entry.rel == e.rel)
                    {
                        let field = if self.list {
                            rect(r.min + vec2(32., 3.), (r.width() - 36.).max(40.), 26.)
                        } else {
                            rect(r.left_bottom() - vec2(0., 24.), r.width(), 24.)
                        };
                        edit.field(ui, field);
                        continue;
                    }
                    if self.list {
                        columns(ui, r, &e.file(), &e.name, &bytes(e.bytes), WHITE)
                    } else {
                        let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                            e.file(),
                            font(11.),
                            if active { WHITE } else { TEXT_EXPLORER },
                        );
                        job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(
                            (r.width() - 6.).max(1.),
                        );
                        let g = ui.painter().layout_job(job);
                        ui.painter().galley(
                            r.center_bottom() - vec2(g.size().x / 2., g.size().y + 3.),
                            g,
                            WHITE,
                        );
                    }
                    let natural = self.sizes.get(&i).copied();
                    let image = || e.node(natural);
                    if resp.drag_started() {
                        resp.dnd_set_drag_payload(image())
                    }
                    if resp.dragged()
                        && let Some(pt) = ui.input(|i| i.pointer.interact_pos())
                    {
                        ui.ctx()
                            .layer_painter(LayerId::new(Order::Tooltip, Id::new("drag_asset")))
                            .text(
                                pt + vec2(12., 8.),
                                Align2::LEFT_TOP,
                                e.file(),
                                font(14.),
                                WHITE,
                            );
                    }
                    resp.context_menu(|ui| {
                        context_style(ui);
                        if context_item(ui, "fit", "Preview", "", true).clicked() {
                            self.light = true;
                            ui.close_menu()
                        }
                        let add = context_item(ui, "image", "Add Image Node", "", self.can_insert);
                        if !self.can_insert {
                            add.clone()
                                .on_hover_text("Open a Space and show the Viewport first");
                        }
                        if add.clicked() {
                            self.insert = Some(image());
                            ui.close_menu()
                        }
                        for (a, glyph, label) in [
                            (Action::Move, "arrow", "Move…"),
                            (Action::Delete, "trash", "Delete…"),
                        ] {
                            if a == Action::Delete {
                                ui.separator();
                            }
                            if context_item(ui, glyph, label, "", true).clicked() {
                                self.start(a, e.clone(), 0);
                                ui.close_menu()
                            }
                        }
                    });
                }
            }
        });
    }
    pub fn preview(&mut self, ui: &mut Ui, media: &mut Media) {
        ui.horizontal(|ui| {
            if glyph(ui, "left", "Previous").clicked() {
                self.step(-1)
            }
            if glyph(ui, "chev", "Next").clicked() {
                self.step(1)
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glyph(ui, "fit", "Large preview").clicked() {
                    self.light = true
                }
                if glyph(ui, "grid", "Background").clicked() {
                    self.solid = !self.solid
                }
            });
        });
        if let Some(i) = self.selected {
            let e = &self.index.files[i];
            let mut r = ui.available_rect_before_wrap();
            r.max.y -= 48.;
            let surface = ui.painter().with_clip_rect(r);
            surface.rect_filled(r, 0, SURFACE_CARD);
            if !self.solid {
                for y in 0..(r.height() / 12.).ceil() as i32 {
                    for x in 0..(r.width() / 12.).ceil() as i32 {
                        if (x + y) % 2 == 0 {
                            surface.rect_filled(
                                rect(r.min + vec2(x as f32, y as f32) * 12., 12., 12.),
                                0,
                                SURFACE_TOOLBAR,
                            );
                        }
                    }
                }
            }
            let size = media.paint(ui, r.shrink(5.), &e.path(), true);
            let info = rect(r.left_bottom() + vec2(0., 3.), r.width(), 22.);
            let mut job =
                eframe::egui::text::LayoutJob::simple_singleline(e.file(), font(FONT_LABEL), WHITE);
            job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(info.width());
            let g = ui.painter().layout_job(job);
            ui.painter()
                .galley(info.left_center() - vec2(0., g.size().y / 2.), g, WHITE);
            ui.interact(info, ui.id().with("preview_path"), Sense::hover())
                .on_hover_text(e.label());
            let mut details = bytes(e.bytes);
            if let Some(size) = size {
                details.push_str(&format!("   /   {} × {} px", size.x, size.y));
            }
            let width = ui
                .painter()
                .layout_no_wrap(details.clone(), font(12.), DIM)
                .size()
                .x;
            let source_width = r.width() - width - 18.;
            if source_width > 48. {
                let mut source = eframe::egui::text::LayoutJob::simple_singleline(
                    e.name.clone(),
                    font(12.),
                    DIM,
                );
                source.wrap = eframe::egui::text::TextWrapping::truncate_at_width(source_width);
                let label = ui.painter().layout_job(source);
                let end = label.size().x;
                ui.painter().galley(
                    r.left_bottom() + vec2(0., 35. - label.size().y / 2.),
                    label,
                    DIM,
                );
                text(
                    ui.painter(),
                    r.left_bottom() + vec2(end + 7., 35.),
                    &format!("/   {details}"),
                    12.,
                    DIM,
                );
            } else {
                text(
                    ui.painter(),
                    r.left_bottom() + vec2(0., 35.),
                    &details,
                    12.,
                    DIM,
                );
            }
        } else {
            ui.label("No selection");
        }
    }
    pub fn dialogs(&mut self, ctx: &Context, p: &Project, media: &mut Media) {
        if let Some(mut edit) = self.rename.take() {
            if edit.finish || (!edit.focus && !edit.drawn) {
                match self.rename_entry(p, &edit) {
                    Ok(()) => {
                        self.error.clear();
                        *media = Media::default();
                    }
                    Err(error) => {
                        self.error = error;
                        edit.focus = true;
                        edit.finish = false;
                        self.rename = Some(edit);
                    }
                }
                ctx.request_repaint();
            } else {
                edit.drawn = false;
                self.rename = Some(edit);
            }
            return;
        }
        if let Some(mut t) = self.task.take() {
            if t.action == Action::New {
                if let Err(e) = self.create_folder(p, t) {
                    self.error = e;
                }
                ctx.request_repaint();
                return;
            }
            let mut cancel = false;
            let mut run = false;
            let modal = settings::dialog("asset_change").show(ctx, |ui| {
                ui.set_width(426.);
                settings::dialog_style(ui);
                let deleting = t.action == Action::Delete;
                let folder = t.source.kind.is_none();
                let title = match (deleting, folder) {
                    (true, true) => "Move folder to trash?",
                    (true, false) => "Move file to trash?",
                    _ => "Move asset",
                };
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(25.), Sense::hover());
                    icon(
                        ui.painter(),
                        if deleting { "trash" } else { "folder" },
                        mark.center(),
                        23.,
                        if deleting { ERROR } else { ACCENT },
                    );
                    ui.label(RichText::new(title).font(font(FONT_DIALOG)));
                });
                ui.add_space(12.);
                Frame::new()
                    .fill(SURFACE_INPUT)
                    .corner_radius(RADIUS_COMPACT)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(402.);
                        ui.horizontal(|ui| {
                            let (mark, _) =
                                ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
                            icon(
                                ui.painter(),
                                if folder { "folder" } else { "image" },
                                mark.center(),
                                19.,
                                ACCENT,
                            );
                            ui.vertical(|ui| {
                                ui.set_width(366.);
                                ui.add(
                                    Label::new(RichText::new(t.source.file()).color(WHITE)).wrap(),
                                );
                                let parent = t
                                    .source
                                    .rel
                                    .parent()
                                    .unwrap_or(Path::new(""))
                                    .display()
                                    .to_string();
                                let path = if parent.is_empty() {
                                    t.source.name.clone()
                                } else {
                                    format!("{} / {}", t.source.name, parent.replace('\\', " / "))
                                };
                                ui.add(Label::new(RichText::new(path).size(12.).color(DIM)).wrap());
                            });
                        });
                    });
                ui.add_space(8.);
                if deleting {
                    if folder {
                        ui.label(
                            RichText::new(
                                "All files and subfolders will be moved, including hidden files.",
                            )
                            .color(TEXT_EXPLORER)
                            .size(13.),
                        );
                    }
                } else {
                    ComboBox::from_label("Destination")
                        .selected_text(self.index.dirs[t.dest].label())
                        .show_ui(ui, |ui| {
                            for (i, d) in self.index.dirs.iter().enumerate() {
                                ui.selectable_value(&mut t.dest, i, d.label());
                            }
                        });
                }
                if !self.error.is_empty() {
                    ui.colored_label(ERROR, &self.error);
                }
                ui.add_space(10.);
                ui.separator();
                ui.add_space(6.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, confirm) = ui.allocate_exact_size(
                        vec2(if deleting { 152. } else { 96. }, 34.),
                        Sense::click(),
                    );
                    let confirm = confirm.on_hover_cursor(CursorIcon::PointingHand);
                    let tint = if deleting { ERROR } else { ACCENT };
                    ui.painter().rect(
                        r,
                        RADIUS_COMPACT,
                        tint.gamma_multiply(if confirm.hovered() { 0.24 } else { 0.12 }),
                        Stroke::new(1_f32, tint.gamma_multiply(0.45)),
                        StrokeKind::Inside,
                    );
                    icon(
                        ui.painter(),
                        if deleting { "trash" } else { "folder" },
                        r.left_center() + vec2(20., 0.),
                        17.,
                        tint,
                    );
                    text(
                        ui.painter(),
                        r.left_center() + vec2(36., 0.),
                        if deleting { "Move to trash" } else { "Move" },
                        14.,
                        tint,
                    );
                    run = confirm.clicked();
                    cancel = ui
                        .add_sized(
                            [84., 34.],
                            Button::new("Cancel").corner_radius(RADIUS_COMPACT),
                        )
                        .clicked();
                });
            });
            if run {
                match t.run(p, &self.index) {
                    Ok(()) => {
                        self.refresh(p);
                        *media = Media::default();
                        return;
                    }
                    Err(e) => self.error = e,
                }
            }
            if !cancel && !modal.should_close() {
                self.task = Some(t)
            } else {
                self.error.clear()
            }
            return;
        }
        if (self.keyboard || self.light)
            && !ctx.wants_keyboard_input()
            && self.selected.is_some()
            && !ctx.memory(|m| m.any_popup_open())
        {
            if ctx.input(|i| i.key_pressed(Key::Space)) {
                self.light = !self.light
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.step(-1)
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.step(1)
            }
        }
        if self.light && self.selected.is_none() {
            self.light = false;
        }
        if self.light
            && let Some(i) = self.selected
        {
            let e = &self.index.files[i];
            let m = Modal::new(Id::new("asset_preview")).show(ctx, |ui| {
                ui.label(e.label());
                let (_, r) = ui.allocate_space(ctx.screen_rect().size() * 0.76);
                media.paint(ui, r, &e.path(), true);
            });
            if m.should_close() {
                self.light = false
            }
        }
    }
}
impl Entry {
    fn node(&self, natural: Option<Vec2>) -> crate::model::ImageNode {
        let natural = natural.unwrap_or(Vec2::splat(240.));
        crate::model::ImageNode::new(
            self.root,
            self.reference(),
            [0.; 2],
            (natural * (300. / natural.max_elem()).min(1.))
                .max(Vec2::splat(1.))
                .into(),
        )
    }
}
fn glyph(ui: &mut Ui, name: &'static str, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, RADIUS_COMPACT, SURFACE_HOVERED);
    }
    icon(
        ui.painter(),
        name,
        r.center(),
        16.,
        if resp.hovered() { WHITE } else { DIM },
    );
    resp.on_hover_text(tip)
}
fn columns(ui: &Ui, r: Rect, name: &str, root: &str, size: &str, color: Color32) {
    let a = r.left() + 34.;
    let b = a + (r.width() - 100.) * 0.46;
    let c = r.right() - 62.;
    for (x, end, s) in [(a, b, name), (b, c, root)] {
        text(
            &ui.painter().with_clip_rect(Rect::from_min_max(
                pos2(x, r.top()),
                pos2(end - 3., r.bottom()),
            )),
            pos2(x, r.center().y),
            s,
            11.,
            color,
        );
    }
    ui.painter().text(
        r.right_center() - vec2(3., 0.),
        Align2::RIGHT_CENTER,
        size,
        font(11.),
        color,
    );
}
fn bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1048576 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{:.1} MB", n as f64 / 1048576.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_highlight_follows_components_and_source() {
        let root = crate::model::AssetRoot::new("Art".into()).id;
        for source in [None, Some(root)] {
            let selected = (source, PathBuf::from("UI/Icons"));
            assert!(folder_ancestor(&(source, "UI".into()), &selected));
            assert!(!folder_ancestor(&(source, "U".into()), &selected));
            assert!(!folder_ancestor(&selected, &selected));
            assert!(!folder_ancestor(&Folder::default(), &selected));
            assert_eq!(
                folder_ancestor(&(Some(root), PathBuf::new()), &selected),
                source.is_some()
            );
        }
    }
    #[test]
    fn merged_sources_keep_names_and_filters() {
        let design = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", design.path(), a.path(), Architecture::Ecs).unwrap();
        let root = crate::model::AssetRoot::new("Concepts".into());
        p.paths.insert(root.id, b.path().canonicalize().unwrap());
        p.data.assets.push(root);
        for base in [a.path(), b.path()] {
            std::fs::create_dir_all(base.join("UI/Icons")).unwrap();
            std::fs::write(base.join("UI/Icons/same.png"), b"image").unwrap();
        }
        let mut browser = Browser {
            index: files::scan(files::roots(&p), &p.dir),
            ..Default::default()
        };
        browser.rebuild_tree();
        assert_eq!(browser.rows.len(), 6);
        browser.merged = true;
        browser.rebuild_tree();
        assert_eq!(browser.rows.len(), 2);
        browser.folded.insert((None, "UI".into()));
        browser.rebuild_tree();
        assert_eq!(browser.rows.len(), 1);
        assert!(browser.rows[0].2);
        browser.folder = (None, "UI".into());
        browser.query = "SaME".into();
        browser.filter();
        assert_eq!(browser.visible.len(), 2);
        assert_ne!(browser.index.files[0].name, browser.index.files[1].name);
        browser.excluded[0] = true;
        browser.filter();
        assert!(browser.visible.is_empty());
        let root = p.data.assets[1].id;
        assert!(browser.reveal_image(root, "UI/Icons/same.png"));
        assert_eq!(browser.chosen().unwrap().root, root);
        assert!(browser.folded.is_empty());
        assert_eq!(browser.visible.len(), 2);
    }

    #[test]
    fn types_menu_can_solo_toggle_and_reset() {
        let ctx = Context::default();
        setup(&ctx);
        let mut b = Browser::default();
        let click = |b: &mut Browser, pos| {
            let mouse = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            for events in [
                vec![],
                vec![],
                vec![Event::PointerMoved(pos)],
                vec![mouse(true)],
                vec![mouse(false)],
            ] {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(rect(Pos2::ZERO, 480., 340.)),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default()
                            .frame(Frame::NONE)
                            .show(ctx, |ui| b.type_filter(ui));
                    },
                );
            }
        };
        click(&mut b, pos2(38., 13.));
        click(&mut b, pos2(171., 88.));
        assert_eq!(b.excluded, [false, true, true, true]);
        click(&mut b, pos2(21., 119.));
        assert_eq!(b.excluded, [false, false, true, true]);
        click(&mut b, pos2(21., 46.));
        assert_eq!(b.excluded, [false; 4]);
    }
    #[test]
    fn inline_new_folder_and_ctrl_rename() {
        let design = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let p = Project::create("Test", design.path(), a.path(), Architecture::Ecs).unwrap();
        let art = a.path().join("Art");
        std::fs::create_dir_all(art.join("New folder")).unwrap();
        std::fs::write(art.join("icon.png"), b"image").unwrap();
        let index = files::scan(files::roots(&p), &p.dir);
        let mut b = Browser {
            folder: (Some(index.dirs[0].root), "Art".into()),
            index,
            rebuild: true,
            ..Default::default()
        };
        b.filter();
        let ctx = Context::default();
        setup(&ctx);
        let media = std::cell::RefCell::new(Media::default());
        let frame = |b: &mut Browser, events, modifiers| {
            let mut media = media.borrow_mut();
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 800., 440.)),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| b.show(ui, &p, &mut media, false));
                    b.dialogs(ctx, &p, &mut media);
                },
            );
        };
        let click = |b: &mut Browser, pos, modifiers| {
            let mouse = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers,
            };
            for events in [
                vec![],
                vec![Event::PointerMoved(pos)],
                vec![mouse(true)],
                vec![mouse(false)],
                vec![],
            ] {
                frame(b, events, modifiers);
            }
        };
        click(&mut b, pos2(787., 13.), Modifiers::NONE);
        assert!(art.join("New folder (2)").is_dir(), "{}", b.error);
        assert_eq!(b.rename.as_ref().unwrap().name, "New folder (2)");
        assert!(ctx.wants_keyboard_input());
        frame(&mut b, vec![Event::Text("Icons".into())], Modifiers::NONE);
        frame(
            &mut b,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        assert!(art.join("Icons").is_dir(), "{}", b.error);
        assert!(art.join("New folder").is_dir());
        b.index = b.loading.take().unwrap().recv().unwrap();
        b.folder = (Some(b.index.dirs[0].root), "Art".into());
        b.filter();
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let key = |key, pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&mut b, vec![key(Key::Enter, false)], Modifiers::NONE);
        click(&mut b, pos2(80., 129.), ctrl);
        assert_eq!(b.rename.as_ref().unwrap().name, "Icons");
        frame(&mut b, vec![key(Key::Escape, true)], Modifiers::NONE);
        assert!(b.rename.is_none());
        frame(&mut b, vec![key(Key::Escape, false)], Modifiers::NONE);
        click(&mut b, pos2(254., 100.), ctrl);
        assert_eq!(b.rename.as_ref().unwrap().name, "icon");
        frame(&mut b, vec![key(Key::Escape, true)], Modifiers::NONE);
        b.list = true;
        frame(&mut b, vec![key(Key::Escape, false)], Modifiers::NONE);
        click(&mut b, pos2(278., 99.), ctrl);
        assert_eq!(b.rename.as_ref().unwrap().name, "icon");
        frame(&mut b, vec![Event::Text("Badge".into())], Modifiers::NONE);
        frame(&mut b, vec![key(Key::Enter, true)], Modifiers::NONE);
        assert!(art.join("Badge.png").is_file(), "{}", b.error);
    }
    #[test]
    fn folder_arrow_and_full_row_have_distinct_actions() {
        let design = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let p = Project::create("Test", design.path(), a.path(), Architecture::Ecs).unwrap();
        std::fs::create_dir_all(a.path().join("UI")).unwrap();
        let mut b = Browser {
            index: files::scan(files::roots(&p), &p.dir),
            rebuild: true,
            ..Default::default()
        };
        let ctx = Context::default();
        setup(&ctx);
        let click = |b: &mut Browser, pos| {
            let mouse = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            for events in [
                vec![],
                vec![Event::PointerMoved(pos)],
                vec![mouse(true)],
                vec![mouse(false)],
            ] {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(rect(Pos2::ZERO, 240., 300.)),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default()
                            .frame(Frame::NONE)
                            .show(ctx, |ui| b.folders(ui));
                    },
                );
            }
        };
        click(&mut b, pos2(10., 41.));
        assert_eq!(b.folded.len(), 1);
        assert_eq!(b.folder, Folder::default());
        click(&mut b, pos2(195., 41.));
        assert_eq!(b.folder, b.rows[0].0);
        click(&mut b, pos2(195., 13.));
        assert_eq!(b.folder, Folder::default());
    }
    #[test]
    fn resize_hide_and_restore_folders() {
        let ctx = Context::default();
        setup(&ctx);
        let mut browser = Browser::default();
        let mut frame = |events, width| {
            let mut shown = None;
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 800., 500.)),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        browser.folder_toggle(ui);
                        if !browser.hide_tree {
                            shown = Some(
                                browser
                                    .folder_split(ui, rect(pos2(0., 30.), width, 300.))
                                    .width(),
                            );
                        }
                    });
                },
            );
            shown
        };
        let mouse = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let start = pos2(136., 100.);
        let end = pos2(286., 100.);
        let button = pos2(11., 11.);
        assert_eq!(frame(vec![], 500.), Some(130.));
        frame(vec![Event::PointerMoved(start)], 500.);
        frame(vec![mouse(start, true)], 500.);
        frame(vec![Event::PointerMoved(end)], 500.);
        assert_eq!(frame(vec![mouse(end, false)], 500.), Some(280.));
        for expected in [None, Some(280.)] {
            frame(vec![Event::PointerMoved(button)], 500.);
            frame(vec![mouse(button, true)], 500.);
            assert_eq!(frame(vec![mouse(button, false)], 500.), expected);
        }
        assert_eq!(frame(vec![], 320.), Some(168.));
        assert_eq!(frame(vec![], 500.), Some(280.));
    }
    #[test]
    fn drop_asset_into_viewport_and_resize_split() {
        let design = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", design.path(), a.path(), Architecture::Ecs).unwrap();
        let space = p.data.create(None);
        image::RgbImage::new(32, 16)
            .save(a.path().join("item.png"))
            .unwrap();
        let mut browser = Browser {
            index: files::scan(files::roots(&p), &p.dir),
            rebuild: true,
            ..Default::default()
        };
        browser.filter();
        let mut editor = Editor {
            browser,
            project: Some(p),
            selected: Some(space),
            ..Default::default()
        };
        let ctx = Context::default();
        setup(&ctx);
        let frame = |e: &mut Editor, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                },
                |ctx| e.draw(ctx),
            );
        };
        let gesture = |e: &mut Editor, start: Pos2, end: Pos2| {
            let event = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            frame(e, vec![Event::PointerMoved(start)]);
            frame(e, vec![event(start, true)]);
            frame(e, vec![Event::PointerMoved(start + vec2(12., 0.))]);
            frame(e, vec![Event::PointerMoved(end)]);
            frame(e, vec![event(end, false)]);
            frame(e, vec![]);
        };
        frame(&mut editor, vec![]);
        frame(&mut editor, vec![]);
        gesture(&mut editor, pos2(260., 590.), pos2(600., 200.));
        let nodes = &editor.project.as_ref().unwrap().data.spaces[0]
            .content
            .images;
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].path, "item.png");
        gesture(&mut editor, pos2(896., 625.), pos2(720., 625.));
        let layout = serde_json::to_value(&editor.dock).unwrap();
        assert_eq!(layout["current"]["tree"]["Split"][2][1]["Split"][1], 0.5625);
    }
}
