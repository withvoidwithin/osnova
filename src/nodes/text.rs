use crate::render::*;
use eframe::egui::{text::LayoutJob, *};

fn append(job: &mut LayoutJob, s: &str, f: &TextFormat) {
    if !s.is_empty() {
        job.append(s, 0., f.clone());
    }
}
fn marker(job: &mut LayoutJob, s: &str, style: &TextFormat, visible: bool) {
    let mut f = style.clone();
    f.color = ACCENT;
    if !visible {
        // Retain a character per delimiter so TextEdit indices still address the source.
        f.font_id.size = 0.1;
        f.color = Color32::TRANSPARENT;
        f.background = Color32::TRANSPARENT;
    }
    append(job, s, &f);
}
fn inline(job: &mut LayoutJob, mut line: &str, style: &TextFormat, visible: bool, depth: u8) {
    if depth < 8 {
        let mut skip = 0;
        while let Some(i) = line[skip..].find(['*', '_', '~', '`']).map(|i| skip + i) {
            let tail = &line[i..];
            let Some(token) = ["**", "__", "~~", "`", "*", "_"]
                .into_iter()
                .find(|t| tail.starts_with(t))
            else {
                skip = i + 1;
                continue;
            };
            let rest = &tail[token.len()..];
            let Some(end) = rest.find(token).filter(|n| *n > 0) else {
                skip = i + token.len();
                continue;
            };
            append(job, &line[..i], style);
            marker(job, token, style, visible);
            let mut f = style.clone();
            match token {
                "**" | "__" => f.font_id.family = font(BOLD_FROM).family,
                "~~" => f.strikethrough = Stroke::new(1_f32, DIM),
                "`" => {
                    f.font_id.family = FontFamily::Monospace;
                    f.background = LINE_DIVIDER;
                    f.color = ACCENT;
                }
                _ => f.italics = true,
            }
            if token == "`" {
                append(job, &rest[..end], &f)
            } else {
                inline(job, &rest[..end], &f, visible, depth + 1)
            }
            marker(job, token, style, visible);
            line = &rest[end + token.len()..];
            skip = 0;
        }
    }
    append(job, line, style);
}

// Keep wrapping and cursor geometry in canvas units. Only the glyph masks need
// extra pixels. Use two reusable atlas densities instead of a new font per frame.
fn sharpen(ctx: &Context, g: &mut Galley, zoom: f32) {
    let density = if zoom > 2. {
        4.
    } else if zoom > 1. {
        2.
    } else {
        return;
    };
    let mut job = (*g.job).clone();
    job.wrap.max_width = f32::INFINITY;
    for section in &mut job.sections {
        if section.format.color != Color32::TRANSPARENT {
            section.format.font_id.size *= density;
        }
    }
    let atlas = ctx.fonts(|fonts| fonts.layout_job(job));
    // Ignore line breaks and advances from the larger font. Each visible glyph
    // in epaint 0.31 occupies four vertices between backgrounds and decorations.
    let mut masks = atlas.rows.iter().flat_map(|row| &row.glyphs);
    let scale = zoom / density;
    for row in &mut g.rows {
        let v = &mut row.visuals;
        let mut quads = v.mesh.vertices[v.glyph_vertex_range.clone()]
            .as_chunks_mut::<4>()
            .0
            .iter_mut();
        for glyph in &mut row.glyphs {
            let Some(sample) = masks.next() else { return };
            if sample.chr != glyph.chr {
                return;
            }
            if glyph.uv_rect.is_nothing() {
                continue;
            }
            let Some(quad) = quads.next() else { return };
            let mask = sample.uv_rect;
            let style = &g.job.sections[glyph.section_index as usize].format;
            if mask.is_nothing() || style.color == Color32::TRANSPARENT {
                continue;
            }
            let top = glyph.pos + mask.offset * scale;
            let size = mask.size * scale;
            for (i, vertex) in quad.iter_mut().enumerate() {
                let right = i & 1 != 0;
                let bottom = i >= 2;
                let shear = if style.italics && !bottom {
                    size.y * 0.25
                } else {
                    0.
                };
                vertex.pos = top
                    + vec2(
                        if right { size.x } else { 0. } + shear,
                        if bottom { size.y } else { 0. },
                    );
                vertex.uv = pos2(
                    if right { mask.max[0] } else { mask.min[0] } as f32,
                    if bottom { mask.max[1] } else { mask.min[1] } as f32,
                );
                v.mesh_bounds.extend_with(vertex.pos);
            }
            glyph.uv_rect = sample.uv_rect;
            glyph.uv_rect.offset *= scale;
            glyph.uv_rect.size = size;
        }
        g.mesh_bounds = g.mesh_bounds.union(v.mesh_bounds);
    }
}

pub fn galley(
    ctx: &Context,
    source: &str,
    width: f32,
    raw: bool,
    cursor: Option<usize>,
    zoom: f32,
) -> std::sync::Arc<Galley> {
    let base = ctx.fonts(|fonts| fonts.layout_job(layout(source, width, raw, cursor)));
    if zoom == 1. {
        return base;
    }
    let mut shape = Shape::galley(Pos2::ZERO, base, WHITE);
    shape.scale(zoom);
    let Shape::Text(mut projected) = shape else {
        unreachable!()
    };
    // epaint transforms vertices and mesh bounds, but TextEdit also needs row and cursor metrics.
    let g = std::sync::Arc::make_mut(&mut projected.galley);
    for row in &mut g.rows {
        row.rect = zoom * row.rect;
        for glyph in &mut row.glyphs {
            glyph.pos = Pos2::ZERO + glyph.pos.to_vec2() * zoom;
            glyph.advance_width *= zoom;
            glyph.line_height *= zoom;
            glyph.font_ascent *= zoom;
            glyph.font_height *= zoom;
            glyph.font_impl_ascent *= zoom;
            glyph.font_impl_height *= zoom;
        }
    }
    sharpen(ctx, g, zoom);
    projected.galley
}
pub(super) fn rules(p: &Painter, g: &Galley, origin: Pos2, width: f32, z: f32) {
    for row in &g.rows {
        if let Some(first) = row.glyphs.first() {
            let section = &g.job.sections[first.section_index as usize];
            if section.format.color == Color32::TRANSPARENT
                && matches!(
                    g.job.text[section.byte_range.clone()].trim(),
                    "---" | "***" | "___"
                )
            {
                p.hline(
                    origin.x..=origin.x + width,
                    origin.y + row.rect.center().y,
                    Stroke::new(z.max(1.), LINE_RULE),
                );
            }
        }
    }
}
fn layout(source: &str, width: f32, raw: bool, cursor: Option<usize>) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut start = 0;
    let mut fenced = false;
    for chunk in source.split_inclusive('\n') {
        let mut line = chunk.strip_suffix('\n').unwrap_or(chunk);
        let end = start + line.chars().count();
        let visible = raw || cursor.is_some_and(|c| (start..=end).contains(&c));
        start = end + 1;
        let mut f = TextFormat {
            font_id: FontId::proportional(FONT_BODY),
            color: WHITE,
            ..Default::default()
        };
        if raw {
            f.font_id.family = FontFamily::Monospace;
        }
        let hashes = line.bytes().take_while(|c| *c == b'#').count();
        if line.starts_with("```") {
            fenced = !fenced;
            marker(&mut job, line, &f, visible);
        } else if fenced {
            f.color = ACCENT;
            f.background = LIGHT_CODE_HOVER;
            f.font_id.family = FontFamily::Monospace;
            append(&mut job, line, &f);
        } else if matches!(line.trim(), "---" | "***" | "___") && !visible {
            // Preserve source indices and line height while painting the rule separately.
            f.color = Color32::TRANSPARENT;
            append(&mut job, line, &f);
        } else {
            if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
                if !raw {
                    f.font_id = font(MARKDOWN_HEADINGS[hashes - 1]);
                }
                f.color = if raw { ACCENT } else { WHITE };
                marker(&mut job, &line[..hashes + 1], &f, visible);
                line = &line[hashes + 1..];
            } else if let Some(prefix) = ["- [ ] ", "- [x] ", "- [X] ", "> ", "- ", "* ", "+ "]
                .into_iter()
                .find(|s| line.starts_with(s))
            {
                if prefix == "> " {
                    f.color = DIM;
                    f.italics = true;
                }
                if visible {
                    marker(&mut job, prefix, &f, true);
                } else {
                    let replacement = match prefix {
                        "> " => "| ",
                        "- [ ] " => "☐ ",
                        "- [x] " | "- [X] " => "☑ ",
                        _ => "• ",
                    };
                    marker(&mut job, replacement, &f, true);
                    marker(&mut job, &prefix[2..], &f, false);
                }
                line = &line[prefix.len()..];
            } else {
                let digits = line.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 && line[digits..].starts_with(". ") {
                    marker(&mut job, &line[..digits + 2], &f, true);
                    line = &line[digits + 2..];
                }
            }
            inline(&mut job, line, &f, visible, 0);
        }
        if chunk.ends_with('\n') {
            append(&mut job, "\n", &f);
        }
    }
    job
}

// One Markdown element may occupy several visual rows. Use the same row
// geometry as TextEdit, including soft wraps, without measuring text again.
pub(super) fn hovered_element(source: &str, galley: &Galley, point: Pos2) -> Option<Rect> {
    let hit = galley
        .rows
        .iter()
        .position(|row| row.rect.contains(point) && row.rect.width() > 0.)?;
    let mut row = 0;
    let mut start = 0;
    let mut paragraph = false;
    let mut fenced = false;
    for line in source.split('\n') {
        let from = row;
        while row < galley.rows.len() {
            row += 1;
            if galley.rows[row - 1].ends_with_newline {
                break;
            }
        }
        let line = line.trim();
        let fence = line.starts_with("```");
        let heading = line.bytes().take_while(|c| *c == b'#').count();
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        let plain = !line.is_empty()
            && !fence
            && !fenced
            && !((1..=6).contains(&heading) && line[heading..].starts_with(' '))
            && !(digits > 0 && line[digits..].starts_with(". "))
            && !["- ", "+ ", "* ", "> "]
                .iter()
                .any(|prefix| line.starts_with(prefix))
            && !matches!(line, "---" | "___" | "***");
        if !(fenced || plain && paragraph) {
            if hit < from {
                row = from;
                break;
            }
            start = from;
        }
        paragraph = plain;
        if fence {
            fenced = !fenced;
        }
        if hit < row && !plain && !fenced {
            break;
        }
    }
    let mut bounds = Rect::NOTHING;
    for r in &galley.rows[start..row] {
        bounds = bounds.union(r.rect);
    }
    Some(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn markdown_preserves_cursor_indices() {
        let md = "# Heading\n- [x] **test**\n> _yes_ ~~no~~\n---\n1. `x`\n```rs\nfoo()\n```";
        for cursor in [None, Some(3), Some(25)] {
            let job = layout(md, 300., false, cursor);
            assert_eq!(job.text.chars().count(), md.chars().count());
            assert!(
                job.sections
                    .iter()
                    .any(|s| s.format.color == Color32::TRANSPARENT)
            );
        }
        assert_eq!(layout(md, 300., true, None).text, md);
    }

    #[test]
    fn zoom_preserves_lines_and_caret_positions() {
        let ctx = Context::default();
        crate::render::setup(&ctx);
        // Measure a Cyrillic glyph from the fallback font at each zoom level.
        let source = "# Blade Echo \u{042D}\nAfter a parry, the player briefly gains **a chance to counterattack**.\n> Combat sounds fade during the parry. Only the blade rings out.\n\n- [x] Base damage increases from 40 to 60.\n```python\ndamage = base_damage * 1.5\n```";
        let _ = ctx.run(RawInput::default(), |ctx| {
            for (raw, cursor) in [(false, None), (true, None), (false, Some(22))] {
                let render = |z: f32| galley(ctx, source, 347., raw, cursor, z);
                let base = render(1.);
                let pixels = |g: &Galley| {
                    let mask = g.rows[0]
                        .glyphs
                        .iter()
                        .find(|c| c.chr == '\u{042D}')
                        .unwrap()
                        .uv_rect;
                    (mask.max[1] - mask.min[1]) as f32
                };
                assert!(pixels(&render(4.)) >= 3.5 * pixels(&base));
                assert!(pixels(&render(1.6)) >= 1.7 * pixels(&base));
                for z in [
                    0.873, 0.66, 0.1, 0.999, 1.005, 1.15, 1.999, 2., 2.001, 2.4, 4.,
                ] {
                    let g = render(z);
                    assert_eq!(base.rows.len(), g.rows.len(), "zoom {z}");
                    assert!(
                        (base.size() - g.size() / z).length() < 0.001,
                        "zoom {z}: {:?} vs {:?}",
                        base.size(),
                        g.size() / z
                    );
                    for (a, b) in base.rows.iter().zip(&g.rows) {
                        assert_eq!(a.glyphs.len(), b.glyphs.len());
                        assert!((a.rect.min.to_vec2() - b.rect.min.to_vec2() / z).length() < 0.001);
                        for (ga, gb) in a.glyphs.iter().zip(&b.glyphs) {
                            assert!((ga.pos.to_vec2() - gb.pos.to_vec2() / z).length() < 0.001);
                        }
                        assert_eq!(a.visuals.mesh.vertices.len(), b.visuals.mesh.vertices.len());
                        // The cropped ink box changes with atlas padding. The
                        // baseline, caret, decorations and line breaks must not.
                        for (i, (va, vb)) in a
                            .visuals
                            .mesh
                            .vertices
                            .iter()
                            .zip(&b.visuals.mesh.vertices)
                            .enumerate()
                        {
                            if !a.visuals.glyph_vertex_range.contains(&i) || z <= 1. {
                                assert!((va.pos.to_vec2() - vb.pos.to_vec2() / z).length() < 0.001);
                            }
                        }
                    }
                }
            }
        });
    }

    #[test]
    fn ctrl_highlight_groups_wrapped_rows_but_separates_items() {
        let ctx = Context::default();
        crate::render::setup(&ctx);
        let source = "# Title\nParagraph with enough words to wrap across several rows.\nSecond line\n\n- First\n- Second\n```\nx = 1\ny = 2\n```";
        let _ = ctx.run(RawInput::default(), |ctx| {
            for zoom in [0.5, 1., 2.4] {
                let g = galley(ctx, source, 150., false, None, zoom);
                let mut lines = vec![0];
                for (i, row) in g.rows.iter().enumerate() {
                    if row.ends_with_newline {
                        lines.push(i + 1);
                    }
                }
                let at =
                    |row: usize| hovered_element(source, &g, g.rows[row].rect.center()).unwrap();
                assert_eq!(at(0), g.rows[0].rect);
                assert!(lines[2] > 2);
                assert_eq!(at(1), at(2));
                assert_eq!(at(1), at(lines[2]));
                assert_eq!(at(lines[4]), g.rows[lines[4]].rect);
                assert_ne!(at(lines[4]), at(lines[5]));
                assert_eq!(at(lines[7]), at(lines[8]));
                assert!(hovered_element(source, &g, pos2(500., 1.)).is_none());
            }
        });
    }

    #[test]
    fn rule_keeps_markdown_visible_in_raw_active_line_and_code() {
        for (src, raw, cursor, visible) in [
            ("---", false, None, false),
            ("---", true, None, true),
            ("---", false, Some(1), true),
            ("```\n---\n```", false, None, true),
        ] {
            let job = layout(src, 400., raw, cursor);
            let section = job
                .sections
                .iter()
                .find(|s| &job.text[s.byte_range.clone()] == "---")
                .unwrap();
            assert_eq!(section.format.color != Color32::TRANSPARENT, visible);
        }
    }
}
