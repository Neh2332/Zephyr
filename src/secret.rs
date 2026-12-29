use crate::fault::Res;

#[cfg(not(target_os = "linux"))]
const NAME: &str = "Zephyr Claude API key";

#[cfg(windows)]
mod here {
    use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
    use windows::core::{HSTRING, PWSTR};

    use super::*;

    pub fn load() -> String {
        let mut held: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(&HSTRING::from(NAME), CRED_TYPE_GENERIC, None, &mut held).is_err() {
                return String::new();
            }
            let (start, size) = ((*held).CredentialBlob, (*held).CredentialBlobSize as usize);
            let bytes = if start.is_null() { &[][..] } else { std::slice::from_raw_parts(start, size) };
            let letters: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
            let key = String::from_utf16_lossy(&letters);
            CredFree(held as _);
            key
        }
    }

    pub fn save(key: &str) -> Res<()> {
        if key.is_empty() {
            let _ = unsafe { CredDeleteW(&HSTRING::from(NAME), CRED_TYPE_GENERIC, None) };
            return Ok(());
        }
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (mut name, mut user) = (wide(NAME), wide("Zephyr"));
        let mut blob: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let made = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_mut_ptr()),
            UserName: PWSTR(user.as_mut_ptr()),
            CredentialBlob: blob.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        unsafe { CredWriteW(&made, 0) }.map_err(|error| crate::fault::Fault::Wrong(format!("Windows couldn't keep the key: {}", error.message())))
    }
}

#[cfg(target_os = "macos")]
mod here {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    use super::*;

    pub fn load() -> String {
        get_generic_password("Zephyr", NAME).ok().and_then(|held| String::from_utf8(held).ok()).unwrap_or_default()
    }

    pub fn save(key: &str) -> Res<()> {
        if key.is_empty() {
            let _ = delete_generic_password("Zephyr", NAME);
            return Ok(());
        }
        set_generic_password("Zephyr", NAME, key.as_bytes()).map_err(|error| crate::fault::Fault::Wrong(format!("The keychain couldn't keep the key: {error}")))
    }
}

#[cfg(target_os = "linux")]
mod here {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    use super::*;

    fn place() -> std::path::PathBuf {
        crate::store::at("claude-key")
    }

    pub fn load() -> String {
        std::fs::read_to_string(place()).unwrap_or_default().trim().into()
    }

    pub fn save(key: &str) -> Res<()> {
        let place = place();
        let _ = std::fs::remove_file(&place);
        if key.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(crate::safe::parent_of(&place))?;
        Ok(std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(place)?.write_all(key.as_bytes())?)
    }
}

pub use here::{load, save};

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_missing_key_is_just_empty() {
        let _ = super::load();
    }
}
