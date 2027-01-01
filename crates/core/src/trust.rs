//! Who signed a file, and does the signature still hold? Windows decides; this only asks.

use crate::text::{file_exists, starts_with, windows_dir};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::File;
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use std::sync::{Mutex, OnceLock};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Security::Cryptography::Catalog::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Valid,
    /// Not signed at all.
    None,
    /// Signed, but by someone Windows does not know.
    Untrusted,
    /// The signature does not fit the file, or Windows blocks its maker.
    Bad(&'static str),
    /// There is no such file, or it could not be read.
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Signer {
    pub state: State,
    pub name: String,
}
impl Signer {
    pub fn valid(&self) -> Option<&str> {
        (self.state == State::Valid).then_some(self.name.as_str())
    }
}

/// Remembers answers, because many entries share a program.
#[derive(Default)]
pub struct Signers {
    seen: Mutex<HashMap<String, Signer>>,
}
impl Signers {
    pub fn get(&self, path: &str) -> Signer {
        let key = path.to_lowercase();
        if let Some(s) = self.seen.lock().unwrap().get(&key) {
            return s.clone();
        }
        let signer = check(path);
        self.seen.lock().unwrap().insert(key, signer.clone());
        signer
    }
    /// Checks many files at once. `step` hears how many are done.
    pub fn prepare(&self, paths: impl IntoIterator<Item = String>, step: impl Fn(usize, usize) + Sync) {
        let unique: HashSet<String> = paths.into_iter().filter(|p| !p.is_empty()).map(|p| p.to_lowercase()).collect();
        let done = std::sync::atomic::AtomicUsize::new(0);
        let total = unique.len();
        unique.into_par_iter().for_each(|p| {
            self.get(&p);
            step(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, total);
        });
    }
}

const OK: i32 = 0;
const NO_SIGNATURE: i32 = 0x800B0100_u32 as i32;

fn check(path: &str) -> Signer {
    if !file_exists(path) {
        return Signer { state: State::Unknown, name: String::new() };
    }
    // Most files of Windows itself are signed through a separate catalog, most others carry their own signature.
    let windows_first = starts_with(path, &format!("{}\\", windows_dir()));
    let (mut code, mut name) = if windows_first { by_catalog(path) } else { by_itself(path) };
    if matches!(describe(code), State::None) {
        (code, name) = if windows_first { by_itself(path) } else { by_catalog(path) };
    }
    let state = describe(code);
    if state != State::Valid {
        name.clear();
    }
    Signer { state, name }
}

fn describe(code: i32) -> State {
    match code as u32 {
        0 => State::Valid,
        0x80096010 => State::Bad("the file was changed after it was signed"),
        0x800B0111 => State::Bad("Windows was told to block its maker"),
        0x800B010C => State::Bad("its maker's certificate was withdrawn"),
        // Self-signed, unknown root, incomplete chain, expired without a time stamp, or a certificate meant for something else.
        0x800B0109 | 0x800B010A | 0x800B0101 | 0x800B0110 | 0x800B0112 | 0x800B0004 => State::Untrusted,
        _ => State::None,
    }
}

fn verify(data: &mut WINTRUST_DATA) -> (i32, String) {
    let mut code = NO_SIGNATURE;
    let mut name = String::new();
    // First without the network. Windows then asks Microsoft only if it does not know a certificate authority yet.
    for flags in [WTD_CACHE_ONLY_URL_RETRIEVAL, WINTRUST_DATA_PROVIDER_FLAGS(0)] {
        data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwProvFlags = flags;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let window = HWND(-1isize as *mut c_void);
        // SAFETY: `data` and everything it points to outlive both calls, and the second call frees what the first made.
        unsafe {
            code = WinVerifyTrust(window, &mut action, data as *mut _ as *mut c_void);
            if code == OK {
                name = signer_of(data.hWVTStateData);
            }
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            WinVerifyTrust(window, &mut action, data as *mut _ as *mut c_void);
        }
        data.hWVTStateData = HANDLE::default();
        if !matches!(code as u32, 0x800B0109 | 0x800B010A) {
            break;
        }
    }
    (code, name)
}

/// SAFETY: `state` must come from a WinVerifyTrust call that has not been closed yet.
unsafe fn signer_of(state: HANDLE) -> String {
    let data = WTHelperProvDataFromStateData(state);
    if data.is_null() {
        return String::new();
    }
    let signer = WTHelperGetProvSignerFromChain(data, 0, false, 0);
    if signer.is_null() {
        return String::new();
    }
    let cert = WTHelperGetProvCertFromChain(signer, 0);
    if cert.is_null() || (*cert).pCert.is_null() {
        return String::new();
    }
    cert_name((*cert).pCert, false)
}

fn by_itself(path: &str) -> (i32, String) {
    let wide = HSTRING::from(path);
    let mut file =
        WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(wide.as_ptr()), ..Default::default() };
    let mut data = WINTRUST_DATA { dwUnionChoice: WTD_CHOICE_FILE, Anonymous: WINTRUST_DATA_0 { pFile: &mut file }, ..Default::default() };
    verify(&mut data)
}

fn by_catalog(path: &str) -> (i32, String) {
    let Ok(file) = File::open(path) else { return (NO_SIGNATURE, String::new()) };
    let handle = HANDLE(file.as_raw_handle());
    // Windows uses SHA-256 today. Some older catalogs list only SHA-1.
    for algorithm in [w!("SHA256"), w!("SHA1")] {
        let mut admin = 0isize;
        // SAFETY: every handle is released before its buffers go away, and buffers have the sizes that Windows asked for.
        unsafe {
            if CryptCATAdminAcquireContext2(&mut admin, None, algorithm, None, None).is_err() {
                continue;
            }
            let mut size = 0u32;
            let _ = CryptCATAdminCalcHashFromFileHandle2(admin, handle, &mut size, None, None);
            let mut hash = vec![0u8; size as usize];
            let mut found = None;
            if size > 0 && CryptCATAdminCalcHashFromFileHandle2(admin, handle, &mut size, Some(hash.as_mut_ptr()), None).is_ok() {
                let catalog = CryptCATAdminEnumCatalogFromHash(admin, &hash, None, None);
                if catalog != 0 {
                    let mut info = CATALOG_INFO { cbStruct: size_of::<CATALOG_INFO>() as u32, ..Default::default() };
                    if CryptCATCatalogInfoFromContext(catalog, &mut info, 0).is_ok() {
                        let tag = HSTRING::from(hash.iter().map(|b| format!("{b:02X}")).collect::<String>());
                        let wide = HSTRING::from(path);
                        let mut member = WINTRUST_CATALOG_INFO {
                            cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
                            pcwszCatalogFilePath: PCWSTR(info.wszCatalogFile.as_ptr()),
                            pcwszMemberTag: PCWSTR(tag.as_ptr()),
                            pcwszMemberFilePath: PCWSTR(wide.as_ptr()),
                            hMemberFile: handle,
                            pbCalculatedFileHash: hash.as_mut_ptr(),
                            cbCalculatedFileHash: size,
                            hCatAdmin: admin,
                            ..Default::default()
                        };
                        let mut data = WINTRUST_DATA {
                            dwUnionChoice: WTD_CHOICE_CATALOG,
                            Anonymous: WINTRUST_DATA_0 { pCatalog: &mut member },
                            ..Default::default()
                        };
                        found = Some(verify(&mut data));
                    }
                    let _ = CryptCATAdminReleaseCatalogContext(admin, catalog, 0);
                }
            }
            let _ = CryptCATAdminReleaseContext(admin, 0);
            if let Some(answer) = found {
                return answer;
            }
        }
    }
    (NO_SIGNATURE, String::new())
}

// ---------------------------------------------------------------- Certificates

/// SAFETY: `cert` must be a valid certificate context.
unsafe fn cert_name(cert: *const CERT_CONTEXT, issuer: bool) -> String {
    let flags = u32::from(issuer);
    let size = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, flags, None, None);
    let mut buffer = vec![0u16; size as usize];
    CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, flags, None, Some(&mut buffer));
    String::from_utf16_lossy(&buffer).trim_end_matches('\0').to_string()
}

const ENCODING: CERT_QUERY_ENCODING_TYPE = CERT_QUERY_ENCODING_TYPE(0x10001);

/// The maker named inside a signature, without checking whether it is genuine.
fn named_signer(kind: CERT_QUERY_OBJECT_TYPE, object: *const c_void, content: CERT_QUERY_CONTENT_TYPE_FLAGS) -> Option<(String, String)> {
    let mut store = HCERTSTORE::default();
    let mut message: *mut c_void = null_mut();
    // SAFETY: `object` is valid for this call; the store, message and certificate are freed exactly once.
    unsafe {
        CryptQueryObject(
            kind,
            object,
            content,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            None,
            None,
            None,
            Some(&mut store),
            Some(&mut message),
            None,
        )
        .ok()?;
        let mut size = 0u32;
        let _ = CryptMsgGetParam(message, CMSG_SIGNER_CERT_INFO_PARAM, 0, None, &mut size);
        // u64 keeps the buffer aligned for the structure inside it.
        let mut info = vec![0u64; (size as usize).div_ceil(8)];
        let mut names = None;
        if size > 0 && CryptMsgGetParam(message, CMSG_SIGNER_CERT_INFO_PARAM, 0, Some(info.as_mut_ptr().cast()), &mut size).is_ok() {
            let cert = CertFindCertificateInStore(store, ENCODING, 0, CERT_FIND_SUBJECT_CERT, Some(info.as_ptr().cast()), None);
            if !cert.is_null() {
                names = Some((cert_name(cert, false), cert_name(cert, true)));
                let _ = CertFreeCertificateContext(Some(cert));
            }
        }
        let _ = CryptMsgClose(Some(message));
        let _ = CertCloseStore(Some(store), 0);
        names
    }
}
pub fn embedded_maker(path: &str) -> String {
    let wide = HSTRING::from(path);
    named_signer(CERT_QUERY_OBJECT_FILE, wide.as_ptr().cast(), CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED).map(|n| n.0).unwrap_or_default()
}
/// The signer and issuer of an app package, from its AppxSignature.p7x file.
pub fn package_signer(path: &str) -> Option<(String, String)> {
    let bytes = std::fs::read(path).ok()?;
    // Four bytes, "PKCX", come before the actual signature.
    let mut body = bytes.get(4..)?.to_vec();
    let blob = CRYPT_INTEGER_BLOB { cbData: body.len() as u32, pbData: body.as_mut_ptr() };
    named_signer(CERT_QUERY_OBJECT_BLOB, &blob as *const _ as *const c_void, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED)
}

pub struct Root {
    pub label: String,
    pub subject: String,
    pub expires: String,
    pub thumbprint: String,
}
pub fn roots(machine: bool) -> Result<Vec<Root>, String> {
    let place = if machine { CERT_SYSTEM_STORE_LOCAL_MACHINE } else { CERT_SYSTEM_STORE_CURRENT_USER };
    let name = w!("Root");
    let mut out = vec![];
    // SAFETY: each context is handed back to the enumeration, which frees it; the store is closed at the end.
    unsafe {
        let store = CertOpenStore(
            CERT_STORE_PROV_SYSTEM_W,
            CERT_QUERY_ENCODING_TYPE(0),
            None,
            CERT_OPEN_STORE_FLAGS(place | CERT_STORE_READONLY_FLAG.0),
            Some(name.as_ptr().cast()),
        )
        .map_err(|e| e.message())?;
        let mut cert: *mut CERT_CONTEXT = null_mut();
        loop {
            cert = CertEnumCertificatesInStore(store, (!cert.is_null()).then_some(cert as *const _));
            if cert.is_null() {
                break;
            }
            let info = &*(*cert).pCertInfo;
            let style = CERT_STRING_TYPE(CERT_X500_NAME_STR.0 | 0x0200_0000);
            let size = CertNameToStrW(ENCODING, &info.Subject, style, None);
            let mut subject = vec![0u16; size as usize];
            CertNameToStrW(ENCODING, &info.Subject, style, Some(&mut subject));
            let subject = String::from_utf16_lossy(&subject).trim_end_matches('\0').to_string();
            let (mut print, mut length) = ([0u8; 20], 20u32);
            let _ = CertGetCertificateContextProperty(cert, CERT_SHA1_HASH_PROP_ID, Some(print.as_mut_ptr().cast()), &mut length);
            let label = cert_name(cert, false);
            out.push(Root {
                label: if label.is_empty() { subject.clone() } else { label },
                subject,
                expires: crate::clock::local_date(info.NotAfter),
                thumbprint: print.iter().map(|b| format!("{b:02X}")).collect(),
            });
        }
        let _ = CertCloseStore(Some(store), 0);
    }
    Ok(out)
}

// ---------------------------------------------------------------- Details that programs give about themselves

pub fn version_info(path: &str, wanted: &[&str]) -> Vec<String> {
    let empty = || vec![String::new(); wanted.len()];
    let wide = HSTRING::from(path);
    // SAFETY: the buffer has the size that Windows asked for, and lives until every answer was copied out of it.
    unsafe {
        let size = GetFileVersionInfoSizeW(&wide, None);
        if size == 0 {
            return empty();
        }
        let mut block = vec![0u64; (size as usize).div_ceil(8)];
        let base = block.as_mut_ptr() as *mut c_void;
        if GetFileVersionInfoW(&wide, None, size, base).is_err() {
            return empty();
        }
        let (mut at, mut length) = (null_mut(), 0u32);
        let mut languages = vec![];
        if VerQueryValueW(base, w!(r"\VarFileInfo\Translation"), &mut at, &mut length).as_bool() && length >= 4 {
            let pair = at as *const u16;
            languages.push(format!("{:04X}{:04X}", pair.read_unaligned(), pair.add(1).read_unaligned()));
        }
        languages.extend(["040904B0", "040904E4", "04090000"].map(String::from));
        let ask = |language: &str, name: &str| {
            let (mut at, mut length) = (null_mut(), 0u32);
            let query = HSTRING::from(format!(r"\StringFileInfo\{language}\{name}"));
            if !VerQueryValueW(base, &query, &mut at, &mut length).as_bool() || length == 0 {
                return String::new();
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(at as *const u16, length as usize))
                .split('\0')
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        };
        // All answers come from the same language, the first one that says anything.
        for language in &languages {
            let all: Vec<String> =
                ["CompanyName", "FileDescription", "FileVersion", "ProductName"].iter().map(|n| ask(language, n)).collect();
            if all.iter().any(|t| !t.is_empty()) {
                return wanted.iter().map(|n| ask(language, n)).collect();
            }
        }
    }
    empty()
}

// ---------------------------------------------------------------- Certificates that belong on every PC

/// Root certificates that come with Windows itself.
const WINDOWS_ROOTS: &str = "
    0119E81BE9A14CD8E22F40AC118C687ECBA3F4D8 06F1AA330B927B753A40E68CDF22E34BCBEF3352 18F7C1FCC3090203FD5BAA2F861A754976C8DD25
    245C97DF7514E7CF2DF8BE72AE957B9E04741E85 31F9FC8BA3805986B721EA7295C65B3A44534274 3B1EFD3A66EA28B16697394703A72CA340A05BD5
    7F88CD7223F3C813818C994614A89C99FA3B5247 8F43288AD272F3103B6FB1428485EA3014C0BCFE 92B46C76E13054E104F230517E6E504D43AB10B5
    A43489159A520F0D93D032CCAF37E7FE20A8B419 BE36A4562FB2EE05DBB3D32323ADF445084ED656 CDD4EEAE6000AC7F40C3802C171E30148030C072";

/// Is this certificate on Microsoft's own list? Windows keeps that list in the registry.
pub fn is_known_root(thumbprint: &str) -> bool {
    static LIST: OnceLock<Vec<u8>> = OnceLock::new();
    const AUTH: &str = r"HKLM\SOFTWARE\Microsoft\SystemCertificates\AuthRoot";
    if WINDOWS_ROOTS.split_whitespace().any(|r| r.eq_ignore_ascii_case(thumbprint)) {
        return true;
    }
    if thumbprint.len() != 40 || !thumbprint.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let list = LIST
        .get_or_init(|| crate::reg::find(&format!(r"{AUTH}\AutoUpdate")).map(|k| crate::reg::bytes(&k, "EncodedCtl")).unwrap_or_default());
    let print: Vec<u8> = (0..20).filter_map(|i| u8::from_str_radix(&thumbprint[i * 2..i * 2 + 2], 16).ok()).collect();
    list.windows(20).any(|w| w == print.as_slice()) || crate::reg::find(&format!(r"{AUTH}\Certificates\{thumbprint}")).is_some()
}
