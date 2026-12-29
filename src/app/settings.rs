use super::*;
use crate::model::AssetRoot;
use std::{collections::BTreeMap, path::PathBuf};

pub(super) struct Draft {
    name: String,
    architecture: Architecture,
    roots: Vec<AssetRoot>,
    paths: BTreeMap<SpaceId, PathBuf>,
    message: String,
    merged: bool,
}
impl From<&Project> for Draft {
    fn from(p: &Project) -> Self {
        let roots = p.data.assets.clone();
        let mut paths = p.paths.clone();
        paths.retain(|id, _| roots.iter().any(|r| r.id == *id));
        Self {
            name: p.data.name.clone(),
            architecture: p.data.architecture,
            roots,
            paths,
            message: String::new(),
            merged: assets::preference(p.data.id)
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default(),
        }
    }
}
pub(super) fn dialog(id: &str) -> Modal {
    Modal::new(Id::new(id))
        .frame(
            Frame::new()
                .fill(SURFACE_DIALOG)
                .stroke(Stroke::new(1_f32, LINE_DIALOG))
                .corner_radius(RADIUS_DIALOG)
                .inner_margin(24),
        )
        .backdrop_color(SURFACE_BACKDROP)
}
pub(super) fn dialog_style(ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = 30.;
    ui.spacing_mut().button_padding = vec2(8., 4.);
    ui.visuals_mut().widgets.inactive.weak_bg_fill = SURFACE_SETTINGS;
    ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_SETTINGS_HOVER;
    ui.visuals_mut().extreme_bg_color = SURFACE_INPUT;
}
fn action(ui: &mut Ui, area: Rect, glyph: &'static str, tip: &str, enabled: bool) -> bool {
    let response = ui.interact(
        area,
        ui.id().with(glyph),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && response.hovered();
    let primary = glyph == "save";
    let p = ui.painter();
    let fill = match (primary, hot) {
        (true, true) => ACCENT,
        (true, false) => SURFACE_SELECTION,
        (_, true) => SURFACE_SETTINGS_HOVER,
        _ if glyph == "x" => Color32::TRANSPARENT,
        _ => SURFACE_SETTINGS,
    };
    p.rect_filled(area, RADIUS_COMPACT, fill);
    let tint = if !enabled {
        DIM.gamma_multiply(0.45)
    } else if glyph == "trash" {
        ERROR
    } else if primary || hot {
        WHITE
    } else {
        TEXT_EXPLORER
    };
    icon(p, glyph, area.center(), 17., tint);
    let response = response.on_hover_text(tip);
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn line(ui: &mut Ui, height: f32) -> Rect {
    ui.allocate_space(vec2(ui.available_width(), height)).1
}
fn caption(ui: &Ui, at: Pos2, label: &str) {
    text(ui.painter(), at, label, 12., DIM);
}
impl Editor {
    pub(super) fn show_settings(&mut self, ctx: &Context) {
        let Some(mut d) = self.settings.take() else {
            return;
        };
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        let modal = dialog("workspace_settings_modal").show(ctx, |ui| {
            ui.set_width(648.);
            dialog_style(ui);
            ui.spacing_mut().item_spacing.y = 6.;
            let head = line(ui, 32.);
            icon(
                ui.painter(),
                "gear",
                head.left_center() + vec2(11., 0.),
                22.,
                ACCENT,
            );
            text(
                ui.painter(),
                head.left_center() + vec2(32., 0.),
                "Workspace Settings",
                FONT_DIALOG,
                WHITE,
            );
            cancel = action(
                ui,
                rect(head.right_top() - vec2(32., 0.), 32., 32.),
                "x",
                "Discard changes",
                true,
            );
            ui.add_space(6.);
            let labels = line(ui, 18.);
            caption(ui, labels.left_center(), "Workspace name");
            caption(ui, labels.right_center() - vec2(146., 0.), "Architecture");
            let row = line(ui, 34.);
            input(
                ui,
                rect(row.min, row.width() - 160., 34.),
                ui.id().with("workspace_name"),
                &mut d.name,
                "Workspace name",
                false,
            );
            let modes = rect(row.right_top() - vec2(146., 0.), 146., 34.);
            ui.painter()
                .rect_filled(modes, RADIUS_COMPACT, SURFACE_INPUT);
            for (i, mode) in [Architecture::Ecs, Architecture::Oop]
                .into_iter()
                .enumerate()
            {
                let area = rect(modes.min + vec2(3. + i as f32 * 71., 3.), 69., 28.);
                let resp = hit(ui, area, ("architecture", i));
                if resp.clicked() {
                    d.architecture = mode;
                }
                let active = d.architecture == mode;
                if active || resp.hovered() {
                    ui.painter().rect_filled(
                        area,
                        RADIUS_COMPACT,
                        if active {
                            SURFACE_SELECTION
                        } else {
                            SURFACE_HOVERED
                        },
                    );
                }
                ui.painter().text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    mode.label(),
                    font(13.),
                    if active { WHITE } else { TEXT_EXPLORER },
                );
            }
            let file = line(ui, 20.);
            icon(
                ui.painter(),
                "doc",
                file.left_center() + vec2(8., 0.),
                15.,
                DIM,
            );
            let filename = project
                .file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let label = rect(file.min + vec2(21., 0.), file.width() - 166., 20.);
            text(
                &ui.painter().with_clip_rect(label),
                label.left_center(),
                &filename,
                12.,
                DIM,
            );
            ui.interact(label, ui.id().with("file_path"), Sense::hover())
                .on_hover_text(project.file.display().to_string());
            ui.painter().text(
                file.right_center(),
                Align2::RIGHT_CENTER,
                "OSNOVA Format 1",
                font(12.),
                ACCENT,
            );
            ui.add_space(6.);
            ui.separator();
            ui.add_space(4.);
            let dirs = line(ui, 32.);
            icon(
                ui.painter(),
                "folder",
                dirs.left_center() + vec2(10., 0.),
                19.,
                ACCENT,
            );
            text(
                ui.painter(),
                dirs.left_center() + vec2(28., 0.),
                "Asset Directories",
                FONT_SUBHEADING,
                WHITE,
            );
            if action(
                ui,
                rect(dirs.right_top() - vec2(32., 0.), 32., 32.),
                "plus",
                "Add directory",
                true,
            ) {
                let mut n = d.roots.len() + 1;
                while d.roots.iter().any(|r| r.name == format!("Assets {n}")) {
                    n += 1;
                }
                d.roots.push(AssetRoot::new(format!("Assets {n}")));
            }
            let columns = line(ui, 18.);
            caption(ui, columns.left_center(), "Shared name");
            caption(ui, columns.left_center() + vec2(184., 0.), "Local path");
            let mut remove = None;
            ScrollArea::vertical()
                .max_height(190.)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if d.roots.is_empty() {
                        ui.label(RichText::new("No directories connected").color(DIM));
                    }
                    for root in &mut d.roots {
                        ui.push_id(root.id, |ui| {
                            let row = line(ui, 32.);
                            input(
                                ui,
                                rect(row.min, 172., 32.),
                                ui.id().with("directory_name"),
                                &mut root.name,
                                "Directory name",
                                false,
                            );
                            let path = d.paths.get(&root.id);
                            let label = path
                                .map(|p| {
                                    p.to_string_lossy().trim_start_matches(r"\\?\").to_string()
                                })
                                .unwrap_or("Not mapped".into());
                            let local = rect(row.min + vec2(184., 0.), row.width() - 306., 32.);
                            ui.painter()
                                .rect_filled(local, RADIUS_COMPACT, SURFACE_INPUT);
                            let inner = local.shrink2(vec2(10., 0.));
                            let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                                label.clone(),
                                font(12.),
                                if path.is_some() { TEXT_EXPLORER } else { DIM },
                            );
                            job.wrap =
                                eframe::egui::text::TextWrapping::truncate_at_width(inner.width());
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(
                                inner.left_center() - vec2(0., g.size().y * 0.5),
                                g,
                                DIM,
                            );
                            ui.interact(local, ui.id().with("path"), Sense::hover())
                                .on_hover_text(label);
                            let slot =
                                |i: f32| rect(row.right_top() - vec2(32. + i * 38., 0.), 32., 32.);
                            if action(ui, slot(2.), "folder", "Browse for a local folder", true)
                                && let Some(path) = rfd::FileDialog::new().pick_folder()
                            {
                                match path.canonicalize() {
                                    Ok(path) if path != project.dir => {
                                        d.paths.insert(root.id, path);
                                        d.message.clear();
                                    }
                                    _ => {
                                        d.message =
                                            "Choose a folder other than the design folder.".into()
                                    }
                                }
                            }
                            if action(
                                ui,
                                slot(1.),
                                "minus",
                                "Clear this local path",
                                d.paths.contains_key(&root.id),
                            ) {
                                d.paths.remove(&root.id);
                            }
                            if action(
                                ui,
                                slot(0.),
                                "trash",
                                "Remove shared directory entry. Files stay on disk.",
                                true,
                            ) {
                                remove = Some(root.id);
                            }
                        });
                    }
                });
            if let Some(id) = remove {
                d.roots.retain(|r| r.id != id);
                d.paths.remove(&id);
            }
            let merge = line(ui, 30.);
            let response = hit(ui, rect(merge.min, 322., 30.), "merge_folders");
            if response.clicked() {
                d.merged = !d.merged;
            }
            let switch = rect(merge.min + vec2(0., 6.), 32., 18.);
            let p = ui.painter();
            p.rect_filled(
                switch,
                9,
                if d.merged {
                    SURFACE_SELECTION
                } else if response.hovered() {
                    SURFACE_HOVERED
                } else {
                    SURFACE_SETTINGS
                },
            );
            p.circle_filled(
                switch.center() + vec2(if d.merged { 7. } else { -7. }, 0.),
                6.,
                if d.merged || response.hovered() {
                    WHITE
                } else {
                    DIM
                },
            );
            text(
                p,
                merge.left_center() + vec2(42., 0.),
                "Merge matching folders in Asset Browser",
                13.,
                TEXT_EXPLORER,
            );
            if !d.message.is_empty() {
                ui.label(RichText::new(&d.message).color(ACCENT));
            }
            ui.separator();
            ui.add_space(5.);
            let footer = line(ui, 34.);
            #[cfg(windows)]
            {
                if action(
                    ui,
                    rect(footer.min, 34., 34.),
                    "link",
                    "Associate .osnova files with this app",
                    true,
                ) {
                    d.message = associate()
                        .err()
                        .unwrap_or_else(|| "Registered for this Windows user.".into());
                }
                caption(
                    ui,
                    footer.left_center() + vec2(44., 0.),
                    ".osnova file association",
                );
            }
            save = action(
                ui,
                rect(footer.right_top() - vec2(48., 0.), 48., 34.),
                "save",
                "Save workspace settings",
                true,
            );
        });
        if save {
            let data = &mut project.data;
            let old = (
                std::mem::replace(&mut data.name, d.name.trim().to_owned()),
                std::mem::replace(&mut data.assets, d.roots),
            );
            if let Err(e) = data.validate() {
                d.message = e;
                d.roots = std::mem::replace(&mut data.assets, old.1);
                data.name = old.0;
            } else {
                data.architecture = d.architecture;
                project.paths = d.paths;
                if let Some(path) = assets::preference(project.data.id) {
                    let _ = write_profile(&path, &d.merged);
                }
                self.browser.merged = d.merged;
                self.browser.refresh(project);
                self.media = crate::media::Media::default();
                self.save();
                if !self.dirty {
                    self.remember();
                }
                return;
            }
        }
        if !cancel && !modal.should_close() {
            self.settings = Some(d);
        }
    }
}
#[cfg(windows)]
fn associate() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = format!("\"{}\" \"%1\"", exe.display());
    for (key, value) in [
        (r"OSNOVA.Workspace\shell\open\command", command.as_str()),
        ("OSNOVA.Workspace", "OSNOVA Workspace"),
        (".osnova", "OSNOVA.Workspace"),
    ] {
        let result = std::process::Command::new(
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows folder")?)
                .join("System32/reg.exe"),
        )
        .args([
            "add",
            &format!(r"HKCU\Software\Classes\{key}"),
            "/ve",
            "/d",
            value,
            "/f",
        ])
        .creation_flags(0x08000000)
        .status();
        if !result.is_ok_and(|s| s.success()) {
            return Err("Could not register the file association.".into());
        }
    }
    Ok(())
}
