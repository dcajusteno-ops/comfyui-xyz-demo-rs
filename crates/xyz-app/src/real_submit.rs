//! 静默真实提交测试（不拉起 GUI 窗口）。
//!
//! 运行：`cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1`
//!
//! 需要真实 ComfyUI（默认 `http://127.0.0.1:8188`，可用 `COMFYUI_URL` 覆盖）与项目根 `data/`。
//! 测试在进程内起本地服务（随机端口、`in_memory` 不写 ui-state），通过 `AppState` 的真实
//! `start_*` / `wardrobe_*` / `dataset_*` / `xyz_*` 路径提交工作流，并泵事件直到完成。
//! 提交会在 ComfyUI `output/` 下产生真实图片（造型台 / Datasets / 多人 / 高清修复 /
//! 默认生图 / Anima / 文字水印 / 手写水印 / 图生图），WD1.4 / CL / 手机同步会上传测试图到
//! ComfyUI `input/`，批量打标会读取 `input/xyz-tag-batch/` 并写入 `output/xyz-tag-batch-cl|wd/`。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::Context;
use serde_json::{json, Value};

use crate::api::LocalApi;
use crate::screens::dataset::DatasetStartMode;
use crate::screens::tagging::TaggingJobKind;
use crate::screens::text::HwStroke;
use crate::screens::xyz::XyzStatus;
use crate::state::AppState;
use crate::tabs::TabId;

const TEST_PROMPT: &str = "1girl, solo";

fn project_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap_or_else(|_| manifest.join("..").join(".."))
}

struct Harness {
    _runtime: tokio::runtime::Runtime,
    ctx: Context,
    state: AppState,
    api: LocalApi,
    base: String,
    started: Instant,
}

impl Harness {
    fn new() -> Self {
        let root = project_root();
        let comfy = std::env::var("COMFYUI_URL")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "http://127.0.0.1:8188".to_owned());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("build tokio runtime");
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .expect("bind local server")
        });
        let port = listener.local_addr().expect("local addr").port();
        // 本地服务用项目内 `.scratch/real-submit-root` 作数据根：记事本等写盘接口不碰真实 `data/`。
        let server_root = root.join(".scratch").join("real-submit-root");
        let _ = std::fs::create_dir_all(server_root.join("data"));
        if let Ok(bytes) = std::fs::read(root.join("data").join("notes.json")) {
            let _ = std::fs::write(server_root.join("data").join("notes.json"), bytes);
        }
        let router = xyz_server::build_router(xyz_server::AppConfig {
            root: server_root,
            comfy_url: comfy.clone(),
            in_memory: true,
            chrome: None,
            recycle_bin: None,
            image_service: false,
            aliyun_url: xyz_server::ALIYUN_TARGET.to_owned(),
            lan_ip: None,
            noobai_service: false,
            open_url: None,
        });
        runtime.spawn(async move {
            let _ = xyz_server::serve(listener, router).await;
        });
        let base = format!("http://127.0.0.1:{port}");
        let api = LocalApi::new(base.clone());
        let mut ready = false;
        for _ in 0..200 {
            if api.get_json("/api/ui-state").is_ok() {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(ready, "本地服务未就绪：{base}");
        let ctx = Context::default();
        let state = AppState::new(LocalApi::new(base.clone()), runtime.handle().clone(), true);
        let mut harness = Self {
            _runtime: runtime,
            ctx,
            state,
            api,
            base,
            started: Instant::now(),
        };
        let value = std::fs::read_to_string(root.join("data").join("ui-state.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .unwrap_or_else(|| json!({"data": {}, "revision": 0}));
        harness.state.apply_ui_state(&harness.ctx, &value);
        // 真实 ui-state 的当前页签 / 自动水印随用户操作变化：测试统一从默认生图 + 关闭水印开始。
        harness.state.active_tab = TabId::Default;
        // 真实 ui-state 可能开着自动水印：测试统一从关闭状态开始，避免影响其它用例的工作流。
        harness.state.connection.status = crate::state::ConnectionStatus::Online;
        harness.state.watermark_auto = false;
        harness.state.watermark_params = xyz_core::watermark::WatermarkParams::default();
        harness.state.watermark_baked = false;
        harness.state.watermark_bake = crate::state::WatermarkBakeState::default();
        for dt in [
            &mut harness.state.default_tab.params.draw_text,
            &mut harness.state.multi_tab.params.base.draw_text,
            &mut harness.state.highres_tab.params.base.draw_text,
        ] {
            if let Some(dt) = dt.as_mut() {
                dt.watermark = None;
            }
        }
        let loaded = harness.pump(Duration::from_secs(30), |state| {
            state.default_tab.options_loaded
        });
        assert!(loaded, "下拉选项未加载（ComfyUI 是否在运行？{comfy}）");
        harness
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn pump(&mut self, timeout: Duration, mut done: impl FnMut(&AppState) -> bool) -> bool {
        let start = Instant::now();
        loop {
            let now = self.now();
            while let Ok(event) = self.state.rx.try_recv() {
                self.state.handle_event(&self.ctx, event, now);
            }
            self.state.tick_dataset(&self.ctx, now);
            self.state.tick_moss_editorial(&self.ctx, now);
            self.state.tick_lora(&self.ctx, now);
            self.state.tick_wardrobe(&self.ctx, now);
            self.state.tick_notes(&self.ctx, now);
            self.state.tick_watermark_bake(&self.ctx, now);
            self.state.tick_watermark_modal(&self.ctx, now);
            if done(&self.state) {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    fn verify_image(&self, path: &str) -> Result<(usize, usize), String> {
        let bytes = self.api.get_bytes(path)?;
        let image = xyz_media::decode_image(&bytes)?;
        let size = image.resolution();
        Ok((size[0], size[1]))
    }

    fn toast_titles(&self) -> Vec<String> {
        self.state
            .notification_log
            .iter()
            .map(|record| record.title.clone())
            .collect()
    }

    fn toast_messages(&self) -> Vec<String> {
        self.state
            .notification_log
            .iter()
            .map(|record| format!("{}: {}", record.title, record.message))
            .collect()
    }
}

fn ensure_checkpoint(checkpoint: &mut String, options: &[String]) {
    if options.is_empty() || options.iter().any(|item| item == checkpoint) {
        return;
    }
    let fallback = options
        .iter()
        .find(|item| item.contains("Illustrious"))
        .or_else(|| options.first())
        .cloned()
        .unwrap_or_default();
    eprintln!("[checkpoint] {checkpoint} 不在 ComfyUI 列表，回退为 {fallback}");
    *checkpoint = fallback;
}

fn prepare_wardrobe(harness: &mut Harness) {
    harness.state.active_tab = TabId::Wardrobe;
    let loaded = harness.pump(Duration::from_secs(30), |state| {
        state.wardrobe.data.is_some()
    });
    assert!(loaded, "造型台数据未加载");
    let now = harness.now();
    assert!(
        harness.state.wardrobe_run(&harness.ctx, None, now),
        "造型台抽词失败"
    );
    assert!(!harness.state.wardrobe.draft.is_empty(), "造型台草稿为空");
    if harness
        .state
        .wardrobe
        .generation
        .params
        .model_stack
        .unet_name
        .is_empty()
    {
        let mut stack = harness.state.anima_tab.params.model_stack.clone();
        let options = &harness.state.default_tab.options;
        if stack.unet_name.is_empty() {
            stack.unet_name = options.unets.first().cloned().unwrap_or_default();
        }
        if stack.clip_name.is_empty() {
            stack.clip_name = options.clips.first().cloned().unwrap_or_default();
        }
        if stack.vae_name.is_empty() {
            stack.vae_name = options.vaes.first().cloned().unwrap_or_default();
        }
        harness.state.wardrobe.generation.params.model_stack = stack;
    }
}

fn assert_result_images(harness: &Harness, result: &crate::generation::JobResult, label: &str) {
    assert!(!result.images.is_empty(), "{label} 没有输出图");
    for image in &result.images {
        let (width, height) = harness
            .verify_image(&image.path)
            .unwrap_or_else(|err| panic!("{label} 输出图不可读 {}: {err}", image.path));
        assert!(width > 0 && height > 0, "{label} 输出图尺寸为 0");
        eprintln!(
            "[{label}] {} -> {width}x{height} ({})",
            image.filename, image.path
        );
    }
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_wardrobe_one_click() {
    let mut harness = Harness::new();
    prepare_wardrobe(&mut harness);
    let before = harness.state.results.len();
    let now = harness.now();
    harness.state.wardrobe_generate(&harness.ctx, now);
    assert!(
        harness.state.wardrobe.generating,
        "造型台一键生图未启动：toasts={:?}",
        harness.toast_titles()
    );
    let ok = harness.pump(Duration::from_secs(300), |state| {
        !state.wardrobe.generating && !state.wardrobe.loop_running && !state.progress.running
    });
    assert!(
        ok,
        "造型台一键生图超时：progress={} label={} toasts={:?}",
        harness.state.progress.running,
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "造型台一键生图失败：{:?}",
        harness.toast_messages()
    );
    assert_result_images(&harness, &harness.state.results[0], "造型台一键生图");
    assert!(
        !harness.state.wardrobe.generated_images.is_empty(),
        "造型台结果列表为空"
    );
    eprintln!("[造型台一键生图] draft = {}", harness.state.wardrobe.draft);
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_wardrobe_continuous() {
    let mut harness = Harness::new();
    prepare_wardrobe(&mut harness);
    harness.state.wardrobe.generation.continuous_count = 2;
    let before = harness.state.results.len();
    let now = harness.now();
    harness.state.wardrobe_run_continuous(&harness.ctx, now);
    assert!(
        harness.state.wardrobe.loop_running,
        "造型台连抽未启动：toasts={:?}",
        harness.toast_titles()
    );
    let ok = harness.pump(Duration::from_secs(600), |state| {
        !state.wardrobe.loop_running && !state.wardrobe.generating && !state.progress.running
    });
    assert!(
        ok,
        "造型台连抽超时：loop_done={} loop_total={} label={} toasts={:?}",
        harness.state.wardrobe.loop_done,
        harness.state.wardrobe.loop_total,
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() >= before + 2,
        "造型台连抽失败：loop_done={} toasts={:?}",
        harness.state.wardrobe.loop_done,
        harness.toast_messages()
    );
    assert_eq!(harness.state.wardrobe.loop_done, 2);
    assert!(
        harness.state.wardrobe.generated_images.len() >= 2,
        "造型台连抽结果不足：{}",
        harness.state.wardrobe.generated_images.len()
    );
    for index in 0..2 {
        assert_result_images(&harness, &harness.state.results[index], "造型台连抽");
    }
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_dataset_preview() {
    let mut harness = Harness::new();
    harness
        .state
        .dataset_start(&harness.ctx, DatasetStartMode::Preview);
    let ok = harness.pump(Duration::from_secs(900), |state| {
        !state.dataset_tab.queue.active && !state.progress.running
    });
    assert!(
        ok,
        "数据集试跑超时：done={} total={} label={} toasts={:?}",
        harness.state.dataset_tab.queue.done,
        harness.state.dataset_tab.queue.total,
        harness.state.progress.label,
        harness.toast_messages()
    );
    let queue = &harness.state.dataset_tab.queue;
    assert_eq!(queue.success, 3, "数据集试跑成功数不对：{:?}", queue);
    assert_eq!(queue.failed, 0, "数据集试跑有失败：{:?}", queue);
    let mut verified = 0usize;
    for item in harness
        .state
        .dataset_tab
        .run
        .items
        .iter()
        .filter(|item| item.status == xyz_core::dataset::DatasetItemStatus::Success)
    {
        assert!(!item.files.is_empty(), "数据集条目 {} 没有文件", item.index);
        for file in &item.files {
            let mut path = format!(
                "/comfy/api/view?filename={}&type={}",
                xyz_core::exampleimages::query_escape(&file.filename),
                xyz_core::exampleimages::query_escape(file.kind.as_deref().unwrap_or("output"))
            );
            if let Some(subfolder) = file.subfolder.as_deref().filter(|s| !s.is_empty()) {
                path.push_str(&format!(
                    "&subfolder={}",
                    xyz_core::exampleimages::query_escape(subfolder)
                ));
            }
            let (width, height) = harness
                .verify_image(&path)
                .unwrap_or_else(|err| panic!("数据集输出图不可读 {path}: {err}"));
            assert!(width > 0 && height > 0);
            verified += 1;
            eprintln!(
                "[数据集试跑] #{} {} -> {width}x{height}",
                item.index, file.filename
            );
        }
    }
    assert!(verified >= 3, "数据集试跑校验的图片不足：{verified}");
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_xyz_sequential() {
    let mut harness = Harness::new();
    if harness.state.default_tab.params.positive_prompt.is_empty() {
        harness.state.default_tab.params.positive_prompt = TEST_PROMPT.to_owned();
    }
    harness.state.xyz_tab.target = "default".to_owned();
    harness.state.xyz_tab.axes = xyz_core::xyz::default_xyz_axes();
    harness.state.xyz_tab.excluded.clear();
    harness.state.start_xyz_queue(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| {
        !state.xyz_queue.active && !state.progress.running
    });
    assert!(
        ok,
        "XYZ 顺序执行超时：done={} total={} label={} toasts={:?}",
        harness.state.xyz_queue.done,
        harness.state.xyz_queue.total,
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert_eq!(harness.state.xyz_tab.results.len(), 2);
    for item in &harness.state.xyz_tab.results {
        assert_eq!(
            item.status,
            XyzStatus::Success,
            "XYZ 组合 {} 失败：{:?}",
            item.label,
            item.error
        );
        let result = item.result.as_ref().expect("XYZ 组合缺少结果");
        assert_result_images(&harness, result, "XYZ 顺序执行");
        eprintln!("[XYZ 顺序执行] {} -> {}", item.label, result.title());
    }
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_multi() {
    let mut harness = Harness::new();
    {
        let options = harness.state.default_tab.options.checkpoints.clone();
        let params = &mut harness.state.multi_tab.params;
        ensure_checkpoint(&mut params.base.checkpoint, &options);
        if params.global_prompt.is_empty() {
            params.global_prompt = TEST_PROMPT.to_owned();
        }
        for character in params.characters.iter_mut().filter(|c| c.enabled) {
            if character.prompt.is_empty() {
                character.prompt = TEST_PROMPT.to_owned();
            }
        }
    }
    let before = harness.state.results.len();
    harness.state.start_multi_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| !state.progress.running);
    assert!(
        ok,
        "多人真实提交超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "多人真实提交失败：{:?}",
        harness.toast_messages()
    );
    assert_result_images(&harness, &harness.state.results[0], "多人");
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_highres() {
    let mut harness = Harness::new();
    let options = harness.state.default_tab.options.checkpoints.clone();
    ensure_checkpoint(
        &mut harness.state.highres_tab.params.base.checkpoint,
        &options,
    );
    if harness
        .state
        .highres_tab
        .params
        .base
        .positive_prompt
        .is_empty()
    {
        harness.state.highres_tab.params.base.positive_prompt = TEST_PROMPT.to_owned();
    }
    let before = harness.state.results.len();
    harness.state.start_highres_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(900), |state| !state.progress.running);
    assert!(
        ok,
        "高修真实提交超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "高修真实提交失败：{:?}",
        harness.toast_messages()
    );
    assert_result_images(&harness, &harness.state.results[0], "高修");
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_wd14() {
    let mut harness = Harness::new();
    let source = [
        "F:/AIimg/ComfyUI-aki-v3.2/ComfyUI/output/Anima/2026-12-28/ComfyUI_00002_.png",
        "F:/AIimg/ComfyUI-aki-v3.2/ComfyUI/input/00206-108149098.png",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|path| path.is_file())
    .expect("找不到可用于 WD1.4 测试的图片");
    let scratch = project_root().join(".scratch");
    std::fs::create_dir_all(&scratch).expect("创建 .scratch");
    let upload_path = scratch.join("xyz-wd14-test.png");
    std::fs::copy(&source, &upload_path).expect("复制测试图");
    let name = crate::screens::tagging::upload_image_file(&harness.api, &upload_path)
        .expect("上传测试图到 ComfyUI input");
    eprintln!("[WD1.4] uploaded {name} from {}", source.display());
    harness.state.tagging_tab.wd_file = None;
    harness.state.tagging_tab.wd14.image_name = name;
    harness.state.start_wd14(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(300), |state| {
        state.tagging_tab.job.is_none() && !state.progress.running
    });
    assert!(
        ok,
        "WD1.4 打标超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let tags = harness.state.tagging_tab.wd_tags.clone();
    assert!(!tags.trim().is_empty(), "WD1.4 没有返回标签");
    assert!(
        harness
            .toast_titles()
            .iter()
            .any(|title| title == "WD1.4 识别完成"),
        "未出现 WD1.4 完成通知：{:?}",
        harness.toast_titles()
    );
    eprintln!("[WD1.4] tags = {}", tags.replace('\n', ", "));
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_lora_pull_all() {
    let mut harness = Harness::new();
    harness.state.lora_pull_all_examples(&harness.ctx);
    let started = harness.pump(Duration::from_secs(120), |state| {
        state.lora_tab.example_status.is_some()
    });
    assert!(
        started,
        "LoRA 一键拉取未返回状态：toasts={:?}",
        harness.toast_titles()
    );
    let status = harness.state.lora_tab.example_status.clone().unwrap();
    eprintln!(
        "[LoRA 一键拉取] started: status={} total={} completed={}",
        status.status, status.total, status.completed
    );
    assert!(status.total > 0, "LoRA 列表为空");
    let done = harness.pump(Duration::from_secs(900), |state| {
        state
            .lora_tab
            .example_status
            .as_ref()
            .is_some_and(|status| !status.is_downloading)
    });
    assert!(done, "LoRA 一键拉取超时");
    let status = harness.state.lora_tab.example_status.clone().unwrap();
    eprintln!(
        "[LoRA 一键拉取] finished: status={} completed={} total={} last_error={}",
        status.status, status.completed, status.total, status.last_error
    );
    assert_eq!(
        status.status, "completed",
        "一键拉取状态异常：{}",
        status.last_error
    );
    assert_eq!(status.completed, status.total);
    assert!(
        harness
            .toast_titles()
            .iter()
            .any(|title| title == "示例图拉取完成"),
        "未出现示例图拉取完成通知：{:?}",
        harness.toast_titles()
    );
    let pending = harness
        .api
        .post_json(
            "/xyz/example-images/check",
            &json!({ "model_types": ["loras"] }),
        )
        .expect("check 示例图");
    eprintln!("[LoRA 一键拉取] check = {pending}");
    assert_eq!(
        pending.get("pending_count").and_then(|v| v.as_u64()),
        Some(0),
        "仍有待拉取示例图：{pending}"
    );
    let _ = harness.base;
}

fn test_image_source() -> PathBuf {
    [
        "F:/AIimg/ComfyUI-aki-v3.2/ComfyUI/output/Anima/2026-12-28/ComfyUI_00002_.png",
        "F:/AIimg/ComfyUI-aki-v3.2/ComfyUI/input/00206-108149098.png",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|path| path.is_file())
    .expect("找不到可用于测试的图片")
}

fn prepare_default(harness: &mut Harness) {
    let options = harness.state.default_tab.options.checkpoints.clone();
    let params = &mut harness.state.default_tab.params;
    ensure_checkpoint(&mut params.checkpoint, &options);
    if params.positive_prompt.trim().is_empty() {
        params.positive_prompt = TEST_PROMPT.to_owned();
    }
    params.draw_text = None;
    params.img2img = None;
    params.batch_size = 1;
    params.width = 832;
    params.height = 1216;
    params.steps = 8;
}

fn run_default(
    harness: &mut Harness,
    label: &str,
    timeout_secs: u64,
) -> crate::generation::JobResult {
    let before = harness.state.results.len();
    harness.state.start_default_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(timeout_secs), |state| {
        !state.progress.running
    });
    assert!(
        ok,
        "{label} 超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "{label} 失败：{:?}",
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    assert_result_images(harness, &result, label);
    result
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_draw_text() {
    let mut harness = Harness::new();
    prepare_default(&mut harness);
    let dt = xyz_core::workflow::DrawTextParams {
        enabled: true,
        text: "测试文本".to_owned(),
        size: 96.0,
        horizontal_align: "center".to_owned(),
        vertical_align: "center".to_owned(),
        stroke_width: 4.0,
        stroke_color: "#000000".to_owned(),
        ..Default::default()
    };
    assert!(dt.font.is_empty(), "默认字体应为空，由提交前归一化补齐");
    harness.state.default_tab.params.draw_text = Some(dt);
    let result = run_default(&mut harness, "文字水印", 300);
    eprintln!(
        "[文字水印] {} -> {}",
        result.title(),
        result.images[0].filename
    );
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_auto_watermark() {
    let mut harness = Harness::new();
    prepare_default(&mut harness);
    harness.state.watermark_auto = true;
    harness.state.watermark_params = xyz_core::watermark::WatermarkParams {
        text: "测试水印".to_owned(),
        font_size: 72.0,
        color: "#FF0000".to_owned(),
        opacity: 100.0,
        position: "bottom-right".to_owned(),
        margin: 24.0,
        rotation: 0.0,
    };
    let ok = harness.pump(Duration::from_secs(30), |state| state.watermark_baked);
    assert!(ok, "自动水印烘焙超时：{:?}", harness.toast_messages());
    let config = harness
        .state
        .default_tab
        .params
        .draw_text
        .as_ref()
        .and_then(|d| d.watermark.clone())
        .expect("默认参数缺少水印配置");
    assert!(config.enabled);
    assert_eq!(config.image_name, "xyz_watermark.png");
    assert_eq!(config.mask_name, "xyz_watermark_mask.png");
    assert_eq!(config.text, "测试水印");
    for (label, dt) in [
        (
            "多人",
            harness.state.multi_tab.params.base.draw_text.as_ref(),
        ),
        (
            "高修",
            harness.state.highres_tab.params.base.draw_text.as_ref(),
        ),
    ] {
        let wm = dt.and_then(|d| d.watermark.as_ref());
        assert!(wm.is_some_and(|w| w.enabled), "{label} 参数缺少水印配置");
    }
    let prompt = xyz_core::workflow::build_default_prompt(
        &harness.state.default_tab.params,
        &harness.state.wildcards,
    );
    assert!(
        prompt.contains_key("wm_load") && prompt.contains_key("wm_mix"),
        "工作流缺少水印节点"
    );
    let color = harness
        .api
        .get_bytes("/comfy/api/view?filename=xyz_watermark.png&type=input")
        .expect("读取水印彩图");
    let mask = harness
        .api
        .get_bytes("/comfy/api/view?filename=xyz_watermark_mask.png&type=input")
        .expect("读取水印 mask");
    assert_ne!(color, mask, "彩图与 mask 不应相同");
    let result = run_default(&mut harness, "自动水印", 300);
    eprintln!(
        "[自动水印] {} -> {}",
        result.title(),
        result.images[0].filename
    );
    // 关闭自动水印：配置写回 disabled，工作流不再插入水印节点
    harness.state.watermark_auto = false;
    let ok = harness.pump(Duration::from_secs(5), |state| {
        state
            .default_tab
            .params
            .draw_text
            .as_ref()
            .and_then(|d| d.watermark.as_ref())
            .is_some_and(|w| !w.enabled)
    });
    assert!(ok, "关闭自动水印后未写回 disabled 配置");
    let prompt = xyz_core::workflow::build_default_prompt(
        &harness.state.default_tab.params,
        &harness.state.wildcards,
    );
    assert!(!prompt.contains_key("wm_load"), "关闭后工作流仍含水印节点");
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_handwriting() {
    let mut harness = Harness::new();
    prepare_default(&mut harness);
    let strokes_a = vec![HwStroke {
        points: vec![(0.2, 0.2), (0.8, 0.8)],
        brush: 0.03,
        color: [255, 255, 255, 255],
        erase: false,
    }];
    let (image_a, mask_a) =
        crate::screens::text::upload_handwriting(&harness.api, 512, 512, &strokes_a, None)
            .expect("上传手写层 A");
    assert_eq!(image_a, "xyz_handwriting.png");
    assert_eq!(mask_a, "xyz_handwriting_mask.png");
    let bytes_a = harness
        .api
        .get_bytes("/comfy/api/view?filename=xyz_handwriting.png&type=input")
        .expect("读取手写层 A");
    let strokes_b = vec![HwStroke {
        points: vec![(0.2, 0.8), (0.8, 0.2)],
        brush: 0.05,
        color: [255, 64, 64, 255],
        erase: false,
    }];
    let (image_b, mask_b) =
        crate::screens::text::upload_handwriting(&harness.api, 512, 512, &strokes_b, None)
            .expect("上传手写层 B");
    assert_eq!(image_b, "xyz_handwriting.png");
    assert_eq!(mask_b, "xyz_handwriting_mask.png");
    let bytes_b = harness
        .api
        .get_bytes("/comfy/api/view?filename=xyz_handwriting.png&type=input")
        .expect("读取手写层 B");
    assert_ne!(bytes_a, bytes_b, "第二次上传没有覆盖第一次的手写层");
    // 重画场景：以上一次手写层为底 + 新笔迹合成，结果应与纯新笔迹不同
    let base = xyz_media::decode_image(&bytes_a).expect("解码手写层 A");
    let (color_with_base, _) =
        crate::screens::text::render_handwriting_pngs(512, 512, &strokes_b, Some(&base))
            .expect("合成手写层");
    let (color_plain, _) =
        crate::screens::text::render_handwriting_pngs(512, 512, &strokes_b, None)
            .expect("导出手写层");
    assert_ne!(color_with_base, color_plain, "底层手写层未参与合成");
    // 真实提交：手写层叠加
    let dt = xyz_core::workflow::DrawTextParams {
        handwriting: Some(xyz_core::workflow::HandwritingParams {
            enabled: true,
            image_name: image_b,
            mask_name: mask_b,
            drawn_width: Some(512.0),
            drawn_height: Some(512.0),
        }),
        ..Default::default()
    };
    harness.state.default_tab.params.draw_text = Some(dt);
    let prompt = xyz_core::workflow::build_default_prompt(
        &harness.state.default_tab.params,
        &harness.state.wildcards,
    );
    assert!(
        prompt
            .values()
            .any(|node| node.class_type == "ImageCompositeMasked"),
        "手写层工作流缺少 ImageCompositeMasked 节点"
    );
    let result = run_default(&mut harness, "手写水印", 300);
    eprintln!(
        "[手写水印] {} -> {}",
        result.title(),
        result.images[0].filename
    );
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_img2img() {
    let mut harness = Harness::new();
    prepare_default(&mut harness);
    let source = test_image_source();
    let scratch = project_root().join(".scratch");
    std::fs::create_dir_all(&scratch).expect("创建 .scratch");
    let upload_path = scratch.join("xyz-i2i-test.png");
    std::fs::copy(&source, &upload_path).expect("复制参考图");
    let name = crate::screens::tagging::upload_image_file(&harness.api, &upload_path)
        .expect("上传参考图到 ComfyUI input");
    eprintln!("[图生图] uploaded {name} from {}", source.display());
    let mut params = harness.state.default_tab.params.clone();
    params.img2img = Some(xyz_core::workflow::Img2ImgParams {
        enabled: true,
        image_name: name.clone(),
        fit: "stretch".to_owned(),
        upscale_method: "lanczos".to_owned(),
        ..Default::default()
    });
    params.denoise = 0.6;
    let prompt = xyz_core::workflow::build_default_prompt(&params, &harness.state.wildcards);
    assert!(
        prompt.contains_key("i2i_load"),
        "开启图生图后缺少 i2i_load 节点"
    );
    assert!(
        prompt.contains_key("i2i_encode"),
        "开启图生图后缺少 i2i_encode 节点"
    );
    assert!(!prompt.contains_key("5"), "开启图生图后不应保留空 Latent");
    let mut off = params.clone();
    off.img2img.as_mut().expect("img2img").enabled = false;
    let prompt_off = xyz_core::workflow::build_default_prompt(&off, &harness.state.wildcards);
    assert!(
        !prompt_off.contains_key("i2i_load"),
        "关闭图生图后仍写入 i2i 节点"
    );
    assert!(prompt_off.contains_key("5"), "关闭图生图后应回到空 Latent");
    harness.state.default_tab.params = params;
    let result = run_default(&mut harness, "图生图", 300);
    eprintln!(
        "[图生图] {} -> {}",
        result.title(),
        result.images[0].filename
    );
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_cl_single() {
    let mut harness = Harness::new();
    let source = test_image_source();
    let scratch = project_root().join(".scratch");
    std::fs::create_dir_all(&scratch).expect("创建 .scratch");
    let upload_path = scratch.join("xyz-cl-test.png");
    std::fs::copy(&source, &upload_path).expect("复制测试图");
    let name = crate::screens::tagging::upload_image_file(&harness.api, &upload_path)
        .expect("上传测试图到 ComfyUI input");
    eprintln!("[CL 单图] uploaded {name}");
    harness.state.tagging_tab.cl_file = None;
    harness.state.tagging_tab.cl_single.image_name = name;
    harness.state.start_cl_single(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(300), |state| {
        state.tagging_tab.job.is_none() && !state.progress.running
    });
    assert!(
        ok,
        "CL 单图打标超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let tags = harness.state.tagging_tab.wd_tags.clone();
    assert!(
        !tags.trim().is_empty(),
        "CL 单图没有返回标签：{:?}",
        harness.toast_messages()
    );
    assert!(
        harness
            .toast_titles()
            .iter()
            .any(|title| title == "CL 单图识别完成"),
        "未出现 CL 单图完成通知：{:?}",
        harness.toast_titles()
    );
    eprintln!("[CL 单图] tags = {}", tags.replace('\n', ", "));
}

fn prepare_batch_folder(folder: &str) -> Vec<String> {
    let comfy_input = std::env::var("COMFYUI_INPUT_DIR")
        .ok()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("F:/AIimg/ComfyUI-aki-v3.2/ComfyUI/input"));
    let dir = comfy_input.join(folder);
    std::fs::create_dir_all(&dir).expect("创建批量测试目录");
    let source = test_image_source();
    let image = image::open(&source)
        .expect("读取测试图")
        .thumbnail(256, 256);
    let mut stems = Vec::new();
    for index in 0..2 {
        let stem = format!("batch_{index}");
        image
            .save(dir.join(format!("{stem}.png")))
            .expect("写入批量测试图");
        stems.push(stem);
    }
    stems
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_batch_cl() {
    let mut harness = Harness::new();
    let stems = prepare_batch_folder("xyz-tag-batch");
    harness.state.tagging_tab.cl_batch.image_folder = "xyz-tag-batch".to_owned();
    harness.state.tagging_tab.cl_batch.output_folder = "xyz-tag-batch-cl".to_owned();
    harness.state.tagging_tab.cl_batch.run_count = 2;
    harness.state.tagging_tab.cl_batch.prepend_text = "cs".to_owned();
    harness
        .state
        .start_batch_tagger(&harness.ctx, TaggingJobKind::BatchCl);
    let ok = harness.pump(Duration::from_secs(300), |state| {
        state.tagging_tab.job.is_none() && !state.progress.running
    });
    assert!(
        ok,
        "CL 批量打标超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness
            .toast_titles()
            .iter()
            .any(|title| title == "批量打标完成"),
        "未出现批量打标完成通知：{:?}",
        harness.toast_messages()
    );
    for stem in &stems {
        let text_path =
            format!("/comfy/api/view?filename={stem}.txt&type=output&subfolder=xyz-tag-batch-cl");
        let bytes = harness
            .api
            .get_bytes(&text_path)
            .unwrap_or_else(|err| panic!("CL 批量输出文本不可读 {text_path}: {err}"));
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(text.contains("cs"), "CL 批量输出缺少前置词：{text}");
        let img_path =
            format!("/comfy/api/view?filename={stem}.png&type=output&subfolder=xyz-tag-batch-cl");
        let (width, height) = harness
            .verify_image(&img_path)
            .unwrap_or_else(|err| panic!("CL 批量输出图不可读 {img_path}: {err}"));
        eprintln!(
            "[CL 批量] {stem}: {width}x{height} text={}",
            text.trim().replace('\n', ", ")
        );
    }
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_batch_wd() {
    let mut harness = Harness::new();
    let stems = prepare_batch_folder("xyz-tag-batch");
    harness.state.tagging_tab.wd_batch.image_folder = "xyz-tag-batch".to_owned();
    harness.state.tagging_tab.wd_batch.output_folder = "xyz-tag-batch-wd".to_owned();
    harness.state.tagging_tab.wd_batch.run_count = 2;
    harness.state.tagging_tab.wd_batch.prepend_text = "cs".to_owned();
    harness
        .state
        .start_batch_tagger(&harness.ctx, TaggingJobKind::BatchWd);
    let ok = harness.pump(Duration::from_secs(300), |state| {
        state.tagging_tab.job.is_none() && !state.progress.running
    });
    assert!(
        ok,
        "WD 批量打标超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness
            .toast_titles()
            .iter()
            .any(|title| title == "批量打标完成"),
        "未出现批量打标完成通知：{:?}",
        harness.toast_messages()
    );
    for stem in &stems {
        let text_path =
            format!("/comfy/api/view?filename={stem}.txt&type=output&subfolder=xyz-tag-batch-wd");
        let bytes = harness
            .api
            .get_bytes(&text_path)
            .unwrap_or_else(|err| panic!("WD 批量输出文本不可读 {text_path}: {err}"));
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(text.contains("cs"), "WD 批量输出缺少前置词：{text}");
        let img_path =
            format!("/comfy/api/view?filename={stem}.png&type=output&subfolder=xyz-tag-batch-wd");
        let (width, height) = harness
            .verify_image(&img_path)
            .unwrap_or_else(|err| panic!("WD 批量输出图不可读 {img_path}: {err}"));
        eprintln!(
            "[WD 批量] {stem}: {width}x{height} text={}",
            text.trim().replace('\n', ", ")
        );
    }
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_mobile_sync() {
    let mut harness = Harness::new();
    let source = test_image_source();
    let bytes = std::fs::read(&source).expect("读取测试图");
    let part = reqwest::blocking::multipart::Part::bytes(bytes)
        .file_name("xyz-mobile-test.png")
        .mime_str("image/png")
        .expect("mime");
    let params = json!({
        "model": "wd-v1-4-moat-tagger-v2",
        "threshold": 0.35,
        "character_threshold": 0.85,
        "replace_underscore": true,
        "trailing_comma": true,
        "exclude_tags": "",
        "device": "GPU",
    })
    .to_string();
    let form = reqwest::blocking::multipart::Form::new()
        .part("image", part)
        .text("params", params);
    let value = harness
        .api
        .post_multipart("/api/mobile/tasks", form)
        .expect("提交手机同步任务");
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .expect("缺少任务 id")
        .to_owned();
    eprintln!("[手机同步] task id = {id}");
    let mut tags = String::new();
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut done = false;
    while Instant::now() < deadline {
        harness.state.refresh_mobile_tasks(&harness.ctx);
        let _ = harness.pump(Duration::from_secs(10), |state| {
            !state.tagging_tab.mobile_loading
        });
        if let Some(task) = harness
            .state
            .tagging_tab
            .mobile_tasks
            .iter()
            .find(|task| task.id == id)
        {
            if task.status == "done" || task.status == "error" {
                eprintln!(
                    "[手机同步] status={} tags={}",
                    task.status,
                    task.tags.replace('\n', ", ")
                );
                assert_eq!(task.status, "done", "手机同步任务失败：{:?}", task.error);
                assert!(!task.tags.trim().is_empty(), "手机同步没有返回标签");
                tags = task.tags.clone();
                done = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(done, "手机同步任务超时");
    harness.state.default_tab.params.positive_prompt.clear();
    harness
        .state
        .apply_mobile_tags(&harness.ctx, &tags, "default");
    assert!(
        !harness.state.default_tab.params.positive_prompt.is_empty(),
        "应用手机标签后正向提示词为空"
    );
    harness.state.remove_mobile_task(&harness.ctx, &id);
    let removed = harness.pump(Duration::from_secs(10), |state| {
        !state
            .tagging_tab
            .mobile_tasks
            .iter()
            .any(|task| task.id == id)
    });
    assert!(removed, "删除手机任务失败");
    harness.state.fetch_mobile_info(&harness.ctx);
    let info_loaded = harness.pump(Duration::from_secs(10), |state| {
        !state.tagging_tab.mobile_info_loading
    });
    assert!(info_loaded, "获取手机连接信息超时");
    let info = harness
        .state
        .tagging_tab
        .mobile_info
        .clone()
        .expect("未获取到手机连接信息");
    assert!(
        info.mobile_url.contains("/mobile"),
        "手机地址异常：{}",
        info.mobile_url
    );
    eprintln!("[手机同步] mobileUrl = {}", info.mobile_url);
}

#[test]
#[ignore = "真实提交：需要本地服务（不依赖 ComfyUI 生成）"]
fn real_submit_notes_crud() {
    let mut harness = Harness::new();
    harness.state.active_tab = TabId::Notes;
    harness.state.open_notes(&harness.ctx);
    let loaded = harness.pump(Duration::from_secs(20), |state| {
        state.notes.loaded && !state.notes.loading
    });
    assert!(loaded, "记事本加载超时");
    let before = harness.state.notes.notes.len();
    let now = harness.now();
    let id = harness.state.notes.add_note(now);
    {
        let note = harness.state.notes.active_mut().expect("新建笔记未激活");
        note.title = "静默测试笔记".to_owned();
        note.content = "masterpiece, best quality".to_owned();
        note.tags = vec!["测试".to_owned()];
    }
    harness.state.notes.touch(now);
    harness.state.save_notes(&harness.ctx, false);
    let saved = harness.pump(Duration::from_secs(20), |state| {
        !state.notes.saving && !state.notes.dirty
    });
    assert!(
        saved,
        "笔记保存超时：dirty={} saving={}",
        harness.state.notes.dirty, harness.state.notes.saving
    );
    let remote = harness.api.get_json("/api/notes").expect("读取笔记");
    let (notes, _) = crate::screens::notes::parse_notes_response(&remote).expect("解析笔记");
    assert!(
        notes
            .iter()
            .any(|note| note.id == id && note.title == "静默测试笔记"),
        "保存后远端没有新笔记"
    );
    harness.state.notes.loaded = false;
    harness.state.open_notes(&harness.ctx);
    let reloaded = harness.pump(Duration::from_secs(20), |state| {
        state.notes.loaded && !state.notes.loading
    });
    assert!(reloaded, "记事本重新加载超时");
    assert!(
        harness.state.notes.notes.iter().any(|note| {
            note.id == id
                && note.content == "masterpiece, best quality"
                && note.tags == vec!["测试".to_owned()]
        }),
        "重新加载后笔记内容不一致"
    );
    harness.state.notes.delete_note(&id, harness.now());
    harness.state.save_notes(&harness.ctx, false);
    let deleted = harness.pump(Duration::from_secs(20), |state| {
        !state.notes.saving && !state.notes.dirty
    });
    assert!(deleted, "删除笔记保存超时");
    let remote = harness.api.get_json("/api/notes").expect("读取笔记");
    let (notes, _) = crate::screens::notes::parse_notes_response(&remote).expect("解析笔记");
    assert!(
        !notes.iter().any(|note| note.id == id),
        "删除后远端仍有笔记"
    );
    assert_eq!(notes.len(), before, "笔记数量未恢复");
    eprintln!("[记事本] CRUD ok，远端共 {} 条", notes.len());
}

#[test]
#[ignore = "真实提交：需要本地服务（不依赖 ComfyUI 生成）"]
fn real_submit_wallpaper_local() {
    let mut harness = Harness::new();
    let scratch = project_root().join(".scratch");
    std::fs::create_dir_all(&scratch).expect("创建 .scratch");
    let path = scratch.join("xyz-wallpaper-test.png");
    // 1.2k×1.2k 随机噪点 PNG（约 5MB，必须 > axum 默认 2MB body 限制）：回归「request or response body error」
    let mut seed: u32 = 0x1234_5678;
    let mut img = image::RgbaImage::new(1200, 1200);
    for pixel in img.pixels_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *pixel = image::Rgba([
            (seed >> 24) as u8,
            (seed >> 16) as u8,
            (seed >> 8) as u8,
            255,
        ]);
    }
    img.save(&path).expect("写入测试壁纸");
    let size = std::fs::metadata(&path).expect("壁纸元数据").len();
    assert!(
        size > 2 * 1024 * 1024 && size <= 20 * 1024 * 1024,
        "测试壁纸大小需在 2MB~20MB：{size}"
    );
    let reference = crate::theme_panel::upload_wallpaper(&harness.api, &path).expect("上传壁纸");
    eprintln!("[本地壁纸] ref = {reference} size = {size}");
    let before = xyz_ui::theme::get_active_theme(&harness.state.theme_library).clone();
    if !xyz_ui::theme::is_theme_editable(&before) {
        harness.state.theme_panel_ensure_editable(&harness.ctx);
        let after = xyz_ui::theme::get_active_theme(&harness.state.theme_library).clone();
        assert_ne!(after.id, before.id, "内置主题未自动复制为可编辑主题");
        assert!(xyz_ui::theme::is_theme_editable(&after));
    }
    harness
        .state
        .theme_panel_patch_active(&harness.ctx, |theme| {
            theme.wallpaper.kind = xyz_ui::theme::WallpaperKind::File;
            theme.wallpaper.reference = Some(reference.clone());
            theme.wallpaper.url = None;
        });
    let loaded = harness.pump(Duration::from_secs(20), |state| state.wallpaper.is_some());
    assert!(
        loaded,
        "本地壁纸未加载：url={} toasts={:?}",
        harness.state.wallpaper_url,
        harness.toast_messages()
    );
    assert!(
        harness.state.wallpaper_url.contains(&reference),
        "壁纸 URL 异常：{}",
        harness.state.wallpaper_url
    );
    harness
        .state
        .theme_panel_patch_active(&harness.ctx, |theme| {
            theme.wallpaper.kind = xyz_ui::theme::WallpaperKind::None;
            theme.wallpaper.reference = None;
            theme.wallpaper.url = None;
        });
    let cleared = harness.pump(Duration::from_secs(20), |state| state.wallpaper.is_none());
    assert!(cleared, "移除壁纸后仍保留纹理");
    eprintln!("[本地壁纸] 上传 / 应用 / 移除 ok");
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_moss() {
    let mut harness = Harness::new();
    {
        let show_text = harness.state.default_tab.options.show_text_available;
        let params = &mut harness.state.moss_tab.params;
        params.normalize();
        let blocks = params
            .base
            .prompt_blocks
            .as_mut()
            .expect("Moss 默认启用分块");
        blocks.enabled = true;
        blocks.prompt = TEST_PROMPT.to_owned();
        blocks.quality = "masterpiece, best quality".to_owned();
        params.base.positive_prompt = blocks.compose();
        params.base.batch_size = 1;
        params.base.width = 1024;
        params.base.height = 1360;
        if let Some(tipo) = params.base.tipo.as_mut() {
            tipo.enabled = true;
        }
        eprintln!(
            "[Moss 生图] unet={} clip={} vae={} blocks={} tipo={} skip={} show_text={show_text}",
            params.model_stack.unet_name,
            params.model_stack.clip_name,
            params.model_stack.vae_name,
            params.base.blocks_enabled(),
            params.base.tipo_enabled(),
            params.skip_layer.is_active()
        );
    }
    let before = harness.state.results.len();
    harness.state.start_moss_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(1200), |state| !state.progress.running);
    assert!(
        ok,
        "Moss 生图超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "Moss 生图失败：{:?}",
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    assert_result_images(&harness, &result, "Moss 生图");
    eprintln!("[Moss 生图] {} texts={:?}", result.title(), result.texts);
}

fn prepare_moss_editorial(harness: &mut Harness) {
    harness.state.active_tab = TabId::Moss;
    let loaded = harness.pump(Duration::from_secs(40), |state| {
        state.moss_tab.editorial.manifest.is_some() && !state.moss_tab.editorial.manifest_loading
    });
    assert!(
        loaded,
        "MOSS manifest 未加载：{:?}",
        harness.toast_messages()
    );
    let char_ok = harness.pump(Duration::from_secs(20), |state| {
        state.moss_tab.editorial.char_detail_id == state.moss_tab.params.editorial.character
            && !state.moss_tab.editorial.char_loading
    });
    assert!(
        char_ok,
        "MOSS 角色校验未完成：err={:?} toasts={:?}",
        harness.state.moss_tab.editorial.char_error,
        harness.toast_messages()
    );
    harness.state.load_moss_poses_page(&harness.ctx, 0);
    let poses_ok = harness.pump(Duration::from_secs(30), |state| {
        !state.moss_tab.editorial.poses.items.is_empty() && !state.moss_tab.editorial.poses.loading
    });
    assert!(
        poses_ok,
        "MOSS 姿势列表未加载：err={:?} toasts={:?}",
        harness.state.moss_tab.editorial.poses.error,
        harness.toast_messages()
    );
}

fn run_moss_editorial_case(harness: &mut Harness, label: &str) -> crate::generation::JobResult {
    let before = harness.state.results.len();
    harness.state.start_moss_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(1200), |state| !state.progress.running);
    assert!(
        ok,
        "{label} 超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "{label} 失败：{:?}",
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    assert_result_images(harness, &result, label);
    result
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_moss_editorial() {
    use xyz_core::moss_editorial::MossEditorialParams;
    use xyz_core::resolution::{ResolutionParams, RATIO_STANDARD_V};

    let mut harness = Harness::new();
    prepare_moss_editorial(&mut harness);
    {
        let params = &mut harness.state.moss_tab.params;
        params.base.seed = 20261230.0;
        params.base.randomize_seed = false;
        params.base.resolution = Some(ResolutionParams::new(RATIO_STANDARD_V, 0.25, 16));
        params.base.sync_resolution_size();
        params.base.steps = 6;
        params.base.cfg = 1.0;
        params.base.batch_size = 1;
        params.base.loras.clear();
        params.base.draw_text = None;
        params.editorial = MossEditorialParams {
            enabled: true,
            character: "miku".to_owned(),
            motif: "moss_cyborg_neon_eye".to_owned(),
            costume: "自动（跟随母题）".to_owned(),
            output_mode: "MOSS画框JSON".to_owned(),
            art_style: "跟随母题（默认）".to_owned(),
            ..Default::default()
        };
        params.normalize();
    }
    let show_text = harness.state.default_tab.options.show_text_available;
    eprintln!(
        "[MOSS 场景换装] editorial_available={} image_control={} show_text={} manifest={:?} poses={}",
        harness.state.default_tab.options.moss_editorial_available,
        harness.state.default_tab.options.moss_image_control_available,
        show_text,
        harness
            .state
            .moss_tab
            .editorial
            .manifest
            .as_ref()
            .map(|m| (m.motifs.len(), m.costume_templates.len())),
        harness.state.moss_tab.editorial.poses.items.len()
    );
    assert!(
        harness.state.default_tab.options.moss_editorial_available,
        "本机缺少 MOSSEditorialBuilder 节点"
    );
    assert!(
        harness
            .state
            .default_tab
            .options
            .moss_image_control_available,
        "本机缺少 MOSSImageControl 节点"
    );

    // 1) 无姿势：仅 MOSSEditorialBuilder（跳过 TIPO/分块）
    let prompt = xyz_core::workflow::build_moss_prompt(
        &harness.state.moss_tab.params,
        &harness.state.wildcards,
        show_text,
    );
    assert_eq!(prompt["editorial"].class_type, "MOSSEditorialBuilder");
    assert!(!prompt.contains_key("tipo"));
    assert!(!prompt.contains_key("pose_control"));
    let result = run_moss_editorial_case(&mut harness, "MOSS 场景换装·无姿势");
    eprintln!(
        "[MOSS 场景换装·无姿势] {} texts={:?}",
        result.title(),
        result.texts
    );

    // 2) 仅转画框：选择姿势但不插入 MOSSImageControl，也不需要深度 LoRA
    let pose = harness.state.moss_tab.editorial.poses.items[0].clone();
    {
        let params = &mut harness.state.moss_tab.params;
        params.editorial.pose_id = pose.id.clone();
        params.editorial.pose_mode = "仅转画框".to_owned();
        params.base.loras.clear();
        harness.state.moss_tab.editorial.pose_detail = Some(pose.clone());
    }
    let prompt = xyz_core::workflow::build_moss_prompt(
        &harness.state.moss_tab.params,
        &harness.state.wildcards,
        show_text,
    );
    assert!(!prompt.contains_key("pose_control"));
    assert_eq!(prompt["editorial"].inputs["姿势参考"], pose.id);
    assert_eq!(prompt["editorial"].inputs["姿势模式"], "仅转画框");
    let result = run_moss_editorial_case(&mut harness, "MOSS 场景换装·仅转画框");
    eprintln!(
        "[MOSS 场景换装·仅转画框] {} texts={:?}",
        result.title(),
        result.texts
    );

    // 3) 精准深度：自动查找并添加深度 LoRA，插入 MOSSImageControl
    {
        let params = &mut harness.state.moss_tab.params;
        params.editorial.pose_mode = "精准深度".to_owned();
        params.editorial.pose_align_box = true;
        params.editorial.pose_strength = 0.85;
        params.editorial.pose_end_percent = 0.65;
        harness.state.moss_tab.editorial.depth_lora_attempted = false;
        harness.state.moss_tab.editorial.depth_lora_error = None;
    }
    harness.state.ensure_moss_depth_lora(&harness.ctx, true);
    let lora_ok = harness.pump(Duration::from_secs(30), |state| {
        !state.moss_tab.editorial.depth_lora_lookup
            && (xyz_core::moss_editorial::MossEditorialParams::has_depth_lora(
                &state.moss_tab.params.base.loras,
            ) || state.moss_tab.editorial.depth_lora_error.is_some())
    });
    assert!(lora_ok, "深度控制 LoRA 查找超时");
    assert!(
        xyz_core::moss_editorial::MossEditorialParams::has_depth_lora(
            &harness.state.moss_tab.params.base.loras
        ),
        "未自动添加深度控制 LoRA：{:?}",
        harness.state.moss_tab.editorial.depth_lora_error
    );
    let depth_lora = harness
        .state
        .moss_tab
        .params
        .base
        .loras
        .iter()
        .find(|l| l.name.contains("moss_image_color_depth_control"))
        .cloned()
        .expect("缺少深度控制 LoRA");
    assert!((depth_lora.strength - 1.0).abs() < 1e-6);
    eprintln!("[MOSS 场景换装] depth lora = {}", depth_lora.name);
    let prompt = xyz_core::workflow::build_moss_prompt(
        &harness.state.moss_tab.params,
        &harness.state.wildcards,
        show_text,
    );
    assert_eq!(prompt["pose_control"].class_type, "MOSSImageControl");
    assert_eq!(
        prompt["pose_control"].inputs["depth_map"],
        json!(["editorial", 3])
    );
    assert_eq!(
        prompt["pose_control"].inputs["strength"],
        json!(["editorial", 4])
    );
    assert_eq!(prompt["9"].inputs["positive"], json!(["pose_control", 0]));
    let result = run_moss_editorial_case(&mut harness, "MOSS 场景换装·精准深度");
    eprintln!(
        "[MOSS 场景换装·精准深度] {} texts={:?}",
        result.title(),
        result.texts
    );

    // 4) 文字特效 + 水印：Moss 工作流 VAEDecode → DrawTextAdvanced → 水印层 → SaveImage
    {
        let params = &mut harness.state.moss_tab.params;
        params.editorial.pose_id.clear();
        params.editorial.pose_mode = "精准深度".to_owned();
        params.base.loras.clear();
        params.base.draw_text = None;
        harness.state.moss_tab.editorial.pose_detail = None;
    }
    harness.state.default_tab.params.draw_text = Some(xyz_core::workflow::DrawTextParams {
        enabled: true,
        text: "MOSS TEST".to_owned(),
        size: 48.0,
        horizontal_align: "center".to_owned(),
        vertical_align: "center".to_owned(),
        ..Default::default()
    });
    harness.state.watermark_auto = true;
    harness.state.watermark_params = xyz_core::watermark::WatermarkParams {
        text: "MOSS 水印".to_owned(),
        font_size: 48.0,
        color: "#FF0000".to_owned(),
        opacity: 100.0,
        position: "bottom-right".to_owned(),
        margin: 16.0,
        rotation: 0.0,
    };
    let baked = harness.pump(Duration::from_secs(30), |state| state.watermark_baked);
    assert!(baked, "自动水印烘焙超时：{:?}", harness.toast_messages());
    let draw_text = harness
        .state
        .default_tab
        .params
        .draw_text
        .clone()
        .expect("默认参数缺少文字特效配置");
    assert!(
        draw_text
            .watermark
            .as_ref()
            .is_some_and(|wm| wm.enabled && wm.image_name == "xyz_watermark.png"),
        "自动水印配置未写入默认 draw_text"
    );
    let mut preview_params = harness.state.moss_tab.params.clone();
    preview_params.base.draw_text = Some(draw_text);
    let prompt =
        xyz_core::workflow::build_moss_prompt(&preview_params, &harness.state.wildcards, show_text);
    assert_eq!(prompt["28"].class_type, "DrawTextAdvanced");
    assert_eq!(prompt["28"].inputs["img_composite"], json!(["10", 0]));
    assert!(prompt.contains_key("wm_mix"), "Moss 工作流缺少水印层");
    assert_eq!(prompt["999_save"].inputs["images"], json!(["wm_mix", 0]));
    let result = run_moss_editorial_case(&mut harness, "MOSS 场景换装·文字特效水印");
    eprintln!(
        "[MOSS 场景换装·文字特效水印] {} texts={:?}",
        result.title(),
        result.texts
    );

    // 5) 自定义画框：写回带 _ctx/_ctx_key 的 layoutData，工作流携带自定义标题与描述
    {
        harness.state.default_tab.params.draw_text = None;
        harness.state.watermark_auto = false;
        let params = &mut harness.state.moss_tab.params;
        params.base.draw_text = None;
        params.editorial.pose_id.clear();
        params.editorial.pose_mode = "精准深度".to_owned();
        params.editorial.override_prompt.clear();
        params.editorial.trigger_input.clear();
        params.editorial.output_mode = "MOSS画框JSON".to_owned();
        params.base.loras.clear();
        harness.state.moss_tab.editorial.pose_detail = None;
        let layout = xyz_core::moss_editorial::MossLayout {
            summary: "自定义全局：雨夜霓虹街头，人物位于画面中央。".to_owned(),
            items: vec![
                xyz_core::moss_editorial::MossLayoutItem {
                    id: "custom_character_1".to_owned(),
                    label: "character".to_owned(),
                    caption: "画面中央的少女，霓虹灯光映在侧脸。".to_owned(),
                    text: String::new(),
                    bbox: [0.08, 0.16, 0.94, 0.84],
                },
                xyz_core::moss_editorial::MossLayoutItem {
                    id: "custom_text_2".to_owned(),
                    label: "text".to_owned(),
                    caption: "顶部清晰醒目的中文排版标题。".to_owned(),
                    text: "MOSS 自定义标题".to_owned(),
                    bbox: [0.05, 0.12, 0.16, 0.88],
                },
            ],
            ..Default::default()
        };
        let aspect = xyz_core::moss_editorial::moss_aspect_for_base(&params.base);
        let data = xyz_core::moss_editorial::layout_data_json(&layout, &params.editorial, aspect);
        assert!(data.contains("_ctx_key"));
        assert!(data.contains("MOSS 自定义标题"));
        params.editorial.layout_data = data;
    }
    let prompt = xyz_core::workflow::build_moss_prompt(
        &harness.state.moss_tab.params,
        &harness.state.wildcards,
        show_text,
    );
    let layout_input = prompt["editorial"].inputs["画框布局数据"]
        .as_str()
        .unwrap_or("");
    assert!(
        layout_input.contains("MOSS 自定义标题") && layout_input.contains("_ctx_key"),
        "工作流未携带自定义画框：{layout_input}"
    );
    let result = run_moss_editorial_case(&mut harness, "MOSS 场景换装·自定义画框");
    eprintln!(
        "[MOSS 场景换装·自定义画框] {} texts={:?}",
        result.title(),
        result.texts
    );
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_default_tipo() {
    let mut harness = Harness::new();
    prepare_default(&mut harness);
    {
        let params = &mut harness.state.default_tab.params;
        params.positive_prompt = TEST_PROMPT.to_owned();
        let mut blocks = xyz_core::prompt_blocks::PromptBlocks::from_prompt(TEST_PROMPT);
        blocks.quality = "masterpiece, best quality".to_owned();
        params.positive_prompt = blocks.compose();
        params.prompt_blocks = Some(blocks);
        params.tipo = Some(xyz_core::tipo::TipoParams::default());
    }
    let result = run_default(&mut harness, "默认生图+TIPO", 900);
    eprintln!(
        "[默认生图+TIPO] {} texts={:?}",
        result.title(),
        result.texts
    );
}

fn assert_dataset_preview_dimensions(harness: &Harness, label: &str, want: (usize, usize)) {
    let items: Vec<_> = harness
        .state
        .dataset_tab
        .run
        .items
        .iter()
        .filter(|item| item.status == xyz_core::dataset::DatasetItemStatus::Success)
        .collect();
    assert_eq!(items.len(), 3, "{label} 成功条目数不对");
    for item in items {
        assert!(
            !item.files.is_empty(),
            "{label} 条目 {} 没有文件",
            item.index
        );
        for file in &item.files {
            let mut path = format!(
                "/comfy/api/view?filename={}&type={}",
                xyz_core::exampleimages::query_escape(&file.filename),
                xyz_core::exampleimages::query_escape(file.kind.as_deref().unwrap_or("output"))
            );
            if let Some(subfolder) = file.subfolder.as_deref().filter(|s| !s.is_empty()) {
                path.push_str(&format!(
                    "&subfolder={}",
                    xyz_core::exampleimages::query_escape(subfolder)
                ));
            }
            let (width, height) = harness
                .verify_image(&path)
                .unwrap_or_else(|err| panic!("{label} 输出图不可读 {path}: {err}"));
            assert_eq!((width, height), want, "{label} 输出尺寸");
            eprintln!(
                "[{label}] #{} {} -> {width}x{height}",
                item.index, file.filename
            );
        }
    }
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_s3_25_resolution_entries() {
    let mut harness = Harness::new();
    let options = harness.state.default_tab.options.checkpoints.clone();

    // 数据集 Anima：3:4 / 0.25MP / 16 -> 448x592
    {
        let cfg = &mut harness.state.dataset_tab.params;
        cfg.mode = "anima".to_owned();
        cfg.reference.enabled = false;
        cfg.anima.stages = xyz_core::dataset::dataset_anima_stages();
        cfg.anima.base.steps = 6;
        assert_eq!(
            set_resolution(&mut cfg.anima.base, "3:4 (Portrait Standard)", 0.25, 16),
            (448, 592)
        );
        assert_eq!(
            set_resolution(&mut cfg.sdxl.base, "3:4 (Portrait Standard)", 0.25, 16),
            (448, 592)
        );
        cfg.sdxl.base.steps = 6;
        ensure_checkpoint(&mut cfg.sdxl.base.checkpoint, &options);
        cfg.sdxl.enable_upscale = false;
        cfg.sdxl.enable_segs_detailer = false;
        cfg.sdxl.enable_hand_detailer = false;
        cfg.sdxl.enable_face_detailer = false;
        cfg.sdxl.enable_eyes_detailer = false;
        cfg.sdxl.enable_nsfw_detailer = false;
        harness.state.dataset_tab.run = xyz_core::dataset::DatasetRunState::default();
    }
    harness
        .state
        .dataset_start(&harness.ctx, DatasetStartMode::Preview);
    let ok = harness.pump(Duration::from_secs(900), |state| {
        !state.dataset_tab.queue.active && !state.progress.running
    });
    assert!(
        ok && harness.state.dataset_tab.queue.failed == 0,
        "数据集 Anima 超时或失败：done={} failed={} toasts={:?}",
        harness.state.dataset_tab.queue.done,
        harness.state.dataset_tab.queue.failed,
        harness.toast_messages()
    );
    assert_dataset_preview_dimensions(&harness, "数据集 Anima", (448, 592));

    // 数据集 SDXL：3:4 / 0.25MP / 16 -> 448x592
    {
        let cfg = &mut harness.state.dataset_tab.params;
        cfg.mode = "sdxl".to_owned();
        harness.state.dataset_tab.run = xyz_core::dataset::DatasetRunState::default();
    }
    harness
        .state
        .dataset_start(&harness.ctx, DatasetStartMode::Preview);
    let ok = harness.pump(Duration::from_secs(900), |state| {
        !state.dataset_tab.queue.active && !state.progress.running
    });
    assert!(
        ok && harness.state.dataset_tab.queue.failed == 0,
        "数据集 SDXL 超时或失败：done={} failed={} toasts={:?}",
        harness.state.dataset_tab.queue.done,
        harness.state.dataset_tab.queue.failed,
        harness.toast_messages()
    );
    assert_dataset_preview_dimensions(&harness, "数据集 SDXL", (448, 592));

    // 造型台：3:4 / 0.25MP / 16 -> 448x592
    prepare_wardrobe(&mut harness);
    {
        let g = &mut harness.state.wardrobe.generation;
        g.params.base.steps = 6;
        assert_eq!(
            set_resolution(&mut g.params.base, "3:4 (Portrait Standard)", 0.25, 16),
            (448, 592)
        );
    }
    let before = harness.state.results.len();
    let now = harness.now();
    harness.state.wardrobe_generate(&harness.ctx, now);
    assert!(
        harness.state.wardrobe.generating,
        "造型台未启动：toasts={:?}",
        harness.toast_titles()
    );
    let ok = harness.pump(Duration::from_secs(300), |state| {
        !state.wardrobe.generating && !state.wardrobe.loop_running && !state.progress.running
    });
    assert!(
        ok && harness.state.results.len() > before,
        "造型台超时或失败：toasts={:?}",
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    assert_result_images(&harness, &result, "造型台分辨率");
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取造型台输出");
    assert_eq!((w, h), (448, 592), "造型台输出尺寸");
    eprintln!("[造型台分辨率] {w}x{h}");

    // XYZ 新尺寸轴：3:4@0.25MP -> 448x592，1:1@0.25MP -> 512x512
    {
        let params = &mut harness.state.default_tab.params;
        params.positive_prompt = TEST_PROMPT.to_owned();
        params.steps = 6;
        assert_eq!(
            set_resolution(params, "3:4 (Portrait Standard)", 0.25, 16),
            (448, 592)
        );
        harness.state.xyz_tab.target = "default".to_owned();
        harness.state.xyz_tab.axes = vec![
            xyz_core::xyz::XyzAxis::new(
                true,
                "resolutionAspect",
                "3:4 (Portrait Standard),1:1 (Square)",
            ),
            xyz_core::xyz::XyzAxis::new(true, "resolutionMegapixels", "0.25"),
        ];
        harness.state.xyz_tab.excluded.clear();
    }
    harness.state.start_xyz_queue(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| {
        !state.xyz_queue.active && !state.progress.running
    });
    assert!(
        ok,
        "XYZ 分辨率轴超时：done={} total={} label={} toasts={:?}",
        harness.state.xyz_queue.done,
        harness.state.xyz_queue.total,
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert_eq!(harness.state.xyz_tab.results.len(), 2);
    for (index, want) in [(0usize, (448usize, 592usize)), (1, (512, 512))] {
        let item = &harness.state.xyz_tab.results[index];
        assert_eq!(
            item.status,
            XyzStatus::Success,
            "XYZ 分辨率组合失败：{item:?}"
        );
        let result = item.result.as_ref().expect("XYZ 结果缺失");
        assert_result_images(&harness, result, "XYZ 分辨率轴");
        let (w, h) = harness
            .verify_image(&result.images[0].path)
            .expect("读取 XYZ 输出");
        assert_eq!((w, h), want, "XYZ 分辨率轴输出尺寸（{}）", item.label);
        eprintln!("[XYZ 分辨率轴] {} -> {w}x{h}", item.label);
    }

    // XYZ 旧宽高轴：回退字面量 512x768（不插入 ResolutionSelector）
    harness.state.xyz_tab.axes = vec![
        xyz_core::xyz::XyzAxis::new(true, "width", "512"),
        xyz_core::xyz::XyzAxis::new(true, "height", "768"),
    ];
    harness.state.start_xyz_queue(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| {
        !state.xyz_queue.active && !state.progress.running
    });
    assert!(
        ok,
        "XYZ 旧宽高轴超时：done={} total={} toasts={:?}",
        harness.state.xyz_queue.done,
        harness.state.xyz_queue.total,
        harness.toast_messages()
    );
    assert_eq!(harness.state.xyz_tab.results.len(), 1);
    let item = &harness.state.xyz_tab.results[0];
    assert_eq!(
        item.status,
        XyzStatus::Success,
        "XYZ 旧宽高轴失败：{item:?}"
    );
    let result = item.result.as_ref().expect("XYZ 旧宽高结果缺失");
    assert_result_images(&harness, result, "XYZ 旧宽高轴");
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取 XYZ 旧宽高输出");
    assert_eq!((w, h), (512, 768), "XYZ 旧宽高轴输出尺寸");
    eprintln!("[XYZ 旧宽高轴] {} -> {w}x{h}", item.label);
}

fn set_resolution(
    base: &mut xyz_core::workflow::BaseGenerationParams,
    ratio: &str,
    megapixels: f64,
    multiple: i64,
) -> (i64, i64) {
    base.resolution = Some(xyz_core::resolution::ResolutionParams::new(
        ratio, megapixels, multiple,
    ));
    base.sync_resolution_size();
    (base.width, base.height)
}

#[test]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
fn real_submit_resolution_selector_sizes() {
    let mut harness = Harness::new();

    // 默认生图：1:1 / 0.25MP / 16 -> 512x512
    prepare_default(&mut harness);
    {
        let params = &mut harness.state.default_tab.params;
        params.steps = 6;
        assert_eq!(set_resolution(params, "1:1 (Square)", 0.25, 16), (512, 512));
    }
    let result = run_default(&mut harness, "分辨率-默认", 600);
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取默认生图输出");
    assert_eq!(
        (w, h),
        (512, 512),
        "默认生图输出尺寸应等于 ResolutionSelector 结果"
    );
    eprintln!("[分辨率] 默认生图 {w}x{h}");

    // 高清修复（关闭放大与修复链）：3:4 / 0.25MP / 16 -> 448x592
    {
        let options = harness.state.default_tab.options.checkpoints.clone();
        let p = &mut harness.state.highres_tab.params;
        ensure_checkpoint(&mut p.base.checkpoint, &options);
        p.base.positive_prompt = TEST_PROMPT.to_owned();
        p.base.negative_prompt = String::new();
        p.base.steps = 6;
        p.base.img2img = None;
        p.base.draw_text = None;
        p.base.tipo = None;
        p.enable_upscale = false;
        p.enable_segs_detailer = false;
        p.enable_face_detailer = false;
        p.enable_eyes_detailer = false;
        p.enable_nsfw_detailer = false;
        p.enable_hand_detailer = false;
        assert_eq!(
            set_resolution(&mut p.base, "3:4 (Portrait Standard)", 0.25, 16),
            (448, 592)
        );
    }
    let before = harness.state.results.len();
    harness.state.start_highres_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| !state.progress.running);
    assert!(
        ok && harness.state.results.len() > before,
        "高修分辨率真实提交失败：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取高修输出");
    assert_eq!(
        (w, h),
        (448, 592),
        "高修输出尺寸应等于 ResolutionSelector 结果"
    );
    eprintln!("[分辨率] 高清修复 {w}x{h}");

    // 多人：1:1 / 0.25MP / 16 -> 512x512
    {
        let options = harness.state.default_tab.options.checkpoints.clone();
        let p = &mut harness.state.multi_tab.params;
        ensure_checkpoint(&mut p.base.checkpoint, &options);
        p.base.steps = 6;
        p.base.cfg = 5.0;
        p.base.scheduler = "simple".to_owned();
        p.global_prompt = TEST_PROMPT.to_owned();
        for character in p.characters.iter_mut().filter(|c| c.enabled) {
            if character.prompt.trim().is_empty() {
                character.prompt = TEST_PROMPT.to_owned();
            }
        }
        assert_eq!(
            set_resolution(&mut p.base, "1:1 (Square)", 0.25, 16),
            (512, 512)
        );
        let (cw, ch) = p.base.resolved_size();
        p.canvas_width = cw;
        p.canvas_height = ch;
    }
    let before = harness.state.results.len();
    harness.state.start_multi_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| !state.progress.running);
    assert!(
        ok && harness.state.results.len() > before,
        "多人分辨率真实提交失败：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取多人输出");
    assert_eq!(
        (w, h),
        (512, 512),
        "多人输出尺寸应等于 ResolutionSelector 结果"
    );
    eprintln!("[分辨率] 多人 {w}x{h}");

    // Anima 文生图：1:1 / 0.25MP / 16 -> 512x512
    {
        let p = &mut harness.state.anima_tab.params;
        p.base.positive_prompt = TEST_PROMPT.to_owned();
        p.base.negative_prompt = String::new();
        p.base.steps = 6;
        p.base.img2img = None;
        p.base.draw_text = None;
        p.base.tipo = None;
        let mut stages = xyz_core::anima::anima_stage_preset("turbo");
        stages.cfg_zero_star = false;
        stages.hires_fix_post = false;
        p.stages = stages;
        assert_eq!(
            set_resolution(&mut p.base, "1:1 (Square)", 0.25, 16),
            (512, 512)
        );
    }
    let before = harness.state.results.len();
    harness.state.start_anima_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| !state.progress.running);
    assert!(
        ok && harness.state.results.len() > before,
        "Anima 分辨率真实提交失败：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取 Anima 输出");
    assert_eq!(
        (w, h),
        (512, 512),
        "Anima 输出尺寸应等于 ResolutionSelector 结果"
    );
    eprintln!("[分辨率] Anima 文生图 {w}x{h}");

    // Anima 图生图（ImageResizeKJv2 宽高连 ResolutionSelector）：3:4 / 0.25MP / 16 -> 448x592
    let source = test_image_source();
    let scratch = project_root().join(".scratch");
    std::fs::create_dir_all(&scratch).expect("创建 .scratch");
    let upload_path = scratch.join("xyz-resolution-anima-i2i.png");
    std::fs::copy(&source, &upload_path).expect("复制 Anima 参考图");
    let name = crate::screens::tagging::upload_image_file(&harness.api, &upload_path)
        .expect("上传 Anima 参考图到 ComfyUI input");
    {
        let p = &mut harness.state.anima_tab.params;
        p.stages.img2img = true;
        p.img2img.image_name = name;
        p.img2img.upscale_method = "lanczos".to_owned();
        p.img2img.keep_proportion = Some("pad_edge".to_owned());
        p.img2img.crop_position = Some("center".to_owned());
        p.base.denoise = 0.6;
        assert_eq!(
            set_resolution(&mut p.base, "3:4 (Portrait Standard)", 0.25, 16),
            (448, 592)
        );
    }
    let before = harness.state.results.len();
    harness.state.start_anima_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| !state.progress.running);
    assert!(
        ok && harness.state.results.len() > before,
        "Anima 图生图分辨率真实提交失败：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取 Anima 图生图输出");
    assert_eq!(
        (w, h),
        (448, 592),
        "Anima 图生图输出尺寸应等于 ResolutionSelector 结果"
    );
    eprintln!("[分辨率] Anima 图生图 {w}x{h}");

    // Moss：1:1 / 0.25MP / 16 -> 512x512
    {
        let p = &mut harness.state.moss_tab.params;
        p.normalize();
        let blocks = p.base.prompt_blocks.as_mut().expect("Moss 默认启用分块");
        blocks.enabled = true;
        blocks.prompt = TEST_PROMPT.to_owned();
        blocks.quality = String::new();
        p.base.positive_prompt = blocks.compose();
        p.base.steps = 4;
        p.base.batch_size = 1;
        if let Some(tipo) = p.base.tipo.as_mut() {
            tipo.enabled = false;
        }
        p.skip_layer.enabled = false;
        assert_eq!(
            set_resolution(&mut p.base, "1:1 (Square)", 0.25, 16),
            (512, 512)
        );
    }
    let before = harness.state.results.len();
    harness.state.start_moss_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(1200), |state| !state.progress.running);
    assert!(
        ok && harness.state.results.len() > before,
        "Moss 分辨率真实提交失败：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    let result = harness.state.results[0].clone();
    let (w, h) = harness
        .verify_image(&result.images[0].path)
        .expect("读取 Moss 输出");
    assert_eq!(
        (w, h),
        (512, 512),
        "Moss 输出尺寸应等于 ResolutionSelector 结果"
    );
    eprintln!("[分辨率] Moss {w}x{h}");
}
