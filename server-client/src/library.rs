//! Wire formats shared by the headless service and native clients.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssetPlan {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub audio_time: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub key: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub sha256: String,
    pub offset: u64,
    pub complete: bool,
    pub audio_time: Option<f64>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Content {
    #[serde(default)]
    pub transcripts: Vec<Value>,
    #[serde(default)]
    pub notes: Value,
    #[serde(default)]
    pub summary: Value,
    #[serde(default)]
    pub metadata: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportMeeting {
    pub recording_id: String,
    pub title: String,
    pub created_at: String,
    pub duration_seconds: f64,
    #[serde(default)]
    pub group_name: Option<String>,
    pub content: Content,
    #[serde(default)]
    pub assets: Vec<AssetPlan>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub duration_seconds: f64,
    pub revision: i64,
    pub group_id: Option<String>,
    pub status: String,
    #[serde(default)]
    pub content: Content,
    #[serde(default)]
    pub assets: Vec<Asset>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub metadata: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeetingPage {
    pub meetings: Vec<Meeting>,
    pub next: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditMeeting {
    pub revision: i64,
    pub title: String,
    pub group_id: Option<String>,
    pub content: Content,
}
