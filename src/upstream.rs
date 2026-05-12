use axum::{body::Body, http::{HeaderMap, HeaderValue, Response, StatusCode}};
use bytes::Bytes;
use futures_util::TryStreamExt;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Instant;
use uuid::Uuid;

use crate::{config::Config, debug::{DebugStore, LastDebug}, model_routing::{split_model_suffix, ModelRoute}};

#[derive(Clone)]
pub struct UpstreamClient {
    cfg: Config,
    client: Client,
    debug: DebugStore,
}

impl UpstreamClient {
    pub fn new(cfg: Config, debug: DebugStore) -> Self {
        let client = Client::builder()
            .no_proxy()
            .build()
            .expect("reqwest client");
        Self { cfg, client, debug }
    }

    pub async fn proxy_models(&self) -> Response<Body> {
        let started = Instant::now();
        let request_id = Uuid::new_v4().to_string();
        let url = format!("{}/models", self.cfg.upstream_base_url);
        let dbg = LastDebug::new(request_id, url.clone());

        let result = self.client
            .get(&url)
            .bearer_auth(&self.cfg.upstream_api_key)
            .send()
            .await;

        match result {
            Ok(resp) => {
                let status = resp.status();
                let headers = clone_json_headers(resp.headers());
                let bytes = resp.bytes().await.unwrap_or_else(|_| Bytes::from_static(b"{}"));
                self.debug.set_last(dbg.finish(status.as_u16(), started)).await;
                build_response(status, headers, Body::from(bytes))
            }
            Err(err) => {
                self.debug.set_last(dbg.fail(err.to_string(), started)).await;
                error_response(StatusCode::BAD_GATEWAY, format!("upstream /models failed: {err}"))
            }
        }
    }

    pub async fn proxy_chat_completions(&self, body_bytes: Bytes) -> Response<Body> {
        let started = Instant::now();
        let request_id = Uuid::new_v4().to_string();
        let url = format!("{}/chat/completions", self.cfg.upstream_base_url);

        let mut dbg = LastDebug::new(request_id, url.clone());

        let mut body: Value = match serde_json::from_slice(&body_bytes) {
            Ok(value) => value,
            Err(err) => {
                let failed = dbg.fail(format!("invalid JSON body: {err}"), started);
                self.debug.set_last(failed).await;
                return error_response(StatusCode::BAD_REQUEST, format!("invalid JSON body: {err}"));
            }
        };

        let route = route_and_rewrite_body(&mut body, &self.cfg);
        let stream = body.get("stream").and_then(Value::as_bool).unwrap_or(false);
        dbg = dbg.with_route(&route, stream);

        apply_feature_flags(&mut body, &self.cfg);
        self.debug.write_request_preview("last-request.json", &body);

        let result = self.client
            .post(&url)
            .bearer_auth(&self.cfg.upstream_api_key)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await;

        match result {
            Ok(resp) => {
                let status = resp.status();
                if stream {
                    let mut headers = clone_sse_headers(resp.headers());
                    headers.insert("x-kolibri-session", header_value(&route.session_key));
                    headers.insert("x-kolibri-upstream-model", header_value(&route.upstream_model));
                    let stream = resp
                        .bytes_stream()
                        .map_err(std::io::Error::other);
                    self.debug.set_last(dbg.finish(status.as_u16(), started)).await;
                    build_response(status, headers, Body::from_stream(stream))
                } else {
                    let headers = clone_json_headers(resp.headers());
                    let bytes = resp.bytes().await.unwrap_or_else(|_| Bytes::from_static(b"{}"));
                    let bytes = maybe_guard_toolcalls_in_content(bytes);
                    self.debug.set_last(dbg.finish(status.as_u16(), started)).await;
                    build_response(status, headers, Body::from(bytes))
                }
            }
            Err(err) => {
                self.debug.set_last(dbg.fail(err.to_string(), started)).await;
                error_response(StatusCode::BAD_GATEWAY, format!("upstream chat/completions failed: {err}"))
            }
        }
    }
}

fn route_and_rewrite_body(body: &mut Value, cfg: &Config) -> ModelRoute {
    let requested = body.get("model").and_then(Value::as_str);
    let route = split_model_suffix(requested, cfg);
    if let Value::Object(map) = body {
        map.insert("model".to_string(), Value::String(route.upstream_model.clone()));
    }
    route
}

fn apply_feature_flags(body: &mut Value, cfg: &Config) {
    let Some(map) = body.as_object_mut() else { return; };

    if cfg.enable_thinking {
        map.insert("enable_thinking".to_string(), Value::Bool(true));
    }

    if cfg.enable_web_search {
        if let Some(field) = &cfg.web_search_field {
            map.insert(field.clone(), Value::Bool(true));
        }
    }

    if let Value::Object(extra) = &cfg.upstream_extra_body {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
    }
}

fn clone_json_headers(headers: &reqwest::header::HeaderMap) -> HeaderMap {
    let mut out = HeaderMap::new();
    let content_type = headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json; charset=utf-8");
    out.insert("content-type", header_value(content_type));
    out.insert("access-control-allow-origin", HeaderValue::from_static("*"));
    out
}

fn clone_sse_headers(headers: &reqwest::header::HeaderMap) -> HeaderMap {
    let mut out = HeaderMap::new();
    let content_type = headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/event-stream; charset=utf-8");
    out.insert("content-type", header_value(content_type));
    out.insert("cache-control", HeaderValue::from_static("no-cache"));
    out.insert("connection", HeaderValue::from_static("keep-alive"));
    out.insert("access-control-allow-origin", HeaderValue::from_static("*"));
    out
}

fn header_value(value: &str) -> HeaderValue {
    HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn build_response(status: reqwest::StatusCode, headers: HeaderMap, body: Body) -> Response<Body> {
    let mut builder = Response::builder().status(StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY));
    for (name, value) in headers.iter() {
        builder = builder.header(name.clone(), value.clone());
    }
    builder.body(body).expect("response")
}

pub fn error_response(status: StatusCode, message: impl Into<String>) -> Response<Body> {
    let body = json!({
        "error": {
            "message": message.into(),
            "type": "gateway_error",
            "code": status.as_u16()
        }
    });
    Response::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .body(Body::from(body.to_string()))
        .expect("error response")
}

fn maybe_guard_toolcalls_in_content(bytes: Bytes) -> Bytes {
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return bytes;
    };

    let mut changed = false;
    if let Some(choices) = value.get_mut("choices").and_then(Value::as_array_mut) {
        for choice in choices {
            let Some(msg) = choice.get_mut("message").and_then(Value::as_object_mut) else {
                continue;
            };
            let Some(content) = msg.get("content").and_then(Value::as_str) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<Value>(content.trim()) else {
                continue;
            };
            let Some(raw_calls) = parsed.get("tool_calls").and_then(Value::as_array) else {
                continue;
            };

            let calls: Vec<Value> = raw_calls
                .iter()
                .enumerate()
                .filter_map(|(idx, call)| normalize_raw_tool_call(idx, call))
                .collect();

            if calls.is_empty() {
                continue;
            }

            msg.insert("content".to_string(), Value::Null);
            msg.insert("tool_calls".to_string(), Value::Array(calls));
            if let Some(obj) = choice.as_object_mut() {
                obj.insert("finish_reason".to_string(), Value::String("tool_calls".to_string()));
            }
            changed = true;
        }
    }

    if changed {
        Bytes::from(serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec()))
    } else {
        bytes
    }
}

fn normalize_raw_tool_call(idx: usize, call: &Value) -> Option<Value> {
    let name = call
        .get("function")
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
        .or_else(|| call.get("name").and_then(Value::as_str))?;

    let args = call
        .get("function")
        .and_then(|f| f.get("arguments"))
        .or_else(|| call.get("arguments"))
        .cloned()
        .unwrap_or_else(|| json!({}));

    let args_string = if let Some(s) = args.as_str() {
        s.to_string()
    } else {
        args.to_string()
    };

    Some(json!({
        "id": call.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("call_kolibri_{}", idx)),
        "type": "function",
        "function": {
            "name": name,
            "arguments": args_string
        }
    }))
}
