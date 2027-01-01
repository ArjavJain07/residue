//! Dates as text.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

fn now() -> SYSTEMTIME {
    // SAFETY: takes nothing and returns a plain value.
    unsafe { GetLocalTime() }
}
pub fn today() -> String {
    let t = now();
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
/// For people: "2026-01-31 at 18:05:09"
pub fn stamp() -> String {
    let t = now();
    format!("{} at {:02}:{:02}:{:02}", today(), t.wHour, t.wMinute, t.wSecond)
}
/// For file names: "20260131-180509"
pub fn compact() -> String {
    let t = now();
    format!("{}-{:02}{:02}{:02}", today().replace('-', ""), t.wHour, t.wMinute, t.wSecond)
}
fn utc(time: FILETIME) -> SYSTEMTIME {
    let mut out = SYSTEMTIME::default();
    // SAFETY: both point to valid values for the whole call.
    let _ = unsafe { FileTimeToSystemTime(&time, &mut out) };
    out
}
pub fn local_date(time: FILETIME) -> String {
    let from = utc(time);
    let mut t = SYSTEMTIME::default();
    // SAFETY: both point to valid values for the whole call.
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &from, &mut t) }.is_err() {
        t = from;
    }
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
/// A file date in full detail: "2026-01-31 18:05:09.1234567", in UTC.
pub fn exact(ticks: u64) -> String {
    let t = utc(FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 });
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:07}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, ticks % 10_000_000)
}
