//! Normalize provider JSON, desktop sections and markdown into desktop list buckets.
use serde_json::{json, Value};
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        Value::Object(o) => o
            .get("blocks")
            .or(o.get("content"))
            .or(o.get("text"))
            .map(text)
            .unwrap_or_default(),
        _ => String::new(),
    }
}
fn clean(s: &str) -> String {
    s.trim()
        .trim_start_matches(['-', '*', '•', ' '])
        .replace("**", "")
        .trim()
        .to_owned()
}
pub fn preview(summary: &Value) -> Value {
    let mut value = summary.clone();
    for _ in 0..4 {
        if let Some(s) = value.as_str() {
            let s = s
                .trim()
                .trim_start_matches("```json")
                .trim_start_matches("```")
                .trim_end_matches("```")
                .trim();
            if let Ok(parsed) = serde_json::from_str::<Value>(s) {
                value = parsed;
                continue;
            }
        }
        break;
    }
    let mut brief = String::new();
    let mut tags = vec![];
    if let Some(obj) = value.as_object() {
        brief = obj
            .get("brief")
            .or(obj.get("overview"))
            .or(obj.get("summary"))
            .map(text)
            .unwrap_or_default();
        if let Some(v) = obj.get("tags").or(obj.get("topics")) {
            if let Some(items) = v.as_array() {
                tags = items.iter().map(text).collect()
            } else if let Some(blocks) = v["blocks"].as_array() {
                tags = blocks.iter().map(text).collect()
            }
        }
        for (k, v) in obj {
            let label = format!("{} {}", k, v["title"].as_str().unwrap_or("")).to_lowercase();
            if brief.is_empty() && (label.contains("summary") || label.contains("overview")) {
                brief = text(v)
            }
            if tags.is_empty() && (label.contains("topic") || label.contains("tags")) {
                if let Some(blocks) = v["blocks"].as_array() {
                    tags = blocks.iter().map(text).collect()
                }
            }
        }
    }
    let markdown = value["markdown"]
        .as_str()
        .or(value.as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| text(&value));
    let mut topics = false;
    let mut paragraphs = vec![];
    for line in markdown.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            let h = line.trim_start_matches('#').trim().to_lowercase();
            topics = h.contains("topic") || h == "tags";
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if topics {
            tags.push(clean(line))
        } else {
            paragraphs.push(clean(line))
        }
    }
    if brief.trim().is_empty() {
        brief = paragraphs.into_iter().take(3).collect::<Vec<_>>().join(" ");
    }
    let mut seen = std::collections::HashSet::new();
    tags = tags
        .into_iter()
        .map(|s| clean(&s))
        .filter(|s| !s.is_empty() && seen.insert(s.to_lowercase()))
        .take(6)
        .map(|s| s.chars().take(64).collect())
        .collect();
    json!({"summary":{"title":"Summary","blocks":[{"content":brief.chars().take(1000).collect::<String>()}]},"topics":{"title":"Topics","blocks":tags.into_iter().map(|s:String|json!({"content":s})).collect::<Vec<_>>()}})
}
pub fn decode(raw: &str) -> Value {
    let s = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    serde_json::from_str(s).unwrap_or_else(|_| json!(raw))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supports_actual_provider_formats() {
        for raw in [
            json!({"markdown":"## Summary\nPlanning.\n## Key Topics\n- Roadmap"}),
            json!({"Overview":{"title":"Summary","blocks":[{"content":"Planning."}]},"Topics":{"title":"Topics","blocks":[{"content":"Roadmap"}]}}),
            json!({"brief":"Planning.","tags":["Roadmap"],"markdown":"Long version"}),
        ] {
            let p = preview(&raw);
            assert!(!p["summary"]["blocks"][0]["content"]
                .as_str()
                .unwrap()
                .is_empty());
            assert_eq!(p["topics"]["blocks"][0]["content"], "Roadmap");
        }
    }
}
