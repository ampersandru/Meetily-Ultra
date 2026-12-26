//! Durable immutable meeting packages. Only public destination identity is saved;
//! credentials remain in the owning native Client and must match when resuming.
use crate::{
    decode_limit,
    library::{Asset, ImportMeeting, Meeting},
    network, scope, Client,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalAsset {
    pub key: String,
    pub path: PathBuf,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transfer {
    #[serde(default)]
    pub recording_id: String,
    pub id: String,
    pub destination: String,
    pub meeting_id: Option<String>,
    pub title: String,
    pub state: String,
    pub error: Option<String>,
    pub sent: u64,
    pub total: u64,
    #[serde(default)]
    pub payload_released: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Package {
    transfer: Transfer,
    manifest: ImportMeeting,
}
#[derive(Deserialize)]
struct Receipt {
    transfer: Transfer,
}

// The native app may construct several Queue handles for one spool. Serialize
// admission through publication so parallel imports cannot double-reserve space.
static ADMISSION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone)]
pub struct Queue {
    root: PathBuf,
}

fn safe_id(id: &str) -> Result<(), String> {
    uuid::Uuid::parse_str(id)
        .map(|_| ())
        .map_err(|_| "Invalid transfer ID.".into())
}
pub fn digest(path: &Path) -> Result<(u64, String), String> {
    let mut file = std::fs::File::open(path).map_err(|_| "Cannot open package asset.")?;
    let mut hash = Sha256::new();
    let mut bytes = [0; 65536];
    let mut size = 0;
    loop {
        let n = file
            .read(&mut bytes)
            .map_err(|_| "Cannot read package asset.")?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash.update(&bytes[..n]);
    }
    Ok((size, hex::encode(hash.finalize())))
}
impl Queue {
    pub async fn forget_uploaded(&self, id: &str) -> Result<(), String> {
        let package = self.load(id).await?;
        if package.transfer.state != "uploaded" {
            return Err("Only a verified uploaded staging copy can be removed.".into());
        }
        let root = tokio::fs::canonicalize(&self.root)
            .await
            .map_err(|_| "Cannot resolve transfer spool.")?;
        let child = self.root.join(id);
        if tokio::fs::symlink_metadata(&child)
            .await
            .map_err(|_| "Cannot inspect staging copy.")?
            .file_type()
            .is_symlink()
        {
            return Err("Refusing redirected staging storage.".into());
        }
        let child = tokio::fs::canonicalize(child)
            .await
            .map_err(|_| "Cannot resolve staging copy.")?;
        if child.parent() != Some(root.as_path()) {
            return Err("Refusing cleanup outside transfer spool.".into());
        }
        tokio::fs::remove_dir_all(child)
            .await
            .map_err(|_| "Cannot remove uploaded staging copy.".into())
    }
    /// Keep the durable receipt/remote ID while releasing verified media copies.
    pub async fn release_uploaded_payload(&self, id: &str) -> Result<(), String> {
        let mut package = self.load(id).await?;
        if package.transfer.state != "uploaded" {
            return Err("Only verified uploaded payloads can be released".into());
        }
        if package.transfer.payload_released {
            return Ok(());
        }
        let root = tokio::fs::canonicalize(&self.root)
            .await
            .map_err(|e| e.to_string())?;
        let folder = self.root.join(id);
        let metadata = tokio::fs::symlink_metadata(&folder)
            .await
            .map_err(|e| e.to_string())?;
        let resolved = tokio::fs::canonicalize(&folder)
            .await
            .map_err(|e| e.to_string())?;
        if metadata.file_type().is_symlink() || resolved.parent() != Some(root.as_path()) {
            return Err("Redirected transfer storage; payload retained".into());
        }
        for index in 0..package.manifest.assets.len() {
            let asset = resolved.join(format!("asset-{index}"));
            match tokio::fs::symlink_metadata(&asset).await {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.to_string()),
                Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
                _ => return Err("Redirected staged asset; payload retained".into()),
            }
            if tokio::fs::canonicalize(&asset)
                .await
                .map_err(|e| e.to_string())?
                .parent()
                != Some(resolved.as_path())
            {
                return Err("Staged asset outside transfer storage".into());
            }
            tokio::fs::remove_file(asset)
                .await
                .map_err(|e| e.to_string())?;
        }
        package.transfer.payload_released = true;
        self.save(&package).await?;
        Ok(())
    }
    pub async fn manifest(&self, id: &str) -> Result<ImportMeeting, String> {
        Ok(self.load(id).await?.manifest)
    }
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    async fn save(&self, package: &Package) -> Result<(), String> {
        safe_id(&package.transfer.id)?;
        Self::checkpoint(&self.root.join(&package.transfer.id), package).await
    }
    async fn checkpoint(folder: &Path, package: &Package) -> Result<(), String> {
        let data = serde_json::to_vec(package).map_err(|_| "Cannot serialize transfer.")?;
        // A generation is immutable until this durable checkpoint is replaced.
        let temp = folder.join("state.tmp");
        let mut file = tokio::fs::File::create(&temp)
            .await
            .map_err(|_| "Cannot checkpoint transfer.")?;
        file.write_all(&data)
            .await
            .map_err(|_| "Cannot checkpoint transfer.")?;
        file.sync_all()
            .await
            .map_err(|_| "Cannot checkpoint transfer.")?;
        drop(file);
        tokio::fs::rename(temp, folder.join("state.json"))
            .await
            .map_err(|_| "Cannot commit transfer checkpoint.".to_string())
    }
    async fn load(&self, id: &str) -> Result<Package, String> {
        safe_id(id)?;
        let bytes = tokio::fs::read(self.root.join(id).join("state.json"))
            .await
            .map_err(|_| "Cannot read transfer.")?;
        let package: Package =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid transfer checkpoint.")?;
        if package.transfer.id != id {
            return Err("Transfer checkpoint identity mismatch.".into());
        }
        Ok(package)
    }
    pub async fn list(&self) -> Result<Vec<Transfer>, String> {
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(|_| "Cannot open transfer spool.")?;
        let mut entries = tokio::fs::read_dir(&self.root)
            .await
            .map_err(|_| "Cannot list transfer spool.")?;
        let mut result = vec![];
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|_| "Cannot list transfer spool.")?
        {
            let name = entry.file_name();
            let Some(id) = name.to_str().filter(|s| safe_id(s).is_ok()) else {
                continue;
            };
            if !entry.file_type().await.is_ok_and(|t| t.is_dir()) {
                continue;
            }
            // Skip transcript and annotation materialization for historical receipts.
            let Ok(bytes) = tokio::fs::read(entry.path().join("state.json")).await else {
                continue;
            };
            if let Ok(receipt) = serde_json::from_slice::<Receipt>(&bytes) {
                if receipt.transfer.id == id {
                    result.push(receipt.transfer);
                }
            }
        }
        Ok(result)
    }
    pub async fn enqueue(
        &self,
        destination: String,
        mut manifest: ImportMeeting,
        files: Vec<LocalAsset>,
    ) -> Result<Transfer, String> {
        let _admission = ADMISSION.lock().await;
        let existing = self.list().await?;
        let budget = 50 * 1024 * 1024 * 1024u64;
        let remaining_budget = existing
            .iter()
            .filter(|t| !t.payload_released)
            .fold(budget, |left, t| left.saturating_sub(t.total));
        if let Some(transfer) = existing
            .iter()
            .find(|t| t.destination == destination && t.recording_id == manifest.recording_id)
        {
            return Ok(transfer.clone());
        }
        if existing.iter().filter(|t| t.state != "uploaded").count() >= 200 || remaining_budget == 0
        {
            return Err("Transfer spool budget reached. Remove verified uploaded staging copies before queuing more.".into());
        }
        if files.len() != manifest.assets.len() || files.len() > 512 {
            return Err("Package asset manifest mismatch.".into());
        }
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(|_| "Cannot create transfer spool.")?;
        // An unfinished .preparing directory is never admitted to the upload queue.
        let id = uuid::Uuid::new_v4().to_string();
        let root = self.root.clone();
        let (manifest, staging) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let stage = tempfile::Builder::new()
                .suffix(".preparing")
                .tempdir_in(root)
                .map_err(|_| "Cannot stage transfer.")?;
            let mut total = 0u64;
            for (index, a) in manifest.assets.iter_mut().enumerate() {
                let input = files
                    .iter()
                    .find(|f| f.key == a.key)
                    .ok_or("Missing package asset.")?;
                let meta =
                    std::fs::symlink_metadata(&input.path).map_err(|_| "Cannot inspect asset.")?;
                if !meta.is_file() || meta.file_type().is_symlink() {
                    return Err("Only regular asset files can be uploaded.".into());
                }
                total = total.checked_add(meta.len()).ok_or("Package too large.")?;
                if total > remaining_budget || meta.len() > 8 * 1024 * 1024 * 1024 {
                    return Err("Package exceeds the storage budget.".into());
                }
                let target = stage.path().join(format!("asset-{index}"));
                std::fs::copy(&input.path, &target)
                    .map_err(|_| "Cannot snapshot asset. Check free disk space.")?;
                let (size, hash) = digest(&target)?;
                a.size = size;
                a.sha256 = hash;
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(target)
                    .and_then(|f| f.sync_all())
                    .map_err(|_| "Cannot flush asset snapshot.")?;
            }
            Ok((manifest, stage))
        })
        .await
        .map_err(|_| "Asset preparation worker failed.")??;
        let transfer = Transfer {
            recording_id: manifest.recording_id.clone(),
            id: id.clone(),
            destination,
            meeting_id: None,
            title: manifest.title.clone(),
            state: "pending".into(),
            error: None,
            sent: 0,
            total: manifest.assets.iter().map(|a| a.size).sum(),
            payload_released: false,
        };
        // Publish only after the checkpoint is durable. Dropping the temporary
        // directory cleans up rejected copies without touching the source files.
        Self::checkpoint(
            staging.path(),
            &Package {
                transfer: transfer.clone(),
                manifest,
            },
        )
        .await?;
        tokio::fs::rename(staging.path(), self.root.join(&id))
            .await
            .map_err(|_| "Cannot commit package directory.")?;
        let _ = staging.keep();
        Ok(transfer)
    }
    pub async fn run(&self, client: &Client, id: &str) -> Result<Transfer, String> {
        let mut package = self.load(id).await?;
        if package.transfer.state == "uploaded" {
            return Ok(package.transfer);
        }
        let result = self.upload(client, &mut package).await;
        if let Err(error) = &result {
            package.transfer.state = "failed".into();
            package.transfer.error = Some(error.clone());
        }
        self.save(&package).await?;
        result.map(|_| package.transfer)
    }
    async fn upload(&self, client: &Client, package: &mut Package) -> Result<(), String> {
        let session = client.snapshot(&package.transfer.destination).await?;
        package.transfer.state = "uploading".into();
        package.transfer.error = None;
        self.save(package).await?;
        let base = &session.connection.address;
        let meeting: Meeting = decode_limit(
            session
                .http
                .post(format!("{base}api/v1/meetings"))
                .bearer_auth(&session.token)
                .json(&package.manifest)
                .send()
                .await
                .map_err(network)?,
            8 * 1024 * 1024,
        )
        .await?;
        package.transfer.meeting_id = Some(meeting.id.clone());
        package.transfer.sent = 0;
        let compression = meeting.content.metadata.clone();
        for a in meeting.assets {
            let index = package
                .manifest
                .assets
                .iter()
                .position(|p| p.key == a.key)
                .ok_or("Server returned an unknown asset.")?;
            let path = self
                .root
                .join(&package.transfer.id)
                .join(format!("asset-{index}"));
            if a.size != package.manifest.assets[index].size
                || a.sha256 != package.manifest.assets[index].sha256
            {
                if crate::audio_compression::verified_copy(
                    &a,
                    package.manifest.assets[index].size,
                    &package.manifest.assets[index].sha256,
                    &compression,
                ) {
                    package.transfer.sent += package.manifest.assets[index].size;
                    continue;
                }
                return Err("Server asset manifest differs from the immutable package.".into());
            }
            let mut offset = a.offset;
            let mut file = tokio::fs::File::open(path)
                .await
                .map_err(|_| "Package snapshot is missing.")?;
            file.seek(std::io::SeekFrom::Start(offset))
                .await
                .map_err(|_| "Cannot resume package asset.")?;
            let mut buffer = vec![0; 4 * 1024 * 1024];
            while offset < a.size {
                let size = ((a.size - offset) as usize).min(buffer.len());
                file.read_exact(&mut buffer[..size])
                    .await
                    .map_err(|_| "Package snapshot is truncated.")?;
                let ack: Asset = decode_limit(
                    session
                        .http
                        .put(format!(
                            "{base}api/v1/assets/{}/chunks?offset={offset}",
                            a.id
                        ))
                        .bearer_auth(&session.token)
                        .body(buffer[..size].to_vec())
                        .send()
                        .await
                        .map_err(network)?,
                    256 * 1024,
                )
                .await?;
                if ack.offset != offset + size as u64 {
                    return Err("Invalid upload acknowledgment.".into());
                }
                offset = ack.offset;
                // Keep checkpoints cheap: at most one JSON write per bounded media chunk.
                self.save(package).await?;
            }
            if !a.complete {
                let _: Asset = decode_limit(
                    session
                        .http
                        .post(format!("{base}api/v1/assets/{}/finalize", a.id))
                        .timeout(std::time::Duration::from_secs(600))
                        .bearer_auth(&session.token)
                        .send()
                        .await
                        .map_err(network)?,
                    256 * 1024,
                )
                .await?;
            }
            package.transfer.sent += a.size;
            self.save(package).await?;
        }
        let _: Meeting = decode_limit(
            session
                .http
                .post(format!("{base}api/v1/meetings/{}/finalize", meeting.id))
                .bearer_auth(&session.token)
                .send()
                .await
                .map_err(network)?,
            8 * 1024 * 1024,
        )
        .await?;
        package.transfer.state = "uploaded".into();
        package.transfer.sent = package.transfer.total;
        Ok(())
    }
}

impl Client {
    pub async fn cache_asset(
        &self,
        expected: &str,
        a: &Asset,
        root: &Path,
    ) -> Result<PathBuf, String> {
        let session = self.snapshot(expected).await?;
        uuid::Uuid::parse_str(&a.id).map_err(|_| "Invalid asset ID.")?;
        if a.size > 8 * 1024 * 1024 * 1024
            || a.sha256.len() != 64
            || !a.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid asset metadata.".into());
        }
        let key = hex::encode(Sha256::digest(scope(&session.connection).as_bytes()));
        let folder = root.join(key);
        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(|_| "Cannot open server cache.")?;
        let ext = a
            .name
            .rsplit('.')
            .next()
            .filter(|s| s.len() < 12 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("bin");
        let target = folder.join(format!("{}-{}.{}", a.id, a.sha256, ext));
        if tokio::fs::metadata(&target)
            .await
            .is_ok_and(|m| m.len() == a.size)
        {
            return Ok(target);
        }
        // Keep a cleanup guard through every early return, including checksum,
        // network and disk failures. Publish only a completely flushed download.
        let pending = tempfile::Builder::new()
            .suffix(".part")
            .tempfile_in(&folder)
            .map_err(|_| "Cannot create cached media.")?;
        let (handle, part) = pending.into_parts();
        let mut file = tokio::fs::File::from_std(handle);
        let mut response = session
            .http
            .get(format!(
                "{}api/v1/assets/{}/content",
                session.connection.address, a.id
            ))
            .bearer_auth(&session.token)
            .timeout(std::time::Duration::from_secs(600))
            .send()
            .await
            .map_err(network)?;
        if !response.status().is_success() {
            return Err("Cannot download server asset.".into());
        }
        let mut count = 0;
        let mut hash = Sha256::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            count += chunk.len() as u64;
            if count > a.size {
                return Err("Asset exceeds its declared size.".into());
            }
            hash.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|_| "Cannot cache server asset. Check free disk space.")?;
        }
        if count != a.size || hex::encode(hash.finalize()) != a.sha256 {
            return Err("Server asset checksum verification failed.".into());
        }
        file.sync_all()
            .await
            .map_err(|_| "Cannot flush cached media.")?;
        drop(file);
        part.persist(&target)
            .map_err(|_| "Cannot commit cached media.")?;
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{AssetPlan, Content};
    fn manifest() -> ImportMeeting {
        ImportMeeting {
            recording_id: "local".into(),
            title: "fixture".into(),
            created_at: "2026".into(),
            duration_seconds: 0.0,
            group_name: None,
            content: Content::default(),
            assets: vec![],
        }
    }

    #[tokio::test]
    async fn failed_preparation_releases_staging_and_keeps_original() {
        let root = tempfile::tempdir().unwrap();
        let queue = Queue::new(root.path().join("spool"));
        let mut input = manifest();
        let mut files = vec![];
        for key in ["first", "missing"] {
            input.assets.push(AssetPlan {
                key: key.into(),
                name: key.into(),
                kind: "attachment".into(),
                size: 0,
                sha256: String::new(),
                audio_time: None,
            });
            files.push(LocalAsset {
                key: key.into(),
                path: root.path().join(key),
            });
        }
        std::fs::write(root.path().join("first"), b"keep").unwrap();
        assert!(queue.enqueue("account".into(), input, files).await.is_err());
        assert_eq!(std::fs::read_dir(&queue.root).unwrap().count(), 0);
        assert_eq!(std::fs::read(root.path().join("first")).unwrap(), b"keep");
    }
    #[tokio::test]
    async fn historical_receipts_do_not_consume_queue_slots() {
        let root = tempfile::tempdir().unwrap();
        let queue = Queue::new(root.path().to_owned());
        for index in 0..201 {
            let id = uuid::Uuid::new_v4().to_string();
            let folder = root.path().join(&id);
            std::fs::create_dir(&folder).unwrap();
            let receipt = serde_json::json!({"transfer":{"id":id,"recording_id":index.to_string(),"destination":"account","state":"uploaded","title":"old","sent":1,"total":1,"payload_released":true},"manifest":manifest()});
            std::fs::write(folder.join("state.json"), receipt.to_string()).unwrap();
        }
        let a = queue.enqueue("account".into(), manifest(), vec![]);
        let b = queue.enqueue("account".into(), manifest(), vec![]);
        let (a, b) = tokio::join!(a, b);
        assert_eq!(a.unwrap().id, b.unwrap().id);
        assert_eq!(queue.list().await.unwrap().len(), 202);
    }
}
