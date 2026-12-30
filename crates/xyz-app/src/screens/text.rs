//! S2.9 文字特效页签（对齐 `TextGenerationPanel.tsx` + `DrawTextControls.tsx` + `HandwritingBoardModal.tsx`）。
//!
//! 与默认生图共用 `comfyui_default_params`（`drawText` 字段）；底部 4 个按钮分别走默认/多人/高清/Anima 构建器。
//! 手写板导出两张同尺寸 PNG（彩图黑底彩字 / mask 白字黑底），固定文件名上传 `/comfy/api/upload/image`。

use std::io::Cursor;

use egui::epaint::TextShape;
use egui::{
    Align, Align2, Color32, Context, Id, Layout, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2,
};
use serde_json::Value;
use xyz_core::workflow::DrawTextParams;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized_w, checkbox, divider, field, gradient_button_w, modal, modal_actions,
    muted_label, number_input, pill, rounded_image, rounded_rect, select, slider_f32, text_input,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::api::LocalApi;
use crate::state::{AppEvent, AppState};

pub const GRADIENT_DIRECTIONS: &[(&str, &str)] = &[
    ("none", "无"),
    ("horizontal", "横向"),
    ("vertical", "纵向"),
    ("diagonal", "对角线"),
    ("angle", "自定义角度"),
];
pub const LAYOUT_DIRECTIONS: &[(&str, &str)] = &[("horizontal", "横向"), ("vertical", "纵向")];
pub const H_ALIGNS: &[(&str, &str)] = &[("left", "居左"), ("center", "居中"), ("right", "居右")];
pub const V_ALIGNS: &[(&str, &str)] = &[("top", "居上"), ("center", "居中"), ("bottom", "居下")];
pub const DIRECTIONS: &[(&str, &str)] = &[("ltr", "左到右"), ("rtl", "右到左")];
pub const DECORATION_OPTIONS: &[(&str, &str)] = &[
    ("none", "无"),
    ("underline", "下划线"),
    ("bold_underline", "粗下划线"),
    ("double_underline", "双下划线"),
    ("dotted_underline", "点状下划线"),
    ("dashed_underline", "虚线下划线"),
    ("wave_underline", "波浪下划线"),
    ("underline_bold_wavy", "粗波浪下划线"),
    ("dot_dash_underline", "点划线下划线"),
    ("double_wave_underline", "双波浪下划线"),
    ("zigzag_underline", "锯齿下划线"),
    ("strikethrough", "删除线"),
    ("double_strikethrough", "双删除线"),
    ("double_strikethrough_bold", "粗双删除线"),
    ("overline", "上划线"),
    ("dashed_overline", "虚线上划线"),
    ("wave_overline", "波浪上划线"),
    ("overline_bold_wavy", "粗波浪上划线"),
    ("underline_overline", "上下划线"),
    ("double_underline_overline", "双上下划线"),
    ("both", "下划线+删除线"),
    ("cross_out", "叉号划除"),
    ("box", "边框"),
    ("double_box", "双线边框"),
    ("dotted_box", "点状边框"),
    ("dashed_box", "虚线边框"),
    ("wavy_box", "波浪边框"),
    ("neon_border", "霓虹边框"),
    ("shadow_box", "投影边框"),
    ("corners", "直角边框"),
    ("star_corners", "星角边框"),
    ("stitch", "缝线效果"),
    ("background_box", "背景块"),
    ("rounded_box", "圆角背景"),
    ("capsule", "胶囊样式"),
    ("pill_border", "胶囊边框"),
    ("highlight", "荧光笔"),
    ("parallelogram", "平行四边形"),
    ("trapezoid", "梯形样式"),
    ("speech_bubble", "对话气泡"),
    ("comic_bubble", "漫画气泡"),
    ("cloud_bubble", "云朵气泡"),
    ("explosion", "爆炸气泡"),
    ("circle", "圆圈"),
    ("rhombus", "菱形"),
    ("tag", "标签样式"),
    ("ribbon", "丝带样式"),
    ("double_ribbon", "双丝带"),
    ("banner", "条幅样式"),
    ("leaf_box", "树叶样式"),
    ("heart_box", "爱心背景"),
    ("bracket_parenthesis", "小括号 ()"),
    ("bracket", "方括号 []"),
    ("bracket_double", "双中括号 [[]]"),
    ("bracket_square_bold", "粗方括号 【】"),
    ("bracket_curly", "大括号 {}"),
    ("bracket_angle", "尖括号 <>"),
    ("arrow_pointer", "箭头指向 ->"),
    ("diamond_ends", "两端菱形"),
    ("circle_ends", "两端圆点"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HwTool {
    Draw,
    Erase,
}

/// 一笔手写笔迹：`points` 为 0..1 归一化坐标，`brush` 为相对画布宽度的笔刷直径。
#[derive(Clone)]
pub struct HwStroke {
    pub points: Vec<(f32, f32)>,
    pub brush: f32,
    pub color: [u8; 4],
    pub erase: bool,
}

pub struct HandwritingBoard {
    pub strokes: Vec<HwStroke>,
    pub current: Option<HwStroke>,
    pub tool: HwTool,
    pub brush: f32,
    pub color: Color32,
    pub opacity: f32,
    pub error: String,
    /// 重画场景：已上传手写层彩图（PNG 字节 + 解码后的图像/纹理），保存时作为底层与笔迹合成。
    pub base_png: Option<Vec<u8>>,
    pub base_image: Option<egui::ColorImage>,
    pub base_tex: Option<egui::TextureHandle>,
    pub base_loading: bool,
}

impl Default for HandwritingBoard {
    fn default() -> Self {
        Self {
            strokes: Vec::new(),
            current: None,
            tool: HwTool::Draw,
            brush: 6.0,
            color: Color32::WHITE,
            opacity: 100.0,
            error: String::new(),
            base_png: None,
            base_image: None,
            base_tex: None,
            base_loading: false,
        }
    }
}

impl HandwritingBoard {
    pub fn undo(&mut self) {
        self.strokes.pop();
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
        self.current = None;
        self.base_png = None;
        self.base_image = None;
        self.base_tex = None;
        self.base_loading = false;
    }

    pub fn has_content(&self) -> bool {
        !self.strokes.is_empty() || self.base_image.is_some()
    }

    /// 把上一次上传的手写层彩图读回画布底层（对齐 TS `initialImageUrl` 回显）。
    pub fn set_base(&mut self, ctx: &Context, png: Vec<u8>) {
        self.base_loading = false;
        match xyz_media::decode_image(&png) {
            Ok(image) => {
                self.base_tex = Some(ctx.load_texture(
                    "handwriting-base",
                    image.clone(),
                    egui::TextureOptions::LINEAR,
                ));
                self.base_image = Some(image);
                self.base_png = Some(png);
            }
            Err(err) => self.error = format!("读取上一次手写层失败：{err}"),
        }
    }
}

#[derive(Default)]
pub struct TextTabState {
    pub board: Option<HandwritingBoard>,
    pub uploading: bool,
    pub status: String,
    pub status_until: f64,
}

pub fn sync_mode(dt: &DrawTextParams) -> &str {
    match dt.sync_mode.as_deref() {
        Some(mode) if !mode.is_empty() => mode,
        _ if dt.sync_with_image => "default",
        _ => "manual",
    }
}

pub fn resolve_canvas_size(
    dt: &DrawTextParams,
    default_size: (i64, i64),
    highres_size: Option<(i64, i64)>,
) -> (i64, i64) {
    match sync_mode(dt) {
        "default" => default_size,
        "highres" => highres_size.unwrap_or(default_size),
        _ => (
            if dt.width > 0.0 { dt.width as i64 } else { 800 },
            if dt.height > 0.0 {
                dt.height as i64
            } else {
                600
            },
        ),
    }
}

pub fn parse_hex_color(value: &str) -> Option<Color32> {
    let hex = value.trim().strip_prefix('#')?;
    let byte = |range: std::ops::Range<usize>| u8::from_str_radix(hex.get(range)?, 16).ok();
    match hex.len() {
        6 => Some(Color32::from_rgb(byte(0..2)?, byte(2..4)?, byte(4..6)?)),
        8 => Some(Color32::from_rgba_unmultiplied(
            byte(0..2)?,
            byte(2..4)?,
            byte(4..6)?,
            byte(6..8)?,
        )),
        _ => None,
    }
}

pub fn format_hex_color(color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

struct Layer<'a> {
    buf: &'a mut [u8],
    width: u32,
    height: u32,
}

impl Layer<'_> {
    fn dab(&mut self, cx: f32, cy: f32, radius: f32, color: [u8; 4], erase: bool) {
        if radius <= 0.0 {
            return;
        }
        let width = self.width;
        let height = self.height;
        let x0 = (cx - radius - 1.0).floor().max(0.0) as i64;
        let y0 = (cy - radius - 1.0).floor().max(0.0) as i64;
        let x1 = (cx + radius + 1.0).ceil().min(width as f32 - 1.0) as i64;
        let y1 = (cy + radius + 1.0).ceil().min(height as f32 - 1.0) as i64;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let cov = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let idx = ((y as u32 * width + x as u32) * 4) as usize;
                if erase {
                    let a = self.buf[idx + 3] as f32 / 255.0;
                    let na = a * (1.0 - cov);
                    self.buf[idx + 3] = (na * 255.0).round() as u8;
                    if self.buf[idx + 3] == 0 {
                        self.buf[idx] = 0;
                        self.buf[idx + 1] = 0;
                        self.buf[idx + 2] = 0;
                    }
                } else {
                    let sa = cov * (color[3] as f32 / 255.0);
                    if sa <= 0.0 {
                        continue;
                    }
                    let da = self.buf[idx + 3] as f32 / 255.0;
                    let out_a = sa + da * (1.0 - sa);
                    if out_a <= 0.0 {
                        continue;
                    }
                    for (c, &channel) in color.iter().enumerate().take(3) {
                        let out = (channel as f32 * sa
                            + self.buf[idx + c] as f32 * da * (1.0 - sa))
                            / out_a;
                        self.buf[idx + c] = out.round().clamp(0.0, 255.0) as u8;
                    }
                    self.buf[idx + 3] = (out_a * 255.0).round() as u8;
                }
            }
        }
    }

    fn segment(
        &mut self,
        from: (f32, f32),
        to: (f32, f32),
        radius: f32,
        color: [u8; 4],
        erase: bool,
    ) {
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        let len = (dx * dx + dy * dy).sqrt();
        let step = (radius * 0.35).max(0.75);
        let steps = ((len / step).ceil() as usize).max(1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.dab(from.0 + dx * t, from.1 + dy * t, radius, color, erase);
        }
    }
}

/// 把笔迹渲染成直通 alpha 的 RGBA 图层（透明底 + 彩色笔迹，橡皮擦除 alpha）。
/// `base` 为上一次手写层彩图（重画场景）：先按画布尺寸拉伸铺底，再叠加笔迹/擦除。
pub fn render_handwriting_layers(
    width: u32,
    height: u32,
    strokes: &[HwStroke],
    base: Option<&egui::ColorImage>,
) -> Vec<u8> {
    let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
    if let Some(base) = base {
        let [bw, bh] = base.resolution();
        let (bw, bh) = (bw.max(1), bh.max(1));
        let raw = base.as_raw();
        for y in 0..height as usize {
            let sy = (((y as f32 + 0.5) * bh as f32 / height as f32).floor() as usize).min(bh - 1);
            for x in 0..width as usize {
                let sx =
                    (((x as f32 + 0.5) * bw as f32 / width as f32).floor() as usize).min(bw - 1);
                let src = (sy * bw + sx) * 4;
                let dst = (y * width as usize + x) * 4;
                buf[dst..dst + 4].copy_from_slice(&raw[src..src + 4]);
            }
        }
    }
    {
        let mut layer = Layer {
            buf: &mut buf,
            width,
            height,
        };
        for stroke in strokes {
            let radius = (stroke.brush * width as f32 * 0.5).max(0.5);
            let pts: Vec<(f32, f32)> = stroke
                .points
                .iter()
                .map(|(x, y)| (x * width as f32, y * height as f32))
                .collect();
            if pts.is_empty() {
                continue;
            }
            if pts.len() == 1 {
                layer.dab(pts[0].0, pts[0].1, radius, stroke.color, stroke.erase);
                continue;
            }
            for pair in pts.windows(2) {
                layer.segment(pair[0], pair[1], radius, stroke.color, stroke.erase);
            }
        }
    }
    buf
}

/// 导出两张 PNG：彩图（黑底 + 笔迹）与 mask（白笔迹黑底，取 red 通道作 alpha）。
pub fn render_handwriting_pngs(
    width: u32,
    height: u32,
    strokes: &[HwStroke],
    base: Option<&egui::ColorImage>,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    if width == 0 || height == 0 {
        return Err("画布尺寸无效".to_owned());
    }
    let layer = render_handwriting_layers(width, height, strokes, base);
    let mut color_buf = vec![0u8; layer.len()];
    let mut mask_buf = vec![0u8; layer.len()];
    for (i, px) in layer.as_chunks::<4>().0.iter().enumerate() {
        let a = px[3] as f32 / 255.0;
        let base = i * 4;
        for c in 0..3 {
            color_buf[base + c] = (px[c] as f32 * a).round() as u8;
            mask_buf[base + c] = (255.0 * a).round() as u8;
        }
        color_buf[base + 3] = 255;
        mask_buf[base + 3] = 255;
    }
    let encode = |buf: Vec<u8>| -> Result<Vec<u8>, String> {
        let img = image::RgbaImage::from_raw(width, height, buf)
            .ok_or_else(|| "手写层导出失败".to_owned())?;
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|err| err.to_string())?;
        Ok(out)
    };
    Ok((encode(color_buf)?, encode(mask_buf)?))
}

pub fn parse_upload_name(value: &Value) -> Result<String, String> {
    value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "上传响应缺少 name".to_owned())
}

pub(crate) fn upload_png(api: &LocalApi, bytes: Vec<u8>, name: &str) -> Result<String, String> {
    let part = reqwest::blocking::multipart::Part::bytes(bytes)
        .file_name(name.to_owned())
        .mime_str("image/png")
        .map_err(|err| err.to_string())?;
    let form = reqwest::blocking::multipart::Form::new()
        .part("image", part)
        .text("type", "input")
        .text("overwrite", "true");
    let value = api.post_multipart("/comfy/api/upload/image", form)?;
    parse_upload_name(&value)
}

pub fn upload_handwriting(
    api: &LocalApi,
    width: u32,
    height: u32,
    strokes: &[HwStroke],
    base: Option<&egui::ColorImage>,
) -> Result<(String, String), String> {
    let (color_png, mask_png) = render_handwriting_pngs(width, height, strokes, base)?;
    let image_name = upload_png(api, color_png, "xyz_handwriting.png")?;
    let mask_name = upload_png(api, mask_png, "xyz_handwriting_mask.png")?;
    Ok((image_name, mask_name))
}

pub fn spawn_upload_handwriting(
    ctx: &Context,
    state: &AppState,
    drawn: (i64, i64),
    strokes: Vec<HwStroke>,
    base: Option<egui::ColorImage>,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = upload_handwriting(
            &api,
            drawn.0.max(1) as u32,
            drawn.1.max(1) as u32,
            &strokes,
            base.as_ref(),
        );
        let _ = tx.send(AppEvent::HandwritingUploaded { result, drawn });
        ctx.request_repaint();
    });
}

/// 重画场景：读取已上传的手写层彩图（`/comfy/api/view`）作为画布底层。
pub fn spawn_load_handwriting_base(ctx: &Context, state: &AppState, image_name: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let url = format!(
            "/comfy/api/view?filename={}&type=input",
            xyz_core::exampleimages::query_escape(&image_name)
        );
        let result = api.get_bytes(&url);
        let _ = tx.send(AppEvent::HandwritingBase(result));
        ctx.request_repaint();
    });
}

fn card<R>(ui: &mut Ui, theme: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn grid_row(
    ui: &mut Ui,
    gap: f32,
    col_w: f32,
    height: f32,
    mut add: impl FnMut(&mut Ui, usize, f32),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..3 {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, height), Sense::hover());
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            add(&mut child, col, col_w);
        }
    });
}

fn color_field(ui: &mut Ui, theme: &Theme, label: &str, value: &mut String, width: f32) -> bool {
    field(ui, theme, label, |ui| {
        ui.horizontal(|ui| {
            let mut changed = false;
            let mut color = parse_hex_color(value).unwrap_or(Color32::WHITE);
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut color,
                egui::color_picker::Alpha::OnlyBlend,
            )
            .changed()
            {
                *value = format_hex_color(color);
                changed = true;
            }
            if text_input(ui, theme, value, "#FFFFFF", (width - 76.0).max(50.0)).changed() {
                changed = true;
            }
            changed
        })
        .inner
    })
}

fn f64_number(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut f64,
    range: std::ops::RangeInclusive<i64>,
    width: f32,
) -> bool {
    let mut v = value.round() as i64;
    if number_input(ui, theme, &mut v, range, width).changed() {
        *value = v as f64;
        true
    } else {
        false
    }
}

fn select_table(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    selected: &mut String,
    table: &[(&str, &str)],
    width: f32,
) -> bool {
    let opts: Vec<(String, &str)> = table
        .iter()
        .map(|(value, label)| ((*value).to_owned(), *label))
        .collect();
    select(ui, theme, id_salt, selected, &opts, width)
}

fn header(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Type", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("文字特效 & 水印")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
    });
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    if state.text_tab.status_until > 0.0 && now > state.text_tab.status_until {
        state.text_tab.status.clear();
        state.text_tab.status_until = 0.0;
    }
    header(ui, cx, &theme);
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(10.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();

    let mut dt = state
        .default_tab
        .params
        .draw_text
        .clone()
        .unwrap_or_default();
    let default_size = (
        state.default_tab.params.width,
        state.default_tab.params.height,
    );
    let highres_size = (
        state.highres_tab.params.base.width,
        state.highres_tab.params.base.height,
    );
    let (canvas_w, canvas_h) = resolve_canvas_size(&dt, default_size, Some(highres_size));
    let mut changed = false;
    if dt.enabled && dt.font.trim().is_empty() {
        if let Some(first) = state.default_tab.options.fonts.first() {
            dt.font = first.clone();
            changed = true;
        }
    }

    // 启用 + 同步尺寸
    card(ui, &theme, |ui| {
        if checkbox(ui, &theme, &mut dt.enabled, "启用文字特效叠加").changed() {
            changed = true;
        }
        if dt.enabled {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let mode = sync_mode(&dt).to_owned();
                let options: Vec<(String, String)> = vec![
                    (
                        "default".to_owned(),
                        format!("同步默认尺寸 ({}x{})", default_size.0, default_size.1),
                    ),
                    (
                        "highres".to_owned(),
                        format!("同步高清尺寸 ({}x{})", highres_size.0, highres_size.1),
                    ),
                    ("manual".to_owned(), "手动指定".to_owned()),
                ];
                for (value, label) in &options {
                    if pill(ui, &theme, label, mode == *value).clicked() && mode != *value {
                        if value == "manual" {
                            dt.width = canvas_w as f64;
                            dt.height = canvas_h as f64;
                        }
                        dt.sync_with_image = value != "manual";
                        dt.sync_mode = Some(value.clone());
                        changed = true;
                    }
                }
            });
            if sync_mode(&dt) == "manual" {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    muted_label(ui, &theme, "手动尺寸:");
                    let mut w = dt.width as i64;
                    let mut h = dt.height as i64;
                    if number_input(ui, &theme, &mut w, 64..=8192, 80.0).changed() {
                        dt.width = w as f64;
                        changed = true;
                    }
                    muted_label(ui, &theme, "x");
                    if number_input(ui, &theme, &mut h, 64..=8192, 80.0).changed() {
                        dt.height = h as f64;
                        changed = true;
                    }
                });
            }
        }
    });
    ui.add_space(8.0);

    // 手写图层
    let mut hw = dt.handwriting.clone().unwrap_or_default();
    let mut hw_changed = false;
    let mut open_board = false;
    let mut clear_hw = false;
    card(ui, &theme, |ui| {
        ui.horizontal_wrapped(|ui| {
            if checkbox(ui, &theme, &mut hw.enabled, "启用手写图层").changed() {
                hw_changed = true;
            }
            let label = if hw.image_name.is_empty() {
                "打开手写板"
            } else {
                "重新绘制"
            };
            if button(
                ui,
                cx,
                ButtonKind::Secondary,
                label,
                Some("Brush"),
                !state.text_tab.uploading,
            )
            .clicked()
            {
                open_board = true;
            }
            if !hw.image_name.is_empty() {
                let url = format!(
                    "/comfy/api/view?filename={}&type=input",
                    xyz_core::exampleimages::query_escape(&hw.image_name)
                );
                state.ensure_image(&ctx, &url);
                if let Some(tex) = state.textures.get(&url) {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    rounded_image(
                        ui.painter(),
                        tex.id(),
                        rect,
                        egui::CornerRadius::same(6),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                if button(ui, cx, ButtonKind::Secondary, "清除手写层", Some("X"), true).clicked()
                {
                    clear_hw = true;
                }
            }
            if state.text_tab.uploading {
                muted_label(ui, &theme, "上传中…");
            }
        });
        if !hw.image_name.is_empty() {
            if let (Some(dw), Some(dh)) = (hw.drawn_width, hw.drawn_height) {
                if dw as i64 != canvas_w || dh as i64 != canvas_h {
                    ui.add_space(4.0);
                    muted_label(
                        ui,
                        &theme,
                        &format!(
                            "当前生图尺寸 {canvas_w}×{canvas_h} 与导出时 {}×{} 不同，笔迹将被拉伸，建议重新绘制",
                            dw as i64, dh as i64
                        ),
                    );
                }
            }
        }
    });
    if clear_hw {
        hw.enabled = false;
        hw.image_name.clear();
        hw.mask_name.clear();
        hw_changed = true;
    }
    if hw_changed {
        dt.handwriting = Some(hw.clone());
        changed = true;
    }
    if open_board {
        let mut board = HandwritingBoard::default();
        if !hw.image_name.is_empty() {
            board.base_loading = true;
            spawn_load_handwriting_base(&ctx, state, hw.image_name.clone());
        }
        state.text_tab.board = Some(board);
    }
    ui.add_space(8.0);

    if dt.enabled {
        if preview_canvas(ui, &theme, &mut dt, canvas_w, canvas_h) {
            changed = true;
        }
        ui.add_space(8.0);

        let fonts_list = state.default_tab.options.fonts.clone();
        let gap = 14.0;
        let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);

        // 文字内容
        field(ui, &theme, "文字内容", |ui| {
            if text_input(
                ui,
                &theme,
                &mut dt.text,
                "输入要绘制的文字...",
                (ui.available_width() - 8.0).max(120.0),
            )
            .changed()
            {
                changed = true;
            }
        });
        ui.add_space(8.0);

        // 排版：字体 / 字号 / 文字颜色
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, &theme, "字体", |ui| {
                    if fonts_list.is_empty() {
                        if text_input(ui, &theme, &mut dt.font, "字体文件名", w).changed() {
                            changed = true;
                        }
                    } else {
                        let mut labels = fonts_list.clone();
                        if !dt.font.is_empty() && !fonts_list.contains(&dt.font) {
                            labels.insert(0, dt.font.clone());
                        }
                        let opts: Vec<(String, &str)> =
                            labels.iter().map(|f| (f.clone(), f.as_str())).collect();
                        let mut font = dt.font.clone();
                        if select(ui, &theme, "text-font", &mut font, &opts, w) {
                            dt.font = font;
                            changed = true;
                        }
                    }
                });
            }
            1 => {
                field(ui, &theme, "字号", |ui| {
                    if f64_number(ui, &theme, &mut dt.size, 8..=400, w) {
                        changed = true;
                    }
                });
            }
            _ => {
                changed |= color_field(ui, &theme, "文字颜色", &mut dt.color, w);
            }
        });

        // 自动换行宽 / 行间距 / 字间距
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, &theme, "自动换行宽", |ui| {
                    if f64_number(ui, &theme, &mut dt.max_width, 0..=8192, w) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, &theme, "行间距", |ui| {
                    if f64_number(ui, &theme, &mut dt.line_spacing, -200..=400, w) {
                        changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "字间距", |ui| {
                    if f64_number(ui, &theme, &mut dt.letter_spacing, -100..=200, w) {
                        changed = true;
                    }
                });
            }
        });

        // 排列方向 / 水平对齐 / 垂直对齐
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, &theme, "排列方向", |ui| {
                    if select_table(
                        ui,
                        &theme,
                        "text-layout",
                        &mut dt.layout_direction,
                        LAYOUT_DIRECTIONS,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, &theme, "水平对齐", |ui| {
                    if select_table(
                        ui,
                        &theme,
                        "text-halign",
                        &mut dt.horizontal_align,
                        H_ALIGNS,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "垂直对齐", |ui| {
                    if select_table(
                        ui,
                        &theme,
                        "text-valign",
                        &mut dt.vertical_align,
                        V_ALIGNS,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
        });

        // 文字方向 / 文字旋转 / 文字装饰
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, &theme, "文字方向", |ui| {
                    if select_table(
                        ui,
                        &theme,
                        "text-direction",
                        &mut dt.direction,
                        DIRECTIONS,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, &theme, "文字旋转", |ui| {
                    if f64_number(ui, &theme, &mut dt.rotation, -360..=360, w) {
                        changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "文字装饰", |ui| {
                    if select_table(
                        ui,
                        &theme,
                        "text-decoration",
                        &mut dt.decoration,
                        DECORATION_OPTIONS,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
        });
        ui.add_space(8.0);

        // 特效组
        card(ui, &theme, |ui| {
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "描边粗细", |ui| {
                        if f64_number(ui, &theme, &mut dt.stroke_width, 0..=100, w) {
                            changed = true;
                        }
                    });
                }
                1 => {
                    changed |= color_field(ui, &theme, "描边颜色", &mut dt.stroke_color, w);
                }
                _ => {}
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "阴影距离", |ui| {
                        if f64_number(ui, &theme, &mut dt.shadow_distance, 0..=100, w) {
                            changed = true;
                        }
                    });
                }
                1 => {
                    field(ui, &theme, "阴影模糊", |ui| {
                        if f64_number(ui, &theme, &mut dt.shadow_blur, 0..=100, w) {
                            changed = true;
                        }
                    });
                }
                _ => {
                    changed |= color_field(ui, &theme, "阴影颜色", &mut dt.shadow_color, w);
                }
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "发光模糊", |ui| {
                        if f64_number(ui, &theme, &mut dt.glow_blur, 0..=100, w) {
                            changed = true;
                        }
                    });
                }
                1 => {
                    changed |= color_field(ui, &theme, "发光颜色", &mut dt.glow_color, w);
                }
                _ => {
                    changed |= color_field(ui, &theme, "背景颜色", &mut dt.background_color, w);
                }
            });
        });
        ui.add_space(8.0);

        // 渐变
        card(ui, &theme, |ui| {
            ui.horizontal_wrapped(|ui| {
                field(ui, &theme, "渐变模式", |ui| {
                    if select_table(
                        ui,
                        &theme,
                        "text-gradient",
                        &mut dt.gradient_direction,
                        GRADIENT_DIRECTIONS,
                        180.0,
                    ) {
                        changed = true;
                    }
                });
                if dt.gradient_direction == "angle" {
                    field(ui, &theme, "渐变角度", |ui| {
                        if f64_number(ui, &theme, &mut dt.gradient_angle, -360..=360, 90.0) {
                            changed = true;
                        }
                    });
                }
                if dt.gradient_direction != "none" {
                    ui.add_space(8.0);
                    if button(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        "+ 追加颜色",
                        Some("Plus"),
                        true,
                    )
                    .clicked()
                    {
                        if dt.gradient_colors.is_empty() {
                            dt.gradient_colors = vec![dt.color.clone(), dt.color2.clone()];
                        }
                        dt.gradient_colors.push("#FFFFFF".to_owned());
                        changed = true;
                    }
                }
            });
            if dt.gradient_direction != "none" {
                ui.add_space(6.0);
                let mut colors = if dt.gradient_colors.is_empty() {
                    vec![dt.color.clone(), dt.color2.clone()]
                } else {
                    dt.gradient_colors.clone()
                };
                let mut remove_index: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (index, value) in colors.iter_mut().enumerate() {
                        let mut color = parse_hex_color(value).unwrap_or(Color32::WHITE);
                        if egui::color_picker::color_edit_button_srgba(
                            ui,
                            &mut color,
                            egui::color_picker::Alpha::Opaque,
                        )
                        .changed()
                        {
                            *value = format_hex_color(color);
                            changed = true;
                        }
                        if button(ui, cx, ButtonKind::Secondary, "×", None, true).clicked() {
                            remove_index = Some(index);
                        }
                    }
                });
                if let Some(index) = remove_index {
                    colors.remove(index);
                    dt.gradient_colors = if colors.len() >= 2 {
                        colors
                    } else {
                        Vec::new()
                    };
                    changed = true;
                } else if changed {
                    dt.gradient_colors = colors;
                }
            }
        });
    } else {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), Sense::hover());
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 8.0, theme.surface_alt());
        painter.rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, theme.border()),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "文字功能已关闭。勾选上方“启用”开启高级文字特效与水印功能。",
            fonts::regular(13.0),
            theme.muted(),
        );
    }

    if changed {
        state.default_tab.params.draw_text = Some(dt);
        state.persist_default_params();
    }
}

pub fn show_footer(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let default_size = (
        state.default_tab.params.width,
        state.default_tab.params.height,
    );
    let highres_size = (
        state.highres_tab.params.base.width,
        state.highres_tab.params.base.height,
    );
    let dt = state
        .default_tab
        .params
        .draw_text
        .clone()
        .unwrap_or_default();
    let (canvas_w, canvas_h) = resolve_canvas_size(&dt, default_size, Some(highres_size));
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let gap = 10.0;
        let btn_w = ((ui.available_width() - gap * 4.0) / 5.0).max(90.0);
        let running = state.progress.running;
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if running {
                "生成中…"
            } else {
                "默认生图"
            },
            Some("Sparkles"),
            !running,
            btn_w,
        )
        .clicked()
        {
            state.start_default_generation(&ctx);
        }
        if gradient_button_w(
            ui,
            cx,
            "多人",
            Some("UserRound"),
            true,
            btn_w,
            Color32::from_rgb(0x74, 0x37, 0x95),
            Color32::from_rgb(0x9b, 0x51, 0xe0),
        )
        .clicked()
        {
            state.start_multi_generation_with_text(&ctx);
        }
        if gradient_button_w(
            ui,
            cx,
            "高清",
            Some("ImageUp"),
            !running,
            btn_w,
            Color32::from_rgb(0x27, 0xae, 0x60),
            Color32::from_rgb(0x2e, 0xcc, 0x71),
        )
        .clicked()
        {
            state.start_highres_generation_with_text(&ctx);
        }
        if gradient_button_w(
            ui,
            cx,
            "Anima",
            Some("Wand2"),
            true,
            btn_w,
            Color32::from_rgb(0xd1, 0x7e, 0x47),
            Color32::from_rgb(0xe1, 0x70, 0x55),
        )
        .clicked()
        {
            state.start_anima_generation(&ctx);
        }
        if gradient_button_w(
            ui,
            cx,
            "Moss",
            Some("Zap"),
            !running,
            btn_w,
            Color32::from_rgb(0x0e, 0x9f, 0x8f),
            Color32::from_rgb(0x14, 0xb8, 0xa6),
        )
        .clicked()
        {
            state.start_moss_generation_with_text(&ctx);
        }
        if !state.text_tab.status.is_empty() {
            muted_label(ui, &theme, &state.text_tab.status);
        }
    });

    board_modal(&ctx, cx, state, canvas_w, canvas_h);
}

fn preview_canvas(
    ui: &mut Ui,
    theme: &Theme,
    dt: &mut DrawTextParams,
    canvas_w: i64,
    canvas_h: i64,
) -> bool {
    let w = canvas_w.max(1) as f32;
    let h = canvas_h.max(1) as f32;
    let avail_w = ui.available_width().max(200.0);
    let mut changed = false;

    // 容器（对齐 TS `.draw-text-canvas-container`：圆角 12、边框、surface-alt 底 + 顶部工具栏）
    let toolbar_h = 34.0_f32;
    let pad = 40.0_f32;
    let inner_w = (avail_w - pad * 2.0).max(120.0);
    let (cw, ch) = if w >= h {
        let cw = inner_w.min(800.0);
        (cw, (cw * h / w).max(60.0))
    } else {
        let ch = 450.0_f32.min(inner_w * h / w).max(60.0);
        ((ch * w / h).max(60.0), ch)
    };
    let wrapper_h = (ch + pad * 2.0).max(400.0);
    let total_h = toolbar_h + wrapper_h;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(avail_w, total_h), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        outer,
        12,
        theme.surface_alt(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let toolbar = Rect::from_min_size(outer.min, Vec2::new(avail_w, toolbar_h));
    painter.rect_filled(
        toolbar,
        egui::CornerRadius {
            nw: 12,
            ne: 12,
            sw: 0,
            se: 0,
        },
        theme.surface(),
    );
    painter.line_segment(
        [toolbar.left_bottom(), toolbar.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    painter.text(
        egui::pos2(toolbar.left() + 16.0, toolbar.center().y),
        Align2::LEFT_CENTER,
        "文字位置视觉调整 (点击/拖拽紫色准星)",
        fonts::bold(13.0),
        theme.muted(),
    );
    painter.text(
        egui::pos2(toolbar.right() - 16.0, toolbar.center().y),
        Align2::RIGHT_CENTER,
        format!("当前画布比例: {canvas_w} x {canvas_h} ({:.2}:1)", w / h),
        fonts::regular(13.0),
        theme.muted(),
    );

    let wrapper = Rect::from_min_max(Pos2::new(outer.left(), toolbar.bottom()), outer.max);
    let rect = Rect::from_center_size(wrapper.center(), Vec2::new(cw, ch));
    let scale = cw / w;

    // 棋盘格底（20px 格，surface / surface-alt 交替）
    painter.rect_filled(rect, 0.0, theme.surface_alt());
    let cell = 20.0_f32;
    let cols = (cw / cell).ceil() as i32;
    let rows = (ch / cell).ceil() as i32;
    for row in 0..rows {
        for col in 0..cols {
            if (row + col) % 2 == 0 {
                continue;
            }
            let min = Pos2::new(
                rect.left() + col as f32 * cell,
                rect.top() + row as f32 * cell,
            );
            let max = Pos2::new(
                (min.x + cell).min(rect.right()),
                (min.y + cell).min(rect.bottom()),
            );
            painter.rect_filled(Rect::from_min_max(min, max), 0.0, theme.surface());
        }
    }
    if let Some(bg) = parse_hex_color(&dt.background_color) {
        if bg.a() > 0 {
            painter.rect_filled(rect, 0.0, bg);
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(2.0, theme.border_strong()),
        StrokeKind::Inside,
    );

    let response = ui
        .interact(
            rect,
            ui.scope_id().with("draw-text-preview"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    let align_x = match dt.horizontal_align.as_str() {
        "center" => 0.5,
        "right" => 1.0,
        _ => 0.0,
    };
    let align_y = match dt.vertical_align.as_str() {
        "center" => 0.5,
        "bottom" => 1.0,
        _ => 0.0,
    };
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let cx = ((pos.x - rect.left()) / scale) as f64;
            let cy = ((pos.y - rect.top()) / scale) as f64;
            let ox = (cx - w as f64 * align_x).round();
            let oy = (cy - h as f64 * align_y).round();
            if (ox - dt.offset_x).abs() > 0.5 || (oy - dt.offset_y).abs() > 0.5 {
                dt.offset_x = ox;
                dt.offset_y = oy;
                changed = true;
            }
        }
    }

    let anchor = Pos2::new(
        rect.left() + (dt.offset_x + w as f64 * align_x) as f32 * scale,
        rect.top() + (dt.offset_y + h as f64 * align_y) as f32 * scale,
    );
    let preview_text = if dt.text.is_empty() {
        "文字预览位置"
    } else {
        dt.text.as_str()
    };
    let font_size = ((dt.size as f32) * scale).clamp(6.0, 300.0);
    let base_color = parse_hex_color(&dt.color).unwrap_or(Color32::WHITE);
    let color = Color32::from_rgba_unmultiplied(
        base_color.r(),
        base_color.g(),
        base_color.b(),
        (base_color.a() as f32 * 0.8) as u8,
    );
    let anchor2 = match (dt.horizontal_align.as_str(), dt.vertical_align.as_str()) {
        ("center", "center") => Align2::CENTER_CENTER,
        ("center", "bottom") => Align2::CENTER_BOTTOM,
        ("center", _) => Align2::CENTER_TOP,
        ("right", "center") => Align2::RIGHT_CENTER,
        ("right", "bottom") => Align2::RIGHT_BOTTOM,
        ("right", _) => Align2::RIGHT_TOP,
        (_, "center") => Align2::LEFT_CENTER,
        (_, "bottom") => Align2::LEFT_BOTTOM,
        _ => Align2::LEFT_TOP,
    };
    // TS 文本块有 4px 8px 内边距：对齐点落在内边距外沿，文字内容相应内缩。
    let text_anchor = Pos2::new(
        anchor.x
            + match dt.horizontal_align.as_str() {
                "center" => 0.0,
                "right" => -8.0,
                _ => 8.0,
            },
        anchor.y
            + match dt.vertical_align.as_str() {
                "center" => 0.0,
                "bottom" => -4.0,
                _ => 4.0,
            },
    );
    let angle = (dt.rotation as f32).to_radians();
    let shadow = ui.painter().layout_no_wrap(
        preview_text.to_owned(),
        fonts::regular(font_size),
        Color32::from_black_alpha(200),
    );
    let shadow_offset = anchor2.pos_in_rect(&shadow.rect).to_vec2();
    painter.add(Shape::Text(
        TextShape::new(
            text_anchor + Vec2::new(0.0, 2.0) - shadow_offset,
            shadow,
            Color32::from_black_alpha(200),
        )
        .with_angle_and_anchor(angle, anchor2),
    ));
    let galley =
        ui.painter()
            .layout_no_wrap(preview_text.to_owned(), fonts::regular(font_size), color);
    let offset = anchor2.pos_in_rect(&galley.rect).to_vec2();
    painter.add(Shape::Text(
        TextShape::new(text_anchor - offset, galley, color).with_angle_and_anchor(angle, anchor2),
    ));
    // 准星（对齐 TS `.text-anchor`：24×24 圆、#ff00ff 底、白色 2px 描边、白色十字、洋红辉光）
    painter.circle_filled(
        anchor,
        19.0,
        Color32::from_rgba_unmultiplied(255, 0, 255, 46),
    );
    painter.circle_filled(anchor, 12.0, Color32::from_rgb(255, 0, 255));
    painter.circle_stroke(anchor, 12.0, Stroke::new(2.0, Color32::WHITE));
    let cross = Color32::from_white_alpha(204);
    painter.line_segment(
        [anchor - Vec2::new(11.0, 0.0), anchor + Vec2::new(11.0, 0.0)],
        Stroke::new(2.0, cross),
    );
    painter.line_segment(
        [anchor - Vec2::new(0.0, 11.0), anchor + Vec2::new(0.0, 11.0)],
        Stroke::new(2.0, cross),
    );
    ui.add_space(4.0);
    muted_label(
        ui,
        theme,
        &format!(
            "偏移 X: {}  Y: {}",
            dt.offset_x.round() as i64,
            dt.offset_y.round() as i64
        ),
    );
    changed
}

fn board_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, canvas_w: i64, canvas_h: i64) {
    let Some(mut board) = state.text_tab.board.take() else {
        return;
    };
    let theme = cx.theme.clone();
    let uploading = state.text_tab.uploading;
    let mut save = false;
    let mut cancel = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("handwriting-board"),
        "手写板",
        680.0,
        |ui, cx: &mut UiCtx| {
            ui.horizontal_wrapped(|ui| {
                if pill(ui, &theme, "画笔", board.tool == HwTool::Draw).clicked() {
                    board.tool = HwTool::Draw;
                }
                if pill(ui, &theme, "橡皮", board.tool == HwTool::Erase).clicked() {
                    board.tool = HwTool::Erase;
                }
                ui.add_space(8.0);
                muted_label(ui, &theme, "粗细");
                slider_f32(ui, &theme, &mut board.brush, 1.0..=60.0, "", 110.0);
                muted_label(ui, &theme, "不透明度");
                slider_f32(ui, &theme, &mut board.opacity, 0.0..=100.0, "", 110.0);
                let mut color = board.color;
                if egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut color,
                    egui::color_picker::Alpha::Opaque,
                )
                .changed()
                {
                    board.color = color;
                }
                if button(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    "撤销",
                    Some("Undo2"),
                    board.has_content(),
                )
                .clicked()
                {
                    board.undo();
                }
                if button(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    "清空",
                    Some("Trash2"),
                    board.has_content(),
                )
                .clicked()
                {
                    board.clear();
                }
            });
            ui.add_space(8.0);

            let w = canvas_w.max(1) as f32;
            let h = canvas_h.max(1) as f32;
            let avail_w = ui.available_width();
            let scale = (avail_w / w).min(420.0 / h).min(1.0);
            let size = Vec2::new((w * scale).max(120.0), (h * scale).max(120.0));
            let (outer, _) = ui.allocate_exact_size(Vec2::new(avail_w, size.y), Sense::hover());
            let rect = Rect::from_center_size(outer.center(), size);
            let painter = ui.painter().clone();
            let canvas_bg = Color32::from_rgb(24, 24, 28);
            painter.rect_filled(rect, 8.0, canvas_bg);
            painter.rect_stroke(
                rect,
                8.0,
                Stroke::new(1.0, theme.border()),
                StrokeKind::Inside,
            );
            if let Some(tex) = board.base_tex.as_ref() {
                painter.image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            if board.base_loading {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "读取上一次手写层…",
                    fonts::regular(12.0),
                    theme.muted(),
                );
            }
            let to_screen =
                |(x, y): (f32, f32)| Pos2::new(rect.left() + x * size.x, rect.top() + y * size.y);
            for stroke in board.strokes.iter().chain(board.current.iter()) {
                let color = if stroke.erase {
                    canvas_bg
                } else {
                    Color32::from_rgba_unmultiplied(
                        stroke.color[0],
                        stroke.color[1],
                        stroke.color[2],
                        stroke.color[3],
                    )
                };
                let width_px = (stroke.brush * w * scale).max(1.0);
                if stroke.points.len() == 1 {
                    painter.circle_filled(to_screen(stroke.points[0]), width_px * 0.5, color);
                }
                for pair in stroke.points.windows(2) {
                    painter.line_segment(
                        [to_screen(pair[0]), to_screen(pair[1])],
                        Stroke::new(width_px, color),
                    );
                    painter.circle_filled(to_screen(pair[1]), width_px * 0.5, color);
                }
            }
            let response = ui
                .interact(
                    rect,
                    ui.scope_id().with("handwriting-canvas"),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            let norm = |pos: Pos2| {
                (
                    ((pos.x - rect.left()) / size.x).clamp(0.0, 1.0),
                    ((pos.y - rect.top()) / size.y).clamp(0.0, 1.0),
                )
            };
            if response.is_pointer_button_down_on() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let p = norm(pos);
                    if let Some(current) = board.current.as_mut() {
                        let far = current
                            .points
                            .last()
                            .map(|last| (last.0 - p.0).abs() + (last.1 - p.1).abs() > 0.0008)
                            .unwrap_or(true);
                        if far {
                            current.points.push(p);
                        }
                    } else {
                        let c = board.color.to_srgba_unmultiplied();
                        let alpha = (c[3] as f32 * (board.opacity / 100.0))
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        board.current = Some(HwStroke {
                            points: vec![p],
                            brush: (board.brush / w).max(0.0005),
                            color: [c[0], c[1], c[2], alpha],
                            erase: board.tool == HwTool::Erase,
                        });
                    }
                }
            } else if let Some(stroke) = board.current.take() {
                board.strokes.push(stroke);
            }

            if !board.error.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(&board.error)
                        .font(fonts::regular(12.0))
                        .color(theme.danger()),
                );
            }
            ui.add_space(6.0);
            muted_label(
                ui,
                &theme,
                &format!(
                    "画布 {canvas_w}×{canvas_h} · 笔迹原样叠加到生成图（彩图 + mask 两张 PNG 上传到 ComfyUI input/）"
                ),
            );
            modal_actions(ui, |ui| {
                if button(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    if uploading {
                        "上传中…"
                    } else {
                        "保存并上传"
                    },
                    Some("Check"),
                    !uploading && board.has_content(),
                )
                .clicked()
                {
                    save = true;
                }
                if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    cancel = true;
                }
            });
        },
    );

    if save {
        let strokes = board.strokes.clone();
        let base = board.base_image.clone();
        state.text_tab.board = Some(board);
        state.upload_handwriting(ctx, (canvas_w, canvas_h), strokes, base);
        return;
    }
    if outcome.closed || cancel {
        state.text_tab.board = None;
    } else {
        state.text_tab.board = Some(board);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(points: Vec<(f32, f32)>, brush: f32, color: [u8; 4]) -> HwStroke {
        HwStroke {
            points,
            brush,
            color,
            erase: false,
        }
    }

    #[test]
    fn option_tables_cover_ts_values() {
        assert_eq!(DECORATION_OPTIONS.len(), 60);
        assert_eq!(DECORATION_OPTIONS[0], ("none", "无"));
        assert_eq!(DECORATION_OPTIONS[59], ("circle_ends", "两端圆点"));
        assert!(DECORATION_OPTIONS.contains(&("underline", "下划线")));
        assert_eq!(GRADIENT_DIRECTIONS.len(), 5);
        assert_eq!(GRADIENT_DIRECTIONS[4], ("angle", "自定义角度"));
        assert_eq!(LAYOUT_DIRECTIONS.len(), 2);
        assert_eq!(H_ALIGNS.len(), 3);
        assert_eq!(V_ALIGNS.len(), 3);
        assert_eq!(DIRECTIONS.len(), 2);
    }

    #[test]
    fn sync_mode_and_canvas_size_follow_ts_rules() {
        let mut dt = DrawTextParams::default();
        assert_eq!(sync_mode(&dt), "default");
        assert_eq!(
            resolve_canvas_size(&dt, (832, 1216), Some((1664, 2432))),
            (832, 1216)
        );

        dt.sync_mode = Some("highres".to_owned());
        assert_eq!(
            resolve_canvas_size(&dt, (832, 1216), Some((1664, 2432))),
            (1664, 2432)
        );
        assert_eq!(resolve_canvas_size(&dt, (832, 1216), None), (832, 1216));

        dt.sync_mode = Some("manual".to_owned());
        dt.sync_with_image = false;
        dt.width = 0.0;
        dt.height = 0.0;
        assert_eq!(resolve_canvas_size(&dt, (832, 1216), None), (800, 600));
        dt.width = 640.0;
        dt.height = 480.0;
        assert_eq!(resolve_canvas_size(&dt, (832, 1216), None), (640, 480));

        dt.sync_mode = None;
        dt.sync_with_image = false;
        assert_eq!(sync_mode(&dt), "manual");
    }

    #[test]
    fn hex_color_round_trip() {
        assert_eq!(
            parse_hex_color("#FFFFFF"),
            Some(Color32::from_rgb(255, 255, 255))
        );
        assert_eq!(
            parse_hex_color("#00000000"),
            Some(Color32::from_rgba_unmultiplied(0, 0, 0, 0))
        );
        assert_eq!(parse_hex_color("not-a-color"), None);
        assert_eq!(format_hex_color(Color32::from_rgb(18, 52, 86)), "#123456");
        assert_eq!(
            format_hex_color(Color32::from_rgba_unmultiplied(18, 52, 86, 128)),
            "#12345680"
        );
    }

    #[test]
    fn handwriting_layers_render_color_and_mask_pngs() {
        let strokes = vec![stroke(vec![(0.2, 0.5), (0.8, 0.5)], 0.05, [255, 0, 0, 255])];
        let layer = render_handwriting_layers(64, 32, &strokes, None);
        let center = ((16 * 64 + 32) * 4) as usize;
        assert_eq!(&layer[center..center + 4], &[255, 0, 0, 255]);
        let corner = 0usize;
        assert_eq!(layer[corner + 3], 0);

        let (color_png, mask_png) = render_handwriting_pngs(64, 32, &strokes, None).unwrap();
        assert!(color_png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(mask_png.starts_with(&[0x89, b'P', b'N', b'G']));
        let color = image::load_from_memory(&color_png).unwrap().to_rgba8();
        let mask = image::load_from_memory(&mask_png).unwrap().to_rgba8();
        assert_eq!(color.dimensions(), (64, 32));
        assert_eq!(mask.dimensions(), (64, 32));
        assert_eq!(color.get_pixel(32, 16).0, [255, 0, 0, 255]);
        assert_eq!(mask.get_pixel(32, 16).0, [255, 255, 255, 255]);
        assert_eq!(color.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(mask.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn handwriting_erase_clears_alpha() {
        let mut strokes = vec![stroke(vec![(0.5, 0.5)], 0.4, [255, 255, 255, 255])];
        let mut eraser = stroke(vec![(0.5, 0.5)], 0.4, [0, 0, 0, 255]);
        eraser.erase = true;
        strokes.push(eraser);
        let layer = render_handwriting_layers(32, 32, &strokes, None);
        let center = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(layer[center + 3], 0);
    }

    #[test]
    fn handwriting_base_layer_is_composited_under_strokes() {
        let base = egui::ColorImage::new([8, 8], vec![Color32::from_rgb(10, 20, 30); 64]);
        let strokes = vec![stroke(vec![(0.5, 0.5)], 0.2, [255, 0, 0, 255])];
        let layer = render_handwriting_layers(16, 16, &strokes, Some(&base));
        // 左上角没有笔迹：保留底层颜色（按画布尺寸拉伸）
        assert_eq!(&layer[0..4], &[10, 20, 30, 255]);
        // 中心被红色笔迹覆盖
        let center = ((8 * 16 + 8) * 4) as usize;
        assert_eq!(&layer[center..center + 4], &[255, 0, 0, 255]);
        // 无底层时左上角透明
        let plain = render_handwriting_layers(16, 16, &strokes, None);
        assert_eq!(plain[3], 0);
        // 导出 PNG 同样带上底层
        let (color_png, mask_png) = render_handwriting_pngs(16, 16, &strokes, Some(&base)).unwrap();
        let color = image::load_from_memory(&color_png).unwrap().to_rgba8();
        let mask = image::load_from_memory(&mask_png).unwrap().to_rgba8();
        assert_eq!(color.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert_eq!(mask.get_pixel(0, 0).0, [255, 255, 255, 255]);
    }

    #[test]
    fn handwriting_board_clear_drops_base_and_has_content_tracks_base() {
        let mut board = HandwritingBoard::default();
        assert!(!board.has_content());
        let ctx = Context::default();
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            4,
            4,
            image::Rgba([255, 255, 255, 255]),
        ))
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
        board.set_base(&ctx, png);
        assert!(board.has_content());
        assert!(board.base_image.is_some());
        board.clear();
        assert!(!board.has_content());
        assert!(board.base_image.is_none());
    }

    #[test]
    fn handwriting_rejects_empty_canvas() {
        assert!(render_handwriting_pngs(0, 32, &[], None).is_err());
    }

    #[test]
    fn upload_handwriting_posts_two_pngs_with_fixed_names() {
        use std::sync::{Arc, Mutex};
        type Seen = Arc<Mutex<Vec<(String, Vec<u8>)>>>;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap()
        });
        let port = listener.local_addr().unwrap().port();
        let seen: Seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let router = axum::Router::new().route(
            "/comfy/api/upload/image",
            axum::routing::post(move |body: axum::body::Bytes| {
                let seen = seen_clone.clone();
                async move {
                    let text = String::from_utf8_lossy(&body).into_owned();
                    let name = text
                        .split("filename=\"")
                        .nth(1)
                        .and_then(|rest| rest.split('"').next())
                        .unwrap_or("")
                        .to_owned();
                    seen.lock().unwrap().push((name.clone(), body.to_vec()));
                    axum::Json(serde_json::json!({"name": name}))
                }
            }),
        );
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let api = LocalApi::new(format!("http://127.0.0.1:{port}"));
        let strokes = vec![stroke(
            vec![(0.2, 0.5), (0.8, 0.5)],
            0.05,
            [255, 255, 255, 255],
        )];
        let (image, mask) = upload_handwriting(&api, 64, 32, &strokes, None).unwrap();
        assert_eq!(image, "xyz_handwriting.png");
        assert_eq!(mask, "xyz_handwriting_mask.png");
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].0, "xyz_handwriting.png");
        assert_eq!(seen[1].0, "xyz_handwriting_mask.png");
        for (_, body) in seen.iter() {
            let text = String::from_utf8_lossy(body);
            assert!(text.contains("name=\"type\""));
            assert!(text.contains("input"));
            assert!(text.contains("name=\"overwrite\""));
            assert!(text.contains("true"));
            assert!(body.windows(4).any(|w| w == b"\x89PNG"));
        }
    }

    #[test]
    fn upload_name_requires_non_empty_name() {
        assert_eq!(
            parse_upload_name(&serde_json::json!({"name": "xyz_handwriting.png"})).unwrap(),
            "xyz_handwriting.png"
        );
        assert!(parse_upload_name(&serde_json::json!({"name": ""})).is_err());
        assert!(parse_upload_name(&serde_json::json!({})).is_err());
    }
}
