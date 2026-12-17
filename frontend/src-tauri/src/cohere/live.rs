//! Live recovery is owned by the serial transcription worker, not a WebView.
use once_cell::sync::Lazy;
use serde::Serialize;
use std::sync::{Mutex,atomic::{AtomicBool,Ordering}};
use tauri::{Emitter,Runtime};
#[derive(Clone,Default,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Status { pub phase:String,pub model:Option<String>,pub error:Option<String>,pub gaps:Vec<Gap> }
#[derive(Clone,Serialize)]
pub struct Gap {pub start:f64,pub end:f64,pub reason:String}
static STATE:Lazy<Mutex<Status>>=Lazy::new(||Mutex::new(Status::default()));
static RESTART:AtomicBool=AtomicBool::new(false);
static WAKE:tokio::sync::Notify=tokio::sync::Notify::const_new();
pub const QUEUE_CAPACITY:usize=64;
pub fn publish<R:Runtime>(app:&tauri::AppHandle<R>,phase:&str,error:Option<String>){
 let mut s=STATE.lock().unwrap_or_else(|e|e.into_inner());s.phase=phase.into();s.error=error;let _=app.emit("live-cohere-status",s.clone());
}
pub fn begin<R:Runtime>(app:&tauri::AppHandle<R>,model:String){
 RESTART.store(false,Ordering::SeqCst);*STATE.lock().unwrap_or_else(|e|e.into_inner())=Status{phase:"ready".into(),model:Some(model),..Default::default()};publish(app,"ready",None);
}
pub fn paused()->bool {STATE.lock().unwrap_or_else(|e|e.into_inner()).phase=="paused"}
fn append_gap(row:&Gap) {
 let path=crate::paths::install_data_root().join("live-transcription-gaps.jsonl");
 use std::io::Write;
 if std::fs::metadata(&path).is_ok_and(|m|m.len()>2*1024*1024){let _=std::fs::File::create(&path);}
 if let Ok(mut file)=std::fs::OpenOptions::new().create(true).append(true).open(path){let _=writeln!(file,"{}",serde_json::json!({"time":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),"start":row.start,"end":row.end,"reason":row.reason}));}
}
pub fn gap<R:Runtime>(app:&tauri::AppHandle<R>,start:f64,end:f64,reason:&str){
 let mut s=STATE.lock().unwrap_or_else(|e|e.into_inner());if s.gaps.len()==32{s.gaps.remove(0);}let row=Gap{start,end,reason:reason.into()};s.gaps.push(row.clone());let _=app.emit("live-cohere-status",s.clone());drop(s);tokio::task::spawn_blocking(move||append_gap(&row));
}
#[tauri::command]
pub fn get_live_cohere_status()->Status {STATE.lock().unwrap_or_else(|e|e.into_inner()).clone()}
#[tauri::command]
pub fn restart_live_cohere()->Result<(),String>{
 if !paused(){return Err("Live transcription is not waiting for recovery".into());}
 RESTART.store(true,Ordering::SeqCst);WAKE.notify_one();Ok(())
}
pub async fn wait_restart(finished:&AtomicBool)->bool{
 loop {if finished.load(Ordering::SeqCst){return false;}if RESTART.swap(false,Ordering::SeqCst){return true;}
 tokio::select!{_=WAKE.notified()=>{},_=tokio::time::sleep(std::time::Duration::from_millis(100))=>{}}
 }
}
pub async fn wait_finished(finished:&AtomicBool){
 while !finished.load(Ordering::SeqCst){tokio::time::sleep(std::time::Duration::from_millis(100)).await;}
}
/// Injectable orchestration used by the worker and fault-injection tests.
pub async fn recover_then<T,E,F>(reload:impl std::future::Future<Output=Result<(),E>>,retry:impl FnOnce()->F)->Result<T,E>
where F:std::future::Future<Output=Result<T,E>> {reload.await?;retry().await}
#[cfg(test)]mod tests{use super::*;
 #[tokio::test]async fn stop_releases_recovery_wait(){assert!(!wait_restart(&AtomicBool::new(true)).await);wait_finished(&AtomicBool::new(true)).await;}
 #[tokio::test]async fn recovery_waits_for_user_and_retries_only_once(){
   let finished=AtomicBool::new(false);RESTART.store(false,Ordering::SeqCst);
   assert!(tokio::time::timeout(std::time::Duration::from_millis(20),wait_restart(&finished)).await.is_err());
   STATE.lock().unwrap().phase="paused".into();restart_live_cohere().unwrap();assert!(wait_restart(&finished).await);
   STATE.lock().unwrap().phase="idle".into();assert!(restart_live_cohere().is_err());
   let calls=Mutex::new(Vec::new());
   let result:Result<(),&str>=recover_then(async{calls.lock().unwrap().push("reload");Ok(())},||async{calls.lock().unwrap().push("retry");Err("still failed")}).await;
   assert_eq!(result,Err("still failed"));assert_eq!(*calls.lock().unwrap(),vec!["reload","retry"]);
 }
 #[tokio::test]async fn queue_reports_overflow_and_keeps_queued_order(){
   let (tx,mut rx)=tokio::sync::mpsc::channel(QUEUE_CAPACITY);
   for i in 0..QUEUE_CAPACITY{tx.try_send(i).unwrap();}
   assert!(matches!(tx.try_send(999),Err(tokio::sync::mpsc::error::TrySendError::Full(999))));
   assert_eq!(rx.recv().await,Some(0));tx.try_send(999).unwrap();
   for i in 1..QUEUE_CAPACITY{assert_eq!(rx.recv().await,Some(i));}assert_eq!(rx.recv().await,Some(999));
 }
}
