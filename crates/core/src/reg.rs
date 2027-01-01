//! The registry, read-only and always the real 64-bit one.

use std::io;
use winreg::enums::*;
use winreg::types::FromRegValue;
use winreg::{RegKey, RegValue};

const READ: u32 = KEY_READ | KEY_WOW64_64KEY;

/// Opens "HKLM\..." or "HKCU\...". Nothing if it does not exist; an error if Windows refuses.
pub fn open(path: &str) -> io::Result<Option<RegKey>> {
    let (hive, rest) = path.split_once('\\').unwrap_or((path, ""));
    let root = RegKey::predef(if hive.eq_ignore_ascii_case("HKLM") { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER });
    child(&root, rest)
}
pub fn child(key: &RegKey, name: &str) -> io::Result<Option<RegKey>> {
    match key.open_subkey_with_flags(name, READ) {
        Ok(k) => Ok(Some(k)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
/// For places where "cannot look" and "is not there" mean the same.
pub fn find(path: &str) -> Option<RegKey> {
    open(path).ok().flatten()
}

fn as_text(v: &RegValue) -> String {
    match v.vtype {
        REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ => {
            let wide: Vec<u16> = v.bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
            let text = String::from_utf16_lossy(&wide);
            if v.vtype == REG_MULTI_SZ {
                text.trim_end_matches('\0').split('\0').collect::<Vec<_>>().join("; ")
            } else {
                text.split('\0').next().unwrap_or("").to_string()
            }
        }
        REG_DWORD => u32::from_reg_value(v).map(|n| (n as i32).to_string()).unwrap_or_default(),
        REG_QWORD => u64::from_reg_value(v).map(|n| (n as i64).to_string()).unwrap_or_default(),
        _ => v.bytes.iter().map(u8::to_string).collect::<Vec<_>>().join("; "),
    }
}
/// A value as text, without replacing %variables%. Empty if it does not exist.
pub fn text(key: &RegKey, name: &str) -> String {
    key.get_raw_value(name).map(|v| as_text(&v).trim().to_string()).unwrap_or_default()
}
pub fn number(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value::<u32, _>(name).ok()
}
pub fn bytes(key: &RegKey, name: &str) -> Vec<u8> {
    key.get_raw_value(name).map(|v| v.bytes.to_vec()).unwrap_or_default()
}
/// Names and values, as text.
pub fn values(key: &RegKey) -> Vec<(String, String)> {
    key.enum_values().flatten().map(|(n, v)| (n, as_text(&v).trim().to_string())).collect()
}
pub fn names(key: &RegKey) -> Vec<String> {
    key.enum_keys().flatten().collect()
}
