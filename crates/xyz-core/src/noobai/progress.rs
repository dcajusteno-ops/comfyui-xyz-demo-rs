//! ComfyUI 采样进度追踪（对齐 `internal/noobai/progress.go`）：
//! 从 `/ws` 的 `progress_state` / `progress` / `executing` 等事件累计跨采样器步数。

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::Instant;

use serde::Deserialize;

#[derive(Default)]
struct NodeSlot {
    offset: i32,
    max: i32,
    value: i32,
    state: String,
}

#[derive(Default)]
struct ProgressState {
    prompt_id: String,
    value: i32,
    total: i32,
    node: String,
    order: Vec<String>,
    nodes: HashMap<String, NodeSlot>,
    updated: Option<Instant>,
}

pub struct ProgressTracker {
    inner: Mutex<ProgressState>,
}

impl Default for ProgressTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressTracker {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(ProgressState::default()),
        }
    }

    fn reset(&self, state: &mut ProgressState, prompt_id: &str) {
        state.prompt_id = prompt_id.to_owned();
        state.value = 0;
        state.total = 0;
        state.node.clear();
        state.order.clear();
        state.nodes.clear();
        state.updated = Some(Instant::now());
    }

    fn ensure_node<'a>(state: &'a mut ProgressState, id: &str) -> &'a mut NodeSlot {
        if !state.nodes.contains_key(id) {
            state.nodes.insert(id.to_owned(), NodeSlot::default());
            state.order.push(id.to_owned());
            state
                .order
                .sort_by(|a, b| match (a.parse::<i32>(), b.parse::<i32>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    _ => a.cmp(b),
                });
        }
        state.nodes.entry(id.to_owned()).or_default()
    }

    fn recalc(state: &mut ProgressState, mut current: String) {
        let mut offset = 0;
        for id in &state.order {
            if let Some(slot) = state.nodes.get_mut(id) {
                slot.offset = offset;
                if slot.max > 0 {
                    offset += slot.max;
                }
            }
        }
        state.total = offset;
        if current.is_empty() {
            for id in state.order.iter().rev() {
                if state.nodes.get(id).map(|slot| slot.max).unwrap_or(0) > 0 {
                    current = id.clone();
                    break;
                }
            }
        }
        state.node = current.clone();
        if let Some(slot) = state.nodes.get(&current) {
            state.value = slot.offset + slot.value;
            if state.total > 0 && state.value > state.total {
                state.value = state.total;
            }
        }
        state.updated = Some(Instant::now());
    }

    pub fn apply(&self, msg_type: &str, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *guard;
        match msg_type {
            "execution_start" => {
                #[derive(Default, Deserialize)]
                struct D {
                    #[serde(default)]
                    prompt_id: String,
                }
                let d = match serde_json::from_slice::<Option<D>>(data) {
                    Ok(Some(d)) => d,
                    Ok(None) => D::default(),
                    Err(_) => return,
                };
                if !d.prompt_id.is_empty() {
                    self.reset(state, &d.prompt_id);
                }
            }
            "progress_state" => {
                #[derive(Default, Deserialize)]
                struct Node {
                    #[serde(default)]
                    value: f64,
                    #[serde(default)]
                    max: f64,
                    #[serde(default)]
                    state: String,
                }
                #[derive(Default, Deserialize)]
                struct D {
                    #[serde(default)]
                    prompt_id: String,
                    #[serde(default)]
                    nodes: BTreeMap<String, Node>,
                }
                let d = match serde_json::from_slice::<Option<D>>(data) {
                    Ok(Some(d)) => d,
                    Ok(None) => D::default(),
                    Err(_) => return,
                };
                if !d.prompt_id.is_empty() && d.prompt_id != state.prompt_id {
                    self.reset(state, &d.prompt_id);
                }
                let mut current = String::new();
                for (id, node) in &d.nodes {
                    if node.max <= 1.0 {
                        continue;
                    }
                    let slot = Self::ensure_node(state, id);
                    slot.max = node.max as i32;
                    slot.value = node.value as i32;
                    slot.state = node.state.clone();
                    if node.state == "running" {
                        current = id.to_string();
                    }
                }
                Self::recalc(state, current);
            }
            "progress" => {
                #[derive(Default, Deserialize)]
                struct D {
                    #[serde(default)]
                    value: i32,
                    #[serde(default)]
                    max: i32,
                    #[serde(default)]
                    prompt_id: String,
                    #[serde(default)]
                    node: String,
                }
                let d = match serde_json::from_slice::<Option<D>>(data) {
                    Ok(Some(d)) => d,
                    Ok(None) => D::default(),
                    Err(_) => return,
                };
                if !d.prompt_id.is_empty() && d.prompt_id != state.prompt_id {
                    self.reset(state, &d.prompt_id);
                }
                let slot = Self::ensure_node(state, &d.node);
                slot.max = d.max;
                slot.value = d.value;
                slot.state = "running".to_owned();
                Self::recalc(state, d.node);
            }
            "executing" => {
                #[derive(Default, Deserialize)]
                struct D {
                    #[serde(default)]
                    node: Option<String>,
                    #[serde(default)]
                    prompt_id: String,
                }
                let d = match serde_json::from_slice::<Option<D>>(data) {
                    Ok(Some(d)) => d,
                    Ok(None) => D::default(),
                    Err(_) => return,
                };
                if d.node.is_none()
                    && (d.prompt_id.is_empty() || d.prompt_id == state.prompt_id)
                    && state.total > 0
                {
                    state.value = state.total;
                }
            }
            "execution_success" | "execution_error" if state.total > 0 => {
                state.value = state.total;
            }
            _ => {}
        }
    }

    /// 只在 `prompt_id` 与当前作业一致时返回 `(value, total, node)`。
    pub fn snapshot(&self, prompt_id: &str) -> Option<(i32, i32, String)> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if prompt_id.is_empty() || guard.prompt_id != prompt_id || guard.total <= 0 {
            return None;
        }
        Some((guard.value, guard.total, guard.node.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_state_skips_placeholder_nodes() {
        let p = ProgressTracker::new();
        p.apply("execution_start", br#"{"prompt_id":"p1"}"#);
        p.apply(
            "progress_state",
            br#"{"prompt_id":"p1","nodes":{"3":{"value":0,"max":28,"state":"running"},"9":{"value":0,"max":1,"state":"running"}}}"#,
        );
        let (value, total, node) = p.snapshot("p1").expect("snapshot");
        assert_eq!((value, total, node.as_str()), (0, 28, "3"));

        p.apply(
            "progress_state",
            br#"{"prompt_id":"p1","nodes":{"3":{"value":28,"max":28,"state":"finished"},"9":{"value":1,"max":1,"state":"finished"},"4":{"value":5,"max":12,"state":"running"}}}"#,
        );
        let (value, total, node) = p.snapshot("p1").expect("snapshot");
        assert_eq!((value, total, node.as_str()), (33, 40, "4"));
    }

    #[test]
    fn progress_legacy_message() {
        let p = ProgressTracker::new();
        p.apply(
            "progress",
            br#"{"prompt_id":"p2","node":"5","value":7,"max":20}"#,
        );
        let (value, total, _) = p.snapshot("p2").expect("snapshot");
        assert_eq!((value, total), (7, 20));
        assert!(p.snapshot("other").is_none());
    }

    #[test]
    fn progress_never_exceeds_total() {
        let p = ProgressTracker::new();
        p.apply(
            "progress_state",
            br#"{"prompt_id":"p3","nodes":{"3":{"value":30,"max":28,"state":"running"}}}"#,
        );
        let (value, total, _) = p.snapshot("p3").expect("snapshot");
        assert_eq!((value, total), (28, 28));
    }
}
