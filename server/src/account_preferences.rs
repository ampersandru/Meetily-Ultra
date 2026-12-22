//! Account display/summary preferences share the existing revisioned profile record.
//! Field patches commute for unrelated controls; capture/model activation stays device-owned.
use crate::{internal, ApiError, App};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use sqlx::Row;
pub fn routes() -> Router<App> {
    Router::new().route("/api/v1/account-preferences", get(read).patch(patch))
}
pub(crate) async fn load(app: &App, owner: &str) -> Result<Value, ApiError> {
    let row=sqlx::query("SELECT payload,revision FROM workspace_documents WHERE owner_id=? AND kind='preferences' AND id='profile'").bind(owner).fetch_optional(&app.db).await.map_err(internal)?;
    Ok(match row {
        Some(r) => {
            json!({"data":serde_json::from_str::<Value>(r.get("payload")).map_err(internal)?,"revision":r.get::<i64,_>("revision")})
        }
        None => json!({"data":{},"revision":0}),
    })
}
fn valid(data: &Value) -> bool {
    let Some(fields) = data.as_object() else {
        return false;
    };
    fields.len() <= 12
        && fields.iter().all(|(key, v)| match key.as_str() {
            "userName" => v.as_str().is_some_and(|s| s.chars().count() <= 200),
            "theme" => v
                .as_str()
                .is_some_and(|s| ["midnight", "vanilla", "charcoal", "deep-night"].contains(&s)),
            "summaryLanguage" => {
                v.is_null()
                    || v.as_str().is_some_and(|s| {
                        !s.is_empty()
                            && s.len() <= 24
                            && s.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
                    })
            }
            "transcriptLineLimit" => v.as_str().filter(|s|s.len()<=128).and_then(|s|serde_json::from_str::<Value>(s).ok()).is_some_and(|v|v["enabled"].is_boolean()&&v["minutes"].as_u64().is_some_and(|n|n>=1&&n<=9_007_199_254_740_991)),
            "leftAligned"
            | "hideSpeakerDots"
            | "hideGuest"
            | "transcriptScrubbing"
            | "wordTimestamps"
            | "cleanTranscript" => v.is_boolean(),
            _ => false,
        })
}
async fn read(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(load(&app, &user.id).await?))
}
async fn patch(
    State(app): State<App>,
    headers: HeaderMap,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if !valid(&patch) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_account_preferences",
        ));
    }
    let _guard = app.storage.lock().await;
    let old = load(&app, &user.id).await?;
    let mut data = old["data"].as_object().cloned().unwrap_or_default();
    data.extend(patch.as_object().unwrap().clone());
    if data.len() > 100 || serde_json::to_string(&data).map_err(internal)?.len() > 12_000 {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "account_preferences_too_large",
        ));
    }
    let revision = old["revision"].as_i64().unwrap_or(0) + 1;
    sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','profile',?,?) ON CONFLICT(owner_id,kind,id) DO UPDATE SET payload=excluded.payload,revision=excluded.revision").bind(&user.id).bind(Value::Object(data.clone()).to_string()).bind(revision).execute(&app.db).await.map_err(internal)?;
    Ok(Json(json!({"data":data,"revision":revision})))
}
/// Job admission snapshots this value; subsequent preference changes do not retarget work.
pub(crate) async fn summary_language(app: &App, owner: &str) -> Result<Option<String>, ApiError> {
    Ok(load(app, owner).await?["data"]["summaryLanguage"]
        .as_str()
        .map(str::to_owned))
}

pub(crate) async fn requested_language(
    app: &App,
    owner: &str,
    meeting: &str,
    explicit: Option<String>,
) -> Result<Option<String>, ApiError> {
    if explicit.is_some() {
        return Ok(explicit);
    }
    let saved:Option<Option<String>>=sqlx::query_scalar("SELECT CASE WHEN json_type(content,'$.metadata.summary_language')='text' THEN json_extract(content,'$.metadata.summary_language') END FROM library_meetings WHERE owner_id=? AND id=? AND deleted=0").bind(owner).bind(meeting).fetch_optional(&app.db).await.map_err(internal)?;
    if let Some(language) = saved.flatten().filter(|s| !s.is_empty()) {
        return Ok(Some(language));
    }
    summary_language(app, owner).await
}

pub(crate) async fn snapshot_defaults(
    app: &App,
    owner: &str,
    kind: &str,
    meeting: &str,
    raw: String,
) -> Result<String, ApiError> {
    if !["summary", "action_items"].contains(&kind) {
        return Ok(raw);
    }
    let Some(language) = requested_language(app, owner, meeting, None).await? else {
        return Ok(raw);
    };
    let mut p: crate::processing::Provider = serde_json::from_str(&raw).map_err(internal)?;
    if p.request["language"].is_null() {
        if !p.request.is_object() {
            p.request = json!({});
        }
        p.request["language"] = json!(language);
    }
    serde_json::to_string(&p).map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_theme_palette_round_trips_without_arbitrary_values() {
        for theme in ["midnight", "vanilla", "charcoal", "deep-night"] {
            assert!(valid(&json!({"theme": theme})));
        }
        assert!(!valid(&json!({"theme":"unknown"})));
    }

    #[tokio::test]
    async fn job_defaults_pin_language_without_replacing_explicit_language_or_prompt() {
        let tmp = tempfile::tempdir().unwrap();
        let app = App::open(&tmp.path().join("defaults.sqlite3"))
            .await
            .unwrap();
        app.bootstrap("admin", "synthetic-password".into())
            .await
            .unwrap();
        let owner: String = sqlx::query_scalar("SELECT id FROM users LIMIT 1")
            .fetch_one(&app.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','profile',?,1)").bind(&owner).bind(json!({"summaryLanguage":"es"}).to_string()).execute(&app.db).await.unwrap();
        let p = crate::processing::Provider {
            id: "summary".into(),
            kind: "summary".into(),
            protocol: "openai".into(),
            base_url: "http://127.0.0.1:1/v1".into(),
            model: "test".into(),
            api_key: None,
            idle_seconds: 0,
            options: json!({}),
            request: json!({"prompt":"Keep this"}),
        };
        let raw = serde_json::to_string(&p).unwrap();
        let value: Value = serde_json::from_str(
            &snapshot_defaults(&app, &owner, "summary", "m", raw)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(value["request"]["language"], "es");
        assert_eq!(value["request"]["prompt"], "Keep this");
        let mut explicit = value;
        explicit["request"]["language"] = json!("fr");
        let kept: Value = serde_json::from_str(
            &snapshot_defaults(&app, &owner, "summary", "m", explicit.to_string())
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(kept["request"]["language"], "fr");
        sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('m',?,'r','Test','2026-12-20',1,'ready',?,'hash')").bind(&owner).bind(json!({"transcripts":[],"metadata":{"summary_language":"de"}}).to_string()).execute(&app.db).await.unwrap();
        assert_eq!(
            requested_language(&app, &owner, "m", None)
                .await
                .unwrap()
                .as_deref(),
            Some("de")
        );
        assert_eq!(
            requested_language(&app, &owner, "m", Some("ja".into()))
                .await
                .unwrap()
                .as_deref(),
            Some("ja")
        );
        assert_eq!(
            requested_language(&app, "other-account", "m", None)
                .await
                .unwrap(),
            None
        );

        app.close().await;
    }
}

#[cfg(test)]
mod line_limit_tests {
 use super::*;
 #[test]
 fn line_limit_patch_is_bounded_and_preserves_numeric_validation(){
  assert!(valid(&json!({"transcriptLineLimit":"{\"enabled\":true,\"minutes\":2}"})));
  for value in ["{}","{\"enabled\":true,\"minutes\":0}","{\"enabled\":true,\"minutes\":1.5}"]{assert!(!valid(&json!({"transcriptLineLimit":value})));}
 }
}
