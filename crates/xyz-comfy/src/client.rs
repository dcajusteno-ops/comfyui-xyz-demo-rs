//! ComfyUI REST 客户端（对齐 `internal/noobai/comfy.go` 的 `comfyClient`）：
//! `object_info` / `prompt` / `history` / `interrupt` / `view` / LoRA 管理器列表。

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{json, Map, Value};

use xyz_core::exampleimages::{path_escape, query_escape};
use xyz_core::noobai::lora::LoraListResponse;
use xyz_core::noobai::workflow::{ComfyHistoryEntry, WfNode, GEN_CLIENT_ID};

const JSON_LIMIT: usize = 16 << 20;

pub struct ComfyClient {
    base: String,
    http: reqwest::Client,
}

impl ComfyClient {
    pub fn new(base: &str) -> Self {
        Self {
            base: base.trim().trim_end_matches('/').to_owned(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("build comfy client"),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// 取一个原始响应（调用方负责读取/关闭）。
    pub async fn get(&self, path: &str) -> Result<reqwest::Response, String> {
        self.http
            .get(format!("{}{}", self.base, path))
            .send()
            .await
            .map_err(|err| err.to_string())
    }

    async fn http_error(
        path: &str,
        status: reqwest::StatusCode,
        resp: reqwest::Response,
    ) -> String {
        let body = resp.bytes().await.unwrap_or_default();
        let slice = &body[..body.len().min(2048)];
        let mut message = String::from_utf8_lossy(slice).trim().to_owned();
        if message.is_empty() {
            message = status_text(status);
        }
        format!("ComfyUI {path}: HTTP {} {message}", status.as_u16())
    }

    pub async fn get_json(&self, path: &str) -> Result<Value, String> {
        let resp = self.get(path).await?;
        let status = resp.status();
        if status != reqwest::StatusCode::OK {
            return Err(Self::http_error(path, status, resp).await);
        }
        let bytes = resp.bytes().await.map_err(|err| err.to_string())?;
        let slice = &bytes[..bytes.len().min(JSON_LIMIT)];
        serde_json::from_slice(slice).map_err(|err| err.to_string())
    }

    pub async fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let raw = serde_json::to_vec(body).map_err(|err| err.to_string())?;
        let resp = self
            .http
            .post(format!("{}{}", self.base, path))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(raw)
            .send()
            .await
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        if status != reqwest::StatusCode::OK {
            return Err(Self::http_error(path, status, resp).await);
        }
        let bytes = resp.bytes().await.map_err(|err| err.to_string())?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        let slice = &bytes[..bytes.len().min(JSON_LIMIT)];
        match serde_json::from_slice::<Value>(slice) {
            Ok(value) => Ok(value),
            Err(err) if err.is_eof() => Ok(Value::Null),
            Err(err) => Err(err.to_string()),
        }
    }

    pub async fn object_info(&self, class: &str) -> Result<Map<String, Value>, String> {
        let payload = self
            .get_json(&format!("/object_info/{}", path_escape(class)))
            .await?;
        let Some(node) = payload.get(class) else {
            return Err(format!("ComfyUI 未返回 {class} 节点信息"));
        };
        let required = node
            .get("input")
            .and_then(|input| input.get("required"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        Ok(required)
    }

    pub async fn queue_prompt(&self, nodes: &BTreeMap<String, WfNode>) -> Result<String, String> {
        let payload = json!({
            "prompt": nodes,
            "client_id": GEN_CLIENT_ID,
        });
        let out = self.post_json("/prompt", &payload).await?;
        let prompt_id = out
            .get("prompt_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if prompt_id.is_empty() {
            return Err("ComfyUI 未返回 prompt_id".to_owned());
        }
        Ok(prompt_id)
    }

    pub async fn history(
        &self,
        prompt_id: &str,
    ) -> Result<BTreeMap<String, ComfyHistoryEntry>, String> {
        let payload = self
            .get_json(&format!("/history/{}", path_escape(prompt_id)))
            .await?;
        serde_json::from_value(payload).map_err(|err| err.to_string())
    }

    pub async fn interrupt(&self) -> Result<(), String> {
        self.post_json("/interrupt", &json!({})).await.map(|_| ())
    }

    pub async fn view_image(
        &self,
        filename: &str,
        subfolder: &str,
        kind: &str,
    ) -> Result<reqwest::Response, String> {
        let kind = if kind.is_empty() { "output" } else { kind };
        let mut parts = vec![format!("filename={}", query_escape(filename))];
        if !subfolder.is_empty() {
            parts.push(format!("subfolder={}", query_escape(subfolder)));
        }
        parts.push(format!("type={}", query_escape(kind)));
        let path = format!("/view?{}", parts.join("&"));
        let resp = self.get(&path).await?;
        if resp.status() != reqwest::StatusCode::OK {
            let status = resp.status();
            let body = resp.bytes().await.unwrap_or_default();
            let slice = &body[..body.len().min(1024)];
            let message = String::from_utf8_lossy(slice).trim().to_owned();
            return Err(format!(
                "ComfyUI 图片读取失败: HTTP {} {message}",
                status.as_u16()
            ));
        }
        Ok(resp)
    }

    pub async fn lora_list_page(&self, page: i64) -> Result<LoraListResponse, String> {
        let path = format!("/api/lm/loras/list?page={page}&page_size=100&sort_by=name");
        let payload = self.get_json(&path).await?;
        serde_json::from_value(payload).map_err(|err| err.to_string())
    }
}

pub fn status_text(status: reqwest::StatusCode) -> String {
    match status.canonical_reason() {
        Some(reason) => format!("{} {reason}", status.as_u16()),
        None => format!("{}", status.as_u16()),
    }
}
