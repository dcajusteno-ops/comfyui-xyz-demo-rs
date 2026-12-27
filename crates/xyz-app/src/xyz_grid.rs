//! XYZ 网格导出（S2.10，对齐 `useGeneration.exportXyzGrid` 的 canvas 排版）。
//!
//! 用 SVG + resvg 渲染：单元格图片以 data URI 内嵌，标题/表头/标签用系统字体绘制。

use std::fmt::Write as _;
use std::path::Path;

use base64::Engine;
use xyz_core::xyz::{field_label, parse_axis_values, template_label, XyzAxis, XyzLoraRef};

use crate::api::LocalApi;
use crate::screens::xyz::{XyzRunItem, XyzStatus};

const FONT_STACK: &str = "Microsoft YaHei, Segoe UI, PingFang SC, sans-serif";

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn text_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|ch| if ch.is_ascii() { size * 0.56 } else { size })
        .sum()
}

fn wrap_width(text: &str, max_width: f32, size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        let candidate = format!("{current}{ch}");
        if !current.is_empty() && text_width(&candidate, size) > max_width {
            lines.push(current);
            current = ch.to_string();
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn wrap_label(label: &str, max_width: f32, max_lines: usize, size: f32) -> Vec<String> {
    let mut lines: Vec<String> = label
        .split(" / ")
        .flat_map(|segment| wrap_width(segment, max_width, size))
        .collect();
    if lines.len() <= max_lines {
        return lines;
    }
    lines.truncate(max_lines);
    if let Some(last) = lines.last_mut() {
        while last.chars().count() > 1 && text_width(&format!("{last}…"), size) > max_width {
            last.pop();
        }
        last.push('…');
    }
    lines
}

fn fit_text(text: &str, max_width: f32, size: f32) -> String {
    if text.is_empty() || text_width(text, size) <= max_width {
        return text.to_owned();
    }
    let mut truncated: Vec<char> = text.chars().collect();
    while truncated.len() > 1
        && text_width(&format!("{}…", truncated.iter().collect::<String>()), size) > max_width
    {
        truncated.pop();
    }
    format!("{}…", truncated.iter().collect::<String>())
}

fn pretty_value(value: &str) -> String {
    let has_sep = value.contains('/') || value.contains('\\');
    let looks_like_file = value.rsplit_once('.').is_some_and(|(_, ext)| {
        (2..=16).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
    });
    if has_sep && looks_like_file {
        value.rsplit(['/', '\\']).next().unwrap_or(value).to_owned()
    } else {
        value.to_owned()
    }
}

fn pretty_label(label: &str) -> String {
    label
        .split(" / ")
        .map(|segment| match segment.find('=') {
            Some(eq) if eq > 0 => {
                format!("{}={}", &segment[..eq], pretty_value(&segment[eq + 1..]))
            }
            _ => segment.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

fn mime_for(filename: &str) -> &'static str {
    let lower = filename.to_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        "image/png"
    }
}

struct GridImage {
    slot: usize,
    data_uri: String,
    width: f32,
    height: f32,
}

pub fn export_xyz_grid(
    api: &LocalApi,
    items: &[XyzRunItem],
    axes: &[XyzAxis],
    loras: &[XyzLoraRef],
    library: &[String],
    target: &str,
    path: &Path,
) -> Result<(), String> {
    let drawable: Vec<(usize, &XyzRunItem)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.status == XyzStatus::Success
                && item
                    .result
                    .as_ref()
                    .is_some_and(|result| !result.images.is_empty())
        })
        .collect();
    if drawable.is_empty() {
        return Err("网格中没有成功的生成图像".to_owned());
    }

    let active_axes: Vec<&XyzAxis> = axes
        .iter()
        .filter(|axis| axis.enabled && !axis.values.trim().is_empty())
        .collect();
    let last_axis = active_axes.last().copied();
    let last_values: Vec<String> = last_axis
        .map(|axis| {
            parse_axis_values(
                &axis.values,
                &axis.field,
                if library.is_empty() {
                    None
                } else {
                    Some(library)
                },
            )
            .into_iter()
            .map(|value| value.as_string())
            .collect()
        })
        .unwrap_or_default();
    let cols = last_values.len().max(1);

    let slot_of = |index: usize, item: &XyzRunItem| item.combo_index.unwrap_or(index);
    let total = items
        .iter()
        .enumerate()
        .map(|(index, item)| slot_of(index, item))
        .max()
        .map(|max| max + 1)
        .unwrap_or(1);
    let rows = total.div_ceil(cols);

    let mut images: Vec<GridImage> = Vec::new();
    for (index, item) in &drawable {
        let image = &item.result.as_ref().unwrap().images[0];
        let bytes = api
            .get_bytes(&image.path)
            .map_err(|_| format!("加载图像失败: {}", item.label))?;
        let decoded =
            xyz_media::decode_image(&bytes).map_err(|_| format!("加载图像失败: {}", item.label))?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        images.push(GridImage {
            slot: slot_of(*index, item),
            data_uri: format!("data:{};base64,{encoded}", mime_for(&image.filename)),
            width: decoded.resolution()[0] as f32,
            height: decoded.resolution()[1] as f32,
        });
    }

    let cell_w = images
        .iter()
        .map(|image| image.width)
        .fold(0.0f32, f32::max)
        .max(64.0);
    let cell_h = images
        .iter()
        .map(|image| image.height)
        .fold(0.0f32, f32::max)
        .max(64.0);
    let font_size = (cell_w / 26.0).round().clamp(18.0, 30.0);
    let header_font_size = (cell_w / 34.0).round().clamp(16.0, 24.0);
    let gap = 14.0f32;
    let margin = 28.0f32;
    let font_line_h = (font_size * 1.45).round();
    let header_line_h = (header_font_size * 1.4).round();

    let label_of_slot = |slot: usize| -> String {
        items
            .iter()
            .enumerate()
            .find(|(index, item)| slot_of(*index, item) == slot)
            .map(|(_, item)| item.label.clone())
            .unwrap_or_default()
    };

    let mut cell_label_lines: Vec<Vec<String>> = Vec::with_capacity(total);
    let mut max_cell_label_lines = 1usize;
    for slot in 0..total {
        let lines = wrap_label(
            &pretty_label(&label_of_slot(slot)),
            cell_w - 24.0,
            2,
            font_size,
        );
        max_cell_label_lines = max_cell_label_lines.max(lines.len());
        cell_label_lines.push(lines);
    }
    let label_h = font_line_h * max_cell_label_lines as f32 + 16.0;
    let cell_total_h = cell_h + label_h;

    let row_headers: Vec<String> = (0..rows)
        .map(|row| {
            let label = pretty_label(&label_of_slot(row * cols));
            let parts: Vec<&str> = label.split(" / ").collect();
            if parts.len() > 1 {
                parts[..parts.len() - 1].join(" / ")
            } else {
                String::new()
            }
        })
        .collect();
    let has_row_headers = row_headers.iter().any(|header| !header.is_empty());
    let row_header_max_lines = ((cell_total_h - 16.0) / header_line_h)
        .floor()
        .clamp(2.0, 6.0) as usize;
    let row_header_w = if has_row_headers {
        let max_line = row_headers
            .iter()
            .filter(|header| !header.is_empty())
            .flat_map(|header| wrap_label(header, 328.0, row_header_max_lines, header_font_size))
            .map(|line| text_width(&line, header_font_size))
            .fold(0.0f32, f32::max);
        (max_line + 24.0).min(340.0)
    } else {
        0.0
    };
    let row_header_lines: Vec<Vec<String>> = row_headers
        .iter()
        .map(|header| {
            if header.is_empty() {
                Vec::new()
            } else {
                wrap_label(
                    header,
                    row_header_w - 12.0,
                    row_header_max_lines,
                    header_font_size,
                )
            }
        })
        .collect();

    let col_headers: Vec<String> = last_axis
        .map(|axis| {
            last_values
                .iter()
                .map(|value| {
                    format!(
                        "{}={}",
                        field_label(&axis.field, loras),
                        pretty_value(value)
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let col_header_lines: Vec<Vec<String>> = col_headers
        .iter()
        .map(|header| wrap_label(header, cell_w, 2, header_font_size))
        .collect();
    let max_col_header_lines = col_header_lines
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(1)
        .max(1);
    let col_header_h = if col_headers.is_empty() {
        0.0
    } else {
        header_line_h * max_col_header_lines as f32 + 18.0
    };
    let title_h = 96.0f32;
    let grid_w = cols as f32 * cell_w + (cols as f32 - 1.0) * gap;
    let grid_h = rows as f32 * cell_total_h + (rows as f32 - 1.0) * gap;
    let canvas_w = margin * 2.0 + row_header_w + if has_row_headers { gap } else { 0.0 } + grid_w;
    let canvas_h = margin
        + title_h
        + col_header_h
        + if col_header_h > 0.0 { gap } else { 0.0 }
        + grid_h
        + margin;
    let canvas_w_px = canvas_w.ceil() as u32;
    let canvas_h_px = canvas_h.ceil() as u32;

    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let title = format!(
        "XYZ 网格 · {} · {:04}-{:02}-{:02} {:02}:{:02}",
        template_label(target),
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute()
    );
    let subtitle = active_axes
        .iter()
        .map(|axis| {
            let values = axis
                .values
                .split(['\n', ','])
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(",");
            format!("{}: {}", field_label(&axis.field, loras), values)
        })
        .collect::<Vec<_>>()
        .join(" ｜ ");

    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{canvas_w_px}\" height=\"{canvas_h_px}\" viewBox=\"0 0 {canvas_w_px} {canvas_h_px}\">"
    );
    let _ = write!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"{canvas_w_px}\" height=\"{canvas_h_px}\" fill=\"#0b1220\"/>"
    );
    let _ = write!(
        svg,
        "<text x=\"{margin}\" y=\"{}\" font-family=\"{FONT_STACK}\" font-size=\"30\" font-weight=\"700\" fill=\"#e2e8f0\">{}</text>",
        margin + 38.0,
        xml_escape(&title)
    );
    if !subtitle.is_empty() {
        let fitted = fit_text(&subtitle, canvas_w - margin * 2.0, 18.0);
        let _ = write!(
            svg,
            "<text x=\"{margin}\" y=\"{}\" font-family=\"{FONT_STACK}\" font-size=\"18\" fill=\"#8ea0b8\">{}</text>",
            margin + 70.0,
            xml_escape(&fitted)
        );
    }

    let grid_top = margin + title_h + col_header_h + if col_header_h > 0.0 { gap } else { 0.0 };
    let grid_left = margin + row_header_w + if has_row_headers { gap } else { 0.0 };

    if !col_headers.is_empty() {
        for (col, lines) in col_header_lines.iter().enumerate() {
            let center_x = grid_left + col as f32 * (cell_w + gap) + cell_w / 2.0;
            let start_y = margin
                + title_h
                + (col_header_h - (lines.len() as f32 - 1.0) * header_line_h) / 2.0;
            for (line_index, line) in lines.iter().enumerate() {
                let y = start_y + line_index as f32 * header_line_h;
                let _ = write!(
                    svg,
                    "<text x=\"{center_x}\" y=\"{y}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"{FONT_STACK}\" font-size=\"{header_font_size}\" font-weight=\"600\" fill=\"#93c5fd\">{}</text>",
                    xml_escape(line)
                );
            }
        }
    }

    if has_row_headers {
        for (row, lines) in row_header_lines.iter().enumerate() {
            if lines.is_empty() {
                continue;
            }
            let center_y = grid_top + row as f32 * (cell_total_h + gap) + cell_h / 2.0;
            let start_y = center_y - (lines.len() as f32 - 1.0) * header_line_h / 2.0;
            for (line_index, line) in lines.iter().enumerate() {
                let y = start_y + line_index as f32 * header_line_h;
                let _ = write!(
                    svg,
                    "<text x=\"{}\" y=\"{y}\" text-anchor=\"end\" dominant-baseline=\"central\" font-family=\"{FONT_STACK}\" font-size=\"{header_font_size}\" font-weight=\"600\" fill=\"#93c5fd\">{}</text>",
                    margin + row_header_w - 6.0,
                    xml_escape(line)
                );
            }
        }
    }

    for (slot, lines) in cell_label_lines.iter().enumerate().take(total) {
        let col = slot % cols;
        let row = slot / cols;
        let x = grid_left + col as f32 * (cell_w + gap);
        let y = grid_top + row as f32 * (cell_total_h + gap);
        let _ = write!(
            svg,
            "<rect x=\"{x}\" y=\"{y}\" width=\"{cell_w}\" height=\"{cell_total_h}\" fill=\"#141d2c\" stroke=\"#263349\" stroke-width=\"1\"/>"
        );
        if let Some(image) = images.iter().find(|image| image.slot == slot) {
            let pad = 8.0f32;
            let scale =
                ((cell_w - pad * 2.0) / image.width).min((cell_h - pad * 2.0) / image.height);
            let w = image.width * scale;
            let h = image.height * scale;
            let img_x = x + (cell_w - w) / 2.0;
            let img_y = y + (cell_h - h) / 2.0;
            let _ = write!(
                svg,
                "<image x=\"{img_x}\" y=\"{img_y}\" width=\"{w}\" height=\"{h}\" preserveAspectRatio=\"none\" href=\"{}\"/>",
                image.data_uri
            );
        } else {
            let status = items
                .iter()
                .enumerate()
                .find(|(index, item)| slot_of(*index, item) == slot)
                .map(|(_, item)| item.status);
            let (text, fill) = match status {
                Some(XyzStatus::Failed) => (format!("✕ {}", XyzStatus::Failed.label()), "#f87171"),
                Some(status) => (format!("✕ {}", status.label()), "#5b6b82"),
                None => ("—".to_owned(), "#5b6b82"),
            };
            let status_size = (font_size * 0.85).round().max(16.0);
            let _ = write!(
                svg,
                "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"{FONT_STACK}\" font-size=\"{status_size}\" font-weight=\"600\" fill=\"{fill}\">{}</text>",
                x + cell_w / 2.0,
                y + cell_h / 2.0,
                xml_escape(&text)
            );
        }
        let _ = write!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{label_h}\" fill=\"#0e1524\"/>",
            x + 1.0,
            y + cell_h,
            cell_w - 2.0
        );
        let label_start_y = y + cell_h + (label_h - (lines.len() as f32 - 1.0) * font_line_h) / 2.0;
        for (line_index, line) in lines.iter().enumerate() {
            let ly = label_start_y + line_index as f32 * font_line_h;
            let _ = write!(
                svg,
                "<text x=\"{}\" y=\"{ly}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"{FONT_STACK}\" font-size=\"{font_size}\" font-weight=\"600\" fill=\"#dbeafe\">{}</text>",
                x + cell_w / 2.0,
                xml_escape(line)
            );
        }
    }
    svg.push_str("</svg>");

    let font_resolver = resvg::usvg::FontdbResolver::system();
    let resolvers = resvg::usvg::Resolvers {
        font: &font_resolver,
        ..resvg::usvg::Resolvers::default()
    };
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default(), &resolvers)
        .map_err(|err| err.to_string())?;
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(canvas_w_px, canvas_h_px).ok_or("无法创建画布")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    image::save_buffer(
        path,
        pixmap.data(),
        canvas_w_px,
        canvas_h_px,
        image::ColorType::Rgba8,
    )
    .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_value_strips_directories_for_files() {
        assert_eq!(
            pretty_value("AnimaLora/三视图/a.safetensors"),
            "a.safetensors"
        );
        assert_eq!(pretty_value("0.4"), "0.4");
        assert_eq!(pretty_value("a/b"), "a/b");
    }

    #[test]
    fn pretty_label_shortens_values_only() {
        assert_eq!(
            pretty_label("替换 demo 模型=AnimaLora/三视图/a.safetensors / CFG=5"),
            "替换 demo 模型=a.safetensors / CFG=5"
        );
    }

    #[test]
    fn wrap_label_splits_segments_and_truncates() {
        let lines = wrap_label("Steps=10 / CFG=5", 400.0, 2, 20.0);
        assert_eq!(lines, vec!["Steps=10", "CFG=5"]);
        let lines = wrap_label("Steps=10 / CFG=5 / Seed=1", 400.0, 2, 20.0);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));
    }

    #[test]
    fn fit_text_truncates_with_ellipsis() {
        assert_eq!(fit_text("abc", 100.0, 18.0), "abc");
        let fitted = fit_text("abcdefghijklmnopqrstuvwxyz", 60.0, 18.0);
        assert!(fitted.ends_with('…'));
        assert!(text_width(&fitted, 18.0) <= 60.0 + 18.0);
    }

    #[test]
    fn xml_escape_handles_special_chars() {
        assert_eq!(xml_escape("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&apos;");
    }

    #[test]
    fn export_grid_renders_png_with_mock_server() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap()
        });
        let port = listener.local_addr().unwrap().port();
        let router = axum::Router::new().route(
            "/comfy/api/view",
            axum::routing::get(|| async {
                let mut png = Vec::new();
                let image = image::RgbaImage::from_pixel(256, 192, image::Rgba([200, 80, 40, 255]));
                image
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .unwrap();
                ([("content-type", "image/png")], png)
            }),
        );
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let api = LocalApi::new(format!("http://127.0.0.1:{port}"));
        let items = vec![
            XyzRunItem {
                id: "a".to_owned(),
                label: "Steps=10 / CFG=5".to_owned(),
                patch: serde_json::Map::new(),
                status: XyzStatus::Success,
                result: Some(crate::generation::JobResult {
                    prompt_id: "p1".to_owned(),
                    images: vec![crate::generation::JobImage {
                        filename: "a.png".to_owned(),
                        subfolder: String::new(),
                        kind: "output".to_owned(),
                        path: "/comfy/api/view?filename=a.png&type=output".to_owned(),
                        node_title: None,
                    }],
                    texts: Vec::new(),
                    meta: None,
                }),
                error: None,
                combo_index: Some(0),
            },
            XyzRunItem {
                id: "b".to_owned(),
                label: "Steps=10 / CFG=7".to_owned(),
                patch: serde_json::Map::new(),
                status: XyzStatus::Failed,
                result: None,
                error: Some("boom".to_owned()),
                combo_index: Some(1),
            },
        ];
        let axes = vec![
            XyzAxis::new(true, "steps", "10"),
            XyzAxis::new(true, "cfg", "5,7"),
        ];
        let dir = std::path::PathBuf::from("target/test-tmp");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("xyz-grid-test.png");
        let _ = std::fs::remove_file(&path);
        export_xyz_grid(&api, &items, &axes, &[], &[], "default", &path).unwrap();
        let decoded = image::open(&path).unwrap();
        assert!(decoded.width() > 64);
        assert!(decoded.height() > 64);
        let _ = std::fs::remove_file(&path);
    }
}
