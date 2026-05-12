use serde::Serialize;

use crate::config::Config;

#[derive(Clone, Debug, Serialize)]
pub struct ModelRoute {
    pub requested_model: String,
    pub upstream_model: String,
    pub session_key: String,
}

pub fn split_model_suffix(raw_model: Option<&str>, cfg: &Config) -> ModelRoute {
    let requested = raw_model
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.upstream_default_model)
        .to_string();

    let (base, suffix) = if cfg.allow_model_suffix {
        match requested.split_once('#') {
            Some((base, suffix)) => (base.trim().to_string(), Some(suffix.trim().to_string())),
            None => (requested.clone(), None),
        }
    } else {
        (requested.clone(), None)
    };

    let upstream_model = normalize_upstream_model(&base, cfg.strip_qwen_prefix);
    let session_key = suffix
        .as_deref()
        .map(sanitize_session_key)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| sanitize_session_key(&cfg.default_session));

    ModelRoute {
        requested_model: requested,
        upstream_model,
        session_key,
    }
}

pub fn normalize_upstream_model(model: &str, strip_qwen_prefix: bool) -> String {
    let raw = model.trim();
    if strip_qwen_prefix && raw.starts_with("qwen/") {
        raw.trim_start_matches("qwen/").to_string()
    } else {
        raw.to_string()
    }
}

pub fn sanitize_session_key(value: &str) -> String {
    let mut out = String::new();
    for ch in value.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '/' | '\\' | ':' | '#') {
            out.push('-');
        }
    }

    while out.contains("--") {
        out = out.replace("--", "-");
    }

    out.trim_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn cfg() -> Config {
        Config::from_env()
    }

    #[test]
    fn split_plain_model() {
        let cfg = cfg();
        let route = split_model_suffix(Some("qwen3.6-plus"), &cfg);
        assert_eq!(route.upstream_model, "qwen3.6-plus");
        assert_eq!(route.session_key, "default");
    }

    #[test]
    fn split_suffixed_model() {
        let cfg = cfg();
        let route = split_model_suffix(Some("qwen3.6-plus#Project_A"), &cfg);
        assert_eq!(route.upstream_model, "qwen3.6-plus");
        assert_eq!(route.session_key, "project_a");
    }

    #[test]
    fn split_qwen_prefixed_model() {
        let cfg = cfg();
        let route = split_model_suffix(Some("qwen/qwen3.6-plus#demo"), &cfg);
        assert_eq!(route.upstream_model, "qwen3.6-plus");
        assert_eq!(route.session_key, "demo");
    }
}
