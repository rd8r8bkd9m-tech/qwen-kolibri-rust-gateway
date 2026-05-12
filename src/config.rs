use serde_json::Value;
use std::{env, net::SocketAddr, path::PathBuf};

#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub local_api_key: String,
    pub allow_localhost_no_auth: bool,
    pub upstream_base_url: String,
    pub upstream_api_key: String,
    pub upstream_default_model: String,
    pub upstream_extra_body: Value,
    pub enable_thinking: bool,
    pub enable_web_search: bool,
    pub web_search_field: Option<String>,
    pub allow_model_suffix: bool,
    pub default_session: String,
    pub strip_qwen_prefix: bool,
    pub debug: bool,
    pub log_requests: bool,
    pub log_bodies: bool,
    pub data_dir: PathBuf,
}

impl Config {
    pub fn from_env() -> Self {
        dotenvy::dotenv().ok();

        let host = env_value("HOST", "127.0.0.1");
        let port = env_value("PORT", "8787").parse::<u16>().unwrap_or(8787);
        let local_api_key = env_value("LOCAL_API_KEY", "local-proxy-key-2026");
        let allow_localhost_no_auth = env_bool("ALLOW_LOCALHOST_NO_AUTH", false);

        let upstream_base_url = trim_right_slash(&env_value(
            "UPSTREAM_BASE_URL",
            "",
        ));
        let upstream_api_key = env_value("UPSTREAM_API_KEY", "");
        let upstream_default_model = env_value("UPSTREAM_DEFAULT_MODEL", "qwen3.6-plus");

        let upstream_extra_body = env::var("UPSTREAM_EXTRA_BODY_JSON")
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .unwrap_or_else(|| Value::Object(Default::default()));

        let enable_thinking = env_bool("KOLIBRI_ENABLE_THINKING", false);
        let enable_web_search = env_bool("KOLIBRI_ENABLE_WEB_SEARCH", false);
        let web_search_field = env::var("KOLIBRI_WEB_SEARCH_FIELD")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let allow_model_suffix = env_bool("KOLIBRI_ALLOW_MODEL_SUFFIX", true);
        let default_session = env_value("KOLIBRI_DEFAULT_SESSION", "default");
        let strip_qwen_prefix = env_bool("KOLIBRI_STRIP_QWEN_PREFIX", true);

        let debug = env_bool("KOLIBRI_DEBUG", true);
        let log_requests = env_bool("KOLIBRI_LOG_REQUESTS", false);
        let log_bodies = env_bool("KOLIBRI_LOG_BODIES", false);
        let data_dir = PathBuf::from(env_value("DATA_DIR", "local-data"));

        Self {
            host,
            port,
            local_api_key,
            allow_localhost_no_auth,
            upstream_base_url,
            upstream_api_key,
            upstream_default_model,
            upstream_extra_body,
            enable_thinking,
            enable_web_search,
            web_search_field,
            allow_model_suffix,
            default_session,
            strip_qwen_prefix,
            debug,
            log_requests,
            log_bodies,
            data_dir,
        }
    }

    pub fn bind_addr(&self) -> SocketAddr {
        format!("{}:{}", self.host, self.port)
            .parse::<SocketAddr>()
            .unwrap_or_else(|_| "127.0.0.1:8787".parse().expect("static socket addr"))
    }

    pub fn base_url(&self) -> String {
        format!("http://{}:{}/v1", self.host, self.port)
    }
}

fn env_value(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn env_bool(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        Err(_) => default,
    }
}

fn trim_right_slash(value: &str) -> String {
    value.trim_end_matches('/').to_string()
}
