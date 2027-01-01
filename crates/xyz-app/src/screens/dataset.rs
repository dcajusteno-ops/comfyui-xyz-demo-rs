//! S2.19 数据集工作台（对齐 `DatasetPanel.tsx` + `DatasetAxisEditor.tsx` +
//! `DatasetIdentityBlock.tsx` + `DatasetPlanTable.tsx` + `DatasetResultGrid.tsx` +
//! `hooks/useDatasetRun.ts` + `lib/dataset/*`）。
//!
//! 角色 LoRA 训练数据集工作台：一次排 N 条（确定性发牌）、顺序出图、每条配 caption，
//! 出图后可按需单独提交「> Save Text」写同名 .txt。持久化键 `comfyui_dataset_params`、
//! `comfyui_dataset_run`。

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use egui::{Align, Align2, Color32, Context, Id, Layout, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{json, Value};
use xyz_core::dataset::{
    active_dataset_loras, build_captions_text, build_dataset_caption_prompt, build_dataset_plan,
    build_dataset_prompt, build_dataset_signature, build_manifest, dataset_default_style,
    normalize_pool, reseed_dataset_config, DatasetAxisKey, DatasetConfig, DatasetFile, DatasetItem,
    DatasetItemStatus, DatasetRunState, DATASET_AXIS_ORDER, MAX_DATASET_COUNT, MIN_DATASET_COUNT,
};
use xyz_core::exampleimages::query_escape;
use xyz_core::workflow::{BaseGenerationParams, LoraSelection};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, ellipsize, field, modal, modal_actions, muted_label,
    number_input, rounded_image, rounded_rect, segmented_inline, select, text_area, text_input,
    text_width, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use crate::api::LocalApi;
use crate::generation::{self, GenEvent, JobMeta, JobResult};
use crate::screens::anima::{f64_slider, grid_row, select_list, select_or_input};
use crate::screens::notes::now_ms;
use crate::screens::resolution_selector;
use crate::state::{AppEvent, AppState, BatchProgress, ProgressState};

pub const DATASET_PARAMS_KEY: &str = "comfyui_dataset_params";
pub const DATASET_RUN_KEY: &str = "comfyui_dataset_run";

const ITEM_TIMEOUT_SECS: f64 = 12.0 * 60.0;
const PREVIEW_COUNT: usize = 3;
const PLAN_PAGE_SIZE: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatasetStartMode {
    Pending,
    Failed,
    #[allow(dead_code)]
    All,
    Preview,
}

#[derive(Debug, Clone)]
pub enum DatasetConfirm {
    RegeneratePlan,
    StartWithoutAnchor(DatasetStartMode),
}

#[derive(Debug, Clone, Default)]
pub struct DatasetQueueState {
    pub active: bool,
    pub pending: VecDeque<String>,
    pub current_id: Option<String>,
    pub total: usize,
    pub done: usize,
    pub success: usize,
    pub failed: usize,
    pub cancel_requested: bool,
    pub timed_out: bool,
    pub item_started_at: f64,
    pub caption_files: Vec<DatasetFile>,
    pub caption_index: usize,
    pub caption_failed: usize,
    pub caption_running: bool,
    pub caption_item_id: Option<String>,
}

#[derive(Default)]
pub struct DatasetTabState {
    pub params: DatasetConfig,
    pub run: DatasetRunState,
    pub queue: DatasetQueueState,
    pub confirm: Option<DatasetConfirm>,
    pub plan_page: usize,
    pub show_all_results: bool,
    pub expanded_axes: HashSet<DatasetAxisKey>,
    pub axis_drafts: HashMap<DatasetAxisKey, String>,
    pub axis_focus: Option<DatasetAxisKey>,
    pub upload_busy: bool,
    pub upload_error: String,
    pub shots_applied: bool,
}

/* ------------------------------------------------------------------ *
 * 后台任务
 * ------------------------------------------------------------------ */

/// 提交「> Save Text」小工作流并轮询 history 直到落盘（不占用生成 WS）。
fn run_caption_prompt_blocking(
    api: &LocalApi,
    prompt: xyz_core::workflow::ComfyPrompt,
) -> Result<(), String> {
    let payload = json!({
        "prompt": prompt,
        "client_id": uuid::Uuid::new_v4().to_string(),
    });
    let submitted = api.post_json("/comfy/api/prompt", &payload)?;
    let prompt_id = submitted
        .get("prompt_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if prompt_id.is_empty() {
        return Err("ComfyUI 没有返回 prompt_id".to_owned());
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        if let Ok(history) = api.get_json(&format!("/comfy/api/history/{prompt_id}")) {
            if let Some(entry) = history.get(&prompt_id) {
                let status = entry.get("status");
                let status_str = status
                    .and_then(|s| s.get("status_str"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if status_str == "error" {
                    let message = status
                        .and_then(|s| s.get("messages"))
                        .and_then(Value::as_array)
                        .and_then(|messages| {
                            messages.iter().find_map(|message| {
                                let pair = message.as_array()?;
                                if pair.first().and_then(Value::as_str) == Some("execution_error") {
                                    pair.get(1)
                                        .and_then(|data| data.get("exception_message"))
                                        .and_then(Value::as_str)
                                        .map(str::to_owned)
                                } else {
                                    None
                                }
                            })
                        })
                        .unwrap_or_else(|| "ComfyUI 执行失败".to_owned());
                    return Err(message);
                }
                return Ok(());
            }
        }
        if std::time::Instant::now() >= deadline {
            return Err("写入 .txt 超时".to_owned());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub fn spawn_dataset_caption(
    ctx: &Context,
    state: &AppState,
    prompt: xyz_core::workflow::ComfyPrompt,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = run_caption_prompt_blocking(&api, prompt);
        let _ = tx.send(AppEvent::DatasetCaptionDone(result));
        ctx.request_repaint();
    });
}

fn history_files(history: &Value, prompt_id: &str) -> Vec<DatasetFile> {
    let mut files: Vec<DatasetFile> = Vec::new();
    let Some(outputs) = history
        .get(prompt_id)
        .and_then(|entry| entry.get("outputs"))
        .and_then(Value::as_object)
    else {
        return files;
    };
    for output in outputs.values() {
        let Some(images) = output.get("images").and_then(Value::as_array) else {
            continue;
        };
        for image in images {
            let kind = image
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("output")
                .to_owned();
            if kind == "temp" {
                continue;
            }
            let filename = image
                .get("filename")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if filename.is_empty() {
                continue;
            }
            let subfolder = image
                .get("subfolder")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            files.push(DatasetFile {
                filename,
                subfolder,
                kind: Some(kind),
            });
        }
    }
    files
}

pub fn spawn_dataset_recover(ctx: &Context, state: &AppState, candidates: Vec<(String, String)>) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let mut recovered: Vec<(String, Vec<DatasetFile>)> = Vec::new();
        for (id, prompt_id) in candidates {
            let Ok(history) = api.get_json(&format!("/comfy/api/history/{prompt_id}")) else {
                continue;
            };
            let files = history_files(&history, &prompt_id);
            if files.is_empty() {
                continue;
            }
            recovered.push((id, files));
        }
        let _ = tx.send(AppEvent::DatasetRecovered(recovered));
        ctx.request_repaint();
    });
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.as_bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if keep {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn spawn_dataset_image_service(ctx: &Context, state: &AppState, dir: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let value = api.get_json("/xyz/images/service")?;
            let ok = value
                .get("success")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let url = value
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if !ok || url.is_empty() {
                let error = value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("图片管理服务未启动");
                return Err(error.to_owned());
            }
            let dir = dir.trim();
            if dir.is_empty() {
                Ok(url)
            } else {
                let sep = if url.contains('?') { '&' } else { '?' };
                Ok(format!("{url}{sep}dir={}", encode_uri_component(dir)))
            }
        })();
        let _ = tx.send(AppEvent::DatasetImageService(result));
        ctx.request_repaint();
    });
}

pub fn spawn_upload_dataset_reference(ctx: &Context, state: &AppState, path: std::path::PathBuf) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let bytes = std::fs::read(&path).map_err(|err| err.to_string())?;
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "ref.png".to_owned());
            let part = reqwest::blocking::multipart::Part::bytes(bytes).file_name(name);
            let form = reqwest::blocking::multipart::Form::new()
                .part("image", part)
                .text("type", "input")
                .text("overwrite", "true");
            let value = api.post_multipart("/comfy/api/upload/image", form)?;
            value
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| "上传响应缺少 name".to_owned())
        })();
        let _ = tx.send(AppEvent::DatasetReferenceUploaded(result));
        ctx.request_repaint();
    });
}

/* ------------------------------------------------------------------ *
 * 状态动作
 * ------------------------------------------------------------------ */

impl AppState {
    pub fn persist_dataset_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.dataset_tab.params) {
            self.persist(DATASET_PARAMS_KEY, value);
        }
    }

    pub fn persist_dataset_run(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.dataset_tab.run) {
            self.persist(DATASET_RUN_KEY, value);
        }
    }

    pub fn dataset_ready(&self) -> bool {
        !self.dataset_tab.upload_busy
    }

    pub fn dataset_set_mode(&mut self, mode: &str) {
        if self.dataset_tab.queue.active {
            return;
        }
        let next = if mode == "sdxl" { "sdxl" } else { "anima" };
        if self.dataset_tab.params.mode == next {
            return;
        }
        self.dataset_tab.params.mode = next.to_owned();
        self.persist_dataset_params();
    }

    fn dataset_replace_plan(&mut self, config: &DatasetConfig, items: Vec<DatasetItem>) {
        self.dataset_tab.run = DatasetRunState {
            version: 1,
            mode: config.mode.clone(),
            plan_seed: config.plan_seed,
            created_at: now_ms() as f64,
            signature: build_dataset_signature(config),
            items,
        };
        self.dataset_tab.plan_page = 0;
        self.persist_dataset_run();
    }

    fn dataset_apply_regenerate(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let next = reseed_dataset_config(
            &self.dataset_tab.params,
            xyz_core::anima_library::random_seed(),
            xyz_core::anima_library::random_seed(),
        );
        let items = build_dataset_plan(&next, None);
        self.dataset_tab.params.plan_seed = next.plan_seed;
        self.dataset_tab.params.seed_base = next.seed_base;
        self.persist_dataset_params();
        let count = items.len();
        self.dataset_replace_plan(&next, items);
        self.push_toast(
            ToastKind::Success,
            "计划已重新生成",
            format!("{count} 条 · 新种子 {}", next.seed_base),
            now,
        );
    }

    pub fn dataset_regenerate_plan(&mut self, ctx: &Context) {
        if self.dataset_tab.queue.active {
            return;
        }
        if self
            .dataset_tab
            .run
            .items
            .iter()
            .any(|item| item.status == DatasetItemStatus::Success)
        {
            self.dataset_tab.confirm = Some(DatasetConfirm::RegeneratePlan);
            return;
        }
        self.dataset_apply_regenerate(ctx);
    }

    pub fn dataset_start(&mut self, ctx: &Context, mode: DatasetStartMode) {
        let now = ctx.input(|i| i.time);
        if self.progress.running || self.dataset_tab.queue.active {
            self.push_toast(
                ToastKind::Info,
                "正在生成中",
                "等当前任务结束再开始数据集队列",
                now,
            );
            return;
        }
        let config = self.dataset_tab.params.clone();
        if self.dataset_tab.run.items.is_empty() {
            let items = build_dataset_plan(&config, None);
            self.dataset_replace_plan(&config, items.clone());
            self.push_toast(
                ToastKind::Info,
                "已自动生成计划",
                format!("{} 条 · 种子 {}", items.len(), config.plan_seed),
                now,
            );
            self.start_dataset_run(ctx, mode, Some(items), None);
            return;
        }
        self.start_dataset_run(ctx, mode, None, None);
    }

    pub fn dataset_retry_failed(&mut self, ctx: &Context) {
        self.start_dataset_run(ctx, DatasetStartMode::Failed, None, None);
    }

    pub fn dataset_rerun_one(&mut self, ctx: &Context, id: &str) {
        self.start_dataset_run(ctx, DatasetStartMode::Pending, None, Some(id.to_owned()));
    }

    fn start_dataset_run(
        &mut self,
        ctx: &Context,
        mode: DatasetStartMode,
        items_override: Option<Vec<DatasetItem>>,
        only_id: Option<String>,
    ) {
        let now = ctx.input(|i| i.time);
        if self.dataset_tab.queue.active {
            self.push_toast(
                ToastKind::Info,
                "已有数据集任务在跑",
                "先停止当前队列再开始新的",
                now,
            );
            return;
        }
        let all: Vec<DatasetItem> = match items_override {
            Some(items) if !items.is_empty() => items,
            _ => self.dataset_tab.run.items.clone(),
        };
        let targets: Vec<String> = if let Some(only_id) = only_id {
            all.iter()
                .filter(|item| item.id == only_id)
                .map(|item| item.id.clone())
                .collect()
        } else {
            match mode {
                DatasetStartMode::All => all.iter().map(|item| item.id.clone()).collect(),
                DatasetStartMode::Failed => all
                    .iter()
                    .filter(|item| item.status == DatasetItemStatus::Failed)
                    .map(|item| item.id.clone())
                    .collect(),
                DatasetStartMode::Preview => all
                    .iter()
                    .filter(|item| item.status.is_pending())
                    .take(PREVIEW_COUNT)
                    .map(|item| item.id.clone())
                    .collect(),
                DatasetStartMode::Pending => all
                    .iter()
                    .filter(|item| item.status.is_pending())
                    .map(|item| item.id.clone())
                    .collect(),
            }
        };
        if targets.is_empty() {
            let message = if mode == DatasetStartMode::Failed {
                "当前没有失败的条目"
            } else {
                "计划里的条目都已生成"
            };
            self.push_toast(ToastKind::Info, "没有要生成的条目", message, now);
            return;
        }
        let total = targets.len();
        self.dataset_tab.queue = DatasetQueueState {
            active: true,
            pending: targets.into(),
            total,
            ..DatasetQueueState::default()
        };
        self.advance_dataset_queue(ctx);
    }

    pub fn advance_dataset_queue(&mut self, ctx: &Context) {
        if !self.dataset_tab.queue.active {
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.dataset_tab.queue.cancel_requested {
            self.finish_dataset_queue(true, now);
            return;
        }
        let Some(id) = self.dataset_tab.queue.pending.pop_front() else {
            self.finish_dataset_queue(false, now);
            return;
        };
        let Some(index) = self
            .dataset_tab
            .run
            .items
            .iter()
            .position(|item| item.id == id)
        else {
            self.advance_dataset_queue(ctx);
            return;
        };
        self.dataset_tab.run.items[index].status = DatasetItemStatus::Running;
        self.dataset_tab.run.items[index].error = None;
        let item = self.dataset_tab.run.items[index].clone();
        self.dataset_tab.queue.current_id = Some(id);
        self.dataset_tab.queue.timed_out = false;
        self.dataset_tab.queue.item_started_at = now;
        self.dataset_tab.queue.caption_files.clear();
        self.dataset_tab.queue.caption_index = 0;
        self.dataset_tab.queue.caption_running = false;
        self.dataset_tab.queue.caption_item_id = None;
        let done = self.dataset_tab.queue.done;
        let total = self.dataset_tab.queue.total;
        self.progress = ProgressState {
            running: true,
            value: done as f64,
            max: total as f64,
            node: None,
            label: format!("数据集 {}/{}", done + 1, total),
            prompt_id: None,
            batch: Some(BatchProgress {
                label: "数据集".to_owned(),
                current: done + 1,
                total,
                item_label: format!("#{}", item.index),
            }),
        };
        self.preview = None;
        self.persist_dataset_run();
        let mut config = self.dataset_tab.params.clone();
        crate::screens::anima::normalize_model_stack(
            &mut config.anima.model_stack,
            &self.default_tab.options,
        );
        crate::screens::anima::normalize_name(
            &mut config.sdxl.base.checkpoint,
            &self.default_tab.options.checkpoints,
        );
        if !self.default_tab.options.resolution_selector_available {
            config.anima.base.clear_resolution_keep_size();
            config.sdxl.base.clear_resolution_keep_size();
        }
        let prompt = build_dataset_prompt(&config, &item, self.default_tab.options.anima_caps);
        let (width, height, steps) = if config.mode == "anima" {
            (
                config.anima.base.width,
                config.anima.base.height,
                config.anima.base.steps,
            )
        } else {
            (
                config.sdxl.base.width,
                config.sdxl.base.height,
                config.sdxl.base.steps,
            )
        };
        let meta = JobMeta {
            label: "数据集".to_owned(),
            width,
            height,
            steps,
            seed: item.seed as i64,
        };
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    fn finish_dataset_queue(&mut self, cancelled: bool, now: f64) {
        let success = self.dataset_tab.queue.success;
        let failed = self.dataset_tab.queue.failed;
        let caption_failed = self.dataset_tab.queue.caption_failed;
        self.dataset_tab.queue.active = false;
        self.dataset_tab.queue.current_id = None;
        self.dataset_tab.queue.pending.clear();
        self.dataset_tab.queue.caption_files.clear();
        self.dataset_tab.queue.caption_running = false;
        self.dataset_tab.queue.caption_item_id = None;
        self.dataset_tab.queue.cancel_requested = false;
        self.dataset_tab.queue.timed_out = false;
        self.progress = ProgressState {
            running: false,
            value: 1.0,
            max: 1.0,
            node: None,
            label: if cancelled {
                "数据集已停止"
            } else {
                "数据集完成"
            }
            .to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        self.persist_dataset_run();
        if cancelled {
            self.push_toast(
                ToastKind::Info,
                "数据集已停止",
                format!("已完成 {success} 张，失败 {failed} 张"),
                now,
            );
        } else {
            let caption_note = if caption_failed > 0 {
                format!(" · {caption_failed} 条 .txt 未写入")
            } else {
                String::new()
            };
            self.push_toast(
                ToastKind::Success,
                "数据集执行结束",
                format!("成功 {success} 张，失败 {failed} 张{caption_note}"),
                now,
            );
            if self.modals.notifier.sound {
                xyz_platform::shell::beep();
            }
        }
    }

    pub fn dataset_stop(&mut self, ctx: &Context) {
        if !self.dataset_tab.queue.active {
            return;
        }
        let now = ctx.input(|i| i.time);
        self.dataset_tab.queue.cancel_requested = true;
        self.dataset_tab.queue.pending.clear();
        for item in &mut self.dataset_tab.run.items {
            if item.status == DatasetItemStatus::Queued {
                item.status = DatasetItemStatus::Cancelled;
            }
        }
        self.progress.running = false;
        self.progress.label = "数据集已停止".to_owned();
        self.persist_dataset_run();
        self.push_toast(
            ToastKind::Info,
            "数据集已停止",
            "已请求中断当前任务，队列不再继续提交",
            now,
        );
        let api = self.api.clone();
        std::thread::spawn(move || {
            let _ = api.post_json("/comfy/api/interrupt", &json!({}));
        });
    }

    fn advance_dataset_caption(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if self.dataset_tab.queue.cancel_requested {
            self.finish_dataset_queue(true, now);
            return;
        }
        loop {
            let index = self.dataset_tab.queue.caption_index;
            let Some(file) = self.dataset_tab.queue.caption_files.get(index).cloned() else {
                self.dataset_tab.queue.caption_files.clear();
                self.dataset_tab.queue.caption_index = 0;
                self.dataset_tab.queue.caption_item_id = None;
                self.advance_dataset_queue(ctx);
                return;
            };
            self.dataset_tab.queue.caption_index += 1;
            let Some(item_id) = self.dataset_tab.queue.caption_item_id.clone() else {
                continue;
            };
            let Some(item) = self
                .dataset_tab
                .run
                .items
                .iter()
                .find(|item| item.id == item_id)
                .cloned()
            else {
                continue;
            };
            let config = self.dataset_tab.params.clone();
            let Some(prompt) = build_dataset_caption_prompt(&config, &item, &file) else {
                continue;
            };
            self.dataset_tab.queue.caption_running = true;
            spawn_dataset_caption(ctx, self, prompt);
            return;
        }
    }

    pub fn handle_dataset_gen_event(&mut self, ctx: &Context, event: GenEvent, now: f64) {
        match event {
            GenEvent::Submitted { prompt_id } => {
                self.progress.prompt_id = Some(prompt_id.clone());
                self.progress.running = true;
                self.progress.label = "已进入队列".to_owned();
                if let Some(id) = self.dataset_tab.queue.current_id.clone() {
                    if let Some(item) = self
                        .dataset_tab
                        .run
                        .items
                        .iter_mut()
                        .find(|item| item.id == id)
                    {
                        item.prompt_id = Some(prompt_id);
                    }
                    self.persist_dataset_run();
                }
            }
            GenEvent::Progress {
                prompt_id,
                node,
                value,
                max,
                label,
            } => {
                self.progress.prompt_id = Some(prompt_id);
                self.progress.node = node;
                self.progress.value = value;
                self.progress.max = max;
                self.progress.label = label;
                self.progress.running = true;
            }
            GenEvent::Preview { image } => {
                self.preview =
                    Some(ctx.load_texture("gen-preview", image, egui::TextureOptions::LINEAR));
            }
            GenEvent::Completed { result } => self.handle_dataset_completed(ctx, result, now),
            GenEvent::Interrupted => {
                self.handle_dataset_failure(ctx, "已中断".to_owned(), now);
            }
            GenEvent::Failed(err) => self.handle_dataset_failure(ctx, err, now),
        }
    }

    fn handle_dataset_failure(&mut self, ctx: &Context, err: String, now: f64) {
        let Some(id) = self.dataset_tab.queue.current_id.clone() else {
            return;
        };
        let cancelled = self.dataset_tab.queue.cancel_requested;
        let timed_out = self.dataset_tab.queue.timed_out;
        let message = if timed_out {
            "单张超时（12 分钟），已请求中断".to_owned()
        } else {
            err
        };
        let mut index = 0;
        if let Some(item) = self
            .dataset_tab
            .run
            .items
            .iter_mut()
            .find(|item| item.id == id)
        {
            index = item.index;
            if cancelled && !timed_out {
                item.status = DatasetItemStatus::Cancelled;
                item.error = None;
            } else {
                item.status = DatasetItemStatus::Failed;
                item.error = Some(message.clone());
            }
        }
        self.dataset_tab.queue.current_id = None;
        self.dataset_tab.queue.timed_out = false;
        self.dataset_tab.queue.done += 1;
        self.preview = None;
        self.progress.running = false;
        self.persist_dataset_run();
        if cancelled && !timed_out {
            self.finish_dataset_queue(true, now);
            return;
        }
        self.dataset_tab.queue.failed += 1;
        self.push_toast(ToastKind::Error, format!("第 {index} 张失败"), message, now);
        self.advance_dataset_queue(ctx);
    }

    fn handle_dataset_completed(&mut self, ctx: &Context, result: JobResult, now: f64) {
        let Some(id) = self.dataset_tab.queue.current_id.clone() else {
            return;
        };
        let cancelled = self.dataset_tab.queue.cancel_requested;
        let files: Vec<DatasetFile> = result
            .images
            .iter()
            .filter(|image| image.kind.as_str() != "temp")
            .map(|image| DatasetFile {
                filename: image.filename.clone(),
                subfolder: if image.subfolder.is_empty() {
                    None
                } else {
                    Some(image.subfolder.clone())
                },
                kind: if image.kind.is_empty() {
                    None
                } else {
                    Some(image.kind.clone())
                },
            })
            .collect();
        let mut index = 0;
        if let Some(item) = self
            .dataset_tab
            .run
            .items
            .iter_mut()
            .find(|item| item.id == id)
        {
            index = item.index;
            if cancelled {
                item.status = DatasetItemStatus::Cancelled;
                item.error = None;
            } else if files.is_empty() {
                item.status = DatasetItemStatus::Failed;
                item.error = Some("ComfyUI 未返回输出图".to_owned());
            } else {
                item.status = DatasetItemStatus::Success;
                item.files = files.clone();
                item.error = None;
            }
        }
        self.dataset_tab.queue.current_id = None;
        self.dataset_tab.queue.done += 1;
        self.preview = None;
        self.progress.running = false;
        self.persist_dataset_run();
        if cancelled {
            self.finish_dataset_queue(true, now);
            return;
        }
        if files.is_empty() {
            self.dataset_tab.queue.failed += 1;
            self.push_toast(
                ToastKind::Error,
                format!("第 {index} 张失败"),
                "ComfyUI 未返回输出图",
                now,
            );
            self.advance_dataset_queue(ctx);
            return;
        }
        self.dataset_tab.queue.success += 1;
        if self.default_tab.options.dataset_caps.save_text {
            self.dataset_tab.queue.caption_files = files;
            self.dataset_tab.queue.caption_index = 0;
            self.dataset_tab.queue.caption_item_id = Some(id);
            self.advance_dataset_caption(ctx);
        } else {
            self.advance_dataset_queue(ctx);
        }
    }

    pub fn handle_dataset_caption_done(
        &mut self,
        ctx: &Context,
        result: Result<(), String>,
        now: f64,
    ) {
        self.dataset_tab.queue.caption_running = false;
        if self.dataset_tab.queue.cancel_requested {
            self.finish_dataset_queue(true, now);
            return;
        }
        if let Err(err) = result {
            self.dataset_tab.queue.caption_failed += 1;
            if self.dataset_tab.queue.caption_failed == 1 {
                self.push_toast(ToastKind::Error, "提示词 .txt 保存失败", err, now);
            }
        }
        self.advance_dataset_caption(ctx);
    }

    pub fn dataset_recover(&mut self, ctx: &Context) {
        if self.dataset_tab.queue.active {
            return;
        }
        let candidates: Vec<(String, String)> = self
            .dataset_tab
            .run
            .items
            .iter()
            .filter(|item| item.status == DatasetItemStatus::Interrupted)
            .filter_map(|item| {
                item.prompt_id
                    .clone()
                    .map(|prompt_id| (item.id.clone(), prompt_id))
            })
            .collect();
        if candidates.is_empty() {
            return;
        }
        spawn_dataset_recover(ctx, self, candidates);
    }

    pub fn handle_dataset_recovered(
        &mut self,
        recovered: Vec<(String, Vec<DatasetFile>)>,
        now: f64,
    ) {
        let mut count = 0usize;
        for (id, files) in recovered {
            if files.is_empty() {
                continue;
            }
            if let Some(item) = self
                .dataset_tab
                .run
                .items
                .iter_mut()
                .find(|item| item.id == id)
            {
                item.status = DatasetItemStatus::Success;
                item.files = files;
                item.error = None;
                count += 1;
            }
        }
        if count > 0 {
            self.persist_dataset_run();
            self.push_toast(
                ToastKind::Success,
                "已补回历史结果",
                format!("{count} 条"),
                now,
            );
        }
    }

    pub fn dataset_export_captions(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let text = build_captions_text(&self.dataset_tab.run.items);
        if text.is_empty() {
            self.push_toast(
                ToastKind::Info,
                "没有可导出的 caption",
                "先成功生成至少一张",
                now,
            );
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("dataset-captions-{}.txt", now_ms()))
            .add_filter("Text", &["txt"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, text) {
            Ok(()) => self.push_toast(
                ToastKind::Success,
                "已导出 caption 清单",
                "格式：文件路径<TAB>caption，按行拆分即可",
                now,
            ),
            Err(err) => self.push_toast(ToastKind::Error, "导出失败", err.to_string(), now),
        }
    }

    pub fn dataset_export_manifest(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("dataset-manifest-{}.json", now_ms()))
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };
        let exported_at = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let payload = build_manifest(
            &self.dataset_tab.params,
            &self.dataset_tab.run,
            &exported_at,
        );
        let count = self.dataset_tab.run.items.len();
        let result = serde_json::to_string_pretty(&payload)
            .map_err(|err| err.to_string())
            .and_then(|text| std::fs::write(&path, text).map_err(|err| err.to_string()));
        match result {
            Ok(()) => self.push_toast(
                ToastKind::Success,
                "已导出 manifest",
                format!("{count} 条记录"),
                now,
            ),
            Err(err) => self.push_toast(ToastKind::Error, "导出失败", err, now),
        }
    }

    pub fn dataset_open_image_manager(&mut self, ctx: &Context) {
        let dir = self.dataset_tab.params.filename_root.clone();
        spawn_dataset_image_service(ctx, self, dir);
    }

    pub fn handle_dataset_image_service(&mut self, result: Result<String, String>, now: f64) {
        match result {
            Ok(url) => xyz_platform::shell::open_url(&url),
            Err(err) => self.push_toast(ToastKind::Error, "打开图片管理失败", err, now),
        }
    }

    pub fn dataset_upload_reference(&mut self, ctx: &Context, path: std::path::PathBuf) {
        if self.dataset_tab.upload_busy {
            return;
        }
        self.dataset_tab.upload_busy = true;
        self.dataset_tab.upload_error.clear();
        spawn_upload_dataset_reference(ctx, self, path);
    }

    pub fn handle_dataset_reference_uploaded(&mut self, result: Result<String, String>) {
        self.dataset_tab.upload_busy = false;
        match result {
            Ok(name) => {
                self.dataset_tab.params.reference.enabled = true;
                self.dataset_tab.params.reference.image_name = name;
                self.dataset_tab.upload_error.clear();
                self.persist_dataset_params();
            }
            Err(err) => self.dataset_tab.upload_error = err,
        }
    }

    pub fn dataset_toggle_reference(&mut self, ctx: &Context, enabled: bool) {
        let now = ctx.input(|i| i.time);
        let mode = self.dataset_tab.params.mode.clone();
        let current_denoise = if mode == "anima" {
            self.dataset_tab.params.anima.base.denoise
        } else {
            self.dataset_tab.params.sdxl.base.denoise
        };
        let lower = enabled && current_denoise > 0.95;
        self.dataset_tab.params.reference.enabled = enabled;
        if lower {
            if mode == "anima" {
                self.dataset_tab.params.anima.base.denoise = 0.6;
            } else {
                self.dataset_tab.params.sdxl.base.denoise = 0.6;
            }
            self.push_toast(
                ToastKind::Info,
                "已下调重绘强度",
                format!("重绘 {current_denoise} 时参考图几乎不起作用，已改为 0.6"),
                now,
            );
        }
        self.persist_dataset_params();
    }

    pub fn tick_dataset(&mut self, ctx: &Context, now: f64) {
        if self.dataset_tab.queue.active
            && self.dataset_tab.queue.current_id.is_some()
            && !self.dataset_tab.queue.timed_out
            && now - self.dataset_tab.queue.item_started_at > ITEM_TIMEOUT_SECS
        {
            self.dataset_tab.queue.timed_out = true;
            let api = self.api.clone();
            std::thread::spawn(move || {
                let _ = api.post_json("/comfy/api/interrupt", &json!({}));
            });
        }
        self.dataset_shots(ctx, now);
    }

    fn dataset_shots(&mut self, ctx: &Context, now: f64) {
        if self.dataset_tab.shots_applied {
            return;
        }
        if std::env::var("XYZ_SHOTS_DATASET").is_err() {
            return;
        }
        self.dataset_tab.shots_applied = true;
        let _ = now;
        let _ = ctx;
        self.dataset_tab.params.character_prompt =
            "blue hair, aqua eyes, school uniform, hair ribbon".to_owned();
        self.dataset_tab.params.trigger = "mychar".to_owned();
        self.dataset_tab.params.target_count = 12;
        let config = self.dataset_tab.params.clone();
        let items = build_dataset_plan(&config, None);
        self.dataset_replace_plan(&config, items);
        self.persist_dataset_params();
    }
}

/* ------------------------------------------------------------------ *
 * 界面
 * ------------------------------------------------------------------ */

fn dataset_view_url(file: &DatasetFile) -> String {
    let mut path = format!(
        "/comfy/api/view?filename={}&type={}",
        query_escape(&file.filename),
        query_escape(file.kind.as_deref().unwrap_or("output"))
    );
    if let Some(subfolder) = file.subfolder.as_deref().filter(|s| !s.is_empty()) {
        path.push_str(&format!("&subfolder={}", query_escape(subfolder)));
    }
    path
}

fn card(ui: &mut Ui, theme: &Theme, width: f32, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            add(ui);
        });
}

fn card_title(ui: &mut Ui, theme: &Theme, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(fonts::bold(14.0))
            .color(theme.text()),
    );
}

fn hint(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(fonts::regular(12.0))
            .color(theme.muted()),
    );
}

fn warn_hint(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(fonts::regular(12.0))
            .color(theme.warning()),
    );
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    state.dataset_shots(&ctx, now);
    header(ui, cx, state, &theme, &ctx, now);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    toolbar(ui, cx, state, &theme, &ctx, now);
    ui.add_space(10.0);
    let width = ui.available_width();
    let stacked = width < 1100.0;
    if stacked {
        side_column(ui, cx, state, &theme, &ctx, now, width);
        ui.add_space(12.0);
        main_column(ui, cx, state, &theme, &ctx, now, width);
    } else {
        let side_w = 360.0;
        let main_w = width - side_w - 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                ui.set_width(side_w);
                side_column(ui, cx, state, &theme, &ctx, now, side_w);
            });
            ui.vertical(|ui| {
                ui.set_width(main_w);
                main_column(ui, cx, state, &theme, &ctx, now, main_w);
            });
        });
    }
    confirm_modal(&ctx, cx, state, now);
}

fn header(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    _now: f64,
) {
    let running = state.dataset_tab.queue.active;
    let items = &state.dataset_tab.run.items;
    let success = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Success)
        .count();
    let failed = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Failed)
        .count();
    let total = items.len();
    let mode = state.dataset_tab.params.mode.clone();
    let plan_mode = state.dataset_tab.run.mode.clone();
    let model_name = if mode == "anima" {
        state.dataset_tab.params.anima.model_stack.unet_name.clone()
    } else {
        state.dataset_tab.params.sdxl.base.checkpoint.clone()
    };
    let model_pool: Vec<String> = if mode == "anima" {
        state.default_tab.options.unets.clone()
    } else {
        state.default_tab.options.checkpoints.clone()
    };
    let model_missing = model_name.is_empty();
    let model_stale = !model_missing && !model_pool.is_empty() && !model_pool.contains(&model_name);
    let current = state.dataset_tab.queue.done;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Images", rect, theme.accent());
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new("数据集工作台")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        let mut mode_value = mode.clone();
        let options = [("anima".to_owned(), "Anima"), ("sdxl".to_owned(), "SDXL")];
        if segmented_inline(ui, theme, &mut mode_value, &options) && !running {
            state.dataset_set_mode(&mode_value);
        }
        hint(
            ui,
            theme,
            &format!(
                "成功 {success}/{total}{}",
                if failed > 0 {
                    format!(" · 失败 {failed}")
                } else {
                    String::new()
                }
            ),
        );
        if running {
            ui.label(
                egui::RichText::new(format!("生成中 {current}/{total}"))
                    .font(fonts::regular(12.0))
                    .color(theme.accent()),
            );
        }
        if plan_mode != mode && total > 0 {
            warn_hint(
                ui,
                theme,
                &format!(
                    "计划属于 {}，切换模型族后请重新规划",
                    if plan_mode == "anima" {
                        "Anima"
                    } else {
                        "SDXL"
                    }
                ),
            );
        }
        if model_missing {
            warn_hint(
                ui,
                theme,
                if mode == "anima" {
                    "未选择 UNet 模型"
                } else {
                    "未选择大模型"
                },
            );
        } else if model_stale {
            warn_hint(ui, theme, "模型不在当前列表，可能已被移动");
        }
    });
    let _ = ctx;
}

fn toolbar(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let running = state.dataset_tab.queue.active;
    let items = &state.dataset_tab.run.items;
    let success = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Success)
        .count();
    let failed = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Failed)
        .count();
    let interrupted = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Interrupted)
        .count();
    let pending = items.iter().filter(|item| item.status.is_pending()).count();
    let total = items.len();
    let save_text = state.default_tab.options.dataset_caps.save_text;
    let _ = save_text;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        ui.add_enabled_ui(!running, |ui| {
            field(ui, theme, "目标张数", |ui| {
                let mut target = state.dataset_tab.params.target_count;
                if number_input(
                    ui,
                    theme,
                    &mut target,
                    MIN_DATASET_COUNT..=MAX_DATASET_COUNT,
                    92.0,
                )
                .changed()
                {
                    state.dataset_tab.params.target_count = target;
                    state.persist_dataset_params();
                }
            });
        });
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "重新规划",
            Some("RefreshCw"),
            !running,
        )
        .clicked()
        {
            state.dataset_regenerate_plan(ctx);
        }
        let start_label = if success > 0 {
            format!("继续生成（剩 {pending}）")
        } else {
            "开始生成".to_owned()
        };
        if button_sized(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Sm,
            &start_label,
            Some("Play"),
            !running && !(total > 0 && pending == 0),
        )
        .clicked()
        {
            request_start(state, ctx, DatasetStartMode::Pending, now);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "试跑 3 张",
            None,
            !running && !(total > 0 && pending == 0),
        )
        .clicked()
        {
            request_start(state, ctx, DatasetStartMode::Preview, now);
        }
        let retry_label = if failed > 0 {
            format!("重试失败（{failed}）")
        } else {
            "重试失败".to_owned()
        };
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            &retry_label,
            None,
            !running && failed > 0,
        )
        .clicked()
        {
            state.dataset_retry_failed(ctx);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "停止",
            Some("Square"),
            running,
        )
        .clicked()
        {
            state.dataset_stop(ctx);
        }
        if interrupted > 0
            && button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                &format!("补齐未完成（{interrupted}）"),
                Some("RotateCcw"),
                !running,
            )
            .clicked()
        {
            state.dataset_recover(ctx);
        }
        let font = fonts::regular(12.0);
        let btn_w = |label: &str| text_width(ui, label, font.clone()) + 20.0 + 16.0 + 6.0;
        let img_w = btn_w("图片管理");
        let cap_w = btn_w("caption 清单");
        let man_w = btn_w("manifest");
        let right_w = img_w + cap_w + man_w + 16.0;
        let avail = (ui.max_rect().right() - ui.cursor().min.x).max(0.0);
        if avail >= right_w + 12.0 {
            ui.add_space(avail - right_w - 12.0);
        } else if avail >= img_w + 20.0 {
            ui.add_space(avail - img_w - 12.0);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "图片管理",
            Some("FolderOpen"),
            true,
        )
        .on_hover_text(format!(
            "在浏览器中打开图片管理，并定位到 {}",
            if state.dataset_tab.params.filename_root.is_empty() {
                "ComfyUI 输出目录"
            } else {
                state.dataset_tab.params.filename_root.as_str()
            }
        ))
        .clicked()
        {
            state.dataset_open_image_manager(ctx);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "caption 清单",
            Some("Download"),
            success > 0,
        )
        .clicked()
        {
            state.dataset_export_captions(ctx);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "manifest",
            Some("FileJson"),
            total > 0,
        )
        .clicked()
        {
            state.dataset_export_manifest(ctx);
        }
    });
}

fn request_start(state: &mut AppState, ctx: &Context, mode: DatasetStartMode, now: f64) {
    let params = &state.dataset_tab.params;
    let mode_name = params.mode.clone();
    let model_name = if mode_name == "anima" {
        params.anima.model_stack.unet_name.clone()
    } else {
        params.sdxl.base.checkpoint.clone()
    };
    if model_name.is_empty() {
        state.push_toast(
            ToastKind::Error,
            "还没有选择模型",
            "先在「模型与采样」里选好模型再开始，否则每一条都会提交失败",
            now,
        );
        return;
    }
    let active_loras = active_dataset_loras(params).len();
    let reference_active = params.reference.enabled && !params.reference.image_name.is_empty();
    if active_loras == 0 && !reference_active {
        state.dataset_tab.confirm = Some(DatasetConfirm::StartWithoutAnchor(mode));
        return;
    }
    state.dataset_start(ctx, mode);
}

fn side_column(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    identity_card(ui, cx, state, theme, ctx, now, width);
    ui.add_space(12.0);
    model_card(ui, cx, state, theme, ctx, width);
    ui.add_space(12.0);
    output_card(ui, cx, state, theme, ctx, now, width);
}

fn identity_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    let mut changed = false;
    card(ui, theme, width, |ui| {
        card_title(ui, theme, "角色与画风");
        let subject_options = [
            ("1girl".to_owned(), "1girl（单人女性）"),
            ("1boy".to_owned(), "1boy（单人男性）"),
            ("1other".to_owned(), "1other（无性别/其它）"),
            ("".to_owned(), "不指定"),
        ];
        field(ui, theme, "主体词", |ui| {
            let mut subject = state.dataset_tab.params.subject.clone();
            if select(
                ui,
                theme,
                "dataset-subject",
                &mut subject,
                &subject_options,
                ui.available_width(),
            ) {
                state.dataset_tab.params.subject = subject;
                changed = true;
            }
        });
        field(ui, theme, "角色描述", |ui| {
            if text_area(
                ui,
                theme,
                &mut state.dataset_tab.params.character_prompt,
                "每条都带：发色 / 瞳色 / 发型 / 体型 / 标志性特征",
                3,
                ui.available_width(),
            )
            .changed()
            {
                changed = true;
            }
        });
        field(ui, theme, "画风附加词", |ui| {
            let mode = state.dataset_tab.params.mode.clone();
            let mut style = state
                .dataset_tab
                .params
                .style
                .get(&mode)
                .cloned()
                .unwrap_or_else(|| dataset_default_style(&mode).to_owned());
            if text_area(
                ui,
                theme,
                &mut style,
                "画质与风格词（只进正向提示词，不会写进 caption）",
                3,
                ui.available_width(),
            )
            .changed()
            {
                state.dataset_tab.params.style.insert(mode, style);
                changed = true;
            }
        });
    });
    if changed {
        state.persist_dataset_params();
    }
    ui.add_space(12.0);
    anchor_card(ui, cx, state, theme, ctx, now, width);
}

fn anchor_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    _now: f64,
    width: f32,
) {
    let running = state.dataset_tab.queue.active;
    let mut changed = false;
    let mode = state.dataset_tab.params.mode.clone();
    let active_loras = active_dataset_loras(&state.dataset_tab.params);
    let reference_active = state.dataset_tab.params.reference.enabled
        && !state.dataset_tab.params.reference.image_name.is_empty();
    let other_mode = if mode == "anima" { "sdxl" } else { "anima" };
    let other_count = if other_mode == "anima" {
        state
            .dataset_tab
            .params
            .anima
            .base
            .loras
            .iter()
            .filter(|lora| lora.active && !lora.name.is_empty())
            .count()
    } else {
        state
            .dataset_tab
            .params
            .sdxl
            .base
            .loras
            .iter()
            .filter(|lora| lora.active && !lora.name.is_empty())
            .count()
    };
    let denoise = if mode == "anima" {
        state.dataset_tab.params.anima.base.denoise
    } else {
        state.dataset_tab.params.sdxl.base.denoise
    };
    let upload_busy = state.dataset_tab.upload_busy;
    let upload_error = state.dataset_tab.upload_error.clone();
    let reference_name = state.dataset_tab.params.reference.image_name.clone();
    card(ui, theme, width, |ui| {
        ui.horizontal(|ui| {
            card_title(ui, theme, "角色锚点");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (label, color) = if !active_loras.is_empty() {
                    (format!("LoRA × {}", active_loras.len()), theme.success())
                } else if reference_active {
                    ("参考图锁定".to_owned(), theme.success())
                } else {
                    ("未配置".to_owned(), theme.warning())
                };
                ui.label(
                    egui::RichText::new(label)
                        .font(fonts::regular(12.0))
                        .color(color),
                );
            });
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("LoRA")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "从 LoRA 管理器添加",
                Some("Plus"),
                !running,
            )
            .clicked()
            {
                state.simple_lora.target = Some("dataset".to_owned());
            }
            if !active_loras.is_empty() {
                let names: Vec<String> = active_loras
                    .iter()
                    .map(|lora| {
                        lora.display_name
                            .clone()
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| lora.name.clone())
                    })
                    .collect();
                let joined = names.join(" / ");
                let shown = ellipsize(
                    ui,
                    &joined,
                    fonts::regular(12.0),
                    ui.available_width().max(40.0),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(shown)
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    )
                    .truncate(),
                );
            }
        });
        let anchor_hint = if !active_loras.is_empty() {
            format!(
                "已挂 {} 个；权重 / 启用 / 删除在下方「模型与采样」的 LoRA 卡片里调。",
                active_loras.len()
            )
        } else {
            "未挂 LoRA。挂上后把触发词填到下面，生成时会一起进正向提示词。".to_owned()
        };
        hint(ui, theme, &anchor_hint);
        field(ui, theme, "触发词", |ui| {
            if text_input(
                ui,
                theme,
                &mut state.dataset_tab.params.trigger,
                "训练目标词，如 mychar",
                ui.available_width(),
            )
            .changed()
            {
                changed = true;
            }
        });
        hint(
            ui,
            theme,
            "挂上 LoRA 时触发词会进正向提示词；没挂 LoRA 时它只进 caption（需开启下方「caption 带触发词」）。",
        );
        if other_count > 0 {
            warn_hint(
                ui,
                theme,
                &format!(
                    "另一族（{}）已挂 {other_count} 个，切到那一族才生效。",
                    if other_mode == "anima" {
                        "Anima"
                    } else {
                        "SDXL"
                    }
                ),
            );
        }
        divider(ui, theme);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let mut enabled = state.dataset_tab.params.reference.enabled;
            if checkbox(ui, theme, &mut enabled, "用参考图锁人物").changed()
                && !running
                && !upload_busy
            {
                state.dataset_toggle_reference(ctx, enabled);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                if upload_busy {
                    "上传中…"
                } else if reference_name.is_empty() {
                    "选择图片"
                } else {
                    "换一张"
                },
                Some("ImagePlus"),
                !running && !upload_busy,
            )
            .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file()
                {
                    state.dataset_upload_reference(ctx, path);
                }
            }
            if !reference_name.is_empty()
                && button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "",
                    Some("X"),
                    !running,
                )
                .on_hover_text("清除参考图")
                .clicked()
            {
                state.dataset_tab.params.reference.enabled = false;
                state.dataset_tab.params.reference.image_name.clear();
                changed = true;
            }
        });
        if !reference_name.is_empty() {
            let shown = ellipsize(
                ui,
                &format!("参考图：{reference_name}"),
                fonts::regular(12.0),
                ui.available_width(),
            );
            hint(ui, theme, &shown);
        }
        if reference_active && denoise > 0.8 {
            warn_hint(
                ui,
                theme,
                &format!("重绘 {denoise}：人物会明显变化，建议 0.55–0.70"),
            );
        }
        if !upload_error.is_empty() {
            warn_hint(ui, theme, &format!("上传失败：{upload_error}"));
        }
    });
    if changed {
        state.persist_dataset_params();
    }
}

fn model_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    _ctx: &Context,
    width: f32,
) {
    let running = state.dataset_tab.queue.active;
    let options = state.default_tab.options.clone();
    let mode = state.dataset_tab.params.mode.clone();
    let mut changed = false;
    card(ui, theme, width, |ui| {
        ui.horizontal(|ui| {
            card_title(ui, theme, "模型与采样");
            hint(ui, theme, "数据集固定单张/条，批次与种子由计划接管");
        });
        ui.add_enabled_ui(!running, |ui| {
            let gap = 10.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(90.0);
            if mode == "anima" {
                let unets = options.unets.clone();
                let clips = options.clips.clone();
                let clip_types = options.clip_types.clone();
                let vaes = options.vaes.clone();
                let stack = &mut state.dataset_tab.params.anima.model_stack;
                grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                    0 => {
                        field(ui, theme, "UNet 模型", |ui| {
                            if select_or_input(
                                ui,
                                theme,
                                "dataset-unet",
                                &mut stack.unet_name,
                                &unets,
                                w,
                            ) {
                                changed = true;
                            }
                        });
                    }
                    1 => {
                        field(ui, theme, "CLIP 模型", |ui| {
                            if select_or_input(
                                ui,
                                theme,
                                "dataset-clip",
                                &mut stack.clip_name,
                                &clips,
                                w,
                            ) {
                                changed = true;
                            }
                        });
                    }
                    _ => {
                        field(ui, theme, "CLIP 类型", |ui| {
                            if select_or_input(
                                ui,
                                theme,
                                "dataset-clip-type",
                                &mut stack.clip_type,
                                &clip_types,
                                w,
                            ) {
                                changed = true;
                            }
                        });
                    }
                });
                grid_row(ui, gap, col_w, 62.0, |ui, col, w| {
                    if col == 0 {
                        field(ui, theme, "VAE", |ui| {
                            if select_or_input(
                                ui,
                                theme,
                                "dataset-vae",
                                &mut stack.vae_name,
                                &vaes,
                                w,
                            ) {
                                changed = true;
                            }
                        });
                    }
                });
                if base_rows(
                    ui,
                    theme,
                    &mut state.dataset_tab.params.anima.base,
                    &options,
                    "dataset-anima",
                ) {
                    changed = true;
                }
                ui.add_space(6.0);
                let mut loras = state.dataset_tab.params.anima.base.loras.clone();
                if lora_list(ui, cx, state, &mut loras) {
                    state.dataset_tab.params.anima.base.loras = loras;
                    changed = true;
                }
            } else {
                let checkpoints = options.checkpoints.clone();
                let checkpoint = &mut state.dataset_tab.params.sdxl.base.checkpoint;
                grid_row(ui, gap, col_w, 62.0, |ui, col, w| {
                    if col == 0 {
                        field(ui, theme, "大模型", |ui| {
                            if select_list(ui, theme, "dataset-ckpt", checkpoint, &checkpoints, w) {
                                changed = true;
                            }
                        });
                    }
                });
                if base_rows(
                    ui,
                    theme,
                    &mut state.dataset_tab.params.sdxl.base,
                    &options,
                    "dataset-sdxl",
                ) {
                    changed = true;
                }
                ui.add_space(6.0);
                let mut loras = state.dataset_tab.params.sdxl.base.loras.clone();
                if lora_list(ui, cx, state, &mut loras) {
                    state.dataset_tab.params.sdxl.base.loras = loras;
                    changed = true;
                }
            }
        });
    });
    if changed {
        state.persist_dataset_params();
    }
}

fn base_rows(
    ui: &mut Ui,
    theme: &Theme,
    base: &mut BaseGenerationParams,
    options: &crate::generation::Options,
    id_prefix: &str,
) -> bool {
    let mut changed = false;
    let gap = 10.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(90.0);
    let samplers = options.samplers.clone();
    let schedulers = options.schedulers.clone();
    let ratio_id = format!("{id_prefix}-ratio");
    let multiple_id = format!("{id_prefix}-multiple");
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            if resolution_selector::aspect_ratio_field(ui, theme, base, &ratio_id, w) {
                changed = true;
            }
        }
        1 => {
            if resolution_selector::megapixels_field(ui, theme, base, w) {
                changed = true;
            }
        }
        _ => {
            if resolution_selector::multiple_field(ui, theme, base, &multiple_id, w) {
                changed = true;
            }
        }
    });
    resolution_selector::resolution_hint(ui, theme, base, options.resolution_selector_available);
    let mut seed = base.seed as i64;
    let mut randomize = base.randomize_seed;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(
                ui,
                theme,
                if randomize {
                    "Seed（随机生成）"
                } else {
                    "Seed"
                },
                |ui| {
                    if number_input(
                        ui,
                        theme,
                        &mut seed,
                        0..=(xyz_core::workflow::MAX_SEED as i64),
                        w,
                    )
                    .changed()
                    {
                        changed = true;
                    }
                },
            );
        }
        1 => {
            field(ui, theme, "随机", |ui| {
                if checkbox(ui, theme, &mut randomize, "每次随机").changed() {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "Steps", |ui| {
                if number_input(ui, theme, &mut base.steps, 1..=200, w).changed() {
                    changed = true;
                }
            });
        }
    });
    base.seed = seed as f64;
    base.randomize_seed = randomize;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "CFG", |ui| {
                if f64_slider(ui, theme, &mut base.cfg, 0.0..=30.0, w) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "降噪", |ui| {
                if f64_slider(ui, theme, &mut base.denoise, 0.0..=1.0, w) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "输出前缀", |ui| {
                if text_input(ui, theme, &mut base.filename_prefix, "Datasets/dataset", w).changed()
                {
                    changed = true;
                }
            });
        }
    });
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "采样器", |ui| {
                if select_list(
                    ui,
                    theme,
                    "dataset-sampler",
                    &mut base.sampler_name,
                    &samplers,
                    w,
                ) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "调度器", |ui| {
                if select_list(
                    ui,
                    theme,
                    "dataset-scheduler",
                    &mut base.scheduler,
                    &schedulers,
                    w,
                ) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "批量", |ui| {
                if number_input(ui, theme, &mut base.batch_size, 1..=64, w).changed() {
                    changed = true;
                }
            });
        }
    });
    ui.add_space(6.0);
    field(ui, theme, "反向提示词", |ui| {
        if text_area(
            ui,
            theme,
            &mut base.negative_prompt,
            "输入反向提示词",
            3,
            ui.available_width(),
        )
        .changed()
        {
            changed = true;
        }
    });
    changed
}

fn lora_list(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    loras: &mut Vec<LoraSelection>,
) -> bool {
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, loras);
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
    }
    outcome.changed
}

fn output_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    _ctx: &Context,
    _now: f64,
    width: f32,
) {
    let running = state.dataset_tab.queue.active;
    let save_text_available = state.default_tab.options.dataset_caps.save_text;
    let mut changed = false;
    let first_item = state.dataset_tab.run.items.first().cloned();
    let filename_root = state.dataset_tab.params.filename_root.clone();
    card(ui, theme, width, |ui| {
        card_title(ui, theme, "落盘与 caption");
        field(ui, theme, "落盘子目录", |ui| {
            ui.add_enabled_ui(!running, |ui| {
                if text_input(
                    ui,
                    theme,
                    &mut state.dataset_tab.params.filename_root,
                    "Datasets/角色名",
                    ui.available_width(),
                )
                .changed()
                {
                    changed = true;
                }
            });
        });
        hint(
            ui,
            theme,
            &format!(
                "实际文件：{}/001_00001_.png（序号由本页给出，计数器由 ComfyUI 追加）",
                if filename_root.is_empty() {
                    "(根目录)"
                } else {
                    filename_root.as_str()
                }
            ),
        );
        ui.add_enabled_ui(!running, |ui| {
            let mut include_trigger = state.dataset_tab.params.caption.include_trigger;
            if checkbox(ui, theme, &mut include_trigger, "caption 带触发词").changed() {
                state.dataset_tab.params.caption.include_trigger = include_trigger;
                changed = true;
            }
            let mut include_character = state.dataset_tab.params.caption.include_character;
            if checkbox(ui, theme, &mut include_character, "caption 带角色固定词").changed() {
                state.dataset_tab.params.caption.include_character = include_character;
                changed = true;
            }
        });
        hint(
            ui,
            theme,
            "画风/画质词永不进 caption（会被 LoRA 学成条件）。",
        );
        divider(ui, theme);
        ui.add_enabled_ui(!running && save_text_available, |ui| {
            let mut save_txt = state.dataset_tab.params.caption.save_txt;
            if checkbox(
                ui,
                theme,
                &mut save_txt,
                "同时保存 .txt（与图片同目录同名）",
            )
            .changed()
            {
                state.dataset_tab.params.caption.save_txt = save_txt;
                changed = true;
            }
        });
        let mode_disabled =
            running || !save_text_available || !state.dataset_tab.params.caption.save_txt;
        ui.add_enabled_ui(!mode_disabled, |ui| {
            field(ui, theme, ".txt 内容", |ui| {
                let options = [
                    ("caption".to_owned(), "训练用 caption（触发词 + 变化词）"),
                    ("prompt".to_owned(), "完整正向提示词"),
                ];
                let mut current = state.dataset_tab.params.caption.save_txt_mode.clone();
                if select(
                    ui,
                    theme,
                    "dataset-save-txt-mode",
                    &mut current,
                    &options,
                    ui.available_width(),
                ) {
                    state.dataset_tab.params.caption.save_txt_mode = if current == "prompt" {
                        "prompt"
                    } else {
                        "caption"
                    }
                    .to_owned();
                    changed = true;
                }
            });
        });
        if save_text_available {
            hint(
                ui,
                theme,
                "图片旁会多一份同名 txt：001_00001_.png + 001_00001_.txt（出图后单独提交一个写文件任务，不改图片工作流）。",
            );
        } else {
            warn_hint(
                ui,
                theme,
                "当前 ComfyUI 没有「> Save Text」节点（ComfyUI_yanc），无法自动写 txt；装好后重开本页即可。",
            );
        }
        if let Some(item) = first_item {
            egui::CollapsingHeader::new(
                egui::RichText::new("第 1 条预览")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            )
            .id_salt("dataset-first-preview")
            .show(ui, |ui| {
                hint(ui, theme, &format!("prompt：{}", item.prompt));
                hint(ui, theme, &format!("caption：{}", item.caption));
            });
        }
    });
    if changed {
        state.persist_dataset_params();
    }
    let _ = cx;
}

fn main_column(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    let running = state.dataset_tab.queue.active;
    let items = state.dataset_tab.run.items.clone();
    let signature = build_dataset_signature(&state.dataset_tab.params);
    let plan_signature = state.dataset_tab.run.signature.clone();
    let plan_stale = !plan_signature.is_empty() && plan_signature != signature && !items.is_empty();
    if plan_stale {
        egui::Frame::new()
            .fill(theme.warning_soft())
            .stroke(Stroke::new(1.0, theme.warning()))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(width - 20.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    ui.label(
                        egui::RichText::new(
                            "角色 / LoRA / 触发词 / 轴 / caption 已改动，已排好的提示词还是旧的（尤其「加了 LoRA 但 prompt 里没有触发词」）。",
                        )
                        .font(fonts::regular(12.0))
                        .color(theme.text()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "重新规划",
                        Some("RefreshCw"),
                        !running,
                    )
                    .clicked()
                    {
                        state.dataset_regenerate_plan(ctx);
                    }
                });
            });
        ui.add_space(10.0);
    }
    axis_editor(ui, cx, state, theme, width);
    ui.add_space(12.0);
    plan_table(ui, cx, state, theme, ctx, now, width, &items);
    ui.add_space(12.0);
    result_grid(ui, cx, state, theme, ctx, width, &items);
    ui.add_space(8.0);
    let enabled = DATASET_AXIS_ORDER
        .iter()
        .filter(|axis| {
            state
                .dataset_tab
                .params
                .axis(**axis)
                .map(|cfg| cfg.enabled)
                .unwrap_or(false)
        })
        .count();
    hint(
        ui,
        theme,
        &format!("启用 {enabled} 个变化轴 · 计划内指纹去重 · 相同自动种子可复现"),
    );
}

fn axis_editor(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme, width: f32) {
    let running = state.dataset_tab.queue.active;
    let enabled = DATASET_AXIS_ORDER
        .iter()
        .filter(|axis| {
            state
                .dataset_tab
                .params
                .axis(**axis)
                .map(|cfg| cfg.enabled)
                .unwrap_or(false)
        })
        .count();
    let total_tags: usize = DATASET_AXIS_ORDER
        .iter()
        .map(|axis| {
            state
                .dataset_tab
                .params
                .axis(*axis)
                .map(|cfg| cfg.pool.len())
                .unwrap_or(0)
        })
        .sum();
    let mut changed = false;
    card(ui, theme, width, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            card_title(ui, theme, "变化轴");
            hint(
                ui,
                theme,
                &format!(
                    "{enabled}/{} 轴启用 · 共 {total_tags} 词 · 点开某一轴可改词池与每条取词数",
                    DATASET_AXIS_ORDER.len()
                ),
            );
        });
        ui.add_space(4.0);
        for axis in DATASET_AXIS_ORDER {
            if axis_card(ui, cx, state, theme, axis, running, width - 24.0) {
                changed = true;
            }
            ui.add_space(6.0);
        }
    });
    if changed {
        state.persist_dataset_params();
    }
}

fn axis_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    axis: DatasetAxisKey,
    disabled: bool,
    width: f32,
) -> bool {
    let mut changed = false;
    let Some(config) = state.dataset_tab.params.axis(axis).cloned() else {
        return false;
    };
    let expanded = state.dataset_tab.expanded_axes.contains(&axis);
    let focused = state.dataset_tab.axis_focus == Some(axis);
    if !focused {
        state
            .dataset_tab
            .axis_drafts
            .insert(axis, config.pool.join("\n"));
    }
    let draft = state
        .dataset_tab
        .axis_drafts
        .get(&axis)
        .cloned()
        .unwrap_or_else(|| config.pool.join("\n"));
    let parsed = normalize_pool(&draft.split('\n').map(str::to_owned).collect::<Vec<_>>());
    let fill = if config.enabled {
        theme.surface_alt()
    } else {
        theme.surface()
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(width - 20.0);
            let mut toggled = false;
            ui.horizontal(|ui| {
                let mut enabled = config.enabled;
                if checkbox(ui, theme, &mut enabled, "").changed() && !disabled {
                    if let Some(cfg) = state.dataset_tab.params.axes.get_mut(axis.as_str()) {
                        cfg.enabled = enabled;
                    }
                    changed = true;
                }
                let (head_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
                let head = ui.interact(
                    head_rect,
                    ui.scope_id().with(("dataset-axis-head", axis)),
                    Sense::click(),
                );
                let painter = ui.painter().clone();
                let rect = head.rect;
                painter.text(
                    egui::pos2(rect.left() + 2.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    axis.label(),
                    fonts::bold(13.0),
                    theme.text(),
                );
                painter.text(
                    egui::pos2(rect.right() - 2.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{} 词 · 每条 {}", config.pool.len(), config.per_item),
                    fonts::regular(11.0),
                    theme.muted(),
                );
                if head.clicked() {
                    toggled = true;
                }
            });
            if toggled {
                if expanded {
                    state.dataset_tab.expanded_axes.remove(&axis);
                } else {
                    state.dataset_tab.expanded_axes.insert(axis);
                }
            }
            if expanded {
                ui.add_space(4.0);
                hint(ui, theme, axis.hint());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    ui.label(
                        egui::RichText::new("每条取")
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                    let mut per_item = config.per_item;
                    ui.add_enabled_ui(!disabled, |ui| {
                        if number_input(ui, theme, &mut per_item, 0..=axis.max_per_item(), 64.0)
                            .changed()
                        {
                            if let Some(cfg) = state.dataset_tab.params.axes.get_mut(axis.as_str())
                            {
                                cfg.per_item = per_item;
                            }
                            changed = true;
                        }
                    });
                    ui.label(
                        egui::RichText::new("个")
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "恢复内置词池",
                        None,
                        !disabled,
                    )
                    .clicked()
                    {
                        let pool: Vec<String> = xyz_core::dataset::default_pool(axis)
                            .iter()
                            .map(|s| (*s).to_owned())
                            .collect();
                        state.dataset_tab.axis_drafts.insert(axis, pool.join("\n"));
                        if let Some(cfg) = state.dataset_tab.params.axes.get_mut(axis.as_str()) {
                            cfg.pool = pool;
                        }
                        changed = true;
                    }
                    hint(
                        ui,
                        theme,
                        &format!("当前 {} 个有效词（逗号/换行分隔，自动去重）", parsed.len()),
                    );
                });
                ui.add_space(4.0);
                let mut buffer = draft.clone();
                let response = ui.add_enabled(
                    !disabled,
                    egui::TextEdit::multiline(&mut buffer)
                        .desired_width(ui.available_width())
                        .desired_rows(6)
                        .font(fonts::regular(12.0))
                        .text_color(theme.text())
                        .frame(
                            egui::Frame::new()
                                .fill(theme.input_bg())
                                .stroke(Stroke::new(1.0, theme.border()))
                                .corner_radius(egui::CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(10, 8)),
                        ),
                );
                if response.has_focus() {
                    state.dataset_tab.axis_focus = Some(axis);
                    state.dataset_tab.axis_drafts.insert(axis, buffer.clone());
                }
                let ctrl_enter = response.has_focus()
                    && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                if ctrl_enter {
                    response.surrender_focus();
                }
                if response.lost_focus() || ctrl_enter {
                    state.dataset_tab.axis_focus = None;
                    let parsed =
                        normalize_pool(&buffer.split('\n').map(str::to_owned).collect::<Vec<_>>());
                    let current = state
                        .dataset_tab
                        .params
                        .axis(axis)
                        .map(|cfg| cfg.pool.clone())
                        .unwrap_or_default();
                    if !disabled && parsed.join("|") != current.join("|") {
                        if let Some(cfg) = state.dataset_tab.params.axes.get_mut(axis.as_str()) {
                            cfg.pool = parsed.clone();
                        }
                        state
                            .dataset_tab
                            .axis_drafts
                            .insert(axis, parsed.join("\n"));
                        changed = true;
                    } else {
                        state
                            .dataset_tab
                            .axis_drafts
                            .insert(axis, current.join("\n"));
                    }
                }
            }
        });
    changed
}

#[allow(clippy::too_many_arguments)]
fn plan_table(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
    items: &[DatasetItem],
) {
    let running = state.dataset_tab.queue.active;
    let pages = items.len().div_ceil(PLAN_PAGE_SIZE).max(1);
    let safe_page = state.dataset_tab.plan_page.min(pages - 1);
    state.dataset_tab.plan_page = safe_page;
    let mut changed = false;
    card(ui, theme, width, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            card_title(ui, theme, "生成计划");
            if !items.is_empty() {
                hint(
                    ui,
                    theme,
                    &format!("共 {} 条 · 第 {}/{} 页", items.len(), safe_page + 1, pages),
                );
            }
            if pages > 1 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "下一页",
                        None,
                        safe_page < pages - 1,
                    )
                    .clicked()
                    {
                        state.dataset_tab.plan_page = (safe_page + 1).min(pages - 1);
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "上一页",
                        None,
                        safe_page > 0,
                    )
                    .clicked()
                    {
                        state.dataset_tab.plan_page = safe_page.saturating_sub(1);
                    }
                });
            }
        });
        if items.is_empty() {
            hint(
                ui,
                theme,
                "还没有计划。点「开始生成」会自动按当前设置排一份并立刻开跑；想先看词再跑，就点「重新规划」。",
            );
            return;
        }
        ui.add_space(4.0);
        let inner_w = ui.available_width();
        let col_index = 44.0;
        let col_seed = 100.0;
        let col_status = 74.0;
        let col_actions = 58.0;
        let gap = 8.0;
        let flex =
            (inner_w - col_index - col_seed - col_status - col_actions - gap * 5.0).max(120.0);
        let col_tags = flex * 0.48;
        let col_caption = flex - col_tags;
        let header_row = |ui: &mut Ui, labels: [&str; 6]| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (label, w) in [
                    (labels[0], col_index),
                    (labels[1], col_tags),
                    (labels[2], col_seed),
                    (labels[3], col_caption),
                    (labels[4], col_status),
                    (labels[5], col_actions),
                ] {
                    table_cell(ui, w, 18.0, Layout::left_to_right(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(label)
                                .font(fonts::bold(11.0))
                                .color(theme.muted()),
                        );
                    });
                }
            });
        };
        header_row(ui, ["#", "变化词", "Seed", "Caption", "状态", ""]);
        let start = safe_page * PLAN_PAGE_SIZE;
        let end = (start + PLAN_PAGE_SIZE).min(items.len());
        for item in &items[start..end] {
            let row_bg = match item.status {
                DatasetItemStatus::Running => Some(theme.accent_soft()),
                DatasetItemStatus::Failed => Some(theme.danger_soft()),
                _ => None,
            };
            let row = egui::Frame::new()
                .fill(row_bg.unwrap_or(Color32::TRANSPARENT))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.set_width(inner_w - 12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        let mono = fonts::regular(12.0);
                        table_cell(
                            ui,
                            col_index,
                            20.0,
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(format!("{:03}", item.index))
                                        .font(mono.clone())
                                        .color(theme.muted()),
                                );
                            },
                        );
                        table_cell(
                            ui,
                            col_tags,
                            20.0,
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let mut chips: Vec<(String, String)> = Vec::new();
                                for axis in DATASET_AXIS_ORDER {
                                    if let Some(tags) = item.tags.get(axis.as_str()) {
                                        for tag in tags {
                                            chips.push((tag.clone(), axis.label().to_owned()));
                                        }
                                    }
                                }
                                paint_chips(ui, theme, &chips, col_tags);
                            },
                        );
                        table_cell(
                            ui,
                            col_seed,
                            20.0,
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let seed_text = format!("{}", item.seed);
                                let shown = ellipsize(ui, &seed_text, mono.clone(), col_seed);
                                ui.label(
                                    egui::RichText::new(shown)
                                        .font(mono.clone())
                                        .color(theme.muted()),
                                )
                                .on_hover_text(seed_text);
                            },
                        );
                        table_cell(
                            ui,
                            col_caption,
                            20.0,
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let caption = if item.caption.is_empty() {
                                    "—".to_owned()
                                } else {
                                    item.caption.clone()
                                };
                                let shown = ellipsize(ui, &caption, mono.clone(), col_caption);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(shown)
                                            .font(mono.clone())
                                            .color(theme.text()),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(caption);
                            },
                        );
                        table_cell(
                            ui,
                            col_status,
                            20.0,
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let color = match item.status {
                                    DatasetItemStatus::Success => theme.success(),
                                    DatasetItemStatus::Failed => theme.danger(),
                                    DatasetItemStatus::Running => theme.accent(),
                                    _ => theme.muted(),
                                };
                                let label = if item.error.is_some() {
                                    format!("{} ⚠", item.status.label())
                                } else {
                                    item.status.label().to_owned()
                                };
                                let response = ui.label(
                                    egui::RichText::new(label)
                                        .font(fonts::bold(12.0))
                                        .color(color),
                                );
                                if let Some(error) = &item.error {
                                    response.on_hover_text(error);
                                }
                            },
                        );
                        table_cell(
                            ui,
                            col_actions,
                            20.0,
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Ghost,
                                    ButtonSize::Sm,
                                    "",
                                    Some("RefreshCw"),
                                    !running,
                                )
                                .on_hover_text("重跑这一条")
                                .clicked()
                                {
                                    state.dataset_rerun_one(ctx, &item.id);
                                }
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Ghost,
                                    ButtonSize::Sm,
                                    "",
                                    Some("Copy"),
                                    true,
                                )
                                .on_hover_text("复制 caption")
                                .clicked()
                                {
                                    ui.ctx().copy_text(item.caption.clone());
                                    state.push_toast(
                                        ToastKind::Success,
                                        "已复制 caption",
                                        String::new(),
                                        now,
                                    );
                                }
                            },
                        );
                    });
                });
            let _ = row;
        }
    });
    let _ = &mut changed;
}

fn table_cell(ui: &mut Ui, width: f32, height: f32, layout: Layout, add: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    add(&mut child);
}

fn paint_chips(ui: &mut Ui, theme: &Theme, chips: &[(String, String)], width: f32) {
    let painter = ui.painter().clone();
    let clip = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 20.0));
    let painter = painter.with_clip_rect(clip);
    let font = fonts::regular(11.0);
    let mut x = clip.left();
    let mut hovered: Option<(Rect, &str)> = None;
    for (tag, tip) in chips {
        let text_w = text_width(ui, tag, font.clone());
        let chip_w = text_w + 10.0;
        if x + chip_w > clip.right() {
            break;
        }
        let rect = Rect::from_min_size(egui::pos2(x, clip.top() + 1.0), Vec2::new(chip_w, 18.0));
        rounded_rect(&painter, rect, 4, theme.badge_bg(), None);
        painter.text(
            egui::pos2(rect.left() + 5.0, rect.center().y),
            Align2::LEFT_CENTER,
            tag,
            font.clone(),
            theme.badge_text(),
        );
        let response = ui.interact(
            rect,
            ui.scope_id()
                .with(("dataset-chip", tag.as_str(), rect.left() as i32)),
            Sense::hover(),
        );
        if response.hovered() {
            hovered = Some((rect, tip.as_str()));
        }
        x += chip_w + 4.0;
    }
    if let Some((rect, tip)) = hovered {
        let response = ui.interact(
            rect,
            ui.scope_id().with(("dataset-chip-tip", rect.left() as i32)),
            Sense::hover(),
        );
        response.on_hover_text(tip);
    }
}

fn result_grid(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    items: &[DatasetItem],
) {
    let done: Vec<&DatasetItem> = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Success && !item.files.is_empty())
        .collect();
    let show_all = state.dataset_tab.show_all_results;
    let shown: Vec<&DatasetItem> = if show_all || done.len() <= 24 {
        done.clone()
    } else {
        done[done.len() - 24..].to_vec()
    };
    let mut toggle = false;
    card(ui, theme, width, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            card_title(ui, theme, "已出图");
            let note = if !show_all && done.len() > shown.len() {
                format!("{} 张（显示最近 {} 张）", done.len(), shown.len())
            } else {
                format!("{} 张", done.len())
            };
            hint(ui, theme, &note);
            if done.len() > 24
                && button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    if show_all {
                        "只看最近 24 张"
                    } else {
                        "展开全部"
                    },
                    None,
                    true,
                )
                .clicked()
            {
                toggle = true;
            }
        });
        if shown.is_empty() {
            hint(ui, theme, "还没有出图。点「开始生成」后这里会按序号铺开。");
            return;
        }
        ui.add_space(4.0);
        let gap = 10.0;
        let inner_w = ui.available_width();
        let cols = ((inner_w + gap) / (140.0 + gap)).floor().max(1.0) as usize;
        let cell_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(80.0);
        let mut index = 0;
        while index < shown.len() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for _ in 0..cols {
                    if index >= shown.len() {
                        break;
                    }
                    let item = shown[index];
                    index += 1;
                    let file = &item.files[0];
                    let url = dataset_view_url(file);
                    state.ensure_image(ctx, &url);
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(cell_w, cell_w), Sense::click());
                    if let Some(texture) = state.textures.get(&url) {
                        let image = texture.resolution_vec2();
                        let (u0, v0, u1, v1) = cover_uv(image, rect.size());
                        rounded_image(
                            ui.painter(),
                            texture.id(),
                            rect,
                            egui::CornerRadius::same(8),
                            Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                            Color32::WHITE,
                        );
                    } else {
                        rounded_rect(
                            ui.painter(),
                            rect,
                            8,
                            theme.surface_alt(),
                            Some(Stroke::new(1.0, theme.border())),
                        );
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "加载中…",
                            fonts::regular(12.0),
                            theme.muted(),
                        );
                    }
                    let badge = format!("{:03}", item.index);
                    let badge_rect = Rect::from_min_size(
                        egui::pos2(rect.right() - 40.0, rect.bottom() - 22.0),
                        Vec2::new(34.0, 16.0),
                    );
                    rounded_rect(ui.painter(), badge_rect, 4, theme.overlay_dark(), None);
                    ui.painter().text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        badge,
                        fonts::regular(11.0),
                        theme.white(),
                    );
                    if response.clicked() {
                        state.lightbox = Some(url.clone());
                    }
                    response.on_hover_text(&item.caption);
                    ui.vertical(|ui| {
                        ui.set_width(cell_w);
                        ui.horizontal(|ui| {
                            let caption = if item.caption.is_empty() {
                                "—".to_owned()
                            } else {
                                item.caption.clone()
                            };
                            let shown_caption =
                                ellipsize(ui, &caption, fonts::regular(11.0), cell_w - 26.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(shown_caption)
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                )
                                .truncate(),
                            )
                            .on_hover_text(caption);
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Ghost,
                                ButtonSize::Sm,
                                "",
                                Some("Copy"),
                                true,
                            )
                            .on_hover_text("复制 caption")
                            .clicked()
                            {
                                ui.ctx().copy_text(item.caption.clone());
                                state.push_toast(
                                    ToastKind::Success,
                                    "已复制 caption",
                                    String::new(),
                                    ctx.input(|i| i.time),
                                );
                            }
                        });
                    });
                }
            });
            ui.add_space(6.0);
        }
    });
    if toggle {
        state.dataset_tab.show_all_results = !show_all;
    }
}

fn cover_uv(image: Vec2, rect: Vec2) -> (f32, f32, f32, f32) {
    if image.x <= 0.0 || image.y <= 0.0 || rect.x <= 0.0 || rect.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let img_aspect = image.x / image.y;
    let rect_aspect = rect.x / rect.y;
    if img_aspect > rect_aspect {
        let w = rect_aspect / img_aspect;
        let u0 = (1.0 - w) / 2.0;
        (u0, 0.0, u0 + w, 1.0)
    } else {
        let h = img_aspect / rect_aspect;
        let v0 = (1.0 - h) / 2.0;
        (0.0, v0, 1.0, v0 + h)
    }
}

fn confirm_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(confirm) = state.dataset_tab.confirm.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let (title, message, confirm_label) = match &confirm {
        DatasetConfirm::RegeneratePlan => (
            "重新规划会清空本页结果记录",
            "已出的图仍留在 ComfyUI 的 output 目录，但本页的序号 / caption 对应关系会被重置。继续？"
                .to_owned(),
            "继续",
        ),
        DatasetConfirm::StartWithoutAnchor(_) => (
            "未配置角色锚点",
            "数据集里没有角色 LoRA，也没开参考图。100 张会画出 100 个不同的人，训练出来的 LoRA 学不到具体角色。仍要继续？"
                .to_owned(),
            "继续",
        ),
    };
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("dataset-confirm-modal"),
        title,
        460.0,
        |ui, cx| {
            muted_label(ui, &theme, &message);
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, confirm_label, None, true).clicked() {
                    Some(true)
                } else if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    Some(false)
                } else {
                    None
                }
            })
        },
    );
    match result.flatten() {
        Some(true) => {
            state.dataset_tab.confirm = None;
            match confirm {
                DatasetConfirm::RegeneratePlan => state.dataset_apply_regenerate(ctx),
                DatasetConfirm::StartWithoutAnchor(mode) => state.dataset_start(ctx, mode),
            }
        }
        Some(false) => state.dataset_tab.confirm = None,
        None => {
            if outcome.closed || !outcome.open {
                state.dataset_tab.confirm = None;
            }
        }
    }
    let _ = now;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::JobImage;
    use serde_json::json;

    fn test_state() -> AppState {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let api = LocalApi::new("http://127.0.0.1:1");
        let mut state = AppState::new(api, runtime.handle().clone(), false);
        state.dataset_tab.params.anima.model_stack.unet_name = "anima.safetensors".to_owned();
        state.dataset_tab.params.target_count = 4;
        state
    }

    fn job_result(files: &[(&str, &str)]) -> JobResult {
        JobResult {
            prompt_id: "pid".to_owned(),
            images: files
                .iter()
                .map(|(filename, subfolder)| JobImage {
                    filename: (*filename).to_owned(),
                    subfolder: (*subfolder).to_owned(),
                    kind: "output".to_owned(),
                    path: format!("/comfy/api/view?filename={filename}&type=output"),
                    node_title: None,
                })
                .collect(),
            texts: Vec::new(),
            meta: None,
        }
    }

    #[test]
    fn start_auto_plans_and_completes_item() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        assert_eq!(state.dataset_tab.run.items.len(), 4);
        assert!(state.dataset_tab.queue.active);
        assert_eq!(state.dataset_tab.queue.total, 4);
        let first_id = state.dataset_tab.run.items[0].id.clone();
        assert_eq!(
            state.dataset_tab.queue.current_id.as_deref(),
            Some(first_id.as_str())
        );
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Running
        );
        assert_eq!(state.progress.label, "数据集 1/4");
        assert_eq!(
            state.progress.batch.as_ref().map(|b| b.label.as_str()),
            Some("数据集")
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已自动生成计划")
        );
        state.handle_dataset_gen_event(
            &ctx,
            GenEvent::Completed {
                result: job_result(&[("001_00001_.png", "Datasets/dataset/001")]),
            },
            1.0,
        );
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Success
        );
        assert_eq!(state.dataset_tab.run.items[0].files.len(), 1);
        assert_eq!(
            state.dataset_tab.run.items[0].files[0].subfolder.as_deref(),
            Some("Datasets/dataset/001")
        );
        assert_eq!(state.dataset_tab.queue.success, 1);
        // 自动进入下一条
        assert_eq!(
            state.dataset_tab.queue.current_id.as_deref(),
            Some(state.dataset_tab.run.items[1].id.as_str())
        );
        assert_eq!(
            state.dataset_tab.run.items[1].status,
            DatasetItemStatus::Running
        );
    }

    #[test]
    fn completed_without_images_marks_failed() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.handle_dataset_gen_event(
            &ctx,
            GenEvent::Completed {
                result: job_result(&[]),
            },
            1.0,
        );
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Failed
        );
        assert_eq!(
            state.dataset_tab.run.items[0].error.as_deref(),
            Some("ComfyUI 未返回输出图")
        );
        assert_eq!(state.dataset_tab.queue.failed, 1);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("第 1 张失败")
        );
    }

    #[test]
    fn failure_marks_item_and_continues() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.handle_dataset_gen_event(&ctx, GenEvent::Failed("boom".to_owned()), 1.0);
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Failed
        );
        assert_eq!(
            state.dataset_tab.run.items[0].error.as_deref(),
            Some("boom")
        );
        assert_eq!(state.dataset_tab.queue.failed, 1);
        assert!(state.dataset_tab.queue.active);
        assert_eq!(
            state.dataset_tab.run.items[1].status,
            DatasetItemStatus::Running
        );
    }

    #[test]
    fn stop_cancels_current_and_pending() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.dataset_stop(&ctx);
        assert!(state.dataset_tab.queue.cancel_requested);
        assert!(state.dataset_tab.run.items[1..]
            .iter()
            .all(|item| item.status == DatasetItemStatus::Cancelled));
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("数据集已停止")
        );
        state.handle_dataset_gen_event(&ctx, GenEvent::Interrupted, 2.0);
        assert!(!state.dataset_tab.queue.active);
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Cancelled
        );
        assert_eq!(state.progress.label, "数据集已停止");
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("已完成 0 张，失败 0 张")
        );
    }

    #[test]
    fn timeout_marks_failed_with_timeout_message() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.dataset_tab.queue.item_started_at = 0.0;
        state.tick_dataset(&ctx, ITEM_TIMEOUT_SECS + 1.0);
        assert!(state.dataset_tab.queue.timed_out);
        state.handle_dataset_gen_event(&ctx, GenEvent::Interrupted, ITEM_TIMEOUT_SECS + 2.0);
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Failed
        );
        assert_eq!(
            state.dataset_tab.run.items[0].error.as_deref(),
            Some("单张超时（12 分钟），已请求中断")
        );
        assert_eq!(state.dataset_tab.queue.failed, 1);
        assert!(state.dataset_tab.queue.active);
    }

    #[test]
    fn caption_flow_runs_after_success() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.default_tab.options.dataset_caps.save_text = true;
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        let item_id = state.dataset_tab.run.items[0].id.clone();
        state.handle_dataset_gen_event(
            &ctx,
            GenEvent::Completed {
                result: job_result(&[("001_00001_.png", "Datasets/dataset/001")]),
            },
            1.0,
        );
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Success
        );
        assert!(state.dataset_tab.queue.caption_running);
        assert_eq!(
            state.dataset_tab.queue.caption_item_id.as_deref(),
            Some(item_id.as_str())
        );
        assert_eq!(state.dataset_tab.queue.caption_index, 1);
        state.handle_dataset_caption_done(&ctx, Ok(()), 2.0);
        assert!(!state.dataset_tab.queue.caption_running);
        assert_eq!(state.dataset_tab.queue.caption_failed, 0);
        // 进入下一条
        assert_eq!(
            state.dataset_tab.run.items[1].status,
            DatasetItemStatus::Running
        );
    }

    #[test]
    fn caption_failure_counts_and_toasts_once() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.default_tab.options.dataset_caps.save_text = true;
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.handle_dataset_gen_event(
            &ctx,
            GenEvent::Completed {
                result: job_result(&[("001_00001_.png", ""), ("001_00002_.png", "")]),
            },
            1.0,
        );
        state.handle_dataset_caption_done(&ctx, Err("no node".to_owned()), 2.0);
        assert_eq!(state.dataset_tab.queue.caption_failed, 1);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("提示词 .txt 保存失败")
        );
        // 第二个文件继续提交
        assert!(state.dataset_tab.queue.caption_running);
        assert_eq!(state.dataset_tab.queue.caption_index, 2);
        state.handle_dataset_caption_done(&ctx, Err("no node".to_owned()), 3.0);
        assert_eq!(state.dataset_tab.queue.caption_failed, 2);
        assert_eq!(
            state.dataset_tab.run.items[1].status,
            DatasetItemStatus::Running
        );
    }

    #[test]
    fn recover_updates_interrupted_items() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_tab.run.items = vec![DatasetItem {
            id: "ds-1".to_owned(),
            index: 1,
            seed: 1.0,
            tags: Default::default(),
            prompt: "p".to_owned(),
            caption: "c".to_owned(),
            fingerprint: String::new(),
            status: DatasetItemStatus::Interrupted,
            prompt_id: Some("pid".to_owned()),
            files: Vec::new(),
            error: None,
        }];
        state.handle_dataset_recovered(
            vec![(
                "ds-1".to_owned(),
                vec![DatasetFile {
                    filename: "a.png".to_owned(),
                    subfolder: None,
                    kind: Some("output".to_owned()),
                }],
            )],
            1.0,
        );
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Success
        );
        assert_eq!(state.dataset_tab.run.items[0].files.len(), 1);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已补回历史结果")
        );
        let _ = ctx;
    }

    #[test]
    fn regenerate_requires_confirm_when_results_exist() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.handle_dataset_gen_event(
            &ctx,
            GenEvent::Completed {
                result: job_result(&[("001_00001_.png", "")]),
            },
            1.0,
        );
        state.dataset_stop(&ctx);
        state.handle_dataset_gen_event(&ctx, GenEvent::Interrupted, 2.0);
        let old_seed = state.dataset_tab.params.plan_seed;
        state.dataset_regenerate_plan(&ctx);
        assert!(matches!(
            state.dataset_tab.confirm,
            Some(DatasetConfirm::RegeneratePlan)
        ));
        assert_eq!(state.dataset_tab.params.plan_seed, old_seed);
        state.dataset_apply_regenerate(&ctx);
        assert_ne!(state.dataset_tab.params.plan_seed, old_seed);
        assert_eq!(state.dataset_tab.run.items.len(), 4);
        assert_eq!(
            state.dataset_tab.run.signature,
            build_dataset_signature(&state.dataset_tab.params)
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("计划已重新生成")
        );
    }

    #[test]
    fn mode_switch_blocked_while_running() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_start(&ctx, DatasetStartMode::Pending);
        state.dataset_set_mode("sdxl");
        assert_eq!(state.dataset_tab.params.mode, "anima");
        state.dataset_stop(&ctx);
        state.handle_dataset_gen_event(&ctx, GenEvent::Interrupted, 2.0);
        state.dataset_set_mode("sdxl");
        assert_eq!(state.dataset_tab.params.mode, "sdxl");
    }

    #[test]
    fn reference_toggle_lowers_denoise() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.dataset_tab.params.anima.base.denoise = 1.0;
        state.dataset_toggle_reference(&ctx, true);
        assert!(state.dataset_tab.params.reference.enabled);
        assert_eq!(state.dataset_tab.params.anima.base.denoise, 0.6);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已下调重绘强度")
        );
        state.dataset_tab.params.anima.base.denoise = 0.7;
        state.dataset_toggle_reference(&ctx, false);
        assert!(!state.dataset_tab.params.reference.enabled);
        assert_eq!(state.dataset_tab.params.anima.base.denoise, 0.7);
    }

    #[test]
    fn apply_ui_state_loads_dataset_params_and_run() {
        let ctx = egui::Context::default();
        let mut state = test_state();
        state.apply_ui_state(
            &ctx,
            &json!({
                "data": {
                    "comfyui_dataset_params": {
                        "mode": "sdxl",
                        "targetCount": 12,
                        "trigger": "mychar",
                        "axes": {"pose": {"enabled": false, "pool": ["standing", "sitting"], "perItem": 2}}
                    },
                    "comfyui_dataset_run": {
                        "version": 1,
                        "mode": "sdxl",
                        "planSeed": 7,
                        "items": [{"id": "a", "index": 1, "seed": 5, "status": "running", "prompt": "p", "caption": "c"}]
                    }
                },
                "revision": 1
            }),
        );
        assert_eq!(state.dataset_tab.params.mode, "sdxl");
        assert_eq!(state.dataset_tab.params.target_count, 12);
        assert_eq!(state.dataset_tab.params.trigger, "mychar");
        let pose = state.dataset_tab.params.axis(DatasetAxisKey::Pose).unwrap();
        assert!(!pose.enabled);
        assert_eq!(pose.pool, vec!["standing", "sitting"]);
        assert_eq!(pose.per_item, 2);
        // 未提供的轴保留默认词池
        assert_eq!(
            state
                .dataset_tab
                .params
                .axis(DatasetAxisKey::Scene)
                .unwrap()
                .pool
                .len(),
            138
        );
        assert_eq!(state.dataset_tab.run.plan_seed, 7);
        assert_eq!(
            state.dataset_tab.run.items[0].status,
            DatasetItemStatus::Interrupted
        );
    }

    #[test]
    fn view_url_and_uri_encoding() {
        let file = DatasetFile {
            filename: "001_00001_.png".to_owned(),
            subfolder: Some("Datasets/x y".to_owned()),
            kind: Some("output".to_owned()),
        };
        assert_eq!(
            dataset_view_url(&file),
            "/comfy/api/view?filename=001_00001_.png&type=output&subfolder=Datasets%2Fx+y"
        );
        assert_eq!(encode_uri_component("Datasets/x y"), "Datasets%2Fx%20y");
    }
}
