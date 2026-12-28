//! Lapisan di atas jendela Chrome selama tugas berjalan, dan kotak kecil sebelum posting terjadwal mulai.
//! Digambar langsung dengan Win32, bukan WebView, supaya ringan. Panel mengendalikan halaman lewat CDP, jadi lapisan ini
//! hanya menahan mouse dan keyboard pengguna. Jendelanya milik proses panel: bila panel tertutup, lapisannya ikut hilang.

use crate::window;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("PanelPostingPelindung");
/// Lama tombol Hentikan menunggu klik kedua.
const SURE: Duration = Duration::from_secs(5);

struct Button {
    text: &'static str,
    /// Tulisan yang meminta klik kedua. Kosong berarti langsung dikerjakan.
    again: &'static str,
    act: Box<dyn Fn() + Send + Sync>,
}

/// Isi satu jendela. Baris pertama judul, sisanya keterangan.
pub struct Pane {
    open: Arc<AtomicBool>,
    lines: Mutex<Vec<String>>,
    buttons: Vec<Button>,
    areas: Mutex<Vec<RECT>>,
    armed: Mutex<Option<(usize, Instant)>>,
    dirty: AtomicBool,
    done: AtomicBool,
}

impl Pane {
    fn new(lines: Vec<String>, open: Arc<AtomicBool>, buttons: Vec<Button>) -> Arc<Self> {
        Arc::new(Pane { lines: Mutex::new(lines), buttons, open, areas: Default::default(), armed: Default::default(), dirty: AtomicBool::new(true), done: AtomicBool::new(false) })
    }

    /// Selama tugas dijeda lapisannya disembunyikan, supaya Chrome bisa dipakai.
    pub fn open(&self, on: bool) {
        self.open.store(on, Ordering::SeqCst);
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    /// Ganti baris langkah.
    pub fn step(&self, text: String) {
        if let Some(line) = self.lines.lock().unwrap().get_mut(2) {
            *line = text;
        }
        self.dirty.store(true, Ordering::SeqCst);
    }

    fn armed(&self, index: usize) -> bool {
        self.armed.lock().unwrap().is_some_and(|(at, time)| at == index && time.elapsed() < SURE)
    }

    fn click(&self, x: i32, y: i32) {
        let hit = self.areas.lock().unwrap().iter().position(|r| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y));
        if let Some((index, button)) = hit.and_then(|i| self.buttons.get(i).map(|b| (i, b))) {
            if button.again.is_empty() || self.armed(index) {
                (button.act)();
            } else {
                *self.armed.lock().unwrap() = Some((index, Instant::now()));
            }
        } else if self.buttons.is_empty() {
            // Kotak pemberitahuan ditutup dengan mengkliknya.
            self.done.store(true, Ordering::SeqCst);
        }
        self.dirty.store(true, Ordering::SeqCst);
    }
}

/// Lapisan selama satu tugas Chrome. Hilang saat nilainya dilepas, apa pun hasil tugasnya.
pub struct Cover {
    pub pane: Arc<Pane>,
    thread: Option<JoinHandle<()>>,
}

impl Cover {
    /// `about`: tujuan dan videonya. `stop` dipanggil setelah pengguna memastikan.
    pub fn over(port: u16, about: String, stop: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        Self::make(port, about, stop, false)
    }

    /// Seperti `over`, tetapi peringatannya boleh ditutup, misalnya untuk menyelesaikan verifikasi Google.
    pub fn shield(port: u16, about: String, stop: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        Self::make(port, about, stop, true)
    }

    fn make(port: u16, about: String, stop: impl Fn() + Send + Sync + 'static, closable: bool) -> Result<Self, String> {
        let process = window::process(port)?;
        let hide = move || {
            std::thread::spawn(move || window::place(port, true));
        };
        let mut lines = vec!["Panel Posting sedang bekerja di jendela ini".into(), about, "Bersiap…".into(), "Mouse dan keyboard dikunci sampai selesai, supaya tidak ada yang terklik. Jangan tutup jendela ini.".into()];
        if closable {
            lines.push("Perlu mengklik sesuatu? Tutup peringatan ini. Prosesnya tetap berjalan.".into());
        }
        let open = Arc::new(AtomicBool::new(false));
        let shut = open.clone();
        let mut buttons = Vec::new();
        if closable {
            buttons.push(Button { text: "Tutup peringatan", again: "", act: Box::new(move || shut.store(true, Ordering::SeqCst)) });
        }
        buttons.extend([
            Button { text: "Sembunyikan jendela", again: "", act: Box::new(hide) },
            Button { text: "Hentikan", again: "Klik lagi untuk menghentikan", act: Box::new(stop) },
        ]);
        let pane = Pane::new(lines, open, buttons);
        let own = pane.clone();
        let thread = std::thread::spawn(move || {
            let Some(hwnd) = make(&own, WINDOW_EX_STYLE(0), 205) else { return };
            while !own.done.load(Ordering::SeqCst) {
                pump();
                if own.open.load(Ordering::SeqCst) {
                    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
                } else {
                    follow(hwnd, process);
                }
                refresh(hwnd, &own);
                std::thread::sleep(Duration::from_millis(60));
            }
            let _ = unsafe { DestroyWindow(hwnd) };
        });
        Ok(Cover { pane, thread: Some(thread) })
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        self.pane.done.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Kotak kecil di kanan bawah layar, tanpa mengambil fokus. Klik untuk menutup.
pub fn announce(lines: Vec<String>, time: Duration) {
    std::thread::spawn(move || {
        let pane = Pane::new(lines, Default::default(), Vec::new());
        let Some(hwnd) = make(&pane, WS_EX_TOPMOST | WS_EX_NOACTIVATE, 245) else { return };
        let mut area = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            let size = |n: i32| n * GetDpiForWindow(hwnd) as i32 / 96;
            let (width, height, gap) = (size(400), size(150), size(16));
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), area.right - width - gap, area.bottom - height - gap, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        let end = Instant::now() + time;
        while Instant::now() < end && !pane.done.load(Ordering::SeqCst) {
            pump();
            refresh(hwnd, &pane);
            std::thread::sleep(Duration::from_millis(60));
        }
        let _ = unsafe { DestroyWindow(hwnd) };
    });
}

/// Buat jendela tersembunyi di utas ini. `pane` harus hidup selama jendelanya ada.
fn make(pane: &Arc<Pane>, style: WINDOW_EX_STYLE, alpha: u8) -> Option<HWND> {
    static ONCE: Once = Once::new();
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        ONCE.call_once(|| {
            let class = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&class);
        });
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | style, CLASS, w!("Panel Posting"), WS_POPUP, 0, 0, 10, 10, None, None, Some(module.into()), None).ok()?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Arc::as_ptr(pane) as isize);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        Some(hwnd)
    }
}

fn pump() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn refresh(hwnd: HWND, pane: &Pane) {
    let late = pane.armed.lock().unwrap().take_if(|(_, time)| time.elapsed() >= SURE).is_some();
    if pane.dirty.swap(false, Ordering::SeqCst) || late {
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// Tempelkan lapisan tepat di atas jendela Chrome, tanpa menutupi jendela lain yang ada di depannya.
fn follow(cover: HWND, process: u32) {
    unsafe {
        let Some((target, area)) = window::shown(process).into_iter().map(|w| (w, bounds(w))).max_by_key(|(_, r)| (r.right - r.left) as i64 * (r.bottom - r.top) as i64) else {
            let _ = ShowWindow(cover, SW_HIDE);
            return;
        };
        let mut now = RECT::default();
        let _ = GetWindowRect(cover, &mut now);
        let above = GetWindow(target, GW_HWNDPREV).ok();
        if now != area || above != Some(cover) || !IsWindowVisible(cover).as_bool() {
            // Menyisipkan di bawah jendela "selalu di atas" akan menulari sifatnya.
            let after = above.filter(|w| *w != cover && GetWindowLongPtrW(*w, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize == 0).unwrap_or(HWND_TOP);
            let keep = if above == Some(cover) { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
            let _ = SetWindowPos(cover, Some(after), area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOACTIVATE | SWP_SHOWWINDOW | keep);
            let _ = InvalidateRect(Some(cover), None, false);
        }
        // Ketikan masuk ke jendela yang aktif, jadi Chrome tidak boleh menjadi yang aktif.
        if GetForegroundWindow() == target && !SetForegroundWindow(cover).as_bool() {
            let (own, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(target, None));
            if AttachThreadInput(own, other, true).as_bool() {
                let _ = SetForegroundWindow(cover);
                let _ = AttachThreadInput(own, other, false);
            }
        }
    }
}

/// Tepi yang terlihat, tanpa bayangan jendela.
fn bounds(window: HWND) -> RECT {
    let mut area = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut area as *mut RECT as *mut _, size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(window, &mut area);
        }
    }
    area
}

unsafe extern "system" fn answer(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let pane = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Pane).as_ref() };
    match (message, pane) {
        (WM_PAINT, Some(pane)) => paint(hwnd, pane),
        (WM_LBUTTONUP, Some(pane)) => pane.click(l.0 as i16 as i32, (l.0 >> 16) as i16 as i32),
        // Alt+F4 tidak boleh membuka lapisannya.
        (WM_CLOSE | WM_ERASEBKGND, _) => {}
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(if message == WM_ERASEBKGND { 1 } else { 0 })
}

fn paint(hwnd: HWND, pane: &Pane) {
    unsafe {
        let mut job = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut job);
        let mut all = RECT::default();
        let _ = GetClientRect(hwnd, &mut all);
        // Digambar di memori dulu supaya tidak berkedip.
        let dc = CreateCompatibleDC(Some(screen));
        let sheet = CreateCompatibleBitmap(screen, all.right, all.bottom);
        let old = SelectObject(dc, sheet.into());
        let fill = |area: &RECT, color: u32| {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc, area, brush);
            let _ = DeleteObject(brush.into());
        };
        // Warna ditulis 0xBBGGRR.
        fill(&all, 0x16110E);
        SetBkMode(dc, TRANSPARENT);
        let size = |n: i32| n * GetDpiForWindow(hwnd).max(96) as i32 / 96;
        let toast = pane.buttons.is_empty();
        let font = |height: i32, bold: bool| CreateFontW(-size(height), 0, 0, 0, if bold { 600 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let (big, small) = (font(if toast { 16 } else { 24 }, true), font(if toast { 14 } else { 16 }, false));
        let side = size(if toast { 18 } else { 24 }).min(all.right / 8);
        let look = DT_WORDBREAK | DT_NOPREFIX | if toast { DT_LEFT } else { DT_CENTER };
        let lines = pane.lines.lock().unwrap().clone();
        let mut rows = Vec::new();
        let mut height = 0;
        for (index, line) in lines.iter().enumerate() {
            let mut text: Vec<u16> = line.encode_utf16().collect();
            if text.is_empty() {
                continue;
            }
            SelectObject(dc, if index == 0 { big } else { small }.into());
            let mut area = RECT { left: side, top: 0, right: all.right - side, bottom: 0 };
            let tall = DrawTextW(dc, &mut text, &mut area, look | DT_CALCRECT);
            rows.push((index, text, height, tall));
            height += tall + size(if toast { 4 } else { 10 });
        }
        let key = size(38);
        let total = height + if toast { 0 } else { size(14) + key };
        let top = ((all.bottom - total) / 2).max(0);
        for (index, mut text, at, tall) in rows {
            SelectObject(dc, if index == 0 { big } else { small }.into());
            SetTextColor(dc, COLORREF(match index { 0 => 0xFFFFFF, 1 => 0xFFC98F, 2 => 0xFFFFFF, _ => 0xD3C9C3 }));
            let mut area = RECT { left: side, top: top + at, right: all.right - side, bottom: top + at + tall };
            DrawTextW(dc, &mut text, &mut area, look);
        }
        SelectObject(dc, small.into());
        SetTextColor(dc, COLORREF(0xFFFFFF));
        let labels: Vec<Vec<u16>> = pane.buttons.iter().enumerate().map(|(i, b)| if pane.armed(i) { b.again } else { b.text }.encode_utf16().collect()).collect();
        let widths: Vec<i32> = labels.iter().map(|text| {
            let mut area = RECT::default();
            DrawTextW(dc, &mut text.clone(), &mut area, DT_CALCRECT | DT_SINGLELINE);
            area.right + size(32)
        }).collect();
        let gap = size(12);
        let mut left = (all.right - widths.iter().sum::<i32>() - gap * (widths.len() as i32 - 1)) / 2;
        let mut areas = Vec::new();
        for (index, (mut text, width)) in labels.into_iter().zip(widths).enumerate() {
            let mut area = RECT { left, top: top + height + size(14), right: left + width, bottom: top + height + size(14) + key };
            fill(&area, if pane.buttons[index].again.is_empty() { 0xD05F1B } else { 0x1E26B3 });
            areas.push(area);
            DrawTextW(dc, &mut text, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            left += width + gap;
        }
        *pane.areas.lock().unwrap() = areas;
        let _ = BitBlt(screen, 0, 0, all.right, all.bottom, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old);
        for item in [sheet.into(), big.into(), small.into()] {
            let _ = DeleteObject(item);
        }
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &job);
    }
}
