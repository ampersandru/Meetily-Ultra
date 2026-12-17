use meetily_server::{sqlite_temp, App};
use std::{
    fs,
    path::PathBuf,
    process::Command,
};
use uuid::Uuid;

fn unique_test_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meetily-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create test dir");
    dir
}

fn cleanup_test_dir(root:&std::path::Path){
 let resolved=root.canonicalize().expect("resolve owned fixture");let parent=std::env::temp_dir().canonicalize().expect("resolve temp parent");
 assert_eq!(resolved.parent(),Some(parent.as_path()));assert!(resolved.file_name().unwrap().to_string_lossy().starts_with("meetily-"));let mut last=None;for _ in 0..20{match fs::remove_dir_all(&resolved){Ok(())=>return,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return,Err(e)=>last=Some(e)}std::thread::sleep(std::time::Duration::from_millis(25));}panic!("clean owned fixture: {:?}",last);
}

#[test]
fn default_controlled_temp_creates_probes_and_preserves_existing_files() {
    let root = unique_test_dir("default-tmp");
    let temp_dir = sqlite_temp::resolve_temp_dir(&root, None);
    fs::create_dir_all(&temp_dir).expect("create subdir");
    let sentinel = temp_dir.join("keep-me.txt");
    fs::write(&sentinel, b"keep").expect("write sentinel");

    let prepared = sqlite_temp::prepare_temp_dir(&temp_dir).expect("prepare temp dir");
    assert_eq!(prepared, temp_dir);
    assert!(sentinel.exists(), "existing file must not be removed");
    let entries: Vec<_> = fs::read_dir(&temp_dir)
        .expect("read temp dir")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["keep-me.txt".to_string()]);

    cleanup_test_dir(&root);
}

#[test]
fn rejects_file_path_as_temp_dir() {
    let root = unique_test_dir("file-as-tmp");
    let file_path = root.join("not-a-dir");
    fs::write(&file_path, b"x").expect("write file");

    let err = sqlite_temp::prepare_temp_dir(&file_path).expect_err("file path must fail");
    assert!(err.contains("not a directory"));

    cleanup_test_dir(&root);
}

#[cfg(unix)]
#[test]
fn rejects_unwritable_temp_dir() {
    use std::os::unix::fs::PermissionsExt;
    // Root ignores mode bits, so skip only if running as uid 0.
    let root = unique_test_dir("ro-tmp");
    let ro_dir = root.join("readonly");
    fs::create_dir_all(&ro_dir).expect("create ro dir");
    fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o500)).expect("chmod 500");

    let probe = sqlite_temp::prepare_temp_dir(&ro_dir);
    // Restore permissions before cleanup.
    let _ = fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o700));
    cleanup_test_dir(&root);

    if std::env::var("USER").as_deref() != Ok("root") {
        assert!(probe.is_err(), "unwritable directory must fail probe");
    }
}

#[tokio::test]
async fn synthetic_db_opens_with_controlled_temp_dir() {
    let root = unique_test_dir("synthetic-db");
    let prepared = sqlite_temp::prepare_temp_dir(&sqlite_temp::resolve_temp_dir(&root, None))
        .expect("prepare temp dir");
    assert!(prepared.is_dir());

    let app = App::open(&root.join("server.sqlite3"))
        .await
        .expect("open synthetic sqlite db");
    assert!(!app.has_users().await.expect("inspect users"));
    app.close().await;
    drop(app);

    cleanup_test_dir(&root);
}

#[test]
fn binary_version_does_not_require_data_or_temp_dir() {
    let bin = env!("CARGO_BIN_EXE_meetily-server");
    let root = unique_test_dir("version-check");
    let bad_file = root.join("bad-tmp");
    fs::write(&bad_file, b"x").expect("write bad file");

    let out = Command::new(bin)
        .arg("--version")
        .env("MEETILY_DATA_DIR", root.join("never-created"))
        .env("MEETILY_SQLITE_TMPDIR", &bad_file)
        .output()
        .expect("run --version");
    assert!(out.status.success());
    assert!(!root.join("never-created").exists());

    cleanup_test_dir(&root);
}

#[test]
fn binary_startup_fails_fast_on_invalid_sqlite_temp_override() {
    let bin = env!("CARGO_BIN_EXE_meetily-server");
    let root = unique_test_dir("invalid-override");
    let bad_file = root.join("not-a-dir");
    fs::write(&bad_file, b"x").expect("write bad file");

    let out = Command::new(bin)
        .env("MEETILY_DATA_DIR", root.join("data"))
        .env("MEETILY_SQLITE_TMPDIR", &bad_file)
        .output()
        .expect("run server with invalid temp override");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not a directory"), "unexpected stderr: {stderr}");

    cleanup_test_dir(&root);
}
