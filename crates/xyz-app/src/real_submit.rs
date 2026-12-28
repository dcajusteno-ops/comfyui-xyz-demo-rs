//! 静默真实提交测试（不拉起 GUI 窗口）。
//!
//! 运行：`cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1`
//!
//! 需要真实 ComfyUI（默认 `http://127.0.0.1:8188`，可用 `COMFYUI_URL` 覆盖）与项目根 `data/`。
//! 测试在进程内起本地服务（随机端口、`in_memory` 不写 ui-state），通过 `AppState` 的真实
//! `start_*` / `wardrobe_*` / `dataset_*` / `xyz_*` 路径提交工作流，并泵事件直到完成。
//! 提交会在 ComfyUI `output/` 下产生真实图片（造型台 / Datasets / 三视图 / 多人 / 高清修复 /
//! 默认生图 / Anima），WD1.4 会上传一张测试图到 ComfyUI `input/xyz-wd14-test.png`。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::Context;
use serde_json::json;

use crate::api::LocalApi;
use crate::screens::dataset::DatasetStartMode;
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
        let router = xyz_server::build_router(xyz_server::AppConfig {
            root: root.clone(),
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
            self.state.tick_lora(&self.ctx, now);
            self.state.tick_wardrobe(&self.ctx, now);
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
fn real_submit_sheet() {
    let mut harness = Harness::new();
    let before = harness.state.results.len();
    harness.state.start_sheet_generation(&harness.ctx);
    let ok = harness.pump(Duration::from_secs(600), |state| !state.progress.running);
    assert!(
        ok,
        "三视图真实提交超时：label={} toasts={:?}",
        harness.state.progress.label,
        harness.toast_messages()
    );
    assert!(
        harness.state.results.len() > before,
        "三视图真实提交失败：{:?}",
        harness.toast_messages()
    );
    assert_result_images(&harness, &harness.state.results[0], "三视图");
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
