use serde_json::{json, Value};
use std::path::PathBuf;
fn scan(mut roots: Vec<PathBuf>) -> Value {
    roots = roots
        .into_iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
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
    json!({"totalBytes":bytes,"files":files,"incomplete":partial})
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
}
