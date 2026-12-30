//! 本地服务 HTTP 客户端（阻塞，供后台线程调用）与 ComfyUI 连接监视器（异步 WS）。

use std::sync::mpsc::Sender;
use std::time::Duration;

use serde_json::Value;

use crate::state::{AppEvent, ConnectionInfo, ConnectionStatus, VramInfo};

#[derive(Clone)]
pub struct LocalApi {
    base: String,
    client: reqwest::blocking::Client,
}

impl LocalApi {
    pub fn new(base: impl Into<String>) -> Self {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .expect("build local api client");
        Self {
            base: base.into().trim_end_matches('/').to_owned(),
            client,
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    pub fn get_json(&self, path: &str) -> Result<Value, String> {
        let resp = self
            .client
            .get(self.url(path))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("{path} HTTP {}: {}", status.as_u16(), text.trim()));
        }
        serde_json::from_str(&text).map_err(|err| err.to_string())
    }

    pub fn get_text(&self, path: &str) -> Result<String, String> {
        let resp = self
            .client
            .get(self.url(path))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("{path} HTTP {}: {}", status.as_u16(), text.trim()));
        }
        Ok(text)
    }

    pub fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let resp = self
            .client
            .post(self.url(path))
            .json(body)
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("{path} HTTP {}: {}", status.as_u16(), text.trim()));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|err| err.to_string())
    }

    /// POST 并返回原始状态码与 JSON 体（供 409 乐观并发冲突分支使用）。
    pub fn post_json_status(&self, path: &str, body: &Value) -> Result<(u16, Value), String> {
        let resp = self
            .client
            .post(self.url(path))
            .json(body)
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status().as_u16();
        let text = resp.text().map_err(|err| err.to_string())?;
        let value = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::Null)
        };
        Ok((status, value))
    }

    pub fn put_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let resp = self
            .client
            .put(self.url(path))
            .json(body)
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("{path} HTTP {}: {}", status.as_u16(), text.trim()));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|err| err.to_string())
    }

    pub fn delete_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let resp = self
            .client
            .delete(self.url(path))
            .json(body)
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("{path} HTTP {}: {}", path, status.as_u16()));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|err| err.to_string())
    }

    pub fn post_multipart(
        &self,
        path: &str,
        form: reqwest::blocking::multipart::Form,
    ) -> Result<Value, String> {
        let resp = self
            .client
            .post(self.url(path))
            .multipart(form)
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("{path} HTTP {}: {}", status.as_u16(), text.trim()));
        }
        serde_json::from_str(&text).map_err(|err| err.to_string())
    }

    /// POST JSON 并返回原始响应体（用于 `/mossed/pose/preview` 返回 PNG）。
    pub fn post_bytes(&self, path: &str, body: &Value) -> Result<Vec<u8>, String> {
        let resp = self
            .client
            .post(self.url(path))
            .json(body)
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().unwrap_or_default();
            return Err(format!("{path} HTTP {}: {}", status.as_u16(), text.trim()));
        }
        resp.bytes()
            .map(|b| b.to_vec())
            .map_err(|err| err.to_string())
    }

    pub fn get_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let resp = self
            .client
            .get(self.url(path))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("{path} HTTP {}", status.as_u16()));
        }
        resp.bytes()
            .map(|b| b.to_vec())
            .map_err(|err| err.to_string())
    }

    /// 取外部 URL 并返回 (状态码, 响应体)；仅放行 http/https。
    pub fn get_url_status(&self, url: &str, timeout_secs: u64) -> Result<(u16, Vec<u8>), String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("仅支持 http/https 地址".to_owned());
        }
        let resp = self
            .client
            .get(url)
            .timeout(Duration::from_secs(timeout_secs))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .map(|b| b.to_vec())
            .map_err(|err| err.to_string())?;
        Ok((status, bytes))
    }

    /// 取外部 JSON 接口（Danbooru）：带 `Accept: application/json`，沿用 reqwest 默认 UA。
    pub fn get_json_url_status(
        &self,
        url: &str,
        timeout_secs: u64,
    ) -> Result<(u16, Vec<u8>), String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("仅支持 http/https 地址".to_owned());
        }
        let resp = self
            .client
            .get(url)
            .header("Accept", "application/json")
            .header("User-Agent", "reqwest/0.12.28")
            .timeout(Duration::from_secs(timeout_secs))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .map(|b| b.to_vec())
            .map_err(|err| err.to_string())?;
        Ok((status, bytes))
    }

    /// 取绝对 URL 的 JSON（NoobAI 服务 9135–9145 等本地服务）。
    pub fn get_json_url(&self, url: &str, timeout_secs: u64) -> Result<Value, String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("仅支持 http/https 地址".to_owned());
        }
        let resp = self
            .client
            .get(url)
            .timeout(Duration::from_secs(timeout_secs))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("HTTP {}: {}", status.as_u16(), text.trim()));
        }
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        if value.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("请求失败")
                .to_owned());
        }
        Ok(value)
    }

    /// POST 绝对 URL 的 JSON（NoobAI 服务）。
    pub fn post_json_url(
        &self,
        url: &str,
        body: &Value,
        timeout_secs: u64,
    ) -> Result<Value, String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("仅支持 http/https 地址".to_owned());
        }
        let resp = self
            .client
            .post(url)
            .json(body)
            .timeout(Duration::from_secs(timeout_secs))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        let text = resp.text().map_err(|err| err.to_string())?;
        if !status.is_success() {
            return Err(format!("HTTP {}: {}", status.as_u16(), text.trim()));
        }
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        if value.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("请求失败")
                .to_owned());
        }
        Ok(value)
    }

    /// 取外部 URL（壁纸 `kind=url`）：仅放行 http/https。
    pub fn get_external_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("仅支持 http/https 壁纸地址".to_owned());
        }
        let resp = self
            .client
            .get(url)
            .timeout(Duration::from_secs(20))
            .send()
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("壁纸 HTTP {}", status.as_u16()));
        }
        resp.bytes()
            .map(|b| b.to_vec())
            .map_err(|err| err.to_string())
    }
}

/// 在后台线程执行任务，完成后通过 channel 回传事件并请求重绘。
pub fn spawn_task<F>(ctx: &egui::Context, tx: &Sender<AppEvent>, task: F)
where
    F: FnOnce() -> AppEvent + Send + 'static,
{
    let ctx = ctx.clone();
    let tx = tx.clone();
    std::thread::spawn(move || {
        let event = task();
        let _ = tx.send(event);
        ctx.request_repaint();
    });
}

fn parse_vram(stats: &Value) -> Option<VramInfo> {
    let device = stats.get("devices")?.as_array()?.first()?;
    let total = device.get("vram_total")?.as_u64()?;
    let free = device.get("vram_free")?.as_u64()?;
    Some(VramInfo {
        name: device
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("未知")
            .to_owned(),
        total,
        free,
    })
}

/// ComfyUI 连接监视器（对齐 `ComfyClient.connectMonitor`）：
/// HTTP `/comfy/system_stats` 取版本与显存 → WS `/comfy/ws?clientId=…` 保持在线状态；断开 5 秒后重连。
pub fn spawn_connection_monitor(
    handle: &tokio::runtime::Handle,
    base: String,
    tx: Sender<AppEvent>,
    ctx: egui::Context,
) {
    handle.spawn(async move {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .build()
            .expect("build monitor client");
        let client_id = uuid::Uuid::new_v4().to_string();
        let ws_base = base
            .replacen("http://", "ws://", 1)
            .replacen("https://", "wss://", 1);
        let ws_url = format!("{ws_base}/comfy/ws?clientId={client_id}");
        loop {
            let stats = match http.get(format!("{base}/comfy/system_stats")).send().await {
                Ok(resp) if resp.status().is_success() => resp.json::<Value>().await.ok(),
                _ => None,
            };
            let Some(stats) = stats else {
                let _ = tx.send(AppEvent::Connection(ConnectionInfo {
                    status: ConnectionStatus::Offline,
                    version: None,
                    message: Some("无法连接 ComfyUI 后端服务".to_owned()),
                }));
                let _ = tx.send(AppEvent::Vram(None));
                ctx.request_repaint();
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };
            let version = stats
                .get("system")
                .and_then(|s| s.get("comfyui_version"))
                .and_then(Value::as_str)
                .unwrap_or("未知版本")
                .to_owned();
            let _ = tx.send(AppEvent::Vram(parse_vram(&stats)));
            match tokio_tungstenite::connect_async(ws_url.as_str()).await {
                Ok((mut socket, _)) => {
                    let _ = tx.send(AppEvent::Connection(ConnectionInfo {
                        status: ConnectionStatus::Online,
                        version: Some(version),
                        message: None,
                    }));
                    ctx.request_repaint();
                    use futures_util::{SinkExt, StreamExt};
                    let mut heartbeat = tokio::time::interval(Duration::from_secs(30));
                    let mut vram_tick = tokio::time::interval(Duration::from_secs(30));
                    loop {
                        tokio::select! {
                            message = socket.next() => {
                                match message {
                                    Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) | None | Some(Err(_)) => break,
                                    Some(Ok(_)) => {}
                                }
                            }
                            _ = heartbeat.tick() => {
                                let _ = socket
                                    .send(tokio_tungstenite::tungstenite::Message::Text(
                                        r#"{"type":"ping"}"#.into(),
                                    ))
                                    .await;
                            }
                            _ = vram_tick.tick() => {
                                if let Ok(resp) = http.get(format!("{base}/comfy/system_stats")).send().await {
                                    if let Ok(stats) = resp.json::<Value>().await {
                                        let _ = tx.send(AppEvent::Vram(parse_vram(&stats)));
                                        ctx.request_repaint();
                                    }
                                }
                            }
                        }
                    }
                    let _ = tx.send(AppEvent::Connection(ConnectionInfo {
                        status: ConnectionStatus::Offline,
                        version: None,
                        message: None,
                    }));
                    ctx.request_repaint();
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::Connection(ConnectionInfo {
                        status: ConnectionStatus::Offline,
                        version: None,
                        message: Some(format!("WebSocket 连接失败：{err}")),
                    }));
                    ctx.request_repaint();
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}
