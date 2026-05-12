use serde_json::Value;

pub fn mask_secret(value: &str) -> String {
    let s = value.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.len() <= 8 {
        return "***".to_string();
    }
    format!("{}...{}", &s[..4], &s[s.len().saturating_sub(4)..])
}

pub fn mask_text(input: &str) -> String {
    let mut out = input.to_string();

    for marker in ["Authorization", "authorization", "Bearer", "api_key", "token", "cookie", "Cookie"] {
        if out.contains(marker) {
            out = replace_bearer_like(&out);
            break;
        }
    }

    out
}

fn replace_bearer_like(input: &str) -> String {
    let mut result = Vec::new();
    let mut prev = "";

    for part in input.split_whitespace() {
        if prev.eq_ignore_ascii_case("bearer") {
            result.push("***".to_string());
        } else if part.starts_with("eyJ") && part.len() > 24 {
            result.push("jwt-***".to_string());
        } else if part.starts_with("sk-") && part.len() > 16 {
            result.push("sk-***".to_string());
        } else {
            result.push(part.to_string());
        }
        prev = part;
    }

    result.join(" ")
}

pub fn mask_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                let key = k.to_ascii_lowercase();
                if key.contains("authorization")
                    || key.contains("cookie")
                    || key.contains("token")
                    || key.contains("api_key")
                    || key.contains("apikey")
                    || key.contains("secret")
                {
                    out.insert(k.clone(), Value::String("***".to_string()));
                } else {
                    out.insert(k.clone(), mask_json(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(mask_json).collect()),
        Value::String(s) => Value::String(mask_text(s)),
        other => other.clone(),
    }
}
