//! Opt-in remembered server session. Passwords are never persisted. Windows seals
//! the bearer token with current-user DPAPI; macOS/Linux use OS secret stores.
use meetily_server_client::SavedSession;
fn service() -> String {
    {
        use sha2::{Digest, Sha256};
        format!(
            "meetily-server-login-{:x}",
            Sha256::digest(
                crate::paths::install_data_root()
                    .to_string_lossy()
                    .as_bytes()
            )
        )
    }
}
#[cfg(windows)]
fn file() -> std::path::PathBuf {
    crate::paths::install_data_root().join("server-login.dpapi")
}
pub fn save(session: &SavedSession) -> Result<(), String> {
    let bytes = serde_json::to_vec(session).map_err(|_| "Cannot serialize remembered session")?;
    store(&bytes)?;
    let marker = crate::paths::install_data_root().join("server-login-disabled");
    if marker.exists() {
        std::fs::remove_file(marker).map_err(|_| "Cannot enable remembered login")?;
    }
    Ok(())
}
pub fn load() -> Result<Option<SavedSession>, String> {
    if crate::paths::install_data_root()
        .join("server-login-disabled")
        .exists()
    {
        return Ok(None);
    }
    let Some(bytes) = read()? else {
        return Ok(None);
    };
    if bytes.len() > 64 * 1024 {
        return Err("Invalid remembered session".into());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "Remembered login is invalid; sign in again".into())
}
pub fn clear() -> Result<(), String> {
    // Persist opt-out even when the OS secret service or remote server is offline.
    std::fs::write(
        crate::paths::install_data_root().join("server-login-disabled"),
        b"signed-out",
    )
    .map_err(|_| "Cannot save login opt-out")?;
    clear_secret()
}
#[cfg(windows)]
fn clear_secret() -> Result<(), String> {
    match std::fs::remove_file(file()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Cannot clear remembered login".into()),
    }
}
#[cfg(windows)]
#[repr(C)]
struct Blob {
    len: u32,
    data: *mut u8,
}
#[cfg(windows)]
#[link(name = "Crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        input: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: *mut std::ffi::c_void,
        prompt: *mut std::ffi::c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: *mut std::ffi::c_void,
        prompt: *mut std::ffi::c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}
#[cfg(windows)]
#[link(name = "Kernel32")]
unsafe extern "system" {
    fn LocalFree(pointer: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
}
#[cfg(windows)]
fn seal(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    if bytes.len() > 64 * 1024 {
        return Err("Remembered session exceeds size limit".into());
    }
    let input = Blob {
        len: bytes.len() as u32,
        data: bytes.as_ptr() as *mut u8,
    };
    let mut output = Blob {
        len: 0,
        data: std::ptr::null_mut(),
    };
    // DPAPI owns output until LocalFree; null optional parameters and UI_FORBIDDEN
    // constrain this operation to the current Windows account without prompting.
    let success = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                1,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                1,
                &mut output,
            )
        }
    };
    if success == 0 {
        return Err("Windows could not protect or restore remembered login".into());
    }
    if output.data.is_null() || output.len == 0 {
        if !output.data.is_null() {
            unsafe {
                LocalFree(output.data.cast());
            }
        }
        return Err("Protected login data is empty".into());
    }
    let value = unsafe { std::slice::from_raw_parts(output.data, output.len as usize).to_vec() };
    unsafe {
        LocalFree(output.data.cast());
    }
    Ok(value)
}
#[cfg(windows)]
fn store(bytes: &[u8]) -> Result<(), String> {
    let encrypted = seal(bytes, true)?;
    let target = file();
    let temp = target.with_extension("tmp");
    std::fs::write(&temp, encrypted).map_err(|_| "Cannot save protected login")?;
    std::fs::rename(temp, target).map_err(|_| "Cannot commit protected login".into())
}
#[cfg(windows)]
fn read() -> Result<Option<Vec<u8>>, String> {
    let path = file();
    let meta = match std::fs::metadata(&path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot read protected login".into()),
    };
    if meta.len() > 64 * 1024 {
        return Err("Protected login exceeds size limit".into());
    }
    seal(
        &std::fs::read(path).map_err(|_| "Cannot read protected login")?,
        false,
    )
    .map(Some)
}
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_void, CString};
    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainFindGenericPassword(
            keychain: *const c_void,
            service_len: u32,
            service: *const u8,
            account_len: u32,
            account: *const u8,
            len: *mut u32,
            data: *mut *mut c_void,
            item: *mut *mut c_void,
        ) -> i32;
        fn SecKeychainAddGenericPassword(
            keychain: *const c_void,
            service_len: u32,
            service: *const u8,
            account_len: u32,
            account: *const u8,
            len: u32,
            data: *const c_void,
            item: *mut *mut c_void,
        ) -> i32;
        fn SecKeychainItemModifyAttributesAndData(
            item: *mut c_void,
            attributes: *const c_void,
            len: u32,
            data: *const c_void,
        ) -> i32;
        fn SecKeychainItemDelete(item: *mut c_void) -> i32;
        fn SecKeychainItemFreeContent(attributes: *mut c_void, data: *mut c_void) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: *const c_void);
    }
    fn lookup() -> Result<Option<(Vec<u8>, *mut c_void)>, String> {
        let service = CString::new(super::service()).map_err(|_| "Invalid credential service")?;
        let account = b"server-session";
        let mut len = 0;
        let mut data = std::ptr::null_mut();
        let mut item = std::ptr::null_mut();
        let status = unsafe {
            SecKeychainFindGenericPassword(
                std::ptr::null(),
                service.as_bytes().len() as u32,
                service.as_ptr().cast(),
                account.len() as u32,
                account.as_ptr(),
                &mut len,
                &mut data,
                &mut item,
            )
        };
        if status == -25300 {
            return Ok(None);
        }
        if status != 0 {
            return Err("macOS Keychain cannot read the saved login".into());
        }
        let bytes = if len > 0 && len <= 65536 && !data.is_null() {
            unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize).to_vec() }
        } else {
            vec![]
        };
        unsafe {
            SecKeychainItemFreeContent(std::ptr::null_mut(), data);
        }
        Ok(Some((bytes, item)))
    }
    pub fn read() -> Result<Option<Vec<u8>>, String> {
        Ok(match lookup()? {
            Some((bytes, item)) => {
                unsafe {
                    CFRelease(item);
                }
                Some(bytes)
            }
            None => None,
        })
    }
    pub fn store(bytes: &[u8]) -> Result<(), String> {
        let status = if let Some((_, item)) = lookup()? {
            let status = unsafe {
                SecKeychainItemModifyAttributesAndData(
                    item,
                    std::ptr::null(),
                    bytes.len() as u32,
                    bytes.as_ptr().cast(),
                )
            };
            unsafe {
                CFRelease(item);
            }
            status
        } else {
            let service =
                CString::new(super::service()).map_err(|_| "Invalid credential service")?;
            let account = b"server-session";
            unsafe {
                SecKeychainAddGenericPassword(
                    std::ptr::null(),
                    service.as_bytes().len() as u32,
                    service.as_ptr().cast(),
                    account.len() as u32,
                    account.as_ptr(),
                    bytes.len() as u32,
                    bytes.as_ptr().cast(),
                    std::ptr::null_mut(),
                )
            }
        };
        if status == 0 {
            Ok(())
        } else {
            Err("macOS Keychain cannot save login".into())
        }
    }
    pub fn clear() -> Result<(), String> {
        if let Some((_, item)) = lookup()? {
            let status = unsafe { SecKeychainItemDelete(item) };
            unsafe {
                CFRelease(item);
            }
            if status != 0 {
                return Err("macOS Keychain cannot clear login".into());
            }
        }
        Ok(())
    }
}
#[cfg(target_os = "macos")]
fn store(bytes: &[u8]) -> Result<(), String> {
    mac::store(bytes)
}
#[cfg(target_os = "macos")]
fn read() -> Result<Option<Vec<u8>>, String> {
    mac::read()
}
#[cfg(target_os = "macos")]
fn clear_secret() -> Result<(), String> {
    mac::clear()
}
#[cfg(target_os = "linux")]
fn store(bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut child = std::process::Command::new("secret-tool")
        .args([
            "store",
            "--label=Meetily remembered server login",
            "service",
            &service(),
            "account",
            "server-session",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| "Install libsecret secret-tool to remember login")?;
    child
        .stdin
        .take()
        .ok_or("Secret store input unavailable")?
        .write_all(bytes)
        .map_err(|_| "Cannot write login to Secret Service")?;
    if child.wait().map_err(|_| "Secret Service failed")?.success() {
        Ok(())
    } else {
        Err("Secret Service could not save login".into())
    }
}
#[cfg(target_os = "linux")]
fn read() -> Result<Option<Vec<u8>>, String> {
    let result = match std::process::Command::new("secret-tool")
        .args(["lookup", "service", &service(), "account", "server-session"])
        .output()
    {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Secret Service unavailable".into()),
    };
    if result.status.success() {
        Ok(Some(result.stdout))
    } else {
        Ok(None)
    }
}
#[cfg(target_os = "linux")]
pub fn clear() -> Result<(), String> {
    let output = match std::process::Command::new("secret-tool")
        .args(["clear", "service", &service(), "account", "server-session"])
        .output()
    {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("Secret Service unavailable".into()),
    };
    if output.status.success() || output.status.code() == Some(1) {
        Ok(())
    } else {
        Err("Cannot clear Secret Service login".into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn dpapi_roundtrip_and_tamper_refusal() {
        let plaintext = b"synthetic-session-not-a-real-token";
        let mut encrypted = seal(plaintext, true).unwrap();
        assert_ne!(encrypted, plaintext);
        assert_eq!(seal(&encrypted, false).unwrap(), plaintext);
        let position = encrypted.len() / 2;
        encrypted[position] ^= 1;
        assert!(seal(&encrypted, false).is_err());
    }
}
