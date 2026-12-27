//! Menyembunyikan jendela Chrome tanpa mode headless: jendelanya dipindah ke luar layar dan dilepas dari taskbar.
//! Halaman tetap digambar normal, dan jendelanya bisa ditampilkan lagi tanpa memuat ulang. `ShowWindow(SW_HIDE)`
//! tidak dipakai karena menghentikan `requestAnimationFrame` di halaman.

use crate::chrome;
use serde_json::json;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Posisi awal supaya jendela tidak sempat berkedip di layar.
pub const AWAY: &str = "--window-position=-32000,-32000";
const FAR: i32 = -32000;

struct Search {
    process: u32,
    found: Vec<HWND>,
}

unsafe extern "system" fn each(window: HWND, search: LPARAM) -> BOOL {
    let search = &mut *(search.0 as *mut Search);
    let mut process = 0;
    GetWindowThreadProcessId(window, Some(&mut process));
    let mut class = [0u16; 64];
    let length = GetClassNameW(window, &mut class).max(0) as usize;
    if process == search.process && IsWindowVisible(window).as_bool() && String::from_utf16_lossy(&class[..length]) == "Chrome_WidgetWin_1" {
        search.found.push(window);
    }
    true.into()
}

fn windows_of(process: u32) -> Vec<HWND> {
    let mut search = Search { process, found: Vec::new() };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

fn is_away(window: HWND) -> bool {
    let mut area = RECT::default();
    // Jendela yang diminimalkan juga berada di -32000, tetapi bukan disembunyikan oleh panel.
    if unsafe { IsIconic(window).as_bool() || GetWindowRect(window, &mut area).is_err() } {
        return false;
    }
    // Chrome yang ditutup selagi tersembunyi dibuka lagi di tepi luar layar, jadi yang dilihat titik tengahnya.
    let middle = POINT { x: (area.left + area.right) / 2, y: (area.top + area.bottom) / 2 };
    unsafe { MonitorFromPoint(middle, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// Jendela Chrome yang benar-benar tampak di layar.
pub fn shown(process: u32) -> Vec<HWND> {
    windows_of(process).into_iter().filter(|w| !unsafe { IsIconic(*w).as_bool() } && !is_away(*w)).collect()
}

/// ID proses Chrome di port ini.
pub fn process(port: u16) -> Result<u32, String> {
    let info = chrome::browser(port)?.call("SystemInfo.getProcessInfo", json!({}))?;
    let process = info["processInfo"].as_array().into_iter().flatten().find(|p| p["type"] == "browser").and_then(|p| p["id"].as_u64());
    process.and_then(|id| u32::try_from(id).ok()).ok_or_else(|| "Proses Chrome tidak dikenal.".into())
}

/// Sembunyikan atau tampilkan semua jendela Chrome di port ini.
pub fn place(port: u16, hidden: bool) -> Result<(), String> {
    let process = process(port)?;
    // Jendela bisa muncul sedikit lebih lambat daripada port kontrolnya.
    let end = Instant::now() + Duration::from_secs(5);
    let mut list = windows_of(process);
    while list.is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
        list = windows_of(process);
    }
    if list.is_empty() {
        return Err("Jendela Chrome tidak ditemukan.".into());
    }
    move_all(&list, hidden).map_err(|e| format!("Jendela Chrome tidak bisa diatur: {}", e.message()))
}

fn move_all(list: &[HWND], hidden: bool) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let bar: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        bar.HrInit()?;
        for &window in list {
            if hidden {
                if IsIconic(window).as_bool() || IsZoomed(window).as_bool() {
                    let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                }
                SetWindowPos(window, None, FAR, FAR, 1280, 900, SWP_NOZORDER | SWP_NOACTIVATE)?;
                bar.DeleteTab(window)?;
            } else if is_away(window) {
                let (width, height) = (GetSystemMetrics(SM_CXSCREEN).min(1360) - 80, GetSystemMetrics(SM_CYSCREEN).min(1000) - 100);
                SetWindowPos(window, None, 40, 30, width, height, SWP_NOZORDER | SWP_NOACTIVATE)?;
                bar.AddTab(window)?;
            }
        }
    }
    Ok(())
}
