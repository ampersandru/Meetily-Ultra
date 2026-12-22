use serde_json::{json, Value};
use std::path::PathBuf;
fn scan(mut roots: Vec<PathBuf>) -> Value {
    roots = roots
        .into_iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    let models = roots.first().map(|p| p.join("models"));
    let recordings = roots.get(1).cloned();
    let (mut app_bytes, mut model_bytes, mut recording_bytes) = (0u64, 0u64, 0u64);
    roots.sort_by_key(|p| p.components().count());
    let mut unique: Vec<PathBuf> = vec![];
    for p in roots {
        if !unique.iter().any(|r| p.starts_with(r)) {
            unique.push(p);
        }
    }
    let mut stack = unique;
    let (mut bytes, mut files, mut partial) = (0u64, 0u64, false);
    let mut visited = 0;
    while let Some(p) = stack.pop() {
        visited += 1;
        if visited >= 200000 {
            partial = true;
            break;
        }
        let Ok(m) = std::fs::symlink_metadata(&p) else {
            partial = true;
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_file() {
            files += 1;
            bytes = bytes.saturating_add(m.len());
            if models.as_ref().is_some_and(|root| p.starts_with(root)) {
                model_bytes = model_bytes.saturating_add(m.len());
            } else if recordings.as_ref().is_some_and(|root| p.starts_with(root)) {
                recording_bytes = recording_bytes.saturating_add(m.len());
            } else {
                app_bytes = app_bytes.saturating_add(m.len());
            }
        } else if m.is_dir() {
            match std::fs::read_dir(p) {
                Ok(entries) => {
                    for e in entries {
                        match e {
                            Ok(e) => {
                                if stack.len() >= 20000 {
                                    partial = true;
                                    break;
                                }
                                stack.push(e.path());
                            }
                            Err(_) => partial = true,
                        }
                    }
                }
                Err(_) => partial = true,
            }
        }
    }
    json!({"totalBytes":bytes,"appDataBytes":app_bytes,"modelsBytes":model_bytes,"recordingsBytes":recording_bytes,"files":files,"incomplete":partial})
}
#[tauri::command]
pub async fn get_local_storage_usage(app: tauri::AppHandle) -> Result<Value, String> {
    let recordings = crate::audio::recording_preferences::recordings_folder_for_import(&app)
        .map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || scan(vec![crate::paths::install_data_root(), recordings]))
        .await
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    #[test]
    fn overlapping_roots_are_not_double_counted() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("recordings");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("fixture"), b"1234").unwrap();
        let v = super::scan(vec![d.path().to_path_buf(), sub]);
        assert_eq!(v["totalBytes"], 4);
        assert_eq!(v["files"], 1);
    }

    #[test]
    fn categories_are_disjoint_and_total_matches_breakdown(){
        let d=tempfile::tempdir().unwrap();let app=d.path();let models=app.join("models");let recordings=app.join("recordings");std::fs::create_dir(&models).unwrap();std::fs::create_dir(&recordings).unwrap();
        std::fs::write(app.join("db"),b"12").unwrap();std::fs::write(models.join("model"),b"1234").unwrap();std::fs::write(recordings.join("audio"),b"123").unwrap();
        let v=super::scan(vec![app.to_path_buf(),recordings]);assert_eq!(v["totalBytes"],9);assert_eq!(v["appDataBytes"],2);assert_eq!(v["modelsBytes"],4);assert_eq!(v["recordingsBytes"],3);
    }
}
