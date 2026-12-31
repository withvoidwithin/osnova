mod assets;
mod docking;
use docking::Panel;
mod cameras;
mod settings;
mod welcome;
mod window;
fn profile_path(file: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("OSNOVA").join(file))
}
fn write_profile(path: &Path, value: &impl serde::Serialize) -> std::io::Result<()> {
    let parent = path.parent().unwrap();
    std::fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(tmp.as_file_mut(), value)?;
    tmp.persist(path)?;
    Ok(())
}
use crate::{
    model::{Architecture, Id as SpaceId, SpaceDrop},
    render::*,
    storage::Project,
    ui::*,
};
use eframe::egui::*;
use std::{collections::HashSet, path::Path};
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn run() -> eframe::Result<()> {
    let window = window::Settings::load();
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_decorations(!cfg!(windows))
            .with_inner_size(window.size)
            .with_min_inner_size([900., 650.])
            .with_icon(window_icon()),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "OSNOVA — Game Design IDE",
        opts,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Editor {
                window,
                ..Editor::startup()
            }))
        }),
    )
}
#[derive(Default)]
struct Form {
    name: String,
    design: String,
    assets: String,
    mode: Option<Architecture>,
}
struct Edit {
    id: SpaceId,
    text: String,
    focus: bool,
}
#[derive(Default)]
struct Editor {
    dock: docking::Dock,
    browser: assets::Browser,
    media: crate::media::Media,
    board: crate::nodes::Board,
    pending_text: Option<f64>,
    cameras: cameras::Cameras,
    window: window::Settings,
    settings: Option<settings::Draft>,
    welcome: bool,
    welcome_page: Option<welcome::Page>,
    recent: Vec<welcome::Recent>,
    project: Option<Project>,
    form: Option<Form>,
    pending_delete: Option<(SpaceId, usize)>,
    selected: Option<SpaceId>,
    space_query: String,
    closed: HashSet<SpaceId>,
    space_drag: Option<(SpaceId, HashSet<SpaceId>)>,
    edit: Option<Edit>,
    error: String,
    dirty: bool,
}
enum Action {
    New(Option<SpaceId>),
    Select(Option<SpaceId>),
    Rename(SpaceId),
    Delete(SpaceId),
    Toggle(SpaceId),
    Move(SpaceId, SpaceDrop),
}
fn choose(title: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .pick_folder()
        .map(|p| p.to_string_lossy().into_owned())
}
impl Editor {
    fn load(&mut self, result: Result<Project, String>) {
        match result {
            Ok(p) => {
                self.cameras.flush();
                *self = Self {
                    window: self.window,
                    project: Some(p),
                    recent: std::mem::take(&mut self.recent),
                    ..Self::default()
                };
                self.load_cameras();
                self.remember()
            }
            Err(e) => self.error = e,
        }
    }
    fn load_cameras(&mut self) {
        if let Some(p) = &self.project {
            self.dock = docking::Dock::load(p.data.id);
            self.browser.load(p);
            self.cameras =
                cameras::Cameras::load(profile_path(&format!("cameras/{}.json", p.data.id)));
        }
    }
    fn save(&mut self) {
        self.pending_text = None;
        let result = self.project.as_mut().unwrap().save();
        self.dirty = result.is_err();
        self.error = result.err().unwrap_or_default();
    }
    fn finish(&mut self, cancel: bool) {
        if let Some(edit) = self.edit.take()
            && !cancel
        {
            let p = self.project.as_mut().unwrap();
            p.data.rename(edit.id, &edit.text);
            self.save()
        }
    }
    fn action(&mut self, a: Action) {
        self.finish(false);
        let Some(p) = self.project.as_mut() else {
            return;
        };
        match a {
            Action::New(parent) => {
                self.space_query.clear();
                let mut ancestor = parent;
                while let Some(id) = ancestor {
                    self.closed.remove(&id);
                    ancestor = p.data.get(id).and_then(|s| s.parent);
                }
                let id = p.data.create(parent);
                self.selected = Some(id);
                self.edit = Some(Edit {
                    id,
                    text: p.data.get(id).unwrap().name.clone(),
                    focus: true,
                });
                self.save()
            }
            Action::Delete(id) => {
                self.pending_delete = Some((id, p.data.branch(id).len()));
            }
            Action::Rename(id) => {
                self.selected = Some(id);
                self.edit = Some(Edit {
                    id,
                    text: p.data.get(id).unwrap().name.clone(),
                    focus: true,
                });
            }
            Action::Select(id) => self.selected = id,
            Action::Move(id, destination) => {
                let changed = p.data.move_space(id, destination);
                if let SpaceDrop::Inside(parent) = destination {
                    self.closed.remove(&parent);
                }
                if changed {
                    self.save();
                }
            }
            Action::Toggle(id) => {
                if !self.closed.remove(&id) {
                    self.closed.insert(id);
                    // Never leave the active parent hidden behind a folded ancestor.
                    let mut ancestor = self.selected;
                    while let Some(ancestor_id) = ancestor {
                        if ancestor_id == id {
                            self.selected = Some(id);
                            break;
                        }
                        ancestor = p.data.get(ancestor_id).and_then(|s| s.parent);
                    }
                }
            }
        }
    }
    fn confirm_delete(&mut self, ctx: &Context, id: SpaceId, count: usize) {
        let Some(space) = self.project.as_ref().and_then(|p| p.data.get(id)) else {
            self.pending_delete = None;
            return;
        };
        let parent = space.parent;
        let mut confirm = false;
        let mut cancel = false;
        let dialog = Modal::new(Id::new("delete_space"))
            .frame(
                Frame::new()
                    .fill(SURFACE_DIALOG)
                    .stroke(Stroke::new(1_f32, LINE_DIALOG))
                    .corner_radius(RADIUS_DIALOG)
                    .inner_margin(24),
            )
            .backdrop_color(SURFACE_BACKDROP)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(360., 160.), Sense::hover());
                let p = ui.painter().clone();
                let at = |x, y| r.min + vec2(x, y);
                text(&p, at(0., 12.), "Delete space?", FONT_CONFIRM, WHITE);
                ui.scope_builder(
                    UiBuilder::new().max_rect(rect(at(0., 35.), 360., 26.)),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(&space.name)
                                    .font(font(FONT_BODY))
                                    .color(ACCENT),
                            )
                            .truncate(),
                        );
                    },
                );
                let warning = if count > 1 {
                    format!("Deleting {count} spaces. This cannot be undone.")
                } else {
                    "This action cannot be undone.".to_owned()
                };
                text(&p, at(0., 75.), &warning, FONT_ROW, DIM);
                p.hline(
                    r.x_range(),
                    at(0., 103.).y,
                    Stroke::new(1_f32, LINE_DIVIDER),
                );
                cancel = button(
                    ui,
                    rect(at(150., 122.), 100., 38.),
                    "cancel_delete",
                    "Cancel",
                    "",
                    false,
                )
                .clicked();
                let bounds = rect(at(260., 122.), 100., 38.);
                let delete = hit(ui, bounds, "confirm_delete");
                let tint = |a| {
                    let [r, g, b, _] = ACCENT_DANGER.to_array();
                    Color32::from_rgba_unmultiplied(r, g, b, a)
                };
                p.rect(
                    bounds,
                    RADIUS_TREE,
                    tint(if delete.hovered() || delete.has_focus() {
                        54
                    } else {
                        27
                    }),
                    Stroke::new(1_f32, tint(70)),
                    StrokeKind::Inside,
                );
                p.text(
                    bounds.center(),
                    Align2::CENTER_CENTER,
                    "Delete",
                    font(FONT_ROW),
                    ERROR,
                );
                confirm = delete.clicked();
            });
        if confirm {
            let removed = self.project.as_mut().unwrap().data.remove_branch(id);
            self.cameras.remove(&removed);
            self.closed.retain(|item| !removed.contains(item));
            if self.selected.is_some_and(|s| removed.contains(&s)) {
                self.selected = parent;
            }
            self.save();
        }
        if confirm || cancel || dialog.should_close() {
            self.pending_delete = None;
            ctx.request_repaint();
        }
    }
    fn workspace_form(&mut self, ui: &mut Ui, area: Rect) {
        let f = self.form.as_mut().unwrap();
        let bounds = Rect::from_center_size(area.center(), vec2(536., 480.));
        let p = ui.painter().clone();
        p.rect(
            bounds,
            RADIUS_CARD,
            SURFACE_CARD,
            Stroke::new(1_f32, LINE_BORDER),
            StrokeKind::Inside,
        );
        light(
            &p.with_clip_rect(bounds.shrink(5.)),
            bounds.min + vec2(24., 20.),
            vec2(260., 175.),
            LIGHT_FORM,
        );
        let pt = |x, y| bounds.min + vec2(x, y);
        icon(&p, "box", pt(42., 44.), 26., ACCENT);
        text(&p, pt(68., 43.), "New workspace", FONT_CREATE, WHITE);
        for (i, (caption, val, hint)) in [
            ("Workspace name", &mut f.name, "Untitled project"),
            ("Design folder", &mut f.design, "Folder for design data"),
            ("Assets folder", &mut f.assets, "Folder for original assets"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 92. + i as f32 * 78.;
            text(&p, pt(28., y), caption, FONT_LABEL, DIM);
            input(
                ui,
                rect(pt(28., y + 15.), if i == 0 { 480. } else { 430. }, 40.),
                Id::new(caption),
                val,
                hint,
                false,
            );
            if i != 0
                && button(
                    ui,
                    rect(pt(468., y + 15.), 40., 40.),
                    caption,
                    "",
                    "folder",
                    false,
                )
                .on_hover_text("Browse folders")
                .clicked()
                && let Some(path) = choose(caption)
            {
                *val = path
            }
        }
        text(&p, pt(28., 326.), "Architecture", FONT_LABEL, DIM);
        for (i, m) in [Architecture::Ecs, Architecture::Oop]
            .into_iter()
            .enumerate()
        {
            if button(
                ui,
                rect(pt(28. + i as f32 * 245., 341.), 235., 40.),
                m.label(),
                m.label(),
                "",
                f.mode == Some(m),
            )
            .on_hover_text(if i == 0 {
                "Entity Component System"
            } else {
                "Object-Oriented Programming"
            })
            .clicked()
            {
                f.mode = Some(m)
            }
        }
        p.hline(
            bounds.x_range(),
            bounds.min.y + 401.,
            Stroke::new(1_f32, LINE_DIVIDER),
        );
        let cancel = button(
            ui,
            rect(pt(28., 419.), 100., 40.),
            "cancel",
            "Cancel",
            "",
            false,
        )
        .clicked();
        if button(
            ui,
            rect(pt(311., 419.), 197., 40.),
            "create",
            "Create workspace",
            "plus",
            true,
        )
        .clicked()
        {
            let result = f
                .mode
                .ok_or("Choose ECS or OOP.".to_string())
                .and_then(|mode| {
                    Project::create(&f.name, Path::new(&f.design), Path::new(&f.assets), mode)
                });
            self.load(result)
        } else if cancel {
            self.form = None;
            self.error.clear()
        }
    }
    fn sidebar(&mut self, ui: &mut Ui, side: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(side, 0, SURFACE_EXPLORER);
        p.vline(
            side.right(),
            side.y_range(),
            Stroke::new(1_f32, LINE_DIVIDER),
        );
        let at = |x, y| side.min + vec2(x, y);
        if self.dirty {
            if button(
                ui,
                rect(at(16., 100. - LOGO_HEIGHT), side.width() - 32., 38.),
                "retry",
                "Retry save",
                "check",
                false,
            )
            .clicked()
            {
                self.save()
            }
            if button(
                ui,
                rect(at(16., 147. - LOGO_HEIGHT), side.width() - 32., 38.),
                "copy",
                "Save a copy",
                "folder",
                false,
            )
            .clicked()
                && let Some(dir) = choose("Save a copy to an unused design folder")
            {
                match self.project.as_mut().unwrap().save_copy(Path::new(&dir)) {
                    Ok(()) => {
                        self.dirty = false;
                        self.error.clear();
                        self.remember()
                    }
                    Err(e) => self.error = e,
                }
            }
        }
        let data = &self.project.as_ref().unwrap().data;
        let top = PANEL_HEADER + 9. + if self.dirty { 118. } else { 0. };
        let center = top + 16.;
        let badge = Rect::from_center_size(at(side.width() - 42., center), vec2(60., 24.));
        let title_rect = rect(at(8., center - 18.), badge.left() - side.left() - 14., 36.);
        let title = hit(ui, title_rect, "sidebar_home")
            .on_hover_text(format!("{}\nWorkspace home", data.name));
        let home_color = if title.hovered() || self.selected.is_none() {
            ACCENT
        } else {
            WHITE
        };
        if title.hovered() {
            p.rect_filled(title_rect, RADIUS_COMPACT, LIGHT_HOVER);
        }
        icon(&p, "home", at(21., center), 16., home_color);
        tree_label(
            &p,
            rect(at(35., center - 15.), title_rect.width() - 27., 30.),
            &data.name,
            18.,
            home_color,
        );
        let symbol = match data.architecture {
            Architecture::Ecs => "layers",
            Architecture::Oop => "box",
        };
        p.rect_filled(badge, RADIUS_COMPACT, SURFACE_SELECTED);
        let tile = Rect::from_center_size(badge.left_center() + vec2(12., 0.), Vec2::splat(20.));
        p.rect_filled(tile, 4, ACCENT.gamma_multiply(0.12));
        icon(&p, symbol, tile.center(), 16., ACCENT);
        let mut label = eframe::egui::text::LayoutJob::simple_singleline(
            data.architecture.label().into(),
            FontId::new(13., FontFamily::Name("heading".into())),
            TEXT_EXPLORER,
        );
        label.sections[0].format.extra_letter_spacing = 0.65;
        let glyphs = p.layout_job(label);
        let caption = badge.center() + vec2(10., 0.);
        p.galley(caption - glyphs.size() * 0.5, glyphs, TEXT_EXPLORER);
        let section = top + 57.;
        p.hline(
            side.x_range(),
            side.top() + section - 15.,
            Stroke::new(1_f32, LINE_DIVIDER),
        );
        let mut action = title.clicked().then_some(Action::Select(None));
        let heading = hit(
            ui,
            rect(at(8., section - 14.), side.width() - 44., 28.),
            "explorer",
        );
        let selected = self.selected;
        heading.context_menu(|ui| menu(ui, selected, None, &mut action));
        let add = hit(
            ui,
            rect(at(side.width() - 34., section - 13.), 26., 26.),
            "add",
        )
        .on_hover_text("New space");
        if add.hovered() {
            p.rect_filled(add.rect, RADIUS_COMPACT, LIGHT_HOVER);
        }
        icon(
            &p,
            "plus",
            add.rect.center(),
            16.,
            if add.hovered() { WHITE } else { DIM },
        );
        if add.clicked() {
            action = Some(Action::New(selected))
        }
        let field = rect(at(8., section + 15.), side.width() - 16., 26.);
        let id = ui.make_persistent_id("space_search");
        let focused = ui.memory(|m| m.has_focus(id));
        box_fill(&p, field, focused, ui.rect_contains_pointer(field));
        icon(
            &p,
            "search",
            field.left_center() + vec2(13., 0.),
            14.,
            if focused { ACCENT } else { DIM },
        );
        let search = ui.put(
            Rect::from_min_max(field.min + vec2(24., 4.), field.max - vec2(23., 3.)),
            TextEdit::singleline(&mut self.space_query)
                .id(id)
                .frame(false)
                .font(font(12.))
                .hint_text(RichText::new("Find space").color(DIM)),
        );
        if !self.space_query.is_empty() {
            let clear = hit(
                ui,
                rect(field.right_top() - vec2(23., 0.), 23., 26.),
                "clear_search",
            )
            .on_hover_text("Clear search");
            icon(
                &p,
                "x",
                clear.rect.center(),
                13.,
                if clear.hovered() { WHITE } else { DIM },
            );
            if clear.clicked()
                || ((focused || search.lost_focus()) && ui.input(|i| i.key_pressed(Key::Escape)))
            {
                self.space_query.clear();
                search.surrender_focus();
            }
        }
        let tree = Rect::from_min_max(at(8., section + 46.), side.max - vec2(8., 8.));
        if !tree.is_positive() {
            return;
        }
        let query = self.space_query.trim().to_lowercase();
        let filtering = !query.is_empty();
        let mut rows = if filtering {
            data.rows(&HashSet::new())
        } else {
            data.rows(&self.closed)
        };
        let mut parents = HashSet::new();
        let mut next = selected;
        let mut visible = HashSet::new();
        for (space, _, _) in rows.iter().rev() {
            if next == Some(space.id) {
                next = space.parent;
                parents.extend(next);
            }
            if filtering
                && (visible.contains(&space.id)
                    || space.name.to_lowercase().contains(&query)
                    || self.edit.as_ref().is_some_and(|e| e.id == space.id))
            {
                visible.insert(space.id);
                visible.extend(space.parent);
            }
        }
        if filtering {
            rows.retain(|(space, _, _)| visible.contains(&space.id));
            self.space_drag = None;
        }
        let empty = rows.is_empty();
        let mut destination = None;
        if self.space_drag.is_some()
            && ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|pt| heading.rect.contains(pt))
            })
        {
            destination = Some(SpaceDrop::Root);
            p.rect_stroke(
                heading.rect,
                RADIUS_TREE,
                Stroke::new(1_f32, ACCENT),
                StrokeKind::Inside,
            );
            text(&p, at(13., section), "Move to root", FONT_LABEL, ACCENT);
        } else {
            text(&p, at(13., section), "SPACES", FONT_LABEL, DIM);
        }
        let pointer = ui
            .input(|i| i.pointer.interact_pos())
            .filter(|p| tree.contains(*p));
        let can_drag = !filtering
            && self.pending_delete.is_none()
            && self.settings.is_none()
            && !self.dock.managing()
            && self.edit.is_none();
        if !can_drag || ui.input(|i| !i.focused) {
            self.space_drag = None;
        }
        let mut end_edit = None;
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        ui.scope_builder(UiBuilder::new().max_rect(tree), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut bottom = tree.top();
                    for (s, depth, children) in rows {
                        let (_, r) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
                        bottom = r.bottom();
                        if !ui.is_rect_visible(r)
                            && !self.edit.as_ref().is_some_and(|e| e.id == s.id)
                        {
                            continue;
                        }
                        let paint = ui.painter().clone();
                        let x = r.left() + 5. + tree_indent(depth, r.width());
                        let active = selected == Some(s.id);
                        let hot = ui.rect_contains_pointer(r);
                        let (glyph_color, label_color) = tree_row(
                            &paint,
                            r,
                            active,
                            hot,
                            parents.contains(&s.id),
                            (depth > 0).then_some(x - 7.),
                        );
                        let y = r.center().y;
                        if let Some((source, branch)) = &self.space_drag {
                            if *source == s.id {
                                paint.rect_filled(r, RADIUS_TREE, SURFACE_SELECTED);
                            }
                            if let Some(pt) =
                                pointer.filter(|p| r.intersect(ui.clip_rect()).contains(*p))
                                && !branch.contains(&s.id)
                            {
                                let edge = ROW_HEIGHT * 0.25;
                                destination =
                                    Some(if pt.y < r.top() + edge || pt.y > r.bottom() - edge {
                                        let before = pt.y < y;
                                        let line = if before {
                                            r.top() + 1.
                                        } else {
                                            r.bottom() - 1.
                                        };
                                        paint.hline(
                                            x..=r.right(),
                                            line,
                                            Stroke::new(2_f32, ACCENT),
                                        );
                                        paint.circle_filled(pos2(x, line), 3., ACCENT);
                                        if before {
                                            SpaceDrop::Before(s.id)
                                        } else {
                                            SpaceDrop::After(s.id)
                                        }
                                    } else {
                                        paint.rect(
                                            r,
                                            RADIUS_TREE,
                                            SURFACE_SELECTED,
                                            Stroke::new(1_f32, ACCENT),
                                            StrokeKind::Inside,
                                        );
                                        SpaceDrop::Inside(s.id)
                                    });
                            }
                        }
                        if children && !filtering {
                            let toggle = hit(
                                ui,
                                rect(pos2(x - 5., r.top()), 21., ROW_HEIGHT),
                                ("toggle", s.id),
                            );
                            if toggle.clicked() {
                                action = Some(Action::Toggle(s.id))
                            }
                            icon(
                                &paint,
                                if self.closed.contains(&s.id) {
                                    "chev"
                                } else {
                                    "down"
                                },
                                pos2(x + 5., y),
                                14.,
                                DIM,
                            );
                        }

                        if !active
                            && self.board.moving()
                            && ui.input(|i| {
                                i.pointer
                                    .interact_pos()
                                    .is_some_and(|p| r.intersect(ui.clip_rect()).contains(p))
                            })
                        {
                            self.board.drop_target = Some(s.id);
                            paint.rect(
                                r,
                                RADIUS_TREE,
                                SURFACE_SELECTED,
                                Stroke::new(1_f32, ACCENT),
                                StrokeKind::Inside,
                            );
                        }
                        icon(&paint, "tree", pos2(x + 22., y), 15., glyph_color);
                        let label = Rect::from_min_max(
                            pos2(x + 36., r.top()),
                            pos2(r.right() - 13., r.bottom()),
                        );
                        if let Some(ed) = self.edit.as_mut().filter(|e| e.id == s.id) {
                            let first = std::mem::take(&mut ed.focus);
                            if first {
                                ui.scroll_to_rect(r, None);
                            }
                            let resp = input(
                                ui,
                                label,
                                Id::new(("name", s.id)),
                                &mut ed.text,
                                "New Space",
                                first,
                            );
                            if !first
                                && (resp.lost_focus()
                                    || resp.clicked_elsewhere()
                                    || ui.input(|i| {
                                        i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)
                                    }))
                            {
                                end_edit = Some(escape)
                            }
                        } else {
                            let mut row = r;
                            if children && !filtering {
                                row.min.x = x + 16.
                            }
                            let resp = ui
                                .interact(
                                    row,
                                    ui.make_persistent_id(("row", s.id)),
                                    Sense::click_and_drag(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if can_drag && resp.drag_started_by(PointerButton::Primary) {
                                self.space_drag = Some((s.id, data.branch(s.id)));
                                ui.ctx().request_repaint();
                            }
                            if resp.hovered() && ui.input(|i| i.modifiers.ctrl) {
                                paint.rect_filled(label, 5, edit_highlight());
                                ui.ctx().set_cursor_icon(CursorIcon::Text);
                            }
                            tree_label(&paint, label, &s.name, 12., label_color);
                            if resp.clicked() && ui.input(|i| i.modifiers.ctrl) {
                                action = Some(Action::Rename(s.id))
                            } else if resp.clicked() || resp.secondary_clicked() {
                                action = Some(Action::Select(Some(s.id)))
                            }
                            resp.context_menu(|ui| menu(ui, Some(s.id), Some(s.id), &mut action));
                            resp.on_hover_text(&s.name);
                        }
                    }
                    if self.space_drag.is_some()
                        && let Some(pt) = pointer
                    {
                        if pt.y >= bottom {
                            destination = Some(SpaceDrop::Root);
                            ui.painter().hline(
                                tree.x_range(),
                                bottom + 1.,
                                Stroke::new(2_f32, ACCENT),
                            );
                            text(
                                ui.painter(),
                                pos2(tree.left() + 8., bottom + 18.),
                                "Move to root",
                                FONT_LABEL,
                                ACCENT,
                            );
                        }
                        let speed = (tree.top() + 22. - pt.y).max(0.)
                            - (pt.y - tree.bottom() + 22.).max(0.);
                        if speed != 0. {
                            ui.scroll_with_delta(vec2(0., speed));
                            ui.ctx().request_repaint();
                        }
                    }
                    let rest = ui.available_rect_before_wrap().intersect(tree);
                    if rest.height() > 1. {
                        let bg = hit(ui, rest, "empty");
                        bg.context_menu(|ui| menu(ui, selected, None, &mut action));
                        if empty {
                            text(
                                ui.painter(),
                                rest.min + vec2(10., 19.),
                                if filtering {
                                    "No matches"
                                } else {
                                    "Use + to add a space"
                                },
                                FONT_ROW,
                                DIM,
                            )
                        }
                    }
                });
        });
        if let Some((id, _)) = &self.space_drag {
            ui.ctx().set_cursor_icon(if destination.is_some() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::NotAllowed
            });
            if ui.input(|i| !i.pointer.primary_down()) {
                if let Some(target) = destination
                    && ui.input(|i| i.pointer.primary_released())
                {
                    action = Some(Action::Move(*id, target));
                }
                self.space_drag = None;
                ui.ctx().request_repaint();
            }
        }
        if let Some(cancel) = end_edit {
            self.finish(cancel)
        }
        if let Some(a) = action {
            self.action(a);
            ui.ctx().request_repaint()
        }
    }
}
fn menu(
    ui: &mut Ui,
    parent: Option<SpaceId>,
    target: Option<SpaceId>,
    action: &mut Option<Action>,
) {
    context_style(ui);
    if context_item(ui, "plus", "New Space", "", true).clicked() {
        *action = Some(Action::New(parent));
        ui.close_menu()
    }
    if let Some(id) = target
        && context_item(ui, "rename", "Rename", "", true).clicked()
    {
        *action = Some(Action::Rename(id));
        ui.close_menu()
    }
    if let Some(id) = target {
        ui.separator();
        if context_item(ui, "trash", "Delete Space", "", true).clicked() {
            *action = Some(Action::Delete(id));
            ui.close_menu()
        }
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // On Windows, maximizing during creation can leave a normal-sized maximized window.
        if ctx.cumulative_pass_nr() == 0 && self.window.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        } else {
            ctx.input(|i| self.window.observe(i.viewport()));
        }
        self.draw(ctx)
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.cameras.flush();
        self.window.save();
    }
}
impl Editor {
    fn panel(&mut self, ui: &mut Ui, k: Panel, area: Rect, percent: &mut String) {
        let mut body = area.shrink2(vec2(10., 6.));
        body.min.y += PANEL_HEADER;
        let r = if matches!(k, Panel::Assets | Panel::Preview) {
            body
        } else {
            area
        };
        if !r.is_positive() {
            return;
        }
        ui.scope_builder(UiBuilder::new().id_salt(k).max_rect(r), |ui| {
            ui.set_clip_rect(r);
            let ctx = &ui.ctx().clone();
            if ui.input(|i| i.pointer.interact_pos().is_some_and(|p| area.contains(p))) {
                self.browser
                    .focus(ui, matches!(k, Panel::Assets | Panel::Preview));
            }
            match k {
                Panel::Explorer => self.sidebar(ui, area),
                Panel::Assets => self.browser.show(
                    ui,
                    self.project.as_ref().unwrap(),
                    &mut self.media,
                    self.selected.is_some() && self.dock.visible(Panel::Viewport),
                ),
                Panel::Preview => self.browser.preview(ui, &mut self.media),
                Panel::Viewport => {
                    let canvas =
                        Rect::from_min_max(area.min + vec2(0., PANEL_HEADER + HEADER), area.max);
                    let p = ui.painter().clone();
                    p.hline(
                        canvas.x_range(),
                        canvas.top(),
                        Stroke::new(1_f32, LINE_DIVIDER),
                    );
                    let home = hit(
                        ui,
                        rect(area.min + vec2(12., PANEL_HEADER), 32., HEADER),
                        "workspace_home",
                    )
                    .on_hover_text("Workspace home");
                    if home.hovered() {
                        p.rect_filled(home.rect, RADIUS_COMPACT, LIGHT_SUBTLE);
                    }
                    icon(&p, "home", home.rect.center(), 18., DIM);
                    if home.clicked() {
                        self.action(Action::Select(None));
                        ctx.request_repaint();
                    }
                    let data = &self.project.as_ref().unwrap().data;
                    let mut path = vec![];
                    let mut space = self.selected.and_then(|id| data.get(id));
                    while let Some(s) = space {
                        path.push((Some(s.id), s.name.as_str()));
                        space = s.parent.and_then(|id| data.get(id));
                    }

                    let mut navigate = None;
                    ui.scope_builder(
                        UiBuilder::new().max_rect(rect(
                            area.min + vec2(44., PANEL_HEADER),
                            (canvas.width() - 52.).max(1.),
                            HEADER,
                        )),
                        |ui| {
                            ui.spacing_mut().interact_size.y = HEADER;
                            ScrollArea::horizontal()
                                .id_salt(("path", self.selected))
                                .stick_to_right(true)
                                .scroll_bar_visibility(
                                    scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.;
                                        for (i, (id, name)) in path.into_iter().rev().enumerate() {
                                            if i > 0 {
                                                ui.add_sized(
                                                    [12., HEADER],
                                                    Label::new(
                                                        RichText::new("/")
                                                            .font(font(FONT_ROW))
                                                            .color(DIM),
                                                    ),
                                                );
                                            }
                                            let current = id == self.selected;
                                            let width =
                                                p.layout_no_wrap(
                                                    name.to_owned(),
                                                    font(FONT_ROW),
                                                    WHITE,
                                                )
                                                .size()
                                                .x + 12.;
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(width, HEADER),
                                                Sense::hover(),
                                            );
                                            let mut color = WHITE;
                                            if !current {
                                                let response = hit(ui, r, ("crumb", id));
                                                color = if response.hovered() {
                                                    ui.painter().rect_filled(
                                                        r,
                                                        RADIUS_COMPACT,
                                                        LIGHT_SUBTLE,
                                                    );
                                                    ACCENT
                                                } else {
                                                    DIM
                                                };
                                                if response.clicked() {
                                                    navigate = Some(id);
                                                }
                                            }
                                            text(
                                                ui.painter(),
                                                r.left_center() + vec2(6., 0.),
                                                name,
                                                FONT_ROW,
                                                color,
                                            );
                                        }
                                    });
                                });
                        },
                    );
                    if let Some(target) = navigate {
                        self.action(Action::Select(target));
                        ctx.request_repaint();
                    }
                    {
                        let enabled = self.settings.is_none()
                            && !self.dock.managing()
                            && self.pending_delete.is_none()
                            && !ctx.memory(|m| m.any_popup_open())
                            && !self.browser.busy();
                        let fit =
                            Rect::from_center_size(canvas.max - vec2(36., 36.), Vec2::splat(38.));
                        let over_fit = self.selected.is_some() && ui.rect_contains_pointer(fit);
                        let enabled = enabled && !over_fit;
                        let view = self.cameras.frame(ctx, self.selected, canvas, enabled);
                        view.grid(&p, canvas);
                        let project = self.project.as_mut().unwrap();
                        let mut changed = ui
                            .scope_builder(UiBuilder::new().max_rect(canvas), |ui| {
                                ui.set_clip_rect(canvas);
                                let enabled = enabled && self.edit.is_none();
                                if let Some(space) = self.selected {
                                    *percent = format!("{:.0}%    /    ", 100. * view.zoom);
                                    if ui.input(|i| {
                                        i.pointer.secondary_clicked()
                                            || i.pointer.primary_released()
                                    }) || ctx.memory(|m| m.any_popup_open())
                                    {
                                        self.board.asset = self.browser.chosen();
                                    }
                                    let changed = self.board.show(
                                        ui,
                                        canvas,
                                        view,
                                        project,
                                        space,
                                        enabled,
                                        crate::nodes::Images {
                                            media: &mut self.media,
                                            insert: &mut self.browser.insert,
                                        },
                                    );
                                    if let Some((root, path)) = self.board.reveal.take() {
                                        if !self.browser.reveal_image(root, &path) {
                                            self.error = "Image is not in the asset index.".into();
                                        }
                                        ctx.request_repaint();
                                    }
                                    changed
                                } else {
                                    let origin = canvas.min + vec2(46., 50.);
                                    let p = p.with_clip_rect(canvas);
                                    icon(&p, "layers", origin + vec2(9., 0.), 18., ACCENT);
                                    text(&p, origin + vec2(27., 0.), "Workspace", FONT_LABEL, DIM);
                                    text(
                                        &p.with_clip_rect(Rect::from_min_max(
                                            canvas.min,
                                            canvas.max - vec2(92., 0.),
                                        )),
                                        origin + vec2(0., 46.),
                                        &project.data.name,
                                        FONT_HOME,
                                        WHITE,
                                    );
                                    self.board.home(ui, canvas, project, enabled)
                                }
                            })
                            .inner;
                        if let Some(space) = self.selected {
                            let button =
                                hit(ui, fit, "fit_content").on_hover_text("Center and fit content");
                            p.rect_filled(
                                fit,
                                RADIUS_TREE,
                                if button.hovered() {
                                    SURFACE_SELECTED
                                } else {
                                    SURFACE_TOOLBAR
                                },
                            );
                            p.rect_stroke(
                                fit,
                                RADIUS_TREE,
                                Stroke::new(1_f32, LINE_STRONG),
                                StrokeKind::Inside,
                            );
                            icon(
                                &p,
                                "fit",
                                fit.center(),
                                20.,
                                if button.hovered() { ACCENT } else { WHITE },
                            );
                            if button.clicked() {
                                let bounds = self.board.bounds(ctx, project, space);
                                self.cameras.fit(space, canvas, bounds);
                                ctx.request_repaint();
                            }
                        }
                        if enabled
                            && let Some(target) = self.board.drop_target
                            && ctx.input(|i| i.pointer.primary_released())
                        {
                            let dest = self.cameras.saved(target);
                            let center =
                                ((canvas.center() - dest.origin(canvas)) / dest.zoom).to_pos2();
                            match self.board.drop_on(ctx, project, target, center) {
                                Ok(bounds) => {
                                    self.selected = Some(target);
                                    self.cameras.focus(target, canvas, bounds);
                                    changed = true;
                                }
                                Err(e) => self.error = e,
                            }
                        }
                        if let Some(e) = self.board.transfer_error.take() {
                            self.error = e;
                        }
                        if changed {
                            self.pending_text = Some(ctx.input(|i| i.time) + 0.4);
                            ctx.request_repaint();
                        }
                    }
                }
            }
        });
    }
    fn draw(&mut self, ctx: &Context) {
        if let Some(t) = self.pending_text {
            let remaining = t - ctx.input(|i| i.time);
            if remaining <= 0.
                || ctx.input(|i| {
                    i.viewport().close_requested()
                        || i.pointer.any_pressed()
                        || i.key_pressed(Key::Escape)
                })
            {
                self.save();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.finish(false);
            if self.dirty {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose)
            }
        }
        if !self.browser.busy()
            && !self.dock.managing()
            && !ctx.wants_keyboard_input()
            && self.pending_delete.is_none()
            && self.settings.is_none()
            && !self.welcome
            && self.edit.is_none()
            && self.form.is_none()
        {
            if self.space_drag.is_none()
                && !ctx.memory(|m| m.any_popup_open())
                && !ctx.input(|i| i.pointer.any_down())
            {
                self.dock.shortcuts(ctx);
            }
            if self.space_drag.is_some() {
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.space_drag = None;
                }
            } else if self.board.active() {
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.board.cancel_cut();
                    self.board.clear();
                }
            } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.selected = None
            }
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let b = ui.max_rect();
            let canvas = Rect::from_min_max(pos2(SIDE, HEADER), b.max - vec2(0., STATUS_HEIGHT));
            let p = ui.painter().clone();
            let screen = (self.welcome, self.form.is_some());
            let mut percent = String::new();
            background(&p, b);
            self.title_bar(ui, b);
            if self.welcome {
                self.cameras.frame(ctx, None, canvas, false);
                let area = Rect::from_min_max(b.min, pos2(b.right(), canvas.bottom()));
                let content = Rect::from_min_max(area.min + vec2(0., LOGO_HEIGHT), area.max);
                crate::canvas::View::default().grid(&p, content);
                if self.form.is_some() {
                    self.workspace_form(ui, area)
                } else {
                    self.show_welcome(ui, if area.height() < 620. { content } else { area })
                }
            } else {
                self.board.drop_target = None;
                let slots = self.dock.slots(
                    ui,
                    Rect::from_min_max(
                        b.min + vec2(0., LOGO_HEIGHT),
                        pos2(b.right(), canvas.bottom()),
                    ),
                );
                for k in [
                    Panel::Explorer,
                    Panel::Assets,
                    Panel::Preview,
                    Panel::Viewport,
                ] {
                    if let Some((_, area)) = slots.iter().find(|(id, _)| *id == k) {
                        self.panel(ui, k, *area, &mut percent);
                    } else if let Some((id, builder)) = self.dock.window(k, ctx.pixels_per_point())
                    {
                        ctx.show_viewport_immediate(id, builder, |child, _| {
                            if !self.dock.observe_window(k, child) {
                                return;
                            }
                            CentralPanel::default()
                                .frame(Frame::NONE)
                                .show(child, |ui| {
                                    self.panel(ui, k, ui.max_rect(), &mut percent);
                                    if child.input(|i| !i.events.is_empty()) {
                                        child.request_repaint_of(ViewportId::ROOT);
                                    }
                                });
                        });
                    }
                }
            }
            if screen != (self.welcome, self.form.is_some()) {
                ctx.request_repaint();
            }
            let status = Rect::from_min_max(pos2(0., canvas.bottom()), b.max);
            p.rect_filled(status, 0, SURFACE_STATUS);
            p.hline(
                status.x_range(),
                status.top(),
                Stroke::new(1_f32, LINE_DIVIDER),
            );
            let note = if self.error.is_empty() && self.pending_text.is_some() {
                "Saving…".to_owned()
            } else if self.error.is_empty() && self.edit.is_some() {
                "Enter to confirm    /    Esc to cancel rename".to_owned()
            } else if self.error.is_empty() {
                if let Some(pr) = &self.project {
                    format!("Saved    /    {} spaces", pr.data.spaces.len())
                } else {
                    "Ready".into()
                }
            } else {
                format!(
                    "{}{}",
                    if self.dirty { "Unsaved  /  " } else { "" },
                    self.error
                )
            };
            text(
                &p.with_clip_rect(Rect::from_min_max(status.min, status.max - vec2(206., 0.))),
                pos2(20., status.center().y),
                &note,
                FONT_LABEL,
                if self.error.is_empty() { DIM } else { ERROR },
            );
            p.text(
                status.right_center() - vec2(18., 0.),
                Align2::RIGHT_CENTER,
                format!("{percent}OSNOVA   /   {VERSION}"),
                font(FONT_STATUS),
                DIM,
            );
        });
        #[cfg(windows)]
        if !self.window.maximized {
            window::resize_edges(ctx);
        }
        self.cameras.tick(ctx);
        self.show_settings(ctx);
        self.dock.show_manager(ctx);
        if !self.welcome
            && !self.dock.managing()
            && self.settings.is_none()
            && self.pending_delete.is_none()
            && let Some(p) = &mut self.project
        {
            self.browser.dialogs(ctx, p, &mut self.media);
        }

        if let Some((id, count)) = self.pending_delete {
            self.confirm_delete(ctx, id, count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::welcome::Recent;
    use super::*;

    #[test]
    fn default_panels_and_image_placement() {
        let ctx = Context::default();
        setup(&ctx);
        let d = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
        let space = p.data.create(None);
        let root = p.data.assets[0].id;
        let mut editor = Editor {
            project: Some(p),
            selected: Some(space),
            ..Default::default()
        };
        editor.browser.insert = Some(crate::model::ImageNode::new(
            root,
            "missing.png".into(),
            [0.; 2],
            [120., 60.],
        ));
        for _ in 0..3 {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    ..Default::default()
                },
                |ctx| editor.draw(ctx),
            );
        }
        let images = &editor.project.as_ref().unwrap().data.spaces[0]
            .content
            .images;
        assert_eq!(images.len(), 1);
        assert!(images[0].position[0] > 0.);
    }
    #[test]
    fn navigation_and_confirmed_branch_deletion() {
        let ctx = Context::default();
        setup(&ctx);
        let mut editor = Editor {
            dock: docking::Dock::canvas_fixture(),
            welcome: true,
            ..Default::default()
        };
        let frame = |editor: &mut Editor, events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                editor.draw(ctx);
            });
        };
        let press = |e: &mut Editor, pos: Pos2, button: PointerButton| {
            frame(e, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    e,
                    vec![Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                )
            }
        };
        let click = |e: &mut Editor, pos| press(e, pos, PointerButton::Primary);
        click(&mut editor, pos2(244., 292.));
        assert!(editor.form.is_some());
        click(&mut editor, pos2(450., 590.));
        assert!(editor.form.is_none());
        let d = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
        let id = p.data.create(None);
        editor.recent.push(Recent {
            name: p.data.name.clone(),
            dir: p.dir.clone(),
        });
        editor.project = Some(p);
        editor.welcome = false;
        let p = editor.project.as_mut().unwrap();
        let node = crate::model::TextNode::new([10000., -9000.]);
        p.new_text(node.id, "Example".into());
        p.data.spaces[0].content.texts.push(node);
        frame(&mut editor, vec![]);
        click(&mut editor, pos2(110., 190.));
        assert_eq!(editor.selected, Some(id));
        click(&mut editor, pos2(1244., 748.));
        let area = rect(pos2(270., 84.), 1010., 700.);
        let view = editor.cameras.frame(&ctx, Some(id), area, false);
        let bounds = editor
            .board
            .bounds(&ctx, editor.project.as_mut().unwrap(), id);
        assert!(
            area.center()
                .distance(view.origin(area) + bounds.center().to_vec2() * view.zoom)
                < 0.1
        );
        click(&mut editor, pos2(600., 460.));
        assert_eq!(
            editor.selected,
            Some(id),
            "canvas click must preserve active space"
        );
        click(&mut editor, pos2(40., 18.));
        assert!(editor.welcome);
        click(&mut editor, pos2(639., 417.));
        assert!(editor.settings.is_some());
        assert_eq!(editor.selected, Some(id));
        editor.settings = None;
        frame(&mut editor, vec![]);
        click(&mut editor, pos2(320., 406.));
        assert!(!editor.welcome);
        assert_eq!(editor.selected, Some(id));
        click(&mut editor, pos2(40., 18.));
        assert!(editor.welcome);
        click(&mut editor, pos2(1118., 144.));
        assert!(!editor.welcome);
        assert_eq!(editor.selected, Some(id));
        let project = editor.project.as_mut().unwrap();
        let child = project.data.create(Some(id));
        project.data.create(Some(child));
        let other = project.data.create(None);
        editor.save();
        editor.selected = Some(child);
        frame(&mut editor, vec![]);
        click(&mut editor, pos2(330., 72.));
        assert_eq!(editor.selected, Some(id));
        click(&mut editor, pos2(48., 86.));
        assert_eq!(editor.selected, None);
        editor.selected = Some(child);
        click(&mut editor, pos2(298., 72.));
        assert!(editor.selected.is_none());
        let request = |e: &mut Editor| {
            press(e, pos2(100., 223.), PointerButton::Secondary);
            frame(e, vec![]);
            click(e, pos2(150., 313.));
            frame(e, vec![]);
            assert_eq!(e.pending_delete, Some((child, 2)));
        };
        request(&mut editor);
        click(&mut editor, pos2(660., 471.));
        assert!(editor.pending_delete.is_none());
        assert_eq!(Project::open(d.path()).unwrap().data.spaces.len(), 4);
        request(&mut editor);
        click(&mut editor, pos2(770., 471.));
        assert_eq!(editor.selected, Some(id));
        let saved = Project::open(d.path()).unwrap();
        assert_eq!(
            saved.data.spaces.iter().map(|s| s.id).collect::<Vec<_>>(),
            [id, other]
        );
    }

    #[test]
    fn explorer_drag_branch() {
        let ctx = Context::default();
        setup(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let assets = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", dir.path(), assets.path(), Architecture::Ecs).unwrap();
        let first = p.data.create(None);
        let second = p.data.create(None);
        let child = p.data.create(Some(second));
        p.save().unwrap();
        let mut e = Editor {
            dock: docking::Dock::canvas_fixture(),
            selected: Some(child),
            project: Some(p),
            ..Default::default()
        };
        let mut drag = |from: f32, to: f32| {
            let start = pos2(105., from);
            let end = pos2(105., to);
            let button = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            for events in [
                vec![],
                vec![Event::PointerMoved(start)],
                vec![button(start, true)],
                vec![Event::PointerMoved(end)],
                vec![button(end, false)],
            ] {
                let input = RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| e.draw(ctx));
            }
            assert_eq!(e.selected, Some(child));
            Project::open(dir.path()).unwrap().data
        };
        let row = 172. + ROW_HEIGHT * 0.5;
        let w = drag(row + ROW_HEIGHT, row);
        assert_eq!(w.get(second).unwrap().parent, Some(first));
        let w = drag(row, row + 2. * ROW_HEIGHT);
        assert_eq!(w.get(first).unwrap().parent, None);
        let w = drag(row + ROW_HEIGHT, 550.);
        assert_eq!(w.get(second).unwrap().parent, None);
        let w = drag(row + ROW_HEIGHT, 175.);
        assert_eq!(w.spaces[0].id, second);
        assert_eq!(w.get(child).unwrap().parent, Some(second));
    }
    #[test]
    fn node_group_transfer() {
        let ctx = Context::default();
        setup(&ctx);
        let d = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
        let space = p.data.create(None);
        let b = crate::model::TextNode::new([130., 152.]);
        let id = b.id;
        p.data.spaces[0].content.texts.push(b);
        p.new_text(id, "Sample".into());
        let second = crate::model::TextNode::new([130., 272.]);
        let id2 = second.id;
        p.data.spaces[0].content.texts.push(second);
        p.new_text(id2, "Second".into());
        let target = p.data.create(None);
        p.save().unwrap();
        let mut e = Editor {
            dock: docking::Dock::canvas_fixture(),
            project: Some(p),
            selected: Some(space),
            ..Default::default()
        };
        let frame = |e: &mut Editor, events: Vec<Event>, modifiers| {
            let input = RawInput {
                screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                events,
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| e.draw(ctx));
        };
        let click = |e: &mut Editor, pos, modifiers| {
            frame(e, vec![Event::PointerMoved(pos)], modifiers);
            for pressed in [true, false] {
                frame(
                    e,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers,
                    }],
                    modifiers,
                );
            }
        };
        let key = |key, modifiers| Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            physical_key: None,
        };
        let plain = Modifiers::NONE;
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        frame(&mut e, vec![], plain);

        let drag = |e: &mut Editor, from: Pos2, to: Pos2| {
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: plain,
            };
            frame(e, vec![Event::PointerMoved(from)], plain);
            frame(e, vec![button(from, true)], plain);
            frame(e, vec![Event::PointerMoved(to)], plain);
            frame(e, vec![button(to, false)], plain);
        };
        drag(&mut e, pos2(350., 226.), pos2(830., 421.));
        frame(&mut e, vec![Event::Copy], ctrl);
        frame(
            &mut e,
            vec![Event::Paste("OSNOVA node selection".into())],
            ctrl,
        );
        let nodes = &e.project.as_ref().unwrap().data.spaces[0].content.texts;
        assert_eq!(nodes.len(), 3);
        let copy = nodes[2].id;
        assert_ne!(copy, id);
        assert_eq!(
            e.project.as_mut().unwrap().read_text(copy).unwrap(),
            "Sample"
        );
        frame(&mut e, vec![key(Key::Delete, plain)], plain);
        click(&mut e, pos2(500., 306.), plain);
        click(&mut e, pos2(500., 426.), Modifiers::SHIFT);
        drag(&mut e, pos2(500., 306.), pos2(510., 316.));
        let nodes = &e.project.as_ref().unwrap().data.spaces[0].content.texts;
        assert_eq!(nodes[0].position, [140., 162.]);
        assert_eq!(nodes[1].position, [140., 282.]);
        frame(&mut e, vec![Event::Cut], ctrl);
        frame(&mut e, vec![key(Key::Escape, plain)], plain);
        assert_eq!(
            e.project.as_ref().unwrap().data.spaces[0]
                .content
                .texts
                .len(),
            2
        );
        frame(
            &mut e,
            vec![Event::Paste("OSNOVA node selection".into())],
            ctrl,
        );
        assert_eq!(
            e.project.as_ref().unwrap().data.spaces[0].content.texts[0].position,
            [140., 162.]
        );
        frame(&mut e, vec![key(Key::A, ctrl)], ctrl);
        frame(&mut e, vec![Event::Copy], ctrl);
        click(&mut e, pos2(105., 188. + ROW_HEIGHT), plain);
        frame(
            &mut e,
            vec![Event::Paste("OSNOVA node selection".into())],
            ctrl,
        );
        let copied = &e.project.as_ref().unwrap().data.spaces[1].content.texts;
        assert_eq!(copied.len(), 2);
        assert_ne!(copied[1].id, id2);
        assert_eq!(copied[1].position[1] - copied[0].position[1], 120.);
        frame(&mut e, vec![key(Key::Delete, plain)], plain);
        click(&mut e, pos2(105., 188.), plain);
        frame(&mut e, vec![key(Key::A, ctrl)], ctrl);
        frame(&mut e, vec![Event::Cut], ctrl);
        click(&mut e, pos2(105., 188. + ROW_HEIGHT), plain);
        assert_eq!(e.selected, Some(target));
        frame(&mut e, vec![Event::PointerMoved(pos2(700., 410.))], plain);
        frame(
            &mut e,
            vec![Event::Paste("OSNOVA node selection".into())],
            ctrl,
        );
        let p = e.project.as_mut().unwrap();
        assert!(p.data.spaces[0].content.texts.is_empty());
        assert_eq!(p.data.spaces[1].content.texts[1].id, id2);
        p.save().unwrap();
        drag(&mut e, pos2(700., 350.), pos2(105., 188.));
        assert_eq!(e.selected, Some(space));
        e.save();
        let mut saved = Project::open(d.path()).unwrap();
        assert!(saved.data.spaces[1].content.texts.is_empty());
        assert_eq!(saved.data.spaces[0].content.texts[0].id, id);
        assert_eq!(saved.read_text(id2).unwrap(), "Second");
        let from = d.path().join(format!("spaces/{space}.json"));
        let dest = d.path().join(format!("spaces/{target}.json"));
        let original = std::fs::read(&from).unwrap();
        let moved = std::mem::take(&mut saved.data.spaces[0].content.texts);
        saved.data.spaces[1].content.texts = moved;
        std::fs::write(&dest, "external").unwrap();
        assert!(saved.save().is_err());
        assert_eq!(std::fs::read(&from).unwrap(), original);
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "external");
    }
    #[test]
    fn text_node_markdown_interaction() {
        let ctx = Context::default();
        setup(&ctx);
        let d = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let mut p = Project::create("Test", d.path(), a.path(), Architecture::Ecs).unwrap();
        let space = p.data.create(None);
        let b = crate::model::TextNode::new([130., 152.]);
        let id = b.id;
        p.data.spaces[0].content.texts.push(b);
        p.new_text(id, "Sample".into());
        p.save().unwrap();
        let mut e = Editor {
            dock: docking::Dock::canvas_fixture(),
            project: Some(p),
            selected: Some(space),
            ..Default::default()
        };
        let frame = |e: &mut Editor, events: Vec<Event>, modifiers| {
            let input = RawInput {
                screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                events,
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| e.draw(ctx));
        };
        let click = |e: &mut Editor, pos, modifiers| {
            frame(e, vec![Event::PointerMoved(pos)], modifiers);
            for pressed in [true, false] {
                frame(
                    e,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers,
                    }],
                    modifiers,
                );
            }
        };
        let key = |key, modifiers| Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            physical_key: None,
        };
        let plain = Modifiers::NONE;
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        frame(&mut e, vec![], plain);
        click(&mut e, pos2(500., 266.), plain);
        frame(&mut e, vec![Event::Text("bad".into())], plain);
        assert_eq!(e.project.as_mut().unwrap().read_text(id).unwrap(), "Sample");
        click(&mut e, pos2(500., 266.), ctrl);
        frame(&mut e, vec![key(Key::A, ctrl)], ctrl);
        frame(&mut e, vec![Event::Text("Test".into())], plain);
        assert_eq!(e.project.as_mut().unwrap().read_text(id).unwrap(), "Test");
        frame(&mut e, vec![key(Key::A, ctrl)], ctrl);
        frame(&mut e, vec![], plain);
        click(&mut e, pos2(715., 741.), plain);
        frame(&mut e, vec![key(Key::Escape, plain)], plain);
        assert_eq!(e.selected, Some(space));
        assert_eq!(
            Project::open(d.path()).unwrap().read_text(id).unwrap(),
            "**Test**"
        );
        click(&mut e, pos2(500., 266.), plain);
        frame(&mut e, vec![key(Key::D, ctrl)], ctrl);
        assert_eq!(
            e.project.as_ref().unwrap().data.spaces[0]
                .content
                .texts
                .len(),
            2
        );
        frame(&mut e, vec![key(Key::Delete, plain)], plain);
        assert_eq!(
            e.project.as_ref().unwrap().data.spaces[0]
                .content
                .texts
                .len(),
            1
        );

        e.project.as_mut().unwrap().data.spaces[0].content.texts[0].sizing =
            crate::model::Sizing::Fixed;
        frame(&mut e, vec![], plain);
        click(&mut e, pos2(680., 254.), plain);
        assert_eq!(
            e.project.as_ref().unwrap().data.spaces[0].content.texts[0].sizing,
            crate::model::Sizing::AutoHeight
        );
        click(&mut e, pos2(710., 254.), plain);
        assert!(e.board.is_raw(id));
        frame(&mut e, vec![Event::Text("!".into())], plain);
        assert!(
            e.project
                .as_mut()
                .unwrap()
                .read_text(id)
                .unwrap()
                .contains('!')
        );
        frame(&mut e, vec![key(Key::Escape, plain)], plain);
        frame(&mut e, vec![], plain);
        click(&mut e, pos2(500., 280.), plain);
        frame(&mut e, vec![Event::Text("?".into())], plain);
        assert!(
            e.project
                .as_mut()
                .unwrap()
                .read_text(id)
                .unwrap()
                .contains('?')
        );
        click(&mut e, pos2(740., 254.), plain);
        assert!(
            e.project.as_ref().unwrap().data.spaces[0]
                .content
                .texts
                .is_empty()
        );
    }

    #[test]
    fn explorer_and_home_edit_modifiers() {
        let ctx = Context::default();
        setup(&ctx);
        let mut p = Project::in_memory();
        let space = p.data.create(None);
        let mut e = Editor {
            dock: docking::Dock::canvas_fixture(),
            project: Some(p),
            ..Default::default()
        };
        let frame = |e: &mut Editor, events: Vec<Event>, modifiers| {
            let input = RawInput {
                screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                events,
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| e.draw(ctx));
        };
        let click = |e: &mut Editor, pos, modifiers| {
            frame(e, vec![Event::PointerMoved(pos)], modifiers);
            for pressed in [true, false] {
                frame(
                    e,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers,
                    }],
                    modifiers,
                );
            }
        };
        let key = |key, modifiers| Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            physical_key: None,
        };
        let plain = Modifiers::NONE;
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        frame(&mut e, vec![], plain);

        click(&mut e, pos2(74., 154.), plain);
        frame(&mut e, vec![Event::Text("missing".into())], plain);
        assert_eq!(e.space_query, "missing");
        click(&mut e, pos2(105., 188.), plain);
        assert_eq!(e.selected, None);
        click(&mut e, pos2(74., 154.), plain);
        frame(&mut e, vec![key(Key::Escape, plain)], plain);
        assert!(e.space_query.is_empty());
        let data = &mut e.project.as_mut().unwrap().data;
        let child = data.create(Some(space));
        data.spaces.last_mut().unwrap().name = "Nested".into();
        e.closed.insert(space);
        e.space_query = "neST".into();
        frame(&mut e, vec![], plain);
        click(&mut e, pos2(105., 188. + ROW_HEIGHT), plain);
        assert_eq!(e.selected, Some(child));
        assert!(e.closed.contains(&space));
        e.space_query.clear();
        frame(&mut e, vec![], plain);
        let row = pos2(105., 188.);
        click(&mut e, row, plain);
        click(&mut e, row, plain);
        assert!(e.edit.is_none());
        assert_eq!(e.selected, Some(space));
        click(&mut e, row, ctrl);
        assert_eq!(e.edit.as_ref().map(|ed| ed.id), Some(space));
        frame(&mut e, vec![], plain);
        frame(&mut e, vec![key(Key::Escape, plain)], plain);
        assert!(e.edit.is_none());
        click(&mut e, pos2(298., 72.), plain);
        frame(&mut e, vec![], plain);
        assert_eq!(e.selected, None);
        click(&mut e, pos2(500., 286.), plain);
        assert!(!e.board.active());
        click(&mut e, pos2(1216., 180.), plain);
        assert!(e.board.active());
        assert!(e.project.as_ref().unwrap().data.home_text.is_none());
        frame(&mut e, vec![key(Key::Escape, plain)], plain);
        click(&mut e, pos2(1216., 180.), plain);
        click(&mut e, pos2(500., 286.), ctrl);
        frame(&mut e, vec![Event::Text("Home".into())], plain);
        let p = e.project.as_mut().unwrap();
        let id = p.data.home_text.unwrap();
        assert_eq!(p.read_text(id).unwrap(), "Home");
        assert!(p.data.spaces[0].content.texts.is_empty());
    }
}
