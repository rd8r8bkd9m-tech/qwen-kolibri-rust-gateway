use axum::{body::Body, http::{HeaderMap, Response}};
use std::net::SocketAddr;

use crate::config::Config;

pub fn is_authorized(headers: &HeaderMap, remote: Option<SocketAddr>, cfg: &Config) -> bool {
    let expected = format!("Bearer {}", cfg.local_api_key);

    if let Some(value) = headers.get(axum::http::header::AUTHORIZATION) {
        if let Ok(raw) = value.to_str() {
            if raw.trim() == expected {
                return true;
            }
        }
    }

    if let Some(value) = headers.get("x-api-key") {
        if let Ok(raw) = value.to_str() {
            if raw.trim() == cfg.local_api_key {
                return true;
            }
        }
    }

    if cfg.allow_localhost_no_auth {
        if let Some(addr) = remote {
            return addr.ip().is_loopback();
        }
    }

    false
}

pub fn unauthorized() -> Response<Body> {
    let body = r#"{"error":{"message":"Missing or invalid Authorization header","type":"authentication_error","code":"unauthorized"}}"#;
    Response::builder()
        .status(401)
        .header("content-type", "application/json; charset=utf-8")
        .body(Body::from(body))
        .expect("unauthorized response")
}
