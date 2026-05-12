use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Arc};
use tokio::sync::RwLock;

use crate::{config::Config, masking::mask_json, model_routing::ModelRoute};

#[derive(Clone, Debug, Serialize)]
pub struct LastDebug {
    pub request_id: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<u128>,
    pub upstream_url: String,
    pub requested_model: Option<String>,
    pub upstream_model: Option<String>,
    pub session_key: Option<String>,
    pub stream: Option<bool>,
    pub status: Option<u16>,
    pub error: Option<String>,
}

impl LastDebug {
    pub fn new(request_id: String, upstream_url: String) -> Self {
        Self {
            request_id,
            started_at: Utc::now(),
            finished_at: None,
            duration_ms: None,
            upstream_url,
            requested_model: None,
            upstream_model: None,
            session_key: None,
            stream: None,
            status: None,
            error: None,
        }
    }

    pub fn with_route(mut self, route: &ModelRoute, stream: bool) -> Self {
        self.requested_model = Some(route.requested_model.clone());
        self.upstream_model = Some(route.upstream_model.clone());
        self.session_key = Some(route.session_key.clone());
        self.stream = Some(stream);
        self
    }

    pub fn finish(mut self, status: u16, started: std::time::Instant) -> Self {
        self.finished_at = Some(Utc::now());
        self.duration_ms = Some(started.elapsed().as_millis());
        self.status = Some(status);
        self
    }

    pub fn fail(mut self, err: impl Into<String>, started: std::time::Instant) -> Self {
        self.finished_at = Some(Utc::now());
        self.duration_ms = Some(started.elapsed().as_millis());
        self.error = Some(err.into());
        self
    }
}

#[derive(Clone)]
pub struct DebugStore {
    cfg: Config,
    last: Arc<RwLock<Option<LastDebug>>>,
}

impl DebugStore {
    pub fn new(cfg: Config) -> Self {
        let debug_dir = cfg.data_dir.join("debug");
        let _ = fs::create_dir_all(&debug_dir);
        Self { cfg, last: Arc::new(RwLock::new(None)) }
    }

    pub async fn set_last(&self, value: LastDebug) {
        if self.cfg.debug {
            let _ = self.write_json("last-debug.json", &json!(value));
        }
        *self.last.write().await = Some(value);
    }

    pub async fn get_last_value(&self) -> Value {
        match self.last.read().await.clone() {
            Some(last) => json!(last),
            None => json!({"ok": false, "message": "no requests yet"}),
        }
    }

    pub fn write_request_preview(&self, name: &str, body: &Value) {
        if !self.cfg.debug || !self.cfg.log_requests {
            return;
        }
        if self.cfg.log_bodies {
            let _ = self.write_json(name, body);
        } else {
            let preview = json!({
                "model": body.get("model").cloned().unwrap_or(Value::Null),
                "stream": body.get("stream").cloned().unwrap_or(Value::Bool(false)),
                "messages_count": body.get("messages").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0),
                "tools_count": body.get("tools").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0),
            });
            let _ = self.write_json(name, &preview);
        }
    }

    pub fn write_json(&self, name: &str, value: &Value) -> std::io::Result<()> {
        let path = self.debug_path(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let masked = mask_json(value);
        fs::write(path, serde_json::to_vec_pretty(&masked).unwrap_or_default())
    }

    fn debug_path(&self, name: &str) -> PathBuf {
        self.cfg.data_dir.join("debug").join(name)
    }
}
