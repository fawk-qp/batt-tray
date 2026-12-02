use crate::device::{classify_device, sanitize_device_text, store_candidate, DeviceEntry, DeviceKind, DeviceState};
use crate::history::{is_reparse_point, DeviceHistory};
use crate::win32::*;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};

const VID_LOGITECH: u16 = 0x046D;
const VID_RAZER: u16 = 0x1532;
const HIDPP_SW_ID: u8 = 0x0B;
const COMPX_TIMEOUT_MS: u32 = 400;
const MAX_CACHE_ENTRIES: usize = 64;
const MAX_CUSTOM_DEVICES_BYTES: i64 = 65_536;

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.is_null() {
            unsafe { CloseHandle(self.0); }
        }
    }
}

struct DevInfoGuard(HDEVINFO);
impl Drop for DevInfoGuard {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.is_null() {
            unsafe { SetupDiDestroyDeviceInfoList(self.0); }
        }
    }
}

struct PreparsedGuard(*mut c_void);
impl Drop for PreparsedGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { HidD_FreePreparsedData(self.0); }
        }
    }
}

struct EventGuard(HANDLE);
impl Drop for EventGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0); }
        }
    }
}

#[derive(Clone, Copy)]
struct RazerPidSpec {
    pid: u16,
    tx_id: u8,
    kind: DeviceKind,
    name: &'static str,
}

const RAZER_PIDS: &[RazerPidSpec] = &[
    RazerPidSpec { pid: 0x00A5, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Viper V2 Pro" },
    RazerPidSpec { pid: 0x00A6, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Viper V2 Pro" },
    RazerPidSpec { pid: 0x00C0, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Viper V3 Pro" },
    RazerPidSpec { pid: 0x00C1, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Viper V3 Pro" },
    RazerPidSpec { pid: 0x00B6, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer DeathAdder V3 Pro" },
    RazerPidSpec { pid: 0x00B7, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer DeathAdder V3 Pro" },
    RazerPidSpec { pid: 0x00AA, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Basilisk V3 Pro" },
    RazerPidSpec { pid: 0x00AB, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Basilisk V3 Pro" },
    RazerPidSpec { pid: 0x00AF, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Cobra Pro" },
    RazerPidSpec { pid: 0x00B0, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Cobra Pro" },
    RazerPidSpec { pid: 0x00A7, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Naga V2 Pro" },
    RazerPidSpec { pid: 0x00A8, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Naga V2 Pro" },
    RazerPidSpec { pid: 0x00B8, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer Viper V3 HyperSpeed" },
    RazerPidSpec { pid: 0x00C2, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer DeathAdder V3 HyperSpeed" },
    RazerPidSpec { pid: 0x00C3, tx_id: 0x1F, kind: DeviceKind::Mouse, name: "Razer DeathAdder V3 HyperSpeed" },
    RazerPidSpec { pid: 0x007A, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer Viper Ultimate" },
    RazerPidSpec { pid: 0x007B, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer Viper Ultimate" },
    RazerPidSpec { pid: 0x007C, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer DeathAdder V2 Pro" },
    RazerPidSpec { pid: 0x007D, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer DeathAdder V2 Pro" },
    RazerPidSpec { pid: 0x0086, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer Basilisk Ultimate" },
    RazerPidSpec { pid: 0x0088, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer Basilisk Ultimate" },
    RazerPidSpec { pid: 0x0094, tx_id: 0x3F, kind: DeviceKind::Mouse, name: "Razer Orochi V2" },
    RazerPidSpec { pid: 0x025A, tx_id: 0x3F, kind: DeviceKind::Keyboard, name: "Razer BlackWidow V3 Pro" },
    RazerPidSpec { pid: 0x025C, tx_id: 0x3F, kind: DeviceKind::Keyboard, name: "Razer BlackWidow V3 Pro" },
];

fn lookup_razer_pid(pid: u16) -> Option<RazerPidSpec> {
    RAZER_PIDS.iter().copied().find(|s| s.pid == pid)
}

#[derive(Clone, Copy)]
struct CompxPidSpec {
    vid: u16,
    pid: u16,
    name: &'static str,
}

const COMPX_PIDS: &[CompxPidSpec] = &[
    CompxPidSpec { vid: 0x3554, pid: 0xF503, name: "VGN Dragonfly F1 Pro" },
    CompxPidSpec { vid: 0x3554, pid: 0xFB3E, name: "VGN F2 Pro Max" },
    CompxPidSpec { vid: 0x3554, pid: 0xF58A, name: "VXE R1 Pro Max" },
    CompxPidSpec { vid: 0x3554, pid: 0xF58E, name: "VXE R1 SE+" },
    CompxPidSpec { vid: 0x373B, pid: 0x1085, name: "VXE R1 SE+" },
    CompxPidSpec { vid: 0x373B, pid: 0x104D, name: "VXE MAD R" },
    CompxPidSpec { vid: 0x373B, pid: 0x1040, name: "VXE MAD R" },
    CompxPidSpec { vid: 0x373B, pid: 0x1031, name: "ATK F1 Ultimate" },
    CompxPidSpec { vid: 0x373B, pid: 0x11D9, name: "ATK A9 Ultimate" },
    CompxPidSpec { vid: 0x373B, pid: 0x101B, name: "ATK X1 Ultimate" },
    CompxPidSpec { vid: 0x3554, pid: 0xF524, name: "Zaopin Z2 Mini" },
    CompxPidSpec { vid: 0x3554, pid: 0xF5F7, name: "Scyrox V8" },
    CompxPidSpec { vid: 0x260D, pid: 0x1175, name: "Dareu A950" },
    CompxPidSpec { vid: 0x260D, pid: 0x1154, name: "Dareu A950" },
];

const COMPX20_PIDS: &[CompxPidSpec] = &[
    CompxPidSpec { vid: 0x3554, pid: 0xFA09, name: "Aula F75" },
];

fn lookup_compx_pid(vid: u16, pid: u16) -> Option<CompxPidSpec> {
    COMPX_PIDS.iter().copied().find(|s| s.vid == vid && s.pid == pid)
}

fn lookup_compx20_pid(vid: u16, pid: u16) -> Option<CompxPidSpec> {
    COMPX20_PIDS.iter().copied().find(|s| s.vid == vid && s.pid == pid)
}

fn is_compx17_vid(vid: u16) -> bool {
    matches!(vid, 0x3554 | 0x373B)
}

fn is_compx20_vid(vid: u16) -> bool {
    matches!(vid, 0x3554 | 0x373B | 0x258A | 0x41E4)
}

fn is_known_vendor_vid(vid: u16) -> bool {
    matches!(vid, VID_LOGITECH | VID_RAZER | 0x3554 | 0x373B | 0x258A | 0x41E4 | 0x260D)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomProtocol {
    Hidpp,
    Razer91,
    Compx17,
    Compx20,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomDeviceSpec {
    pub vid: u16,
    pub pid: u16,
    pub protocol: CustomProtocol,
    pub slot: Option<DeviceKind>,
    pub razer_tx_id: Option<u8>,
    pub hidpp_receiver: Option<bool>,
    pub name: String,
}

fn parse_hex_u16(raw: &str) -> Option<u16> {
    let t = raw.trim();
    let hex = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    if hex.is_empty() || hex.len() > 4 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(hex, 16).ok().filter(|&v| v != 0)
}

pub fn parse_custom_devices_tsv(raw: &str) -> Vec<CustomDeviceSpec> {
    let mut out: Vec<CustomDeviceSpec> = Vec::new();
    let raw = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);

    for line in raw.lines() {
        if out.len() >= MAX_CACHE_ENTRIES {
            break;
        }
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let mut cols = line.split('\t');
        let (Some(vid_s), Some(pid_s), Some(proto_s), Some(slot_s), Some(param_s), Some(name_s)) =
            (cols.next(), cols.next(), cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        if cols.next().is_some() {
            continue;
        }

        let Some(vid) = parse_hex_u16(vid_s) else {
            continue;
        };
        let Some(pid) = parse_hex_u16(pid_s) else {
            continue;
        };

        let protocol = match proto_s.trim().to_ascii_lowercase().as_str() {
            "hidpp" => CustomProtocol::Hidpp,
            "razer91" => CustomProtocol::Razer91,
            "compx17" => CustomProtocol::Compx17,
            "compx20" => CustomProtocol::Compx20,
            _ => continue,
        };

        let slot = match slot_s.trim().to_ascii_lowercase().as_str() {
            "mouse" => Some(DeviceKind::Mouse),
            "keyboard" => Some(DeviceKind::Keyboard),
            "headset" => Some(DeviceKind::Headphones),
            "" | "-" => None,
            _ => continue,
        };

        let param_low = param_s.trim().to_ascii_lowercase();
        let mut razer_tx_id = None;
        let mut hidpp_receiver = None;
        if !param_low.is_empty() && param_low != "-" && param_low != "auto" {
            match protocol {
                CustomProtocol::Razer91 => {
                    let hex = param_low.strip_prefix("0x").unwrap_or(&param_low);
                    if hex.is_empty() || hex.len() > 2 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        continue;
                    }
                    let Ok(tx) = u8::from_str_radix(hex, 16) else {
                        continue;
                    };
                    if tx == 0 {
                        continue;
                    }
                    razer_tx_id = Some(tx);
                }
                CustomProtocol::Hidpp => {
                    if param_low == "receiver" || param_low == "1" {
                        hidpp_receiver = Some(true);
                    } else if param_low == "direct" || param_low == "0" {
                        hidpp_receiver = Some(false);
                    } else {
                        continue;
                    }
                }
                CustomProtocol::Compx17 | CustomProtocol::Compx20 => {
                    continue;
                }
            }
        }

        let name_clean = sanitize_device_text(name_s, 64);
        let name = if name_clean == "-" { String::new() } else { name_clean };

        let spec = CustomDeviceSpec {
            vid,
            pid,
            protocol,
            slot,
            razer_tx_id,
            hidpp_receiver,
            name,
        };
        if let Some(existing) = out.iter_mut().find(|e| e.vid == vid && e.pid == pid) {
            *existing = spec;
        } else {
            out.push(spec);
        }
    }

    out
}

fn load_custom_devices() -> Vec<CustomDeviceSpec> {
    let Some(dir) = DeviceHistory::storage_dir() else {
        return Vec::new();
    };
    if is_reparse_point(&dir) {
        return Vec::new();
    }
    let path = dir.join("devices.tsv");
    let path_w: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let h = HandleGuard(unsafe {
        CreateFileW(
            path_w.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    });
    if h.0 == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    unsafe {
        if GetFileType(h.0) != FILE_TYPE_DISK {
            return Vec::new();
        }
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        if GetFileInformationByHandle(h.0, &mut info) == 0 {
            return Vec::new();
        }
        if (info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) != 0 {
            return Vec::new();
        }
        let mut fsize: i64 = 0;
        if GetFileSizeEx(h.0, &mut fsize) == 0 || fsize <= 0 || fsize > MAX_CUSTOM_DEVICES_BYTES {
            return Vec::new();
        }
        let mut buf = vec![0u8; fsize as usize];
        let mut total = 0usize;
        while total < buf.len() {
            let mut read_bytes = 0u32;
            let ok = ReadFile(
                h.0,
                buf[total..].as_mut_ptr() as *mut c_void,
                (buf.len() - total) as u32,
                &mut read_bytes,
                null_mut(),
            );
            if ok == 0 || read_bytes == 0 {
                break;
            }
            total += read_bytes as usize;
        }
        buf.truncate(total);
        let Ok(text) = std::str::from_utf8(&buf) else {
            return Vec::new();
        };
        parse_custom_devices_tsv(text)
    }
}

fn is_logitech_receiver_pid(pid: u16) -> bool {
    matches!(pid, 0xC52B | 0xC548 | 0xC547 | 0xC539 | 0xC53F)
}

unsafe fn read_hid_product_string(h: HANDLE) -> String {
    let mut buf = [0u16; 128];
    if HidD_GetProductString(h, buf.as_mut_ptr() as *mut c_void, (buf.len() * 2 - 2) as u32) == 0 {
        return String::new();
    }
    buf[127] = 0;
    sanitize_device_text(&from_wide_slice(&buf), 64)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TransactStatus {
    Matched,
    TimedOut,
    Error,
}

unsafe fn hid_transact_overlapped<F>(
    h: HANDLE,
    tx: &[u8],
    rx: &mut [u8],
    min_match_len: usize,
    mut match_fn: F,
    total_timeout_ms: u32,
) -> TransactStatus
where
    F: FnMut(&[u8]) -> bool,
{
    let ev_w = EventGuard(CreateEventW(null_mut(), 1, 0, null()));
    if ev_w.0.is_null() {
        return TransactStatus::Error;
    }
    let mut ov_w = OVERLAPPED { hEvent: ev_w.0, ..Default::default() };
    let mut written = 0u32;
    let ok_w = WriteFile(
        h,
        tx.as_ptr() as *const c_void,
        tx.len() as u32,
        &mut written,
        &mut ov_w as *mut OVERLAPPED as *mut c_void,
    );
    if ok_w == 0 {
        if GetLastError() != ERROR_IO_PENDING {
            return TransactStatus::Error;
        }
        let wrc = WaitForSingleObject(ov_w.hEvent, total_timeout_ms);
        if wrc != WAIT_OBJECT_0 {
            CancelIoEx(h, &mut ov_w);
            GetOverlappedResult(h, &mut ov_w, &mut written, 1);
            return if wrc == WAIT_TIMEOUT {
                TransactStatus::TimedOut
            } else {
                TransactStatus::Error
            };
        }
        if GetOverlappedResult(h, &mut ov_w, &mut written, 0) == 0 {
            return TransactStatus::Error;
        }
    }

    let deadline = GetTickCount64() + total_timeout_ms as u64;
    let ev_r = EventGuard(CreateEventW(null_mut(), 1, 0, null()));
    if ev_r.0.is_null() {
        return TransactStatus::Error;
    }
    let mut ov_r = OVERLAPPED { hEvent: ev_r.0, ..Default::default() };

    while GetTickCount64() < deadline {
        ResetEvent(ov_r.hEvent);
        let mut read_bytes = 0u32;
        let ok_r = ReadFile(
            h,
            rx.as_mut_ptr() as *mut c_void,
            rx.len() as u32,
            &mut read_bytes,
            &mut ov_r,
        );
        if ok_r == 0 {
            if GetLastError() != ERROR_IO_PENDING {
                return TransactStatus::Error;
            }
            let now = GetTickCount64();
            let rem = deadline.saturating_sub(now) as u32;
            let rrc = WaitForSingleObject(ov_r.hEvent, rem);
            if rrc != WAIT_OBJECT_0 {
                CancelIoEx(h, &mut ov_r);
                GetOverlappedResult(h, &mut ov_r, &mut read_bytes, 1);
                return if rrc == WAIT_TIMEOUT {
                    TransactStatus::TimedOut
                } else {
                    TransactStatus::Error
                };
            }
            if GetOverlappedResult(h, &mut ov_r, &mut read_bytes, 0) == 0 {
                return TransactStatus::Error;
            }
        }
        let n = read_bytes as usize;
        if n >= min_match_len && n <= rx.len() && match_fn(&rx[..n]) {
            return TransactStatus::Matched;
        }
    }
    TransactStatus::TimedOut
}

pub fn voltage_to_percent(mv: i32) -> i32 {
    const LI_ION: &[(i32, i32)] = &[
        (4186, 100), (4067, 90), (3989, 80), (3922, 70), (3859, 60), (3811, 50),
        (3783, 40),  (3763, 30), (3743, 20), (3706, 10), (3663, 5),  (3500, 0),
    ];
    const AA: &[(i32, i32)] = &[
        (1500, 100), (1400, 85), (1300, 65), (1250, 45), (1200, 25), (1100, 10), (1000, 0),
    ];

    let pts = if mv >= 2500 {
        LI_ION
    } else if mv >= 900 {
        AA
    } else {
        return -1;
    };

    if mv >= pts[0].0 {
        return pts[0].1;
    }
    for i in 1..pts.len() {
        if mv >= pts[i].0 {
            let dm = pts[i - 1].0 - pts[i].0;
            let dp = pts[i - 1].1 - pts[i].1;
            if dm <= 0 {
                return pts[i].1;
            }
            return pts[i].1 + ((mv - pts[i].0) * dp + dm / 2) / dm;
        }
    }
    0
}

pub fn parse_hidpp_battery_response(feat_id: u16, resp: &[u8]) -> Option<(i32, bool)> {
    if resp.len() < 7 {
        return None;
    }
    match feat_id {
        0x1004 => {
            let mut pct = resp[4] as i32;
            if pct == 0 {
                let bits = resp[5];
                pct = if (bits & 0x08) != 0 {
                    90
                } else if (bits & 0x04) != 0 {
                    50
                } else if (bits & 0x02) != 0 {
                    20
                } else if (bits & 0x01) != 0 {
                    5
                } else {
                    0
                };
            }
            if !(0..=100).contains(&pct) {
                return None;
            }
            Some((pct, (1..=4).contains(&resp[6])))
        }
        0x1000 => {
            if resp[4] > 100 {
                return None;
            }
            Some((resp[4] as i32, (1..=4).contains(&resp[6])))
        }
        0x1001 => {
            let mv = ((resp[4] as i32) << 8) | (resp[5] as i32);
            let pct = voltage_to_percent(mv);
            if pct < 0 {
                return None;
            }
            Some((pct, (resp[6] & 0x80) != 0))
        }
        _ => None,
    }
}

pub fn razer_calc_crc(buf: &[u8; 91]) -> u8 {
    let mut crc = 0u8;
    for &b in &buf[3..=88] {
        crc ^= b;
    }
    crc
}

pub fn parse_razer_battery_response(resp: &[u8; 91], expected_tx_id: u8) -> Option<i32> {
    if resp[1] != 0x02
        || resp[2] != expected_tx_id
        || resp[7] != 0x07
        || resp[8] != 0x80
        || resp[89] != razer_calc_crc(resp)
    {
        return None;
    }
    let pct = ((resp[10] as i32) * 100 + 127) / 255;
    if (0..=100).contains(&pct) { Some(pct) } else { None }
}

pub fn parse_hidpp_ping_response(resp: &[u8]) -> bool {
    resp.len() >= 20 && resp[6] == 0xAA && resp[4] >= 2
}

pub fn build_compx_battery_request() -> [u8; 17] {
    let mut tx = [0u8; 17];
    tx[0] = 0x08;
    tx[1] = 0x04;
    tx[16] = 0x49;
    tx
}

pub fn parse_compx_battery_response(resp: &[u8]) -> Option<(i32, bool)> {
    if resp.len() < 17 || resp[0] != 0x08 || resp[1] != 0x04 {
        return None;
    }
    let sum: u32 = resp[..17].iter().map(|&b| b as u32).sum();
    if (sum & 0xFF) != 0x55 || resp[6] > 100 {
        return None;
    }
    let pct = resp[6] as i32;
    let charging = resp[7] != 0 && pct < 100;
    Some((pct, charging))
}

pub fn build_compx20_battery_request() -> [u8; 20] {
    let mut tx = [0u8; 20];
    tx[0] = 0x13;
    tx[1] = 0x4A;
    tx[2] = 0x01;
    tx[19] = 0x5E;
    tx
}

pub fn parse_compx20_battery_response(resp: &[u8]) -> Option<(i32, bool)> {
    if resp.len() < 20 || resp[0] != 0x13 || resp[1] != 0x4A || resp[2] != 0x01 {
        return None;
    }
    let sum: u32 = resp[..19].iter().map(|&b| b as u32).sum();
    if (sum & 0xFF) as u8 != resp[19] || resp[5] > 100 {
        return None;
    }
    Some((resp[5] as i32, false))
}

unsafe fn hidpp_call(
    h: HANDLE,
    out_cap: usize,
    in_cap: usize,
    dev_idx: u8,
    feat_idx: u8,
    func_id: u8,
    params: &[u8],
) -> Result<Vec<u8>, bool> {
    let mut tx = vec![0u8; out_cap.max(20)];
    tx[0] = 0x11;
    tx[1] = dev_idx;
    tx[2] = feat_idx;
    tx[3] = (func_id << 4) | HIDPP_SW_ID;
    let copy_len = params.len().min(16);
    tx[4..4 + copy_len].copy_from_slice(&params[..copy_len]);

    let mut rx = vec![0u8; in_cap.max(20)];
    let status = hid_transact_overlapped(
        h,
        &tx,
        &mut rx,
        7,
        |r| {
            if r[0] == 0x10 && r.len() >= 7 && r[1] == dev_idx && (r[2] == 0x8F || r[2] == 0xFF) {
                return true;
            }
            if r[0] == 0x11 && r.len() >= 20 && r[1] == dev_idx {
                if r[2] == 0xFF || r[2] == 0x8F {
                    return true;
                }
                return r[2] == feat_idx && (r[3] & 0x0F) == HIDPP_SW_ID;
            }
            false
        },
        150,
    );
    if status != TransactStatus::Matched {
        return Err(false);
    }
    if rx[2] == 0xFF || rx[2] == 0x8F {
        return Err(true);
    }
    Ok(rx)
}

unsafe fn hidpp_find_feature(
    h: HANDLE,
    out_cap: usize,
    in_cap: usize,
    dev_idx: u8,
    feat_id: u16,
) -> Result<u8, bool> {
    let params = [(feat_id >> 8) as u8, (feat_id & 0xFF) as u8];
    let resp = hidpp_call(h, out_cap, in_cap, dev_idx, 0x00, 0x00, &params)?;
    Ok(resp[4])
}

unsafe fn query_hidpp_device_info(
    h: HANDLE,
    out_cap: usize,
    in_cap: usize,
    dev_idx: u8,
) -> (String, DeviceKind) {
    let mut name = String::new();
    let mut kind = DeviceKind::Unknown;

    let Ok(name_feat) = hidpp_find_feature(h, out_cap, in_cap, dev_idx, 0x0005) else {
        return (name, kind);
    };
    if name_feat == 0 {
        return (name, kind);
    }

    if let Ok(resp) = hidpp_call(h, out_cap, in_cap, dev_idx, name_feat, 0x00, &[]) {
        let name_len = (resp[4] as usize).min(64);
        let mut raw = Vec::with_capacity(name_len);
        while raw.len() < name_len {
            let off = raw.len() as u8;
            let Ok(chunk_resp) = hidpp_call(h, out_cap, in_cap, dev_idx, name_feat, 0x01, &[off]) else {
                break;
            };
            let take_n = (name_len - raw.len()).min(16);
            for &b in &chunk_resp[4..4 + take_n] {
                if b == 0 {
                    break;
                }
                raw.push(b);
            }
            if take_n == 0 {
                break;
            }
        }
        name = sanitize_device_text(&String::from_utf8_lossy(&raw), 64);
    }

    if let Ok(resp) = hidpp_call(h, out_cap, in_cap, dev_idx, name_feat, 0x02, &[]) {
        kind = match resp[4] {
            0 => DeviceKind::Keyboard,
            3 => DeviceKind::Mouse,
            8 => DeviceKind::Headphones,
            _ => DeviceKind::Unknown,
        };
    }

    (name, kind)
}

#[derive(Clone)]
struct HidppCacheEntry {
    pinged: bool,
    bat_feat_id: u16,
    bat_feat_idx: u8,
    name: String,
    kind: DeviceKind,
}

unsafe fn hidpp_ping(
    h: HANDLE,
    out_cap: usize,
    in_cap: usize,
    dev_idx: u8,
) -> Result<bool, bool> {
    let params = [0x00u8, 0x00u8, 0xAAu8];
    match hidpp_call(h, out_cap, in_cap, dev_idx, 0x00, 0x01, &params) {
        Ok(resp) => Ok(parse_hidpp_ping_response(&resp)),
        Err(proto_err) => Err(proto_err),
    }
}

#[derive(Clone, Copy)]
struct NegCacheEntry {
    fail_count: u32,
    backoff_until_ms: u64,
}

fn hidpp_cache() -> &'static Mutex<HashMap<String, HidppCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, HidppCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn razer_tx_cache() -> &'static Mutex<HashMap<String, u8>> {
    static CACHE: OnceLock<Mutex<HashMap<String, u8>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn neg_cache() -> &'static Mutex<HashMap<String, NegCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, NegCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn neg_backoff_ms(fail_count: u32) -> u64 {
    match fail_count {
        0 => 0,
        1 => 240_000,
        2 => 600_000,
        _ => 1_800_000,
    }
}

fn neg_should_skip(path_key: &str, now_ms: u64) -> bool {
    let key = path_key.to_lowercase();
    neg_cache()
        .lock()
        .ok()
        .and_then(|g| g.get(&key).copied())
        .map(|e| now_ms < e.backoff_until_ms)
        .unwrap_or(false)
}

fn neg_record_failure(path_key: &str, now_ms: u64) {
    let key = path_key.to_lowercase();
    if let Ok(mut g) = neg_cache().lock() {
        if let Some(entry) = g.get_mut(&key) {
            entry.fail_count = entry.fail_count.saturating_add(1);
            entry.backoff_until_ms = now_ms.saturating_add(neg_backoff_ms(entry.fail_count));
            return;
        }
        if g.len() >= MAX_CACHE_ENTRIES {
            if let Some(evict_key) = g
                .iter()
                .min_by_key(|(_, e)| e.backoff_until_ms)
                .map(|(k, _)| k.clone())
            {
                g.remove(&evict_key);
            }
        }
        g.insert(
            key,
            NegCacheEntry {
                fail_count: 1,
                backoff_until_ms: now_ms.saturating_add(neg_backoff_ms(1)),
            },
        );
    }
}

fn neg_record_success(path_key: &str) {
    let key = path_key.to_lowercase();
    if let Ok(mut g) = neg_cache().lock() {
        g.remove(&key);
    }
}

pub fn reset_negative_cache() {
    if let Ok(mut g) = neg_cache().lock() {
        g.clear();
    }
    if let Ok(mut g) = razer_tx_cache().lock() {
        g.clear();
    }
}

unsafe fn probe_logitech_hidpp(
    out: &mut [DeviceState; 3],
    path_u16: &[u16],
    path_key: &str,
    pid: u16,
    out_cap: usize,
    in_cap: usize,
    slot_override: Option<DeviceKind>,
    hidpp_receiver: Option<bool>,
    name_override: &str,
) -> bool {
    let h = HandleGuard(CreateFileW(
        path_u16.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null_mut(),
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
        null_mut(),
    ));
    if h.0 == INVALID_HANDLE_VALUE {
        return false;
    }

    let product_fallback = read_hid_product_string(h.0);
    let is_receiver = hidpp_receiver.unwrap_or_else(|| is_logitech_receiver_pid(pid));
    let mut targets = vec![0xFFu8];
    if is_receiver {
        targets.extend(1u8..=6u8);
    }

    let mut saw_reply = false;
    for dev_idx in targets {
        let cache_key = format!("{}#{}", path_key.to_lowercase(), dev_idx);
        let cached = hidpp_cache().lock().ok().and_then(|g| g.get(&cache_key).cloned());

        if let Some(c) = cached.filter(|e| e.pinged) {
            let func_id = if c.bat_feat_id == 0x1004 { 0x01 } else { 0x00 };
            if let Ok(resp) = hidpp_call(h.0, out_cap, in_cap, dev_idx, c.bat_feat_idx, func_id, &[]) {
                saw_reply = true;
                if let Some((pct, charging)) = parse_hidpp_battery_response(c.bat_feat_id, &resp) {
                    let name = if !is_receiver && !name_override.is_empty() {
                        name_override.to_string()
                    } else if !c.name.is_empty() {
                        c.name
                    } else if !name_override.is_empty() {
                        name_override.to_string()
                    } else {
                        product_fallback.clone()
                    };
                    let mut k = slot_override.unwrap_or(c.kind);
                    if k == DeviceKind::Unknown {
                        k = classify_device(&name, "", 0);
                    }
                    if k == DeviceKind::Unknown {
                        k = DeviceKind::Mouse;
                    }
                    store_candidate(
                        out,
                        k,
                        DeviceEntry {
                            key: String::new(),
                            name,
                            container_id: String::new(),
                            bth_addr: 0,
                            percent: pct,
                            charging,
                            active_audio: false,
                            connected: true,
                        },
                    );
                    continue;
                }
            }
            if let Ok(mut g) = hidpp_cache().lock() {
                g.remove(&cache_key);
            }
            continue;
        }

        match hidpp_ping(h.0, out_cap, in_cap, dev_idx) {
            Ok(true) => {
                saw_reply = true;
            }
            Ok(false) => continue,
            Err(true) => {
                saw_reply = true;
                continue;
            }
            Err(false) => continue,
        }

        let mut found = None;
        let mut proto_err = false;
        for &fid in &[0x1004u16, 0x1000u16, 0x1001u16] {
            match hidpp_find_feature(h.0, out_cap, in_cap, dev_idx, fid) {
                Ok(fidx) if fidx != 0 => {
                    found = Some((fid, fidx));
                    break;
                }
                Ok(_) => {}
                Err(true) => {
                    proto_err = true;
                    break;
                }
                Err(false) => {}
            }
        }
        let Some((bat_feat_id, bat_feat_idx)) = found else {
            let _ = proto_err;
            continue;
        };
        if proto_err {
            continue;
        }

        let func_id = if bat_feat_id == 0x1004 { 0x01 } else { 0x00 };
        let Ok(bat_resp) = hidpp_call(h.0, out_cap, in_cap, dev_idx, bat_feat_idx, func_id, &[]) else {
            continue;
        };
        let Some((pct, charging)) = parse_hidpp_battery_response(bat_feat_id, &bat_resp) else {
            continue;
        };

        let (mut dev_name, mut dev_kind) = query_hidpp_device_info(h.0, out_cap, in_cap, dev_idx);
        if !is_receiver && !name_override.is_empty() {
            dev_name = name_override.to_string();
        }
        if dev_name.is_empty() && !name_override.is_empty() {
            dev_name = name_override.to_string();
        }
        if dev_name.is_empty() && !is_receiver {
            dev_name = product_fallback.clone();
        }
        if dev_name.is_empty() {
            dev_name = "Logitech Device".to_string();
        }
        if let Some(sk) = slot_override {
            dev_kind = sk;
        }
        if dev_kind == DeviceKind::Unknown {
            dev_kind = classify_device(&dev_name, "", 0);
        }
        if dev_kind == DeviceKind::Unknown {
            dev_kind = DeviceKind::Mouse;
        }

        if let Ok(mut g) = hidpp_cache().lock() {
            if g.len() >= MAX_CACHE_ENTRIES {
                g.clear();
            }
            g.insert(
                cache_key,
                HidppCacheEntry {
                    pinged: true,
                    bat_feat_id,
                    bat_feat_idx,
                    name: dev_name.clone(),
                    kind: dev_kind,
                },
            );
        }

        store_candidate(
            out,
            dev_kind,
            DeviceEntry {
                key: String::new(),
                name: dev_name,
                container_id: String::new(),
                bth_addr: 0,
                percent: pct,
                charging,
                active_audio: false,
                connected: true,
            },
        );

        if !is_receiver && dev_idx == 0xFF {
            break;
        }
    }
    saw_reply
}

unsafe fn razer_feature_query(h: HANDLE, tx_id: u8, cmd_id: u8, resp: &mut [u8; 91]) -> bool {
    let mut req = [0u8; 91];
    req[2] = tx_id;
    req[6] = 0x02;
    req[7] = 0x07;
    req[8] = cmd_id;
    req[89] = razer_calc_crc(&req);

    if HidD_SetFeature(h, req.as_mut_ptr() as *mut c_void, req.len() as u32) == 0 {
        return false;
    }
    Sleep(35);

    resp.fill(0);
    if HidD_GetFeature(h, resp.as_mut_ptr() as *mut c_void, resp.len() as u32) == 0 {
        return false;
    }
    resp[1] == 0x02
        && resp[2] == tx_id
        && resp[7] == 0x07
        && resp[8] == cmd_id
        && resp[89] == razer_calc_crc(resp)
}

unsafe fn probe_razer_device(
    out: &mut [DeviceState; 3],
    h: HANDLE,
    path_key: &str,
    spec: Option<RazerPidSpec>,
    slot_override: Option<DeviceKind>,
    tx_override: Option<u8>,
    name_override: &str,
) -> bool {
    let path_low = path_key.to_lowercase();
    let cached_tx = if tx_override.is_none() && spec.is_none() {
        razer_tx_cache().lock().ok().and_then(|g| g.get(&path_low).copied())
    } else {
        None
    };

    let mut candidates: Vec<u8> = Vec::with_capacity(3);
    if let Some(tx) = tx_override {
        candidates.push(tx);
    } else if let Some(sp) = spec {
        candidates.push(sp.tx_id);
    } else {
        if let Some(tx) = cached_tx {
            candidates.push(tx);
        }
        for tx in [0x1Fu8, 0x3Fu8] {
            if !candidates.contains(&tx) {
                candidates.push(tx);
            }
        }
    }

    let mut resp = [0u8; 91];
    let mut found: Option<(u8, i32)> = None;
    for tx_id in candidates {
        if razer_feature_query(h, tx_id, 0x80, &mut resp) {
            if let Some(pct) = parse_razer_battery_response(&resp, tx_id) {
                found = Some((tx_id, pct));
                break;
            }
        }
        if cached_tx == Some(tx_id) {
            if let Ok(mut g) = razer_tx_cache().lock() {
                g.remove(&path_low);
            }
        }
    }
    let Some((tx_id, pct)) = found else {
        return false;
    };

    if tx_override.is_none() && spec.is_none() {
        if let Ok(mut g) = razer_tx_cache().lock() {
            if g.len() >= MAX_CACHE_ENTRIES {
                g.clear();
            }
            g.insert(path_low, tx_id);
        }
    }

    let mut ch_resp = [0u8; 91];
    let charging = razer_feature_query(h, tx_id, 0x84, &mut ch_resp) && ch_resp[10] != 0;

    let mut name = if !name_override.is_empty() {
        name_override.to_string()
    } else {
        read_hid_product_string(h)
    };
    if name.is_empty() {
        name = spec.map(|s| s.name).unwrap_or("Razer Wireless Device").to_string();
    }

    let kind = if let Some(k) = slot_override {
        k
    } else if let Some(sp) = spec {
        sp.kind
    } else {
        let cls = classify_device(&name, "", 0);
        if cls != DeviceKind::Unknown { cls } else { DeviceKind::Mouse }
    };

    store_candidate(
        out,
        kind,
        DeviceEntry {
            key: String::new(),
            name,
            container_id: String::new(),
            bth_addr: 0,
            percent: pct,
            charging,
            active_audio: false,
            connected: true,
        },
    );
    true
}

unsafe fn probe_compx_protocol(
    out: &mut [DeviceState; 3],
    path_u16: &[u16],
    tx_proto: &[u8],
    min_len: usize,
    parse_fn: fn(&[u8]) -> Option<(i32, bool)>,
    default_kind: DeviceKind,
    fallback_name: &str,
    slot_override: Option<DeviceKind>,
    name_override: &str,
    out_cap: usize,
    in_cap: usize,
) -> bool {
    let h = HandleGuard(CreateFileW(
        path_u16.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null_mut(),
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
        null_mut(),
    ));
    if h.0 == INVALID_HANDLE_VALUE {
        return false;
    }

    let mut tx = vec![0u8; out_cap.max(min_len)];
    tx[..tx_proto.len()].copy_from_slice(tx_proto);
    let mut rx = vec![0u8; in_cap.max(min_len)];

    let mut matched = false;
    for attempt in 0..2 {
        let status = hid_transact_overlapped(
            h.0,
            &tx,
            &mut rx,
            min_len,
            |r| parse_fn(r).is_some(),
            COMPX_TIMEOUT_MS,
        );
        match status {
            TransactStatus::Matched => {
                matched = true;
                break;
            }
            TransactStatus::TimedOut if attempt == 0 => continue,
            _ => break,
        }
    }
    if !matched {
        return false;
    }

    let Some((pct, charging)) = parse_fn(&rx) else {
        return false;
    };

    let mut name = if !name_override.is_empty() {
        name_override.to_string()
    } else {
        read_hid_product_string(h.0)
    };
    if name.is_empty() {
        name = fallback_name.to_string();
    }

    let kind = if let Some(k) = slot_override {
        k
    } else {
        let cls = classify_device(&name, "", 0);
        if cls != DeviceKind::Unknown { cls } else { default_kind }
    };

    store_candidate(
        out,
        kind,
        DeviceEntry {
            key: String::new(),
            name,
            container_id: String::new(),
            bth_addr: 0,
            percent: pct,
            charging,
            active_audio: false,
            connected: true,
        },
    );
    true
}

unsafe fn enumerate_hid_interfaces<F>(mut cb: F)
where
    F: FnMut(HANDLE, &[u16], &str, &HIDD_ATTRIBUTES, &HIDP_CAPS),
{
    let mut hid_guid = GUID::default();
    HidD_GetHidGuid(&mut hid_guid);

    let set = DevInfoGuard(SetupDiGetClassDevsW(
        &hid_guid,
        null(),
        null_mut(),
        DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
    ));
    if set.0 == INVALID_HANDLE_VALUE {
        return;
    }

    let path_offset = size_of::<u32>();
    let detail_cb_size = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
    let mut idx = 0u32;

    loop {
        let mut if_data = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        if SetupDiEnumDeviceInterfaces(set.0, null_mut(), &hid_guid, idx, &mut if_data) == 0 {
            break;
        }
        idx += 1;

        let mut req_size = 0u32;
        SetupDiGetDeviceInterfaceDetailW(set.0, &mut if_data, null_mut(), 0, &mut req_size, null_mut());
        if (req_size as usize) < path_offset + 2 {
            continue;
        }

        let mut raw_detail = vec![0u64; ((req_size as usize) + 7) / 8];
        let detail_ptr = raw_detail.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        (*detail_ptr).cbSize = detail_cb_size;

        if SetupDiGetDeviceInterfaceDetailW(set.0, &mut if_data, detail_ptr, req_size, null_mut(), null_mut()) == 0 {
            continue;
        }

        let path_u16_len = ((req_size as usize) - path_offset) / 2;
        if path_u16_len == 0 {
            continue;
        }
        let path_ptr = (detail_ptr as *const u8).add(path_offset) as *const u16;
        let mut path_buf = std::slice::from_raw_parts(path_ptr, path_u16_len).to_vec();
        if path_buf.last().copied() != Some(0) {
            path_buf.push(0);
        }
        let path_key = from_wide_slice(&path_buf);

        let probe_h = HandleGuard(CreateFileW(
            path_buf.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(),
            OPEN_EXISTING,
            0,
            null_mut(),
        ));
        if probe_h.0 == INVALID_HANDLE_VALUE {
            continue;
        }

        let mut attrs = HIDD_ATTRIBUTES {
            Size: size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        if HidD_GetAttributes(probe_h.0, &mut attrs) == 0 {
            continue;
        }

        let mut ppd_raw: *mut c_void = null_mut();
        if HidD_GetPreparsedData(probe_h.0, &mut ppd_raw) == 0 || ppd_raw.is_null() {
            continue;
        }
        let ppd = PreparsedGuard(ppd_raw);

        let mut caps = HIDP_CAPS::default();
        if HidP_GetCaps(ppd.0, &mut caps) != HIDP_STATUS_SUCCESS {
            continue;
        }

        cb(probe_h.0, &path_buf, &path_key, &attrs, &caps);
    }
}

pub unsafe fn scan_vendor_hid_devices(out: &mut [DeviceState; 3]) {
    let custom_devices = load_custom_devices();
    let now_ms = GetTickCount64();

    enumerate_hid_interfaces(|probe_h, path_buf, path_key, attrs, caps| {
        if let Some(custom) = custom_devices
            .iter()
            .find(|c| c.vid == attrs.VendorID && c.pid == attrs.ProductID)
        {
            let iface_ok = match custom.protocol {
                CustomProtocol::Hidpp => {
                    caps.UsagePage == 0xFF00
                        && (caps.Usage == 0x0001 || caps.Usage == 0x0002)
                        && caps.InputReportByteLength >= 20
                        && caps.OutputReportByteLength >= 20
                }
                CustomProtocol::Razer91 => caps.FeatureReportByteLength == 91,
                CustomProtocol::Compx17 => {
                    caps.UsagePage == 0xFF02
                        && caps.Usage == 0x0002
                        && caps.InputReportByteLength >= 17
                        && caps.OutputReportByteLength >= 17
                }
                CustomProtocol::Compx20 => {
                    caps.UsagePage == 0xFF02
                        && caps.Usage == 0x0002
                        && caps.InputReportByteLength >= 20
                        && caps.OutputReportByteLength >= 20
                }
            };
            if !iface_ok || neg_should_skip(path_key, now_ms) {
                return;
            }
            let ok = match custom.protocol {
                CustomProtocol::Hidpp => probe_logitech_hidpp(
                    out,
                    path_buf,
                    path_key,
                    attrs.ProductID,
                    caps.OutputReportByteLength as usize,
                    caps.InputReportByteLength as usize,
                    custom.slot,
                    custom.hidpp_receiver,
                    &custom.name,
                ),
                CustomProtocol::Razer91 => probe_razer_device(
                    out,
                    probe_h,
                    path_key,
                    lookup_razer_pid(attrs.ProductID),
                    custom.slot,
                    custom.razer_tx_id,
                    &custom.name,
                ),
                CustomProtocol::Compx17 => {
                    let req = build_compx_battery_request();
                    let fallback = lookup_compx_pid(attrs.VendorID, attrs.ProductID)
                        .map(|s| s.name)
                        .unwrap_or("Wireless Mouse");
                    probe_compx_protocol(
                        out,
                        path_buf,
                        &req,
                        17,
                        parse_compx_battery_response,
                        DeviceKind::Mouse,
                        fallback,
                        custom.slot,
                        &custom.name,
                        caps.OutputReportByteLength as usize,
                        caps.InputReportByteLength as usize,
                    )
                }
                CustomProtocol::Compx20 => {
                    let req = build_compx20_battery_request();
                    let fallback = lookup_compx20_pid(attrs.VendorID, attrs.ProductID)
                        .map(|s| s.name)
                        .unwrap_or("Wireless Keyboard");
                    probe_compx_protocol(
                        out,
                        path_buf,
                        &req,
                        20,
                        parse_compx20_battery_response,
                        DeviceKind::Keyboard,
                        fallback,
                        custom.slot,
                        &custom.name,
                        caps.OutputReportByteLength as usize,
                        caps.InputReportByteLength as usize,
                    )
                }
            };
            if ok {
                neg_record_success(path_key);
            } else {
                neg_record_failure(path_key, now_ms);
            }
            return;
        }

        if attrs.VendorID == VID_LOGITECH
            && caps.UsagePage == 0xFF00
            && (caps.Usage == 0x0001 || caps.Usage == 0x0002)
            && caps.InputReportByteLength >= 20
            && caps.OutputReportByteLength >= 20
        {
            if !neg_should_skip(path_key, now_ms) {
                let ok = probe_logitech_hidpp(
                    out,
                    path_buf,
                    path_key,
                    attrs.ProductID,
                    caps.OutputReportByteLength as usize,
                    caps.InputReportByteLength as usize,
                    None,
                    None,
                    "",
                );
                if ok {
                    neg_record_success(path_key);
                } else {
                    neg_record_failure(path_key, now_ms);
                }
            }
            return;
        }

        if attrs.VendorID == VID_RAZER && caps.FeatureReportByteLength == 91 {
            if !neg_should_skip(path_key, now_ms) {
                let spec = lookup_razer_pid(attrs.ProductID);
                let ok = probe_razer_device(out, probe_h, path_key, spec, None, None, "");
                if ok {
                    neg_record_success(path_key);
                } else {
                    neg_record_failure(path_key, now_ms);
                }
            }
            return;
        }

        let spec17 = lookup_compx_pid(attrs.VendorID, attrs.ProductID);
        if caps.UsagePage == 0xFF02
            && caps.Usage == 0x0002
            && ((is_compx17_vid(attrs.VendorID)
                && caps.InputReportByteLength == 17
                && caps.OutputReportByteLength == 17)
                || (spec17.is_some()
                    && caps.InputReportByteLength >= 17
                    && caps.OutputReportByteLength >= 17))
        {
            if !neg_should_skip(path_key, now_ms) {
                let req = build_compx_battery_request();
                let ok = probe_compx_protocol(
                    out,
                    path_buf,
                    &req,
                    17,
                    parse_compx_battery_response,
                    DeviceKind::Mouse,
                    spec17.map(|s| s.name).unwrap_or("Wireless Mouse"),
                    None,
                    "",
                    caps.OutputReportByteLength as usize,
                    caps.InputReportByteLength as usize,
                );
                if ok {
                    neg_record_success(path_key);
                } else {
                    neg_record_failure(path_key, now_ms);
                }
            }
            return;
        }

        let spec20 = lookup_compx20_pid(attrs.VendorID, attrs.ProductID);
        if caps.UsagePage == 0xFF02
            && caps.Usage == 0x0002
            && ((is_compx20_vid(attrs.VendorID)
                && caps.InputReportByteLength == 20
                && caps.OutputReportByteLength == 20)
                || (spec20.is_some()
                    && caps.InputReportByteLength >= 20
                    && caps.OutputReportByteLength >= 20))
        {
            if !neg_should_skip(path_key, now_ms) {
                let req = build_compx20_battery_request();
                let ok = probe_compx_protocol(
                    out,
                    path_buf,
                    &req,
                    20,
                    parse_compx20_battery_response,
                    DeviceKind::Keyboard,
                    spec20.map(|s| s.name).unwrap_or("Wireless Keyboard"),
                    None,
                    "",
                    caps.OutputReportByteLength as usize,
                    caps.InputReportByteLength as usize,
                );
                if ok {
                    neg_record_success(path_key);
                } else {
                    neg_record_failure(path_key, now_ms);
                }
            }
        }
    });
}

pub(crate) unsafe fn attach_and_write_stdout(text: &str) {
    let mut out_h = GetStdHandle(STD_OUTPUT_HANDLE);
    if out_h.is_null() || out_h == INVALID_HANDLE_VALUE || GetFileType(out_h) == 0 {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        out_h = GetStdHandle(STD_OUTPUT_HANDLE);
    }
    if out_h.is_null() || out_h == INVALID_HANDLE_VALUE {
        return;
    }
    let mut mode = 0u32;
    if GetConsoleMode(out_h, &mut mode) != 0 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut written = 0u32;
        WriteConsoleW(out_h, wide.as_ptr(), wide.len() as u32, &mut written, null_mut());
    } else {
        let bytes = text.as_bytes();
        let mut offset = 0usize;
        while offset < bytes.len() {
            let mut written = 0u32;
            let chunk = (bytes.len() - offset).min(u32::MAX as usize) as u32;
            if WriteFile(out_h, bytes[offset..].as_ptr() as *const c_void, chunk, &mut written, null_mut()) == 0
                || written == 0
            {
                break;
            }
            offset += written as usize;
        }
    }
}

pub unsafe fn dump_hid_devices() {
    let custom_devices = load_custom_devices();
    let mut output = String::new();
    enumerate_hid_interfaces(|probe_h, _path_buf, _path_key, attrs, caps| {
        let is_custom = custom_devices.iter().any(|c| c.vid == attrs.VendorID);
        if caps.UsagePage < 0xFF00 && !is_known_vendor_vid(attrs.VendorID) && !is_custom {
            return;
        }
        let raw_name = read_hid_product_string(probe_h);
        let safe_name: String = raw_name
            .chars()
            .map(|c| if c == '"' || c == '\\' { '\'' } else { c })
            .collect();
        let _ = writeln!(
            output,
            "VID={:04X} PID={:04X} Page={:04X} Usage={:04X} In={} Out={} Feat={} Name=\"{}\"",
            attrs.VendorID,
            attrs.ProductID,
            caps.UsagePage,
            caps.Usage,
            caps.InputReportByteLength,
            caps.OutputReportByteLength,
            caps.FeatureReportByteLength,
            safe_name,
        );
    });
    if output.is_empty() {
        output.push_str("# no matching HID interfaces\n");
    }
    attach_and_write_stdout(&output);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpp_unified_battery_and_fallback() {
        let mut resp = [0u8; 20];
        resp[4] = 68;
        resp[6] = 0;
        assert_eq!(parse_hidpp_battery_response(0x1004, &resp), Some((68, false)));

        resp[4] = 0;
        resp[5] = 0x04;
        resp[6] = 2;
        assert_eq!(parse_hidpp_battery_response(0x1004, &resp), Some((50, true)));
    }

    #[test]
    fn hidpp_voltage_curves_liion_and_aa() {
        assert_eq!(voltage_to_percent(4186), 100);
        assert_eq!(voltage_to_percent(3500), 0);
        assert!(voltage_to_percent(3811) == 50);

        assert_eq!(voltage_to_percent(1500), 100);
        assert_eq!(voltage_to_percent(1000), 0);
        assert_eq!(voltage_to_percent(1250), 45);
        assert_eq!(voltage_to_percent(800), -1);

        let mut resp = [0u8; 20];
        resp[4] = (3811 >> 8) as u8;
        resp[5] = (3811 & 0xFF) as u8;
        resp[6] = 0x80;
        assert_eq!(parse_hidpp_battery_response(0x1001, &resp), Some((50, true)));
    }

    #[test]
    fn hidpp_ping_validation() {
        let mut resp = [0u8; 20];
        resp[4] = 4;
        resp[5] = 2;
        resp[6] = 0xAA;
        assert!(parse_hidpp_ping_response(&resp));

        resp[4] = 1;
        assert!(!parse_hidpp_ping_response(&resp));

        resp[4] = 4;
        resp[6] = 0x55;
        assert!(!parse_hidpp_ping_response(&resp));
    }

    #[test]
    fn razer_crc_txid_and_percent() {
        let mut resp = [0u8; 91];
        resp[1] = 0x02;
        resp[2] = 0x1F;
        resp[6] = 0x02;
        resp[7] = 0x07;
        resp[8] = 0x80;
        resp[10] = 255;
        resp[89] = razer_calc_crc(&resp);
        assert_eq!(parse_razer_battery_response(&resp, 0x1F), Some(100));
        assert_eq!(parse_razer_battery_response(&resp, 0x3F), None);

        resp[10] = 128;
        resp[89] = razer_calc_crc(&resp);
        assert_eq!(parse_razer_battery_response(&resp, 0x1F), Some(50));

        resp[89] ^= 0x01;
        assert_eq!(parse_razer_battery_response(&resp, 0x1F), None);
    }

    #[test]
    fn compx_request_and_response() {
        let req = build_compx_battery_request();
        let req_sum: u32 = req.iter().map(|&b| b as u32).sum();
        assert_eq!(req_sum & 0xFF, 0x55);

        let mut resp = [0u8; 17];
        resp[0] = 0x08;
        resp[1] = 0x04;
        resp[6] = 73;
        resp[7] = 1;
        let partial: u32 = resp[..16].iter().map(|&b| b as u32).sum();
        resp[16] = ((0x55i32 - (partial as i32 & 0xFF)).rem_euclid(256)) as u8;
        assert_eq!(parse_compx_battery_response(&resp), Some((73, true)));

        resp[6] = 100;
        let partial2: u32 = resp[..16].iter().map(|&b| b as u32).sum();
        resp[16] = ((0x55i32 - (partial2 as i32 & 0xFF)).rem_euclid(256)) as u8;
        assert_eq!(parse_compx_battery_response(&resp), Some((100, false)));

        resp[16] ^= 0xFF;
        assert_eq!(parse_compx_battery_response(&resp), None);
    }

    #[test]
    fn compx20_request_and_response() {
        let req = build_compx20_battery_request();
        let req_sum: u32 = req[..19].iter().map(|&b| b as u32).sum();
        assert_eq!(req_sum & 0xFF, 0x5E);
        assert_eq!(req[19], 0x5E);

        let mut resp = [0u8; 20];
        resp[0] = 0x13;
        resp[1] = 0x4A;
        resp[2] = 0x01;
        resp[4] = 0x02;
        resp[5] = 0x60;
        resp[6] = 0x01;
        resp[19] = 0xC1;
        assert_eq!(parse_compx20_battery_response(&resp), Some((96, false)));

        let mut bad_crc = resp;
        bad_crc[19] ^= 0x01;
        assert_eq!(parse_compx20_battery_response(&bad_crc), None);

        let mut bad_pct = resp;
        bad_pct[5] = 101;
        let s: u32 = bad_pct[..19].iter().map(|&b| b as u32).sum();
        bad_pct[19] = (s & 0xFF) as u8;
        assert_eq!(parse_compx20_battery_response(&bad_pct), None);

        assert_eq!(parse_compx20_battery_response(&resp[..19]), None);
    }

    #[test]
    fn custom_devices_tsv_parsing() {
        let tsv = "\u{FEFF}# header comment\r\n\
                   \r\n\
                     # indented comment\n\
                   3554\tFA09\tcompx20\tkeyboard\t-\tAula F75\r\n\
                   0x1532\t0x00C0\trazer91\tmouse\t0x1F\tRazer Viper V3 Pro\n\
                   046D\tC548\thidpp\t-\treceiver\tLogitech Bolt\n\
                   3554\tFA09\tbadproto\tkeyboard\t-\tBad Proto\n\
                   3554\tFA09\tcompx20\tspeaker\t-\tBad Slot\n\
                   3554\tFA09\tcompx20\tkeyboard\t-\tExtra\tField\n\
                   3554\tFA09\tcompx20\tkeyboard\t134A\tBad Param\n\
                   3554\tFA09\tcompx20\tkeyboard\n";

        let specs = parse_custom_devices_tsv(tsv);
        assert_eq!(specs.len(), 3);

        assert_eq!(
            specs[0],
            CustomDeviceSpec {
                vid: 0x3554,
                pid: 0xFA09,
                protocol: CustomProtocol::Compx20,
                slot: Some(DeviceKind::Keyboard),
                razer_tx_id: None,
                hidpp_receiver: None,
                name: "Aula F75".to_string(),
            }
        );
        assert_eq!(specs[1].protocol, CustomProtocol::Razer91);
        assert_eq!(specs[1].razer_tx_id, Some(0x1F));
        assert_eq!(specs[1].slot, Some(DeviceKind::Mouse));

        assert_eq!(specs[2].protocol, CustomProtocol::Hidpp);
        assert_eq!(specs[2].slot, None);
        assert_eq!(specs[2].hidpp_receiver, Some(true));
    }

    #[test]
    fn negative_cache_backoff_and_reset() {
        reset_negative_cache();
        let path = "\\\\?\\hid#vid_3554&pid_fa09#test";
        assert!(!neg_should_skip(path, 1_000));

        neg_record_failure(path, 1_000);
        assert!(neg_should_skip(path, 1_000 + 100_000));
        assert!(!neg_should_skip(path, 1_000 + 240_000));

        neg_record_failure(path, 300_000);
        assert!(neg_should_skip(path, 300_000 + 500_000));
        assert!(!neg_should_skip(path, 300_000 + 600_000));

        neg_record_success(path);
        assert!(!neg_should_skip(path, 300_000));

        for i in 0..70 {
            neg_record_failure(&format!("\\\\?\\hid#dev_{}", i), 10_000 + i as u64);
        }
        let len = neg_cache().lock().unwrap().len();
        assert_eq!(len, MAX_CACHE_ENTRIES);

        reset_negative_cache();
        assert_eq!(neg_cache().lock().unwrap().len(), 0);
    }
}
