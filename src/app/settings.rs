use super::*;
use crate::model::AssetRoot;
use std::{collections::BTreeMap, path::PathBuf};

pub(super) struct Draft {
    name: String,
    architecture: Architecture,
    roots: Vec<AssetRoot>,
    paths: BTreeMap<SpaceId, PathBuf>,
    message: String,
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
        }
    }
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
        let modal = Modal::new(Id::new("workspace_settings_modal"))
            .frame(
                Frame::new()
                    .fill(SURFACE_DIALOG)
                    .stroke(Stroke::new(1_f32, LINE_DIALOG))
                    .corner_radius(RADIUS_DIALOG)
                    .inner_margin(24),
            )
            .backdrop_color(SURFACE_BACKDROP)
            .show(ctx, |ui| {
                ui.set_width(600.);
                ui.spacing_mut().interact_size.y = 30.;
                ui.spacing_mut().button_padding = vec2(8., 4.);
                ui.visuals_mut().widgets.inactive.weak_bg_fill = SURFACE_SETTINGS;
                ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_SETTINGS_HOVER;
                ui.visuals_mut().extreme_bg_color = SURFACE_INPUT;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Workspace Settings").font(font(FONT_DIALOG)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("OSNOVA Format 1").color(ACCENT));
                    });
                });
                ui.add_space(12.);
                ui.label(RichText::new("Workspace name").color(DIM));
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut d.name).desired_width(422.));
                    for mode in [Architecture::Ecs, Architecture::Oop] {
                        ui.selectable_value(&mut d.architecture, mode, mode.label());
                    }
                });
                ui.add(
                    Label::new(
                        RichText::new(
                            project
                                .file
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy(),
                        )
                        .color(DIM),
                    )
                    .truncate(),
                )
                .on_hover_text(project.file.display().to_string());
                ui.add_space(12.);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Asset Directories").font(font(FONT_SUBHEADING)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("+ Add directory").clicked() {
                            let mut n = d.roots.len() + 1;
                            while d.roots.iter().any(|r| r.name == format!("Assets {n}")) {
                                n += 1;
                            }
                            d.roots.push(AssetRoot::new(format!("Assets {n}")));
                        }
                    });
                });
                ui.label(
                    RichText::new("Directory names are shared. Each computer uses its own paths.")
                        .color(DIM),
                );
                let mut remove = None;
                ScrollArea::vertical().max_height(190.).show(ui, |ui| {
                    for root in &mut d.roots {
                        ui.push_id(root.id, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(TextEdit::singleline(&mut root.name).desired_width(133.));
                                let path = d.paths.get(&root.id);
                                let label = path
                                    .map(|p| {
                                        p.to_string_lossy().trim_start_matches(r"\\?\").to_string()
                                    })
                                    .unwrap_or("Not mapped".into());
                                ui.add_sized(
                                    [210., 30.],
                                    Label::new(RichText::new(&label).color(DIM)).truncate(),
                                )
                                .on_hover_text(&label);
                                if ui.button("Browse").clicked()
                                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                                {
                                    match path.canonicalize() {
                                        Ok(path) if path != project.dir => {
                                            d.paths.insert(root.id, path);
                                            d.message.clear();
                                        }
                                        _ => {
                                            d.message =
                                                "Choose a folder other than the design folder."
                                                    .into()
                                        }
                                    }
                                }
                                if ui
                                    .button("Clear")
                                    .on_hover_text("Clear this local path")
                                    .clicked()
                                {
                                    d.paths.remove(&root.id);
                                }
                                if ui
                                    .button("Remove")
                                    .on_hover_text("Remove shared entry. Files stay on disk.")
                                    .clicked()
                                {
                                    remove = Some(root.id);
                                }
                            });
                        });
                    }
                });
                if let Some(id) = remove {
                    d.roots.retain(|r| r.id != id);
                    d.paths.remove(&id);
                }
                ui.add_space(12.);
                ui.separator();
                #[cfg(windows)]
                if ui.button("Associate .osnova files with this app").clicked() {
                    d.message = associate()
                        .err()
                        .unwrap_or_else(|| "Registered for this Windows user.".into());
                }
                if !d.message.is_empty() {
                    ui.label(RichText::new(&d.message).color(ACCENT));
                }
                ui.add_space(8.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    save = ui
                        .add_sized([90., 32.], Button::new("Save").fill(SURFACE_SELECTION))
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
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
