//! The install's ECDSA P-256 key: made at the first opt-in, kept encrypted for the user (DPAPI on Windows, a
//! mode-600 file elsewhere), never compiled in.
use std::path::{Path, PathBuf};

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use sha2::Digest;

use super::wire::{b64, hex};

pub struct InstallKey {
    key: SigningKey,
}

impl InstallKey {
    pub fn from_secret(bytes: &[u8]) -> Option<InstallKey> {
        SigningKey::from_slice(bytes).ok().map(|key| InstallKey { key })
    }

    pub fn generate() -> Result<InstallKey, String> {
        for _ in 0..16 {
            let mut bytes = [0u8; 32];
            os_random(&mut bytes)?;
            if let Some(k) = InstallKey::from_secret(&bytes) {
                return Ok(k);
            }
        }
        Err("could not make a key".into())
    }

    /// The uncompressed point 0x04 || X || Y (65 bytes).
    pub fn point(&self) -> Vec<u8> {
        self.key.verifying_key().to_encoded_point(false).as_bytes().to_vec()
    }

    pub fn public_b64(&self) -> String {
        b64(&self.point())
    }

    /// The first 16 bytes of SHA-256(point), lowercase hex.
    pub fn id(&self) -> String {
        hex(&sha2::Sha256::digest(self.point())[..16])
    }

    /// ECDSA P-256 over SHA-256 of the exact bytes, r || s (64 bytes), base64.
    pub fn sign_b64(&self, body: &[u8]) -> String {
        let sig: Signature = self.key.sign(body);
        b64(&sig.to_bytes())
    }

    fn secret(&self) -> Vec<u8> {
        self.key.to_bytes().to_vec()
    }
}

pub fn key_file(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) { "install-key.dpapi" } else { "install-key" })
}

/// The stored key, or None when none was made yet (the user never opted in).
pub fn load(dir: &Path) -> Option<InstallKey> {
    let stored = std::fs::read(key_file(dir)).ok()?;
    InstallKey::from_secret(&unprotect(&stored)?)
}

/// The stored key, made and stored now when there is none.
pub fn load_or_create(dir: &Path) -> Result<InstallKey, String> {
    if let Some(k) = load(dir) {
        return Ok(k);
    }
    let k = InstallKey::generate()?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let sealed = protect(&k.secret())?;
    write_private(&key_file(dir), &sealed).map_err(|e| format!("could not store the key: {e}"))?;
    Ok(k)
}

pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(key_file(dir));
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn os_random(out: &mut [u8]) -> Result<(), String> {
    use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    // SAFETY: the buffer is valid for its length; no algorithm handle with the system-preferred flag.
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), out.as_mut_ptr(), out.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status == 0 { Ok(()) } else { Err(format!("BCryptGenRandom failed: {status:#x}")) }
}

#[cfg(not(windows))]
fn os_random(out: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).map_err(|e| format!("/dev/urandom: {e}"))
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn dpapi(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: input points at `data` for the call; output is filled by the system and freed with LocalFree below.
    let ok = unsafe {
        if seal {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        }
    };
    if ok == 0 || output.pbData.is_null() {
        return None;
    }
    // SAFETY: the system returned cbData bytes at pbData.
    let out = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData as _) };
    Some(out)
}

#[cfg(windows)]
fn protect(secret: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(secret, true).ok_or_else(|| "DPAPI could not encrypt the key".into())
}

#[cfg(windows)]
fn unprotect(stored: &[u8]) -> Option<Vec<u8>> {
    dpapi(stored, false)
}

#[cfg(not(windows))]
fn protect(secret: &[u8]) -> Result<Vec<u8>, String> {
    Ok(secret.to_vec())
}

#[cfg(not(windows))]
fn unprotect(stored: &[u8]) -> Option<Vec<u8>> {
    Some(stored.to_vec())
}

#[cfg(test)]
pub fn verify(public_b64: &str, body: &[u8], sig_b64: &str) -> bool {
    use p256::ecdsa::signature::Verifier;
    let Some(point) = super::wire::b64_decode(public_b64) else { return false };
    let Ok(vk) = p256::ecdsa::VerifyingKey::from_sec1_bytes(&point) else { return false };
    let Some(Ok(sig)) = super::wire::b64_decode(sig_b64).map(|s| Signature::from_slice(&s)) else { return false };
    vk.verify(body, &sig).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_id_point_and_signature() {
        let k = InstallKey::from_secret(&[7u8; 32]).unwrap();
        let point = k.point();
        assert_eq!((point.len(), point[0]), (65, 4));
        assert_eq!(k.id(), hex(&sha2::Sha256::digest(&point)[..16]));
        assert_eq!(k.id().len(), 32);
        let body = br#"{"v":2}"#;
        let sig = k.sign_b64(body);
        assert_eq!(super::super::wire::b64_decode(&sig).unwrap().len(), 64);
        assert!(verify(&k.public_b64(), body, &sig));
        assert!(!verify(&k.public_b64(), br#"{"v":3}"#, &sig));
    }

    #[test]
    fn key_is_stored_sealed_and_reloads() {
        let dir = std::env::temp_dir().join(format!("skate-launcher-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load(&dir).is_none());
        let a = load_or_create(&dir).unwrap();
        let stored = std::fs::read(key_file(&dir)).unwrap();
        if cfg!(windows) {
            assert!(stored.len() > 32 && !stored.windows(32).any(|w| w == a.secret().as_slice()), "DPAPI blob, not the raw key");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(key_file(&dir)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let b = load_or_create(&dir).unwrap();
        assert_eq!(a.id(), b.id());
        let c = InstallKey::generate().unwrap();
        assert_ne!(a.id(), c.id());
        forget(&dir);
        assert!(load(&dir).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
