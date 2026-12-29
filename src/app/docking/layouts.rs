use super::*;

const KEYS: [Key; 8] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
];

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) enum Entry {
    Default,
    Ultrawide,
    Custom(String),
}
impl Entry {
    fn name(&self) -> &str {
        match self {
            Self::Default => "Default",
            Self::Ultrawide => "Ultrawide",
            Self::Custom(n) => n,
        }
    }
    fn layout(&self, saved: &BTreeMap<String, Layout>) -> Layout {
        match self {
            Self::Default => Layout::default(),
            Self::Ultrawide => Layout {
                tree: split(
                    0,
                    0.38861385,
                    split(
                        0,
                        0.6215539,
                        split(1, 0.5, Leaf(Preview), Leaf(Assets)),
                        Leaf(Explorer),
                    ),
                    Leaf(Viewport),
                ),
                ..Layout::default()
            },
            Self::Custom(n) => saved[n].clone(),
        }
    }
}

struct Rename {
    index: usize,
    original: String,
    focus: bool,
}
#[derive(Default)]
pub(super) struct Manager {
    rows: Vec<(Entry, Layout)>,
    selected: usize,
    drag: Option<usize>,
    editing: Option<Rename>,
    error: String,
    reveal: bool,
    dirty: bool,
    switch: bool,
}
impl Dock {
    fn entries(&self) -> Vec<Entry> {
        let mut seen = HashSet::new();
        self.order
            .iter()
            .cloned()
            .chain([Entry::Default, Entry::Ultrawide].into_iter().filter(|_| {
                self.order.is_empty() || self.order.iter().any(|e| !matches!(e, Entry::Custom(_)))
            }))
            .chain(self.saved.keys().cloned().map(Entry::Custom))
            .filter(|e| {
                !matches!(e,Entry::Custom(name) if !self.saved.contains_key(name))
                    && seen.insert(e.clone())
            })
            .collect()
    }
    pub(super) fn prepare_layouts(&mut self) {
        let mut order = self.entries();
        let active = self
            .active
            .clone()
            .filter(|e| order.contains(e))
            .or_else(|| {
                order
                    .iter()
                    .find(|e| e.layout(&self.saved) == self.current)
                    .cloned()
            });
        for entry in &mut order {
            let selected = active.as_ref() == Some(entry);
            if !matches!(entry, Entry::Custom(_)) {
                let mut layout = if selected {
                    self.current.clone()
                } else {
                    entry.layout(&self.saved)
                };
                layout.preset = Some(entry.clone());
                let name = unique(entry.name(), |n| self.saved.contains_key(n));
                self.saved.insert(name.clone(), layout);
                *entry = Entry::Custom(name);
            }
            if selected {
                self.active = Some(entry.clone());
            }
        }
        if active.is_none() {
            let name = unique("Layout 1", |n| self.saved.contains_key(n));
            self.saved.insert(name.clone(), self.current.clone());
            self.active = Some(Entry::Custom(name.clone()));
            order.push(Entry::Custom(name));
        } else if let Some(e) = &self.active {
            self.current = e.layout(&self.saved);
        }
        self.order = order;
    }
    pub(super) fn open_manager(&mut self) {
        self.prepare_layouts();
        let rows: Vec<_> = self
            .entries()
            .into_iter()
            .map(|e| {
                let l = e.layout(&self.saved);
                (e, l)
            })
            .collect();
        let selected = rows
            .iter()
            .position(|(e, _)| Some(e) == self.active.as_ref())
            .or_else(|| rows.iter().position(|(_, l)| l == &self.current))
            .unwrap_or(0);
        self.manager = Some(Manager {
            rows,
            selected,
            reveal: true,
            ..Default::default()
        });
    }
    pub(crate) fn managing(&self) -> bool {
        self.manager.is_some()
    }
    pub(crate) fn shortcuts(&mut self, ctx: &Context) {
        if self.managing() || self.moving.is_some() {
            return;
        }
        let Some(index) = ctx.input(|i| {
            KEYS.iter()
                .position(|k| i.modifiers.is_none() && i.key_pressed(*k))
        }) else {
            return;
        };
        if self.active.is_none() {
            self.prepare_layouts();
        }
        if let Some(e) = self.entries().get(index) {
            self.active = Some(e.clone());
            self.current = e.layout(&self.saved);
            self.generation += 1;
            self.save();
            ctx.request_repaint();
        }
    }
    fn commit(&mut self, m: &Manager) -> std::io::Result<()> {
        let mut names = HashSet::new();
        for (entry, _) in &m.rows {
            if let Entry::Custom(n) = entry {
                let trimmed = n.trim();
                if trimmed.is_empty() || !names.insert(trimmed) {
                    return Err(std::io::Error::other(
                        "Choose a unique, non-empty name for each layout.",
                    ));
                }
            }
        }
        let next = Dock {
            active: Some(m.rows[m.selected].0.clone()),
            current: if m.switch {
                m.rows[m.selected].1.clone()
            } else {
                self.current.clone()
            },
            order: m.rows.iter().map(|(e, _)| e.clone()).collect(),
            saved: m
                .rows
                .iter()
                .filter_map(|(e, l)| match e {
                    Entry::Custom(n) => Some((n.clone(), l.clone())),
                    _ => None,
                })
                .collect(),
            ..Default::default()
        };
        if let Some(path) = &self.path {
            write_profile(path, &next)?
        }
        self.saved = next.saved;
        self.order = next.order;
        self.current = next.current;
        self.active = next.active;
        if m.switch {
            self.generation += 1
        }
        Ok(())
    }
    pub(crate) fn show_manager(&mut self, ctx: &Context) {
        let Some(mut m) = self.manager.take() else {
            return;
        };
        let mut close = false;
        let modal = settings::dialog("layouts_manager").show(ctx, |ui| {
            settings::dialog_style(ui);
            ui.set_width(680.);
            ui.horizontal(|ui| {
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
                icon(ui.painter(), "layers", mark.center(), 21., ACCENT);
                ui.label(RichText::new("Layouts").font(font(FONT_DIALOG)));
                ui.label(RichText::new(m.rows.len().to_string()).size(13.).color(DIM));
                ui.with_layout(eframe::egui::Layout::right_to_left(Align::Center), |ui| {
                    close = icon_button(ui, "x", "Close", true);
                });
            });
            ui.add_space(12.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(336., 231.),
                    eframe::egui::Layout::top_down(Align::Min),
                    |ui| close |= m.list(ui),
                );
                ui.add_space(4.);
                ui.allocate_ui_with_layout(
                    vec2(320., 231.),
                    eframe::egui::Layout::top_down(Align::Min),
                    |ui| m.detail(ui),
                );
            });
            if !m.error.is_empty() {
                ui.colored_label(ERROR, &m.error);
            }
            ui.add_space(10.);
            ui.separator();
            ui.add_space(8.);
            ui.horizontal(|ui| {
                let can_delete = m.rows.len() > 1;
                if icon_button(ui, "plus", "Create layout from current panels", true) {
                    m.add(&self.current)
                }
                if icon_button(ui, "trash", "Delete selected layout", can_delete) {
                    m.remove()
                }
                ui.with_layout(eframe::egui::Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, "refresh", "Restore default layouts", true) {
                        m.restore();
                    }
                });
            });
        });
        close |= modal.should_close();
        if close && m.editing.take().is_some() {
            m.dirty = true;
        }
        if m.dirty {
            for (entry, _) in &mut m.rows {
                if let Entry::Custom(n) = entry {
                    *n = n.trim().into()
                }
            }
            m.dirty = false;
            match self.commit(&m) {
                Ok(()) => {
                    m.switch = false;
                    m.error.clear();
                    ctx.request_repaint();
                }
                Err(e) => {
                    m.error = e.to_string();
                    close = false;
                }
            }
        }
        if !close {
            self.manager = Some(m);
        }
    }
}
fn icon_button(ui: &mut Ui, glyph: &'static str, tip: &str, enabled: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(
        vec2(34., 32.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && response.hovered();
    let fill = if hot {
        SURFACE_HOVERED
    } else if glyph == "x" || !enabled {
        Color32::TRANSPARENT
    } else {
        SURFACE_SETTINGS
    };
    ui.painter().rect_filled(r, RADIUS_COMPACT, fill);
    let tint = if !enabled {
        DIM.gamma_multiply(0.38)
    } else if glyph == "trash" {
        ERROR
    } else if hot {
        WHITE
    } else {
        TEXT_EXPLORER
    };
    icon(ui.painter(), glyph, r.center(), 18., tint);
    enabled
        && response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked()
}
fn unique(base: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(base) {
        return base.to_owned();
    }
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !exists(n))
        .unwrap()
}
impl Manager {
    fn restore(&mut self) {
        self.editing = None;
        for preset in [Entry::Default, Entry::Ultrawide] {
            let index = self
                .rows
                .iter()
                .position(|(_, l)| l.preset.as_ref() == Some(&preset));
            let name = unique(preset.name(), |n| {
                self.rows
                    .iter()
                    .enumerate()
                    .any(|(i, (e, _))| Some(i) != index && e.name() == n)
            });
            let mut l = preset.layout(&BTreeMap::new());
            l.preset = Some(preset);
            let row = (Entry::Custom(name), l);
            if let Some(i) = index {
                self.rows[i] = row;
                self.switch |= i == self.selected;
            } else {
                self.rows.push(row);
            }
        }
        self.dirty = true;
    }
    fn add(&mut self, current: &Layout) {
        let mut i = 1;
        let name = loop {
            let candidate = format!("Layout {i}");
            if !self
                .rows
                .iter()
                .any(|(e, _)| e.name().eq_ignore_ascii_case(&candidate))
            {
                break candidate;
            }
            i += 1;
        };
        let mut copy = current.clone();
        copy.locked = false;
        copy.preset = None;
        self.rows.push((Entry::Custom(name), copy));
        self.switch = true;
        self.selected = self.rows.len() - 1;
        self.dirty = true;
        self.editing = Some(Rename {
            index: self.selected,
            original: self.rows[self.selected].0.name().into(),
            focus: true,
        });
        self.reveal = true;
        self.error.clear();
    }
    fn remove(&mut self) {
        if self.rows.len() > 1 {
            self.editing = None;
            self.dirty = true;
            self.switch = true;
            self.rows.remove(self.selected);
            self.selected = self.selected.min(self.rows.len() - 1);
            self.reveal = true;
        }
    }
    fn reorder(&mut self, from: usize, to: usize) {
        let row = self.rows.remove(from);
        self.rows.insert(to, row);
        self.selected = match self.selected {
            i if i == from => to,
            i if from < i && i <= to => i - 1,
            i if to <= i && i < from => i + 1,
            i => i,
        };
        self.dirty = true;
        self.reveal = true;
    }
    fn list(&mut self, ui: &mut Ui) -> bool {
        let mut apply = false;
        let mut dest = None;
        if self.editing.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            let edit = self.editing.take().unwrap();
            self.rows[edit.index].0 = Entry::Custom(edit.original);
            self.error.clear();
        }
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let reveal = std::mem::take(&mut self.reveal);
        ScrollArea::vertical()
            .id_salt("layouts")
            .drag_to_scroll(false)
            .max_height(231.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                for (i, (entry, layout)) in self.rows.iter_mut().enumerate() {
                    let editing = self.editing.as_ref().is_some_and(|e| e.index == i);
                    let (r, _) = ui
                        .allocate_exact_size(vec2(ui.available_width() - 7., 43.), Sense::hover());
                    let lock =
                        Rect::from_center_size(r.right_center() - vec2(19., 0.), Vec2::splat(30.));
                    let mut row = r;
                    row.max.x = lock.left();
                    let response = ui.interact(
                        row,
                        ui.id().with(("layout_row", i)),
                        if editing {
                            Sense::hover()
                        } else {
                            Sense::click_and_drag()
                        },
                    );
                    let label = rect(r.left_top() + vec2(65., 5.), r.width() - 118., 33.);
                    let rename = matches!(entry, Entry::Custom(_))
                        && response.hovered()
                        && ui.input(|s| s.modifiers.ctrl)
                        && pointer.is_some_and(|pt| label.contains(pt));
                    if !editing && response.hovered() {
                        ui.ctx().set_cursor_icon(if rename {
                            CursorIcon::Text
                        } else {
                            CursorIcon::Grab
                        })
                    }
                    if response.clicked() {
                        self.switch = true;
                        self.dirty = true;
                        self.selected = i;
                    }
                    if rename && response.clicked() {
                        self.editing = Some(Rename {
                            index: i,
                            original: entry.name().into(),
                            focus: true,
                        });
                        self.error.clear();
                    } else if response.double_clicked() {
                        apply = true
                    }
                    if response.drag_started() {
                        self.drag = Some(i)
                    }
                    if reveal && self.selected == i {
                        response.scroll_to_me(Some(Align::Center))
                    }
                    let p = ui.painter();
                    box_fill(p, r, self.selected == i, response.hovered());
                    let c = r.left_center();
                    for x in [11., 15.] {
                        for y in [-4., 0., 4.] {
                            p.circle_filled(c + vec2(x, y), 1., DIM);
                        }
                    }
                    let badge = Rect::from_center_size(c + vec2(44., 0.), vec2(34., 22.));
                    p.rect_filled(badge, RADIUS_COMPACT, SURFACE_INPUT);
                    let key = if i < 8 {
                        format!("F{}", i + 1)
                    } else {
                        "—".into()
                    };
                    p.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        key,
                        font(FONT_LABEL),
                        ACCENT,
                    );
                    if self.selected == i {
                        p.circle_filled(
                            c + vec2(r.width() - 46., 0.),
                            3.5,
                            Color32::from_rgb(117, 220, 178),
                        );
                    }
                    let toggle = hit(ui, lock, ("lock", i)).on_hover_text(if layout.locked {
                        "Unlock layout"
                    } else {
                        "Lock layout"
                    });
                    let p = ui.painter();
                    icon(
                        p,
                        if layout.locked { "lock" } else { "unlock" },
                        lock.center(),
                        16.,
                        if toggle.hovered() {
                            WHITE
                        } else if layout.locked {
                            ACCENT
                        } else {
                            DIM
                        },
                    );
                    if toggle.clicked() {
                        layout.locked = !layout.locked;
                        self.dirty = true;
                        self.switch |= self.selected == i;
                    }
                    if let Entry::Custom(name) = entry
                        && let Some(edit) = self.editing.as_mut().filter(|e| e.index == i)
                    {
                        let input = input(
                            ui,
                            label,
                            Id::new(("layout_rename", i)),
                            name,
                            "Layout name",
                            std::mem::take(&mut edit.focus),
                        );
                        if input.changed() {
                            self.error.clear()
                        }
                        if input.lost_focus() {
                            self.dirty = true;
                            self.editing = None
                        }
                    } else {
                        if rename {
                            p.rect_filled(label, 5, edit_highlight());
                        }
                        let end = label.right();
                        text(
                            &p.with_clip_rect(Rect::from_min_max(r.min, pos2(end, r.bottom()))),
                            c + vec2(73., 0.),
                            entry.name(),
                            FONT_ROW,
                            WHITE,
                        );
                    }
                    let p = ui.painter();
                    if let Some(from) = self.drag
                        && let Some(pt) = pointer
                        && r.expand(2.).contains(pt)
                        && ui.clip_rect().contains(pt)
                    {
                        dest = Some(i);
                        p.hline(
                            r.x_range(),
                            if i > from { r.bottom() } else { r.top() },
                            Stroke::new(2_f32, ACCENT),
                        );
                    }
                }
            });
        if let Some(from) = self.drag {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if !ui.input(|i| i.pointer.primary_down()) {
                if let Some(to) = dest
                    && ui.input(|i| i.pointer.primary_released())
                {
                    self.reorder(from, to)
                }
                self.drag = None;
            }
        }
        apply
    }
    fn detail(&self, ui: &mut Ui) {
        let l = &self.rows[self.selected].1;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 231.), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, RADIUS_TREE, SURFACE_CARD);
        let mut slots = vec![];
        let virtual_rect = rect(Pos2::ZERO, 2100., 1050.);
        l.tree
            .partition(virtual_rect, &l.off(), &mut slots, &mut vec![], &mut vec![]);
        for (k, slot) in slots {
            let transform = emath::RectTransform::from_to(virtual_rect, r.shrink(5.));
            let tile = transform.transform_rect(slot).shrink(2.);
            if !tile.is_positive() {
                continue;
            }
            p.rect_filled(
                tile,
                RADIUS_COMPACT,
                if k == Viewport {
                    SURFACE_SELECTED
                } else {
                    SURFACE_SETTINGS
                },
            );
            let label = tile.width() > 105. && tile.height() > 56.;
            let pen = p.with_clip_rect(tile);
            icon(
                &pen,
                k.glyph(),
                tile.center() - vec2(0., if label { 10. } else { 0. }),
                17.,
                ACCENT,
            );
            if label {
                pen.text(
                    tile.center() + vec2(0., 12.),
                    Align2::CENTER_CENTER,
                    k.title(),
                    font(12.),
                    TEXT_EXPLORER,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_layouts_reorder_delete_and_hotkeys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layouts.json");
        let mut old = serde_json::to_value(Dock::default()).unwrap();
        old.as_object_mut().unwrap().remove("order");
        old["saved"]["UltraWide"] = serde_json::to_value(Layout::default()).unwrap();
        let mut dock: Dock = serde_json::from_value(old).unwrap();
        dock.path = Some(path.clone());
        dock.open_manager();
        let mut m = dock.manager.take().unwrap();
        m.remove();
        assert_eq!(m.rows.len(), 2);
        m.restore();
        assert_eq!(m.rows.len(), 3);
        m.reorder(2, 0);
        m.reorder(1, 0);
        dock.commit(&m).unwrap();
        assert!(dock.saved.contains_key("UltraWide"));
        m.selected = 2;
        m.remove();
        for i in 0..7 {
            let mut l = Layout::default();
            for (j, p) in ALL.iter().enumerate() {
                if (i + 1) & (1 << j) != 0 {
                    l.hidden.insert(*p);
                }
            }
            m.add(&l);
        }
        dock.commit(&m).unwrap();
        let mut loaded: Dock = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(!loaded.saved.contains_key("UltraWide"));
        assert_eq!(loaded.entries()[0].name(), "Ultrawide");
        let ctx = Context::default();
        for (i, key) in KEYS.iter().enumerate() {
            let event = Event::Key {
                key: *key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let _ = ctx.run(
                RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ctx| loaded.shortcuts(ctx),
            );
            assert!(loaded.current == m.rows[i].1);
        }
    }
    #[test]
    fn header_opens_manager() {
        let ctx = Context::default();
        setup(&ctx);
        let d = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
        let mut editor = Editor {
            project: Some(p),
            ..Default::default()
        };
        let pos = pos2(if cfg!(windows) { 1111. } else { 1249. }, 18.);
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
            vec![],
        ] {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                },
                |ctx| editor.draw(ctx),
            );
        }
        assert!(editor.dock.managing());
    }
    #[test]
    fn ctrl_click_edits_custom_name_inline() {
        let mut dock = Dock::default();
        dock.saved.insert("Example".into(), Layout::default());
        dock.open_manager();
        let ctx = Context::default();
        setup(&ctx);
        let pos = pos2(395., 402.);
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let mouse = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: ctrl,
        };
        let mut frame = |events, modifiers| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ctx| dock.show_manager(ctx),
            );
        };
        frame(vec![], Modifiers::NONE);
        frame(vec![], Modifiers::NONE);
        frame(vec![Event::PointerMoved(pos)], ctrl);
        frame(vec![mouse(true)], ctrl);
        frame(vec![mouse(false)], ctrl);
        frame(vec![Event::Text("Changed".into())], Modifiers::NONE);
        let manager = dock.manager.as_ref().unwrap();
        assert_eq!(manager.selected, 2);
        assert!(manager.rows[2].0.name().contains("Changed"));
        assert!(dock.saved.contains_key("Example"));
    }
    #[test]
    fn new_layout_tracks_panel_changes_after_close_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layouts.json");
        let mut dock = Dock {
            path: Some(path.clone()),
            ..Default::default()
        };
        dock.open_manager();
        let ctx = Context::default();
        setup(&ctx);
        let pos = pos2(317., 564.);
        let click = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        for events in [
            vec![],
            vec![],
            vec![Event::PointerMoved(pos)],
            vec![click(true)],
            vec![click(false)],
            vec![],
        ] {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                },
                |ctx| dock.show_manager(ctx),
            );
        }
        let name = "Layout 1";
        assert!(dock.active == Some(Entry::Custom(name.into())));
        assert!(path.exists());
        dock.manager = None;
        dock.current.hidden.insert(Preview);
        if let Split(_, ratio, _) = &mut dock.current.tree {
            *ratio = 0.37;
        }
        dock.save();
        let mut loaded: Dock = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(loaded.saved[name] == dock.current);
        loaded.open_manager();
        assert_eq!(loaded.manager.take().unwrap().selected, 2);
        for key in [Key::F1, Key::F3] {
            let _ = ctx.run(
                RawInput {
                    events: vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ctx| loaded.shortcuts(ctx),
            );
            assert_eq!(loaded.visible(Preview), key == Key::F1);
        }
        assert!(loaded.current == dock.current);
    }
    #[test]
    fn editable_presets_and_window_state_survive_reload() {
        let mut dock = Dock {
            active: Some(Entry::Default),
            ..Default::default()
        };
        dock.current.hidden.insert(Explorer);
        dock.open_manager();
        let mut m = dock.manager.take().unwrap();
        assert!(m.rows[0].1.hidden.contains(&Explorer));
        m.rows[0].0 = Entry::Custom("Art".into());
        m.rows[0].1.locked = true;
        m.rows[0].1.windows.insert(
            Preview,
            Placement {
                origin: Some([-1240, 80]),
                size: [640., 480.],
                maximized: false,
            },
        );
        m.switch = true;
        dock.commit(&m).unwrap();
        let mut loaded: Dock = serde_json::from_slice(&serde_json::to_vec(&dock).unwrap()).unwrap();
        loaded.open_manager();
        assert!(loaded.current.locked);
        assert!(loaded.current.off().contains(&Preview));
        assert_eq!(loaded.current.windows[&Preview].origin, Some([-1240, 80]));
        assert_eq!(loaded.window(Preview, 1.).unwrap().1.resizable, Some(false));
        let mut m = loaded.manager.take().unwrap();
        m.add(&loaded.current);
        assert!(!m.rows[2].1.locked && m.rows[2].1.preset.is_none());
        m.rows[2].0 = Entry::Custom("Default".into());
        m.selected = 1;
        m.remove();
        loaded.commit(&m).unwrap();
        loaded.open_manager();
        let mut m = loaded.manager.take().unwrap();
        assert_eq!(m.rows.len(), 2);
        m.restore();
        m.restore();
        assert_eq!(m.rows.len(), 3);
        assert_eq!(m.rows[0].0.name(), "Default 2");
        assert_eq!(m.rows[1].0.name(), "Default");
        assert!(m.rows[1].1.windows.contains_key(&Preview));
        assert!(m.rows[0].1.windows.is_empty() && !m.rows[0].1.locked);
        assert_eq!(m.rows[2].0.name(), "Ultrawide");
    }
    #[test]
    fn lock_icon_does_not_activate_another_row() {
        let mut dock = Dock::default();
        dock.open_manager();
        let ctx = Context::default();
        setup(&ctx);
        let pos = pos2(611., 355.);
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
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                },
                |ctx| dock.show_manager(ctx),
            );
        }
        assert!(dock.saved["Ultrawide"].locked);
        assert!(!dock.current.locked);
        assert_eq!(dock.manager.unwrap().selected, 0);
    }
    #[test]
    fn manager_drag_and_close() {
        let mut dock = Dock::default();
        dock.open_manager();
        let ctx = Context::default();
        setup(&ctx);
        let frame = |d: &mut Dock, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                },
                |ctx| d.show_manager(ctx),
            );
        };
        let mouse = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let a = pos2(313., 308.);
        let b = pos2(313., 355.);
        frame(&mut dock, vec![]);
        frame(&mut dock, vec![]);
        frame(&mut dock, vec![Event::PointerMoved(a)]);
        frame(&mut dock, vec![mouse(a, true)]);
        frame(&mut dock, vec![Event::PointerMoved(b)]);
        frame(&mut dock, vec![mouse(b, false)]);
        assert_eq!(dock.manager.as_ref().unwrap().rows[0].0.name(), "Ultrawide");
        frame(
            &mut dock,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!dock.managing());
        assert_eq!(dock.entries()[0].name(), "Ultrawide");
    }
}
