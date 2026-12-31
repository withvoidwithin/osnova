use eframe::egui::*;
use resvg::{tiny_skia, usvg};
include!(concat!(env!("OUT_DIR"), "/theme.rs"));
pub fn edit_highlight() -> Color32 {
    let [r, g, b, a] = EDIT;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub fn font(s: f32) -> FontId {
    if s >= BOLD_FROM {
        FontId::new(s, FontFamily::Name("heading".into()))
    } else {
        FontId::proportional(s)
    }
}
pub fn setup(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let family = FontFamily::Name("heading".into());
    f.families.insert(
        family.clone(),
        f.families[&FontFamily::Proportional].clone(),
    );
    for (name, bytes, kind) in [
        (
            "latin",
            include_bytes!("../assets/fonts/manrope-latin-500.ttf").as_slice(),
            FontFamily::Proportional,
        ),
        (
            "cyr",
            include_bytes!("../assets/fonts/manrope-cyrillic-500.ttf").as_slice(),
            FontFamily::Proportional,
        ),
        (
            "latin-b",
            include_bytes!("../assets/fonts/manrope-latin-700.ttf").as_slice(),
            family.clone(),
        ),
        (
            "cyr-b",
            include_bytes!("../assets/fonts/manrope-cyrillic-700.ttf").as_slice(),
            family,
        ),
    ] {
        f.font_data
            .insert(name.into(), FontData::from_static(bytes).into());
        f.families.get_mut(&kind).unwrap().insert(0, name.into());
    }
    ctx.set_fonts(f);
    ctx.style_mut(|s| {
        s.visuals = Visuals::dark();
        s.visuals.override_text_color = Some(WHITE);
        s.visuals.selection.bg_fill = SURFACE_SELECTION;
        s.visuals.selection.stroke = Stroke::new(SELECTION_WIDTH, ACCENT);
        s.visuals.window_fill = SURFACE_WINDOW_FILL;
        s.visuals.menu_corner_radius = RADIUS_CONTROL.into();
        s.spacing.menu_margin = Margin::same(5);
        s.visuals.widgets.hovered.bg_fill = SURFACE_HOVERED;
        s.spacing.interact_size.y = INTERACTION_HEIGHT;
        s.spacing.scroll.bar_width *= 0.5;
        s.spacing.scroll.floating_width *= 0.5;
        s.spacing.scroll.floating_allocated_width *= 0.5;
        s.text_styles.insert(TextStyle::Button, font(FONT_ROW));
    });
}
fn svg(data: &str, size: u32) -> tiny_skia::Pixmap {
    let tree = usvg::Tree::from_str(
        &data.replace("currentColor", "#ffffff"),
        &usvg::Options::default(),
    )
    .unwrap();
    let mut px = tiny_skia::Pixmap::new(size, size).unwrap();
    let scale = size as f32 / tree.size().height();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut px.as_mut(),
    );
    px
}
const LOGO: &str = include_str!("../assets/branding/mark.svg");
pub fn window_icon() -> IconData {
    let px = svg(LOGO, 64);
    let rgba = px
        .pixels()
        .iter()
        .flat_map(|v| {
            let c = v.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
fn icon_texture(p: &Painter, name: &'static str) -> TextureHandle {
    let id = Id::new(("svg", name));
    p.ctx()
        .data_mut(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            macro_rules! images{($($n:literal),*)=>{match name{
 "logo"=>LOGO,$($n=>include_str!(concat!("../assets/icons/",$n,".svg")),)*_=>unreachable!()}}}
            let px = svg(
                images!(
                    "plus",
                    "doc",
                    "link",
                    "minus",
                    "save",
                    "refresh",
                    "lock",
                    "unlock",
                    "trash",
                    "tree",
                    "folder",
                    "grid",
                    "table",
                    "image",
                    "search",
                    "chev",
                    "down",
                    "home",
                    "gear",
                    "check",
                    "box",
                    "layers",
                    "x",
                    "arrow",
                    "left",
                    "panel",
                    "fit",
                    "image-fit",
                    "image-fill",
                    "stretch",
                    "reset",
                    "replace",
                    "copy",
                    "cut",
                    "duplicate",
                    "paste",
                    "rename",
                    "code",
                    "auto-height",
                    "branch",
                    "history",
                    "text",
                    "heart",
                    "info"
                ),
                96,
            );
            let tex = p.ctx().load_texture(
                name,
                ColorImage::from_rgba_premultiplied([96, 96], px.data()),
                TextureOptions::LINEAR,
            );
            p.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
            tex
        })
}
pub fn menu_icon(ui: &Ui, name: &'static str) -> Image<'static> {
    Image::new((icon_texture(ui.painter(), name).id(), Vec2::splat(18.))).tint(TEXT_TAGLINE)
}
pub fn icon(p: &Painter, name: &'static str, center: Pos2, s: f32, c: Color32) {
    let tex = icon_texture(p, name);
    p.image(
        tex.id(),
        Rect::from_center_size(center, Vec2::splat(s)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        c,
    );
}
pub fn light(p: &Painter, center: Pos2, radius: Vec2, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..=48 {
        mesh.colored_vertex(
            center + Vec2::angled(std::f32::consts::TAU * i as f32 / 48.) * radius,
            Color32::TRANSPARENT,
        );
        if i > 0 {
            mesh.add_triangle(0, i, i + 1)
        }
    }
    p.add(mesh);
}
pub fn background(p: &Painter, b: Rect) {
    p.rect_filled(b, 0, BG);
    light(
        p,
        b.min + vec2(b.width() * HALO_X, b.height() * HALO_Y),
        vec2(HALO_W, HALO_H),
        LIGHT_NATIVE_HALO,
    );
}
