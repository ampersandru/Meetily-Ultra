//! Executable/model paths come only from deployment configuration, never HTTP.
use crate::processing::Provider;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::process::{Child, Command};
#[derive(Clone, Default)]
pub struct Runtimes {
    inner: Arc<Mutex<HashMap<String, Entry>>>,
}
struct Entry {
    child: Child,
    pins: usize,
    last_used: Instant,
    idle: Duration,
    signature: String,
}
pub struct Lease {
    manager: Runtimes,
    key: String,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut entries) = self.manager.inner.lock() {
            if let Some(e) = entries.get_mut(&self.key) {
                e.pins = e.pins.saturating_sub(1);
                e.last_used = Instant::now();
            }
        }
    }
}
impl Runtimes {
    pub async fn acquire(&self, p: &Provider) -> Result<Option<Lease>, String> {
        let variable = match p.protocol.as_str() {
            "ollama" => "MEETILY_OLLAMA_BIN",
            "whisper_cpp" => "MEETILY_WHISPER_BIN",
            _ => return Ok(None),
        };
        let Ok(program) = std::env::var(variable) else {
            return Ok(None);
        };
        let url = reqwest::Url::parse(&p.base_url).map_err(|_| "invalid_runtime_url")?;
        if url.scheme() != "http" || !matches!(url.host_str(), Some("127.0.0.1" | "localhost")) {
            return Err("managed_runtime_requires_http_loopback".into());
        }
        let port = url
            .port()
            .filter(|p| *p >= 1024)
            .ok_or("managed_runtime_requires_unprivileged_explicit_port")?;
        let key = p.protocol.clone();
        let signature = if p.protocol == "ollama" {
            p.base_url.clone()
        } else {
            format!("{}|{}", p.base_url, p.model)
        };
        {
            let mut entries = self.inner.lock().map_err(|_| "runtime_owner_unavailable")?;
            if let Some(e) = entries.get_mut(&key) {
                if e.child
                    .try_wait()
                    .map_err(|_| "runtime_status_failed")?
                    .is_some()
                {
                    entries.remove(&key);
                }
            }
            if let Some(e) = entries.get(&key) {
                if e.signature != signature {
                    return Err("unload_previous_runtime_before_changing_model_or_address".into());
                }
            }
            if !entries.contains_key(&key) {
                let mut c = Command::new(program);
                c.kill_on_drop(true)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if p.protocol == "ollama" {
                    c.env("OLLAMA_MAX_LOADED_MODELS", "1")
                        .env("OLLAMA_NUM_PARALLEL", "1")
                        .arg("serve")
                        .env("OLLAMA_HOST", format!("127.0.0.1:{port}"));
                } else {
                    let model = std::env::var("MEETILY_WHISPER_MODEL")
                        .map_err(|_| "managed_whisper_model_not_configured")?;
                    c.args([
                        "--host",
                        "127.0.0.1",
                        "--port",
                        &port.to_string(),
                        "--model",
                        &model,
                        "--convert",
                    ]);
                    if std::env::var("MEETILY_WHISPER_DEVICE").as_deref() == Ok("cpu") {
                        c.arg("--no-gpu");
                    }
                }
                #[cfg(windows)]
                c.creation_flags(0x08000000);
                let child = c.spawn().map_err(|_| "managed_runtime_start_failed")?;
                entries.insert(
                    key.clone(),
                    Entry {
                        child,
                        pins: 0,
                        last_used: Instant::now(),
                        idle: Duration::from_secs(p.idle_seconds as u64),
                        signature,
                    },
                );
            }
            let e = entries.get_mut(&key).unwrap();
            e.pins += 1;
            e.idle = Duration::from_secs(p.idle_seconds as u64);
        }
        let lease = Lease {
            manager: self.clone(),
            key,
        };
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|_| "runtime_probe_failed")?;
        for _ in 0..60 {
            let path = if p.protocol == "ollama" {
                "api/version"
            } else {
                "health"
            };
            if client
                .get(format!("{}/{path}", p.base_url))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success())
            {
                return Ok(Some(lease));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Err("managed_runtime_readiness_timeout".into())
    }
    pub fn status(&self) -> Value {
        match self.inner.lock(){Ok(entries)=>Value::Array(entries.iter().map(|(key,e)|json!({"engine":key,"pid":e.child.id(),"active_jobs":e.pins,"idle_seconds":e.idle.as_secs(),"device":"backend-selected; qualify on host"})).collect()),Err(_)=>json!([])}
    }
    pub fn unload(&self) -> Result<(), String> {
        let mut entries = self.inner.lock().map_err(|_| "runtime_owner_unavailable")?;
        if entries.values().any(|e| e.pins > 0) {
            return Err("runtime_in_use".into());
        }
        for e in entries.values_mut() {
            e.child.start_kill().map_err(|_| "runtime_stop_failed")?;
        }
        Ok(())
    }
    pub fn tick(&self) {
        if let Ok(mut entries) = self.inner.lock() {
            entries.retain(|_, e| {
                if e.child.try_wait().ok().flatten().is_some() {
                    return false;
                }
                if e.pins == 0 && e.last_used.elapsed() >= e.idle {
                    let _ = e.child.start_kill();
                }
                true
            });
        }
    }
    pub async fn shutdown(&self) {
        let children = if let Ok(mut entries) = self.inner.lock() {
            entries.drain().map(|(_, e)| e.child).collect::<Vec<_>>()
        } else {
            vec![]
        };
        for mut child in children {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Launched only as an isolated child by the runtime ownership test"]
    fn child_process() {
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
    #[tokio::test]
    async fn pinned_runtime_rejects_unload_and_is_reaped_after_idle_release() {
        let manager = Runtimes::default();
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "runtime::tests::child_process",
                "--ignored",
                "--nocapture",
            ])
            .kill_on_drop(true)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        manager.inner.lock().unwrap().insert(
            "fixture".into(),
            Entry {
                child,
                pins: 1,
                last_used: Instant::now(),
                idle: Duration::ZERO,
                signature: "fixture".into(),
            },
        );
        let lease = Lease {
            manager: manager.clone(),
            key: "fixture".into(),
        };
        assert!(manager.unload().is_err());
        manager.tick();
        assert_eq!(manager.inner.lock().unwrap().len(), 1);
        drop(lease);
        for _ in 0..40 {
            manager.tick();
            if manager.inner.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(manager.inner.lock().unwrap().is_empty());
        manager.shutdown().await;
    }
}
