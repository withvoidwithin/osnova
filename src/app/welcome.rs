use super::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
pub(super) struct Recent {
    pub(super) name: String,
    pub(super) dir: PathBuf,
}

impl Editor {
    pub(super) fn startup() -> Self {
        let recent = profile_path("recent.json")
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut editor = Self {
            recent,
            welcome: true,
            ..Default::default()
        };
        if let Some(file) = std::env::args_os().nth(1) {
            editor.load(Project::open(Path::new(&file)));
            return editor;
        }
        if let Some(first) = editor.recent.first() {
            match Project::open(&first.dir) {
                Ok(p) => {
                    editor.recent[0].dir = p.dir.clone();
                    editor.recent[0].name = p.data.name.clone();
                    editor.project = Some(p);
                    editor.welcome = false;
                }
                Err(e) => editor.error = e,
            }
        }
        editor.load_cameras();
        editor
    }
    pub(super) fn remember(&mut self) {
        let Some(p) = &self.project else { return };
        self.recent.retain(|entry| entry.dir != p.dir);
        self.recent.insert(
            0,
            Recent {
                name: p.data.name.clone(),
                dir: p.dir.clone(),
            },
        );
        self.recent.truncate(5);
        if let Some(path) = profile_path("recent.json")
            && let Err(e) = write_profile(&path, &self.recent)
        {
            self.error = format!("Could not update recent workspaces: {e}")
        }
    }
    pub(super) fn show_welcome(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.painter().clone();
        let panel =
            Rect::from_center_size(area.center(), vec2((area.width() - 80.).min(1000.), 550.));
        let pt = |x, y| panel.min + vec2(x, y);
        let width = panel.width();
        let left = width * 0.52;
        let half = (left - 12.) / 2.;
        let right = left + 54.;
        let rw = width - right;
        icon(&p, "logo", pt(26., 30.), 52., Color32::WHITE);
        text(&p, pt(68., 17.), "OSNOVA", FONT_WELCOME, WHITE);
        text(&p, pt(69., 46.), "Game Design IDE", FONT_ROW, DIM);
        let has_project = self.project.is_some();
        let about_x = width - 110. - if has_project { 52. } else { 0. };
        if button(
            ui,
            rect(pt(about_x, 10.), 110., 40.),
            "about",
            "About",
            "info",
            false,
        )
        .clicked()
        {
            self.welcome_page = Some(Page::About);
        }
        p.hline(
            panel.x_range(),
            pt(0., 87.).y,
            Stroke::new(1_f32, LINE_BORDER),
        );
        text(&p, pt(0., 135.), "Workspaces", FONT_WORKSPACES, WHITE);
        text(&p, pt(right, 135.), "News & updates", FONT_DIALOG, WHITE);
        let news = rect(pt(right, 164.), rw, 196.);
        let resp = hit(ui, news, "news");
        p.rect(
            news,
            RADIUS_NEWS,
            SURFACE_NEWS,
            Stroke::new(1_f32, if resp.hovered() { ACCENT } else { LINE_NEWS }),
            StrokeKind::Inside,
        );
        let glow = p.with_clip_rect(news.shrink(2.));
        light(
            &glow,
            news.right_top() + vec2(-40., 40.),
            vec2(235., 210.),
            LIGHT_NEWS,
        );
        let mark = news.right_top() + vec2(-54., 51.);
        for i in 0..3 {
            let offset = vec2(6. * i as f32, -7. * i as f32);
            let tile = Rect::from_center_size(mark - offset, vec2(54., 39.));
            p.rect(
                tile,
                RADIUS_TAG,
                SURFACE_NEWS_BADGE,
                Stroke::new(1_f32, ACCENT.gamma_multiply(0.55)),
                StrokeKind::Inside,
            );
            if i == 2 {
                icon(&p, "image", tile.center(), 21., ACCENT);
            }
        }
        let at = |x, y| news.min + vec2(x, y);
        text(
            &p,
            at(22., 28.),
            &format!("OSNOVA   /   {VERSION}"),
            FONT_LABEL,
            ACCENT,
        );
        text(&p, at(22., 64.), "Image Nodes", FONT_WORDMARK, WHITE);
        text(
            &p,
            at(22., 100.),
            "Crop and rotate on the canvas.",
            FONT_ROW,
            DIM,
        );
        text(
            &p,
            at(22., 121.),
            "Search spaces in Explorer.",
            FONT_ROW,
            DIM,
        );
        text(&p, at(22., 165.), "Read release notes", FONT_ROW, ACCENT);
        icon(&p, "arrow", at(164., 165.), 16., ACCENT);
        if resp.clicked() {
            self.welcome_page = Some(Page::Notes);
        }
        for (i, (glyph, label, url)) in [
            ("branch", "GitHub repository", Some(REPO)),
            ("history", "Releases on GitHub", Some(RELEASES)),
            ("heart", "Support development", None),
        ]
        .into_iter()
        .enumerate()
        {
            let row = rect(pt(right, 384. + i as f32 * 54.), rw, 50.);
            let color = if let Some(url) = url {
                let link = hit(ui, row, ("link", i)).on_hover_text(url);
                if link.clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(url));
                }
                if link.hovered() {
                    p.rect_filled(row, RADIUS_RECENT, LIGHT_SUBTLE);
                }
                icon(&p, "arrow", row.right_center() - vec2(16., 0.), 16., DIM);
                WHITE
            } else {
                p.text(
                    row.right_center() - vec2(9., 0.),
                    Align2::RIGHT_CENTER,
                    "Coming soon",
                    font(FONT_STATUS),
                    DIM,
                );
                DIM
            };
            icon(&p, glyph, row.left_center() + vec2(17., 0.), 18., DIM);
            text(
                &p,
                row.left_center() + vec2(41., 0.),
                label,
                FONT_ROW,
                color,
            );
            if i < 2 {
                p.hline(
                    row.x_range(),
                    row.bottom() + 2.,
                    Stroke::new(1_f32, LIGHT_HOVER),
                );
            }
        }
        if button(
            ui,
            rect(pt(0., 164.), half, 46.),
            "new",
            "New workspace",
            "plus",
            true,
        )
        .clicked()
        {
            self.form = Some(Form::default());
            self.error.clear()
        }
        if button(
            ui,
            rect(pt(half + 12., 164.), half, 46.),
            "open",
            "Open workspace",
            "folder",
            false,
        )
        .on_hover_text("Select a .osnova workspace file")
        .clicked()
            && let Some(dir) = rfd::FileDialog::new()
                .add_filter("OSNOVA workspace", &["osnova"])
                .pick_file()
        {
            self.load(Project::open(&dir));
            return;
        }
        text(&p, pt(0., 250.), "Recent workspaces", FONT_ROW, DIM);
        if self.recent.is_empty() {
            p.text(
                pt(left / 2., 340.),
                Align2::CENTER_CENTER,
                "No recent workspaces",
                font(FONT_BODY),
                DIM,
            );
        }
        let mut open = None;
        for (i, entry) in self.recent.iter().enumerate() {
            let r = rect(pt(0., 274. + i as f32 * 55.), left, 52.);
            let active = self.project.as_ref().is_some_and(|pr| pr.dir == entry.dir);
            let path = entry.dir.display().to_string();
            let gear = Rect::from_center_size(r.right_center() - vec2(22., 0.), Vec2::splat(36.));
            let settings = hit(ui, gear, ("settings", i)).on_hover_text("Workspace Settings");
            let resp = hit(
                ui,
                Rect::from_min_max(r.min, pos2(gear.left(), r.bottom())),
                ("recent", i),
            )
            .on_hover_text(&path);
            if active || resp.hovered() {
                box_fill(&p, r, active, resp.hovered())
            }
            icon(&p, "box", r.left_center() + vec2(20., 0.), 19., ACCENT);
            let label = p.with_clip_rect(r.shrink2(vec2(42., 0.)));
            text(&label, r.min + vec2(42., 16.), &entry.name, FONT_ROW, WHITE);
            text(
                &label,
                r.min + vec2(42., 36.),
                path.trim_start_matches(r"\\?\"),
                FONT_STATUS,
                DIM,
            );
            if settings.hovered() {
                p.rect_filled(gear, RADIUS_COMPACT, LIGHT_HOVER);
            }
            icon(
                &p,
                "gear",
                gear.center(),
                19.,
                if settings.hovered() { ACCENT } else { DIM },
            );
            if resp.clicked() || settings.clicked() {
                open = Some((active, entry.dir.clone(), settings.clicked()));
            }
        }
        if self.project.is_some()
            && button(
                ui,
                rect(pt(width - 40., 10.), 40., 40.),
                "back",
                "",
                "x",
                false,
            )
            .on_hover_text("Return to workspace")
            .clicked()
        {
            self.welcome = false;
            self.error.clear()
        }
        if let Some((active, dir, settings)) = open {
            if !active {
                match Project::open(&dir) {
                    Ok(project) => self.load(Ok(project)),
                    Err(e) => {
                        self.error = e;
                        return;
                    }
                }
            }
            self.welcome = settings;
            if active {
                self.error.clear();
            }
            if settings {
                self.settings = self.project.as_ref().map(settings::Draft::from);
            }
        }
        if let Some(page) = self.welcome_page {
            self.welcome_page = page.show(ui.ctx());
        }
    }
}

const REPO: &str = "https://github.com/withvoidwithin/osnova";
const RELEASES: &str = "https://github.com/withvoidwithin/osnova/releases";
const GPL: &str = include_str!("../../LICENSE");
const MANROPE: &str = include_str!("../../assets/fonts/OFL.txt");

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Page {
    About,
    Gpl,
    License,
    Notes,
}
impl Page {
    fn show(self, ctx: &Context) -> Option<Self> {
        let mut next = Some(self);
        let modal = Modal::new(Id::new("welcome_info"))
            .frame(
                Frame::new()
                    .fill(SURFACE_DIALOG)
                    .stroke(Stroke::new(1_f32, LINE_DIALOG))
                    .corner_radius(RADIUS_DIALOG)
                    .inner_margin(24),
            )
            .backdrop_color(SURFACE_BACKDROP)
            .show(ctx, |ui| self.contents(ui, &mut next));
        if modal.should_close() { None } else { next }
    }
    fn contents(self, ui: &mut Ui, next: &mut Option<Self>) {
        ui.set_width(510.);
        let (head, _) = ui.allocate_exact_size(vec2(510., 40.), Sense::hover());
        let p = ui.painter().clone();
        let title = match self {
            Self::About => "About OSNOVA",
            Self::Gpl => "GNU General Public License",
            Self::License => "Third-party licenses",
            Self::Notes => "Release notes",
        };
        text(&p, head.left_center(), title, FONT_DIALOG, WHITE);
        let close = Rect::from_center_size(head.right_center() - vec2(18., 0.), Vec2::splat(36.));
        if button(ui, close, "close_info", "", "x", false).clicked() {
            *next = None;
        }
        ui.add_space(16.);
        ui.separator();
        ui.add_space(16.);
        match self {
            Self::About => {
                let (brand, _) = ui.allocate_exact_size(vec2(510., 74.), Sense::hover());
                icon(&p, "logo", brand.left_center() + vec2(28., 0.), 56., WHITE);
                text(
                    &p,
                    brand.left_center() + vec2(74., -13.),
                    "OSNOVA",
                    FONT_PROJECT,
                    WHITE,
                );
                text(
                    &p,
                    brand.left_center() + vec2(74., 15.),
                    &format!("Game Design IDE    /    {VERSION}"),
                    FONT_ROW,
                    DIM,
                );
                ui.add_space(22.);
                let (link, _) = ui.allocate_exact_size(vec2(510., 44.), Sense::hover());
                if button(
                    ui,
                    rect(link.min, 250., 44.),
                    "gpl",
                    "GNU GPL v3",
                    "layers",
                    false,
                )
                .clicked()
                {
                    *next = Some(Self::Gpl);
                }
                if button(
                    ui,
                    rect(link.min + vec2(260., 0.), 250., 44.),
                    "licenses",
                    "Third-party licenses",
                    "layers",
                    false,
                )
                .clicked()
                {
                    *next = Some(Self::License);
                }
            }
            Self::Gpl | Self::License => {
                let (caption, body) = if self == Self::Gpl {
                    ("OSNOVA   /   GPL-3.0-only   /   No warranty", GPL)
                } else {
                    ("Manrope   /   SIL Open Font License 1.1", MANROPE)
                };
                ui.label(
                    RichText::new(caption)
                        .font(font(FONT_SECTION))
                        .color(ACCENT),
                );
                ui.add_space(10.);
                ScrollArea::vertical().max_height(330.).show(ui, |ui| {
                    ui.add(
                        Label::new(RichText::new(body).font(font(FONT_LABEL)))
                            .wrap()
                            .selectable(true),
                    );
                });
                ui.add_space(14.);
                let (back, _) = ui.allocate_exact_size(vec2(115., 36.), Sense::hover());
                if button(ui, back, "back_about", "About", "left", false).clicked() {
                    *next = Some(Self::About);
                }
            }
            Self::Notes => {
                ui.label(
                    RichText::new(format!("OSNOVA   /   {VERSION}"))
                        .color(ACCENT)
                        .font(font(FONT_ROW)),
                );
                for (title, details) in [
                    (
                        "Transform images",
                        "Drag edges or corners to resize. Drag just outside a corner to rotate. Ctrl-drag an edge to crop or restore the image.",
                    ),
                    (
                        "Adjust the details",
                        "Drag a round handle to soften corners or hold Alt for one corner. Set opacity beside the image and choose Fit, Fill or Stretch below.",
                    ),
                    (
                        "Move mixed selections",
                        "Select text and images together. Right-click for group actions or drop the selection onto a space in Explorer.",
                    ),
                    (
                        "Find spaces and folders",
                        "Search in Explorer to see matches and their parents. Clear the search to reorder spaces. Both trees highlight the selected path.",
                    ),
                ] {
                    ui.add_space(12.);
                    ui.label(RichText::new(title).font(font(FONT_SECTION)));
                    ui.label(RichText::new(details).font(font(FONT_ROW)).color(DIM));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_pages_and_workspace_actions() {
        for (w, h) in [(900., 650.), (1280., 820.)] {
            let ctx = Context::default();
            setup(&ctx);
            let mut editor = Editor {
                welcome: true,
                ..Default::default()
            };
            let frame = |e: &mut Editor, events| {
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(rect(Pos2::ZERO, w, h)),
                        events,
                        ..Default::default()
                    },
                    |ctx| e.draw(ctx),
                );
            };
            let click = |e: &mut Editor, pos| {
                frame(e, vec![Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    frame(
                        e,
                        vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                    );
                }
                for _ in 0..4 {
                    frame(e, vec![]);
                }
            };
            let half = ((w - 80.).min(1000.)) / 2.;
            let c = pos2(w / 2., h / 2.);
            click(&mut editor, c + vec2(half - 55., -263.));
            assert_eq!(editor.welcome_page, Some(Page::About));
            click(&mut editor, c + vec2(-125., 90.));
            assert_eq!(editor.welcome_page, Some(Page::Gpl));
            click(&mut editor, pos2(15., 25.));
            click(&mut editor, c + vec2(half - 55., -263.));
            click(&mut editor, c + vec2(125., 90.));
            assert_eq!(editor.welcome_page, Some(Page::License));
            click(&mut editor, pos2(15., 25.));
            assert_eq!(editor.welcome_page, None);
            click(&mut editor, c + vec2(200., -50.));
            assert_eq!(editor.welcome_page, Some(Page::Notes));
            click(&mut editor, pos2(15., 25.));
            assert_eq!(editor.welcome_page, None);
            click(&mut editor, c + vec2(100. - half, -107.));
            assert!(editor.form.is_some());
        }
    }
}
