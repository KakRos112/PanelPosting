//! Jendela panel: ringkas, serta masuk dan keluar tray. Di tray, jendelanya dihancurkan supaya WebView2 melepas memorinya;
//! tugas yang sedang berjalan tetap jalan karena dikerjakan di Rust.

use crate::{App, Shared};
use std::sync::atomic::Ordering;
use std::sync::OnceLock;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::core::PCWSTR;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

const TRAY: &str = "main";
const SMALL: LogicalSize<f64> = LogicalSize::new(360.0, 420.0);

#[derive(Default)]
pub struct View {
    pub compact: bool,
    /// Tempat jendela penuh sebelum diringkas.
    full: Option<WINDOWPLACEMENT>,
    /// Tempat jendela sebelum masuk tray.
    last: Option<WINDOWPLACEMENT>,
}

fn handle(window: &WebviewWindow) -> Result<HWND, String> {
    window.hwnd().map(|h| HWND(h.0)).map_err(|e| e.to_string())
}

static HANDLE: OnceLock<AppHandle> = OnceLock::new();

/// Beri tahu tampilan saat bilah judul atau tepi jendela ditekan. Tekanan itu tidak pernah sampai ke halaman,
/// jadi menu yang terbuka tidak tahu harus menutup. Dipanggil dari utas utama tiap halaman dimuat; pemasangan ulang tidak menumpuk.
pub fn watch_frame(window: &tauri::Window) {
    let _ = HANDLE.set(window.app_handle().clone());
    if let Ok(hwnd) = window.hwnd() {
        let hwnd = HWND(hwnd.0);
        let _ = unsafe { SetWindowSubclass(hwnd, Some(frame), 1, 0) };
        icons(hwnd);
    }
}

/// Tauri memakai satu ukuran gambar untuk semua tempat. Ambil ukuran yang pas dari ikon exe, supaya bilah judul dan taskbar tajam.
fn icons(hwnd: HWND) {
    // Nomor ikon yang ditanam tauri-build ke dalam exe.
    const ICON: usize = 32512;
    for (kind, width) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        unsafe {
            let size = GetSystemMetrics(width);
            let Ok(module) = GetModuleHandleW(None) else { return };
            if let Ok(icon) = LoadImageW(Some(module.into()), PCWSTR(ICON as *const u16), IMAGE_ICON, size, size, LR_SHARED) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }
}

unsafe extern "system" fn frame(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if matches!(message, WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN) {
        if let Some(handle) = HANDLE.get() {
            // Dari utas lain, supaya tidak memanggil balik jendela di tengah penanganan pesannya.
            std::thread::spawn(move || handle.emit("frame", ()));
        }
    }
    unsafe { DefSubclassProc(hwnd, message, w, l) }
}

fn placement(window: &WebviewWindow) -> Result<WINDOWPLACEMENT, String> {
    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(handle(window)?, &mut place) }.map_err(|e| e.message())?;
    if place.showCmd == SW_SHOWMINIMIZED.0 as u32 {
        let maximized = (place.flags & WPF_RESTORETOMAXIMIZED).0 != 0;
        place.showCmd = if maximized { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL }.0 as u32;
    }
    Ok(place)
}

fn restore(window: &WebviewWindow, place: &WINDOWPLACEMENT) -> Result<(), String> {
    unsafe { SetWindowPlacement(handle(window)?, place) }.map_err(|e| e.message())
}

/// Jendela kecil di tepi kanan layar dan selalu di atas, supaya halaman Chrome tetap terlihat saat memilih elemen.
#[tauri::command(async)]
pub fn compact(window: WebviewWindow, app: Shared, on: bool) -> Result<(), String> {
    let mut view = app.view.lock().unwrap();
    if view.compact == on {
        return Ok(());
    }
    let small = || -> tauri::Result<()> {
        window.unmaximize()?;
        window.set_min_size(Some(SMALL))?;
        window.set_always_on_top(true)?;
        if let Some(monitor) = window.current_monitor()? {
            let (area, scale) = (monitor.work_area(), monitor.scale_factor());
            let height = (area.size.height as f64 / scale - 60.0).min(720.0);
            window.set_size(LogicalSize::new(420.0, height))?;
            let size = window.outer_size()?;
            window.set_position(PhysicalPosition::new(area.position.x + area.size.width as i32 - size.width as i32, area.position.y + 20))?;
        }
        Ok(())
    };
    if on {
        view.full = Some(placement(&window)?);
        small().map_err(|e| e.to_string())?;
    } else {
        let config = &window.config().app.windows[0];
        let least = LogicalSize::new(config.min_width.unwrap_or(1000.0), config.min_height.unwrap_or(560.0));
        window.set_always_on_top(false).and_then(|_| window.set_min_size(Some(least))).map_err(|e| e.to_string())?;
        if let Some(place) = view.full.take() {
            restore(&window, &place)?;
        }
    }
    view.compact = on;
    Ok(())
}

/// Dipanggil tampilan setelah isiannya tersimpan.
#[tauri::command(async)]
pub fn to_tray(window: WebviewWindow, app: Shared) -> Result<(), String> {
    app.view.lock().unwrap().last = Some(placement(&window)?);
    app.in_tray.store(true, Ordering::SeqCst);
    *app.mirror.lock().unwrap() = None;
    if let Err(error) = window.destroy() {
        app.in_tray.store(false, Ordering::SeqCst);
        return Err(error.to_string());
    }
    Ok(())
}

/// Angkat jendela panel ke atas jendela lain. Windows bisa menolak permintaan fokus selagi Chrome dipakai,
/// jadi urutannya dinaikkan dulu lewat mode selalu di atas.
pub fn raise(handle: &AppHandle) {
    let app = handle.state::<App>();
    let compact = app.view.lock().unwrap().compact;
    let Some(window) = handle.get_webview_window("main") else { return };
    let _ = window.unminimize();
    if !compact {
        let _ = window.set_always_on_top(true);
        let _ = window.set_always_on_top(false);
    }
    let _ = window.set_focus();
}

/// Tampilkan jendela, atau buat lagi bila sedang di tray.
pub fn show(handle: &AppHandle) {
    let handle = handle.clone();
    // Membuat jendela langsung di dalam penangan peristiwa bisa macet di Windows.
    std::thread::spawn(move || {
        let app = handle.state::<App>();
        let mut view = app.view.lock().unwrap();
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
            return;
        }
        let made = WebviewWindowBuilder::from_config(&handle, &handle.config().app.windows[0]).and_then(|b| b.visible(false).build());
        let Ok(window) = made else { return };
        app.in_tray.store(false, Ordering::SeqCst);
        if view.compact {
            let _ = window.set_min_size(Some(SMALL));
            let _ = window.set_always_on_top(true);
        }
        if let Some(place) = view.last.take() {
            let _ = restore(&window, &place);
        }
        let _ = window.show();
        let _ = window.set_focus();
    });
}

pub fn tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Tampilkan panel", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip(if tauri::is_dev() { "Panel Posting DEV" } else { "Panel Posting" })
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(|_| ())
}

/// Keadaan tugas di tooltip ikon tray, supaya terlihat tanpa membuka jendela.
pub fn tell(handle: &AppHandle, text: &str) {
    if let Some(tray) = handle.tray_by_id(TRAY) {
        let _ = tray.set_tooltip(Some(format!("Panel Posting: {}", text.chars().take(90).collect::<String>())));
    }
}
