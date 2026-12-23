//! Immutable upstream package, downloaded only by the explicit UAC helper.
//! Whole-file SHA-256 also covers bytes outside Authenticode's signed ranges.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use super::{DOWNLOAD_FAILED, PACKAGE_INVALID, SIGNATURE_INVALID};
use crate::util::{Result, io, wide};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
use windows::core::PCWSTR;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    version: String,
    url: String,
    size: u64,
    sha256: String,
}

pub(super) fn manifest() -> &'static Manifest {
    static VALUE: OnceLock<Manifest> = OnceLock::new();
    VALUE.get_or_init(|| {
        serde_json::from_str(include_str!("../../vendor/pawnio/installer.json"))
            .expect("embedded PawnIO installer manifest")
    })
}

pub(super) fn legacy_manifest() -> &'static Manifest {
    static VALUE: OnceLock<Manifest> = OnceLock::new();
    VALUE.get_or_init(|| {
        serde_json::from_str(include_str!("../../vendor/pawnio/legacy-installer.json"))
            .expect("embedded legacy PawnIO installer manifest")
    })
}

fn check_bytes(bytes: &[u8], expected: &Manifest) -> Result<()> {
    if bytes.len() as u64 != expected.size {
        argus_core::diagnostics::warn(
            "PawnIO package length",
            format!(
                "version={}; expected={}; actual={}",
                expected.version,
                expected.size,
                bytes.len()
            ),
        );
        return Err(PACKAGE_INVALID);
    }
    let digest = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if digest != expected.sha256 {
        argus_core::diagnostics::warn(
            "PawnIO package digest",
            format!(
                "version={}; expected={}; actual={digest}",
                expected.version, expected.sha256
            ),
        );
        return Err(PACKAGE_INVALID);
    }
    Ok(())
}

/// Searches immutable system-protected offline locations for an exact SHA-256-matching
/// PawnIO installer so enabling Kernel Sensors works 100% offline with zero trust weakening.
fn try_offline_package(expected: &Manifest) -> Option<Vec<u8>> {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let progfiles = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let candidates = [
        std::path::PathBuf::from(&sysroot)
            .join("System32")
            .join("PawnIO_setup.exe"),
        std::path::PathBuf::from(&progfiles)
            .join("Argus Privileged")
            .join("PawnIO_setup.exe"),
    ];
    for candidate in candidates {
        if let Ok(bytes) = load_offline_candidate(&candidate, expected) {
            return Some(bytes);
        }
    }
    None
}

fn load_offline_candidate(path: &Path, expected: &Manifest) -> Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(io)?;
    if file.metadata().map_err(io)?.len() != expected.size {
        return Err(PACKAGE_INVALID);
    }
    let mut bytes = Vec::with_capacity(expected.size as usize);
    (&file)
        .take(expected.size + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    check_bytes(&bytes, expected)?;
    Ok(bytes)
}

pub(super) fn download(expected: &Manifest) -> Result<Vec<u8>> {
    if let Some(bytes) = try_offline_package(expected) {
        return Ok(bytes);
    }
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("redirect limit");
            }
            if attempt.url().scheme() == "https"
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.error("unexpected download host")
            }
        }))
        .user_agent(concat!("Argus/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| download_error("PawnIO HTTP client", &error))?;
    let response = client
        .get(&expected.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|error| download_error("PawnIO HTTP request", &error))?;
    if response
        .content_length()
        .is_some_and(|size| size != expected.size)
    {
        argus_core::diagnostics::warn(
            "PawnIO HTTP content length",
            format!(
                "version={}; expected={}; actual={:?}",
                expected.version,
                expected.size,
                response.content_length()
            ),
        );
        return Err(PACKAGE_INVALID);
    }
    let mut bytes = Vec::with_capacity(expected.size as usize);
    response
        .take(expected.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            argus_core::diagnostics::warn("PawnIO HTTP body", argus_core::diagnostics::io(&error));
            DOWNLOAD_FAILED
        })?;
    check_bytes(&bytes, expected)?;
    Ok(bytes)
}

fn download_error(stage: &'static str, error: &reqwest::Error) -> u32 {
    argus_core::diagnostics::warn(
        stage,
        format!(
            "status={:?}; timeout={}; connect={}; redirect={}; body={}; causes={}",
            error.status().map(|s| s.as_u16()),
            error.is_timeout(),
            error.is_connect(),
            error.is_redirect(),
            error.is_body(),
            argus_core::diagnostics::error_chain(error)
        ),
    );
    DOWNLOAD_FAILED
}

/// Pin the verified executable against replacement until its process exits.
pub(super) fn verify(path: &Path, expected: &Manifest) -> Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(io)?;
    if file.metadata().map_err(io)?.len() != expected.size {
        return Err(PACKAGE_INVALID);
    }
    let mut bytes = Vec::with_capacity(expected.size as usize);
    (&file)
        .take(expected.size + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    check_bytes(&bytes, expected)?;
    file.rewind().map_err(io)?;
    let name = wide(&path.to_string_lossy());
    let run_wintrust = |offline_cache_only: bool| -> i32 {
        let mut info = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(name.as_ptr()),
            hFile: HANDLE(file.as_raw_handle()),
            ..Default::default()
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: if offline_cache_only {
                WTD_REVOKE_NONE
            } else {
                WTD_REVOKE_WHOLECHAIN
            },
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: if offline_cache_only {
                WTD_CACHE_ONLY_URL_RETRIEVAL
            } else {
                WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT
            },
            ..Default::default()
        };
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let res = unsafe {
            WinVerifyTrust(
                HWND(std::ptr::null_mut()),
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            )
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        unsafe {
            WinVerifyTrust(
                HWND(std::ptr::null_mut()),
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            );
        }
        res
    };

    const CERT_E_REVOCATION_FAILURE: i32 = 0x800B_010Eu32 as i32;
    const CRYPT_E_REVOCATION_OFFLINE: i32 = 0x8009_2013u32 as i32;
    let mut result = run_wintrust(false);
    if matches!(
        result,
        CERT_E_REVOCATION_FAILURE | CRYPT_E_REVOCATION_OFFLINE
    ) {
        result = run_wintrust(true);
    }
    if result != 0 {
        argus_core::diagnostics::warn(
            "PawnIO WinVerifyTrust",
            format!(
                "{}; path={}",
                argus_core::diagnostics::code(result as u32),
                argus_core::diagnostics::path(path)
            ),
        );
        return Err(SIGNATURE_INVALID);
    }
    Ok(file)
}

pub(super) fn version() -> &'static str {
    &manifest().version
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_the_pinned_sha256_for_unchanged_bytes() {
        let expected = Manifest {
            version: "test".into(),
            url: "https://example.invalid/setup.exe".into(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(check_bytes(b"abc", &expected).is_ok());
        assert!(check_bytes(b"abd", &expected).is_err());
    }

    #[test]
    fn rejects_truncation_and_same_size_replacement() {
        for expected in [manifest(), legacy_manifest()] {
            assert!(check_bytes(&[], expected).is_err());
            assert!(check_bytes(&vec![0; expected.size as usize], expected).is_err());
            assert_eq!(expected.sha256.len(), 64);
            assert!(expected.size < 16 * 1024 * 1024);
            assert_eq!(
                reqwest::Url::parse(&expected.url).unwrap().host_str(),
                Some("github.com")
            );
        }
    }

    #[test]
    fn offline_candidate_loader_enforces_exact_size_and_sha256() {
        let dir = std::env::temp_dir().join(format!("argus_pawnio_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let good = dir.join("good.exe");
        let bad = dir.join("bad.exe");
        std::fs::write(&good, b"abc").unwrap();
        std::fs::write(&bad, b"xyz").unwrap();
        let expected = Manifest {
            version: "test".into(),
            url: "https://example.invalid/setup.exe".into(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert_eq!(load_offline_candidate(&good, &expected).unwrap(), b"abc");
        assert!(load_offline_candidate(&bad, &expected).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
