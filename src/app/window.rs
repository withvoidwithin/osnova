use super::*;
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Settings {
    pub size: [f32; 2],
    pub maximized: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            size: [1280., 820.],
            maximized: false,
        }
    }
}
impl Settings {
    pub fn load() -> Self {
        profile_path("window.json")
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|s| Self::valid(s.size))
            .unwrap_or_default()
    }
    fn valid([w, h]: [f32; 2]) -> bool {
        (900.0..=32768.).contains(&w) && (650.0..=32768.).contains(&h)
    }
    pub fn observe(&mut self, v: &ViewportInfo) {
        if v.minimized == Some(true) || v.fullscreen == Some(true) {
            return;
        }
        self.maximized = v.maximized.unwrap_or(self.maximized);
        if !self.maximized
            && let Some(r) = v.inner_rect
            && Self::valid(r.size().into())
        {
            self.size = r.size().into();
        }
    }
    pub fn save(&self) {
        if let Some(path) = profile_path("window.json")
            && let Err(e) = write_profile(&path, self)
        {
            eprintln!("Could not save window size: {e}");
        }
    }
}

impl Editor {
    pub(super) fn title_bar(&mut self, ui: &mut Ui, b: Rect) {
        let bar = rect(b.min, b.width(), LOGO_HEIGHT);
        let p = ui.painter().clone();
        p.rect_filled(bar, 0, SURFACE_STATUS);
        let logo = hit(ui, rect(bar.min, 140., LOGO_HEIGHT), "welcome").on_hover_text("Welcome");
        if logo.hovered() {
            p.rect_filled(logo.rect, 0, LIGHT_TREE);
        }
        icon(
            &p,
            "logo",
            pos2(21., bar.center().y),
            MARK_SIZE * 0.6,
            WHITE,
        );
        text(
            &p,
            pos2(40., bar.center().y),
            "OSNOVA",
            FONT_WORDMARK,
            if logo.hovered() { WHITE } else { TEXT_TAGLINE },
        );
        if logo.clicked() && !self.welcome {
            self.finish(false);
            if !self.dirty {
                self.board.clear();
                self.welcome = true;
                self.error.clear();
                ui.ctx().request_repaint();
            }
        }
        let right = bar.right() - if cfg!(windows) { 138. } else { 0. };
        let left = if self.welcome { right } else { right - 120. };
        if !self.welcome {
            ui.scope_builder(
                UiBuilder::new().max_rect(rect(pos2(left, 3.), 116., 30.)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.spacing_mut().button_padding = vec2(8., 4.);
                    ui.spacing_mut().interact_size.y = 30.;
                    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_HOVERED;
                    ui.horizontal(|ui| {
                        if ui
                            .add(Button::image(menu_icon(ui, "gear")))
                            .on_hover_text("Settings")
                            .clicked()
                        {
                            self.settings = self.project.as_ref().map(Into::into)
                        }
                        self.dock.menu(ui);
                    });
                },
            );
            p.vline(
                right - 1.,
                9.0..=LOGO_HEIGHT - 9.,
                Stroke::new(1_f32, LINE_STRONG),
            );
        }
        #[cfg(windows)]
        {
            let ctx = ui.ctx().clone();
            let drag = ui.interact(
                rect(
                    pos2(logo.rect.right(), 4.),
                    left - logo.rect.right(),
                    LOGO_HEIGHT - 4.,
                ),
                Id::new("title_drag"),
                Sense::click_and_drag(),
            );
            let maximized = ctx
                .input(|i| i.viewport().maximized)
                .unwrap_or(self.window.maximized);
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized))
            } else if drag.drag_started_by(PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag)
            }
            for (i, title) in [
                "Minimize",
                if maximized { "Restore" } else { "Maximize" },
                "Close",
            ]
            .into_iter()
            .enumerate()
            {
                let r = rect(pos2(right + 46. * i as f32, 0.), 46., LOGO_HEIGHT);
                let response = hit(ui, r, ("caption", i)).on_hover_text(title);
                if response.hovered() {
                    p.rect_filled(
                        r,
                        0,
                        if i == 2 {
                            Color32::from_rgb(196, 43, 50)
                        } else {
                            SURFACE_HOVERED
                        },
                    );
                }
                let c = r.center();
                let pen = Stroke::new(
                    1_f32,
                    if response.hovered() {
                        WHITE
                    } else {
                        TEXT_TAGLINE
                    },
                );
                let square = Rect::from_center_size(c, Vec2::splat(10.));
                match i {
                    0 => {
                        p.hline(square.x_range(), c.y, pen);
                    }
                    1 if maximized => {
                        let back = square.translate(vec2(1., -1.));
                        let front = square.translate(vec2(-1., 1.));
                        p.line_segment([back.left_top(), back.right_top()], pen);
                        p.line_segment([back.right_top(), back.right_bottom()], pen);
                        p.rect_stroke(front, 0, pen, StrokeKind::Inside);
                    }
                    1 => {
                        p.rect_stroke(square, 0, pen, StrokeKind::Inside);
                    }
                    _ => {
                        p.line_segment([square.left_top(), square.right_bottom()], pen);
                        p.line_segment([square.right_top(), square.left_bottom()], pen);
                    }
                }
                if response.clicked() {
                    match i {
                        0 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                        1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                        _ => {
                            if self.pending_text.is_some() {
                                self.save()
                            }
                            self.finish(false);
                            if !self.dirty {
                                ctx.send_viewport_cmd(ViewportCommand::Close)
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
pub(super) fn resize_edges(ctx: &Context) {
    use eframe::egui::viewport::ResizeDirection::*;
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let r = ctx.screen_rect();
    let side = |n: f32, max: f32| {
        if n < 4. {
            -1
        } else if n >= max - 4. {
            1
        } else {
            0
        }
    };
    let (direction, cursor) = match (side(p.x, r.width()), side(p.y, r.height())) {
        (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
        (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
        (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
        (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
        (-1, 0) => (West, CursorIcon::ResizeHorizontal),
        (1, 0) => (East, CursorIcon::ResizeHorizontal),
        (0, -1) => (North, CursorIcon::ResizeVertical),
        (0, 1) => (South, CursorIcon::ResizeVertical),
        _ => return,
    };
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction))
    }
    ctx.set_cursor_icon(cursor);
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn caption_commands() {
        let ctx = Context::default();
        setup(&ctx);
        let mut editor = Editor {
            welcome: true,
            ..Default::default()
        };
        let frame = |editor: &mut Editor, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(rect(Pos2::ZERO, 1280., 820.)),
                    events,
                    ..Default::default()
                },
                |ctx| editor.draw(ctx),
            )
            .viewport_output
            .remove(&ViewportId::ROOT)
            .unwrap()
            .commands
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let click = |e: &mut Editor, x| {
            let p = pos2(x, 18.);
            frame(e, vec![Event::PointerMoved(p)]);
            frame(e, vec![button(p, true)]);
            frame(e, vec![button(p, false)])
        };
        frame(&mut editor, vec![]);
        assert!(click(&mut editor, 1165.).contains(&ViewportCommand::Minimized(true)));
        assert!(click(&mut editor, 1211.).contains(&ViewportCommand::Maximized(true)));
        assert!(click(&mut editor, 1257.).contains(&ViewportCommand::Close));
        editor.dirty = true;
        assert!(!click(&mut editor, 1257.).contains(&ViewportCommand::Close));
        let p = pos2(600., 18.);
        frame(&mut editor, vec![Event::PointerMoved(p), button(p, true)]);
        assert!(
            frame(&mut editor, vec![Event::PointerMoved(p + vec2(20., 0.))])
                .contains(&ViewportCommand::StartDrag)
        );
        frame(&mut editor, vec![button(p, false)]);
        let corner = pos2(1279., 819.);
        assert!(
            frame(
                &mut editor,
                vec![Event::PointerMoved(corner), button(corner, true)]
            )
            .contains(&ViewportCommand::BeginResize(
                eframe::egui::viewport::ResizeDirection::SouthEast
            ))
        );
    }
}
