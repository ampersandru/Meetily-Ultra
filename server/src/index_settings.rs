//! Account-owned indexing policy, shared by browser, desktop and extraction workers.
use crate::{internal, ApiError, App};
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub semantic_search_enabled: bool,
    pub default_search_mode: String,
    pub document_enabled: bool,
    pub image_enabled: bool,
    pub video_enabled: bool,
    pub decode_device: String,
    pub gpu_device: String,
    pub cpu_fallback: bool,
    pub interval_seconds: u32,
    pub skip_similar: bool,
    pub ocr_enabled: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            semantic_search_enabled: true,
            default_search_mode: "hybrid".into(),
            document_enabled: true,
            image_enabled: true,
            video_enabled: false,
            decode_device: "auto".into(),
            gpu_device: String::new(),
            cpu_fallback: true,
            interval_seconds: 30,
            skip_similar: true,
            ocr_enabled: true,
        }
    }
}
impl Settings {
    pub fn allows(&self, name: &str, kind: &str) -> bool {
        let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if kind == "video" || ["mp4", "webm", "mkv", "mov", "avi"].contains(&ext.as_str()) {
            self.video_enabled && self.ocr_enabled
        } else if kind == "image"
            || ["png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp"].contains(&ext.as_str())
        {
            self.image_enabled && self.ocr_enabled
        } else {
            self.document_enabled
        }
    }
    pub fn valid(&self) -> bool {
        ["auto", "cpu", "gpu"].contains(&self.decode_device.as_str())
            && self.gpu_device.len() <= 32
            && self
                .gpu_device
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b':')
            && (1..=60).contains(&self.interval_seconds)
            && ["hybrid", "keyword", "semantic"].contains(&self.default_search_mode.as_str())
    }
}
pub async fn load(app: &App, owner: &str) -> Result<Settings, ApiError> {
    let raw:Option<String>=sqlx::query_scalar("SELECT payload FROM workspace_documents WHERE owner_id=? AND kind='preferences' AND id='indexing'").bind(owner).fetch_optional(&app.db).await.map_err(internal)?;
    raw.map(|r| serde_json::from_str(&r).map_err(internal))
        .unwrap_or_else(|| Ok(Settings::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_policy_and_limits() {
        let mut s = Settings::default();
        assert!(!s.allows("clip.mp4", "attachment"));
        assert!(s.allows("report.csv", "attachment"));
        s.video_enabled = true;
        assert!(s.allows("clip.mp4", "video"));
        s.ocr_enabled = false;
        assert!(!s.allows("clip.mp4", "video"));
        s.document_enabled = false;
        assert!(!s.allows("report.csv", "attachment"));
        s.interval_seconds = 0;
        assert!(!s.valid());
    }
}
