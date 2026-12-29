use serde_json::Value;
use std::{env, fs, path::PathBuf};

// Compile only the roles used by the native renderer.
const ROLES: &[(&str, &str)] = &[
    ("HALO_X", "/backlight/center/0"),
    ("HALO_Y", "/backlight/center/1"),
    ("HALO_W", "/backlight/nativeRadii/0"),
    ("HALO_H", "/backlight/nativeRadii/1"),
    ("ACCENT_DANGER", "/color/accent/danger"),
    ("EDIT", "/color/accent/edit"),
    ("ERROR", "/color/accent/error"),
    ("ACCENT", "/color/accent/main"),
    ("ACCENT_READ_ERROR", "/color/accent/readError"),
    ("LIGHT_ACTIVE", "/color/light/active"),
    ("LIGHT_CODE_HOVER", "/color/light/codeHover"),
    ("LIGHT_FORM", "/color/light/form"),
    ("LIGHT_HOVER", "/color/light/hover"),
    ("LIGHT_NATIVE_HALO", "/color/light/nativeHalo"),
    ("LIGHT_NEWS", "/color/light/news"),
    ("LIGHT_ROW", "/color/light/row"),
    ("LIGHT_ROW_GLOW", "/color/light/rowGlow"),
    ("LIGHT_SUBTLE", "/color/light/subtle"),
    ("LIGHT_TREE", "/color/light/tree"),
    ("LINE_NODE", "/color/line/node"),
    ("LINE_NODE_HOVER", "/color/line/nodeHover"),
    ("LINE_BORDER", "/color/line/border"),
    ("LINE_DIALOG", "/color/line/dialog"),
    ("LINE_DIVIDER", "/color/line/divider"),
    ("LINE_GRID", "/color/line/grid"),
    ("LINE_NEWS", "/color/line/news"),
    ("LINE_ROW", "/color/line/row"),
    ("LINE_RULE", "/color/line/rule"),
    ("LINE_SELECTED", "/color/line/selected"),
    ("LINE_STRONG", "/color/line/strong"),
    ("SURFACE_BACKDROP", "/color/surface/backdrop"),
    ("SURFACE_BAR_SHADOW", "/color/surface/barShadow"),
    ("SURFACE_NODE_HEADER", "/color/surface/nodeHeader"),
    ("BG", "/color/surface/canvas"),
    ("SURFACE_CARD", "/color/surface/card"),
    ("SURFACE_CONTROL", "/color/surface/control"),
    ("SURFACE_DIALOG", "/color/surface/dialog"),
    ("SURFACE_EXPLORER", "/color/surface/explorer"),
    ("SURFACE_FORMAT_BAR", "/color/surface/formatBar"),
    ("SURFACE_HOVERED", "/color/surface/hovered"),
    ("SURFACE_INPUT", "/color/surface/input"),
    ("SURFACE_NEWS", "/color/surface/news"),
    ("SURFACE_NEWS_BADGE", "/color/surface/newsBadge"),
    ("SURFACE_SELECTED", "/color/surface/selected"),
    ("SURFACE_SELECTION", "/color/surface/selection"),
    ("SURFACE_SETTINGS", "/color/surface/settings"),
    ("SURFACE_SETTINGS_HOVER", "/color/surface/settingsHover"),
    ("SURFACE_STATUS", "/color/surface/status"),
    ("SURFACE_TOOLBAR", "/color/surface/toolbar"),
    ("SURFACE_WINDOW_FILL", "/color/surface/windowFill"),
    ("TEXT_EXPLORER", "/color/text/explorer"),
    ("WHITE", "/color/text/primary"),
    ("DIM", "/color/text/secondary"),
    ("TEXT_TAGLINE", "/color/text/tagline"),
    ("ICON_BUTTON", "/icon/button"),
    ("PANEL_HEADER", "/layout/panelHeader"),
    ("HEADER", "/layout/breadcrumb"),
    ("SIDE", "/layout/explorer"),
    ("GRID_STEP", "/layout/grid"),
    ("GRID_RADIUS", "/layout/gridDotRadius"),
    ("LOGO_HEIGHT", "/layout/header"),
    ("ROW_HEIGHT", "/layout/row"),
    ("STATUS_HEIGHT", "/layout/status"),
    ("MARK_SIZE", "/logo/box/1"),
    ("NODE_PADDING", "/native/nodePadding"),
    ("INTERACTION_HEIGHT", "/native/interactionHeight"),
    ("MARKDOWN_HEADINGS", "/native/markdownHeadings"),
    ("SELECTION_WIDTH", "/native/selectionWidth"),
    ("BOLD_FROM", "/native/boldFrom"),
    ("RADIUS_CARD", "/radius/card"),
    ("RADIUS_COMPACT", "/radius/compact"),
    ("RADIUS_DIALOG", "/radius/dialog"),
    ("RADIUS_NEWS", "/radius/news"),
    ("RADIUS_RECENT", "/radius/recent"),
    ("RADIUS_CONTROL", "/radius/control"),
    ("RADIUS_TAG", "/radius/tag"),
    ("RADIUS_TOOLBAR", "/radius/toolbar"),
    ("RADIUS_TREE", "/radius/tree"),
    ("FONT_BODY", "/type/body/size"),
    ("FONT_CONFIRM", "/type/confirm/size"),
    ("FONT_CREATE", "/type/create/size"),
    ("FONT_DIALOG", "/type/dialog/size"),
    ("FONT_HOME", "/type/home/size"),
    ("FONT_LABEL", "/type/label/size"),
    ("FONT_PROJECT", "/type/project/size"),
    ("FONT_ROW", "/type/row/size"),
    ("FONT_SECTION", "/type/section/size"),
    ("FONT_STATUS", "/type/status/size"),
    ("FONT_SUBHEADING", "/type/subheading/size"),
    ("FONT_WELCOME", "/type/welcome/size"),
    ("FONT_WORDMARK", "/type/wordmark/size"),
    ("FONT_WORKSPACES", "/type/workspaces/size"),
];

fn main() {
    const FILE: &str = "assets/themes/dark.json";
    println!("cargo:rerun-if-changed={FILE}");
    let theme: Value = serde_json::from_slice(&fs::read(FILE).unwrap()).unwrap();
    let mut code = String::new();
    for &(name, path) in ROLES {
        let v = theme
            .pointer(path)
            .unwrap_or_else(|| panic!("Missing theme role {path}"));
        let declaration = if path.starts_with("/color/") {
            let hex = v
                .as_str()
                .and_then(|s| s.strip_prefix('#'))
                .unwrap_or_else(|| panic!("Invalid color {path}"));
            assert!(
                hex.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(hex.len(), 6 | 8),
                "Invalid color {path}"
            );
            let mut rgba = [255; 4];
            for i in 0..hex.len() / 2 {
                rgba[i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
            }
            let [r, g, b, a] = rgba;
            if name == "EDIT" {
                format!("[u8;4] = {rgba:?}")
            } else {
                // Glow blends premultiplied sRGB bytes.
                let [r, g, b] = [r, g, b].map(|c| (u16::from(c) * u16::from(a) + 127) / 255);
                format!("Color32 = Color32::from_rgba_premultiplied({r},{g},{b},{a})")
            }
        } else if path.starts_with("/radius/") {
            format!("u8 = {}", v.as_u64().unwrap())
        } else if name == "MARKDOWN_HEADINGS" {
            let heights: [f32; 6] = serde_json::from_value(v.clone()).unwrap();
            assert!(
                heights.iter().all(|n| n.is_finite() && *n > 0.),
                "Invalid heading size"
            );
            format!("[f32;6] = {heights:?}")
        } else {
            let number = v.as_f64().unwrap() as f32;
            assert!(
                number.is_finite() && (number > 0. || path.starts_with("/backlight/center/")),
                "Invalid theme metric {path}"
            );
            format!("f32 = {number:?}")
        };
        code.push_str(&format!("pub const {name}: {declaration};\n"));
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("theme.rs"),
        code,
    )
    .unwrap();
}
