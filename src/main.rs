#![windows_subsystem = "windows"]
mod config;
mod gfx;
mod overlay;
mod uia;
mod vt;

use config::Config;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc};
use std::time::{Duration, Instant};
use vt::{Client, Level, Verdict};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const WM_RESULT: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_PROBE: u32 = WM_APP + 3;
const T_HOVER: usize = 1;
const T_HIDE: usize = 2;
const T_ANIM: usize = 3;

const ID_OPEN: usize = 1;
const ID_MODE: usize = 10; // 11..13
const ID_QUIT: usize = 99;
const C_EDIT: i32 = 101;
const C_RADIO: i32 = 102; // 102..104
const C_COMPACT: i32 = 105;
const C_SAVE: i32 = 106;
const C_LINK: i32 = 107;
const MODES: [&str; 3] = ["both", "hover", "hotkey"];

struct Probe {
    pos: (i32, i32),
    hotkey: bool,
}

struct Res {
    verdict: Verdict,
    pos: (i32, i32),
    url: Option<String>,
}

struct Shown {
    level: Level,
    text: String,
    pos: (i32, i32),
    frame: usize,
    dot: bool,
}

struct App {
    cfg: Config,
    vt: Arc<Client>,
    busy: Arc<AtomicBool>,
    overlay: overlay::Overlay,
    main: HWND,
    settings: HWND,
    tx: mpsc::Sender<Probe>,
    last_pos: (i32, i32),
    dwell: Option<Instant>,
    shown_for: Option<String>,
    shown: Option<Shown>,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

fn pretty_hotkey(s: &str) -> String {
    s.split('+').map(|p| { let mut c = p.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join("+")
}

fn parse_hotkey(spec: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut m = 0u32;
    let mut key = None;
    for p in spec.split('+').map(|p| p.trim().to_lowercase()) {
        match p.as_str() {
            "alt" => m |= 1,
            "ctrl" => m |= 2,
            "shift" => m |= 4,
            "win" => m |= 8,
            k if k.len() == 1 => key = Some(k.to_uppercase().chars().next()? as u32),
            k if k.starts_with('f') => key = Some(0x6F + k[1..].parse::<u32>().ok()?),
            _ => return None,
        }
    }
    Some((HOT_KEY_MODIFIERS(m | 0x4000), key?))
}

fn clipboard_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let r = (|| {
            let h = GetClipboardData(13).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        r
    }
}

// ---------------------------------------------------------------- showing results

fn pill_text(v: &Verdict) -> String {
    let mut t = v.text.clone();
    if matches!(v.level, Level::Warn | Level::Bad) {
        let nums: Vec<&str> = v.detail.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).collect();
        if nums.len() >= 3 {
            t += &format!("  {}/{}", nums[0], nums[2]);
        }
    } else if v.level == Level::Err && !v.detail.is_empty() {
        t += &format!("  {}", v.detail);
    }
    if t.chars().count() > 64 {
        t = t.chars().take(63).collect::<String>() + "…";
    }
    t
}

fn render(a: &App) {
    if let Some(s) = &a.shown {
        if s.dot {
            a.overlay.show_dot(s.level, s.frame, s.pos);
        } else {
            a.overlay.show_pill(s.level, &s.text, s.frame, s.pos);
        }
    }
}

fn show(a: &mut App, v: &Verdict, pos: (i32, i32)) {
    let dot = a.cfg.compact && v.level != Level::Err;
    a.shown = Some(Shown { level: v.level, text: pill_text(v), pos, frame: 0, dot });
    render(a);
    unsafe {
        let hide = if v.level == Level::Wait { 20000 } else { a.cfg.hide_ms as u32 };
        SetTimer(Some(a.main), T_HIDE, hide, None);
        if v.level == Level::Wait {
            SetTimer(Some(a.main), T_ANIM, 280, None);
        } else {
            let _ = KillTimer(Some(a.main), T_ANIM);
        }
    }
}

fn hide(a: &mut App) {
    a.shown = None;
    a.overlay.hide();
    unsafe {
        let _ = KillTimer(Some(a.main), T_ANIM);
        let _ = KillTimer(Some(a.main), T_HIDE);
    }
}

fn lookup(a: &mut App, url: String, pos: (i32, i32)) {
    if a.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    show(a, &Verdict::new(Level::Wait, "Checking...", ""), pos);
    let (vt, cfg, busy, main) = (a.vt.clone(), a.cfg.clone(), a.busy.clone(), a.main.0 as isize);
    std::thread::spawn(move || {
        let v = vt.check(&cfg, &url);
        let r = Box::new(Res { verdict: v, pos, url: Some(url) });
        busy.store(false, Ordering::SeqCst);
        unsafe {
            let _ = PostMessageW(Some(HWND(main as *mut _)), WM_RESULT, WPARAM(Box::into_raw(r) as usize), LPARAM(0));
        }
    });
}

fn hover_tick(a: &mut App) {
    if !matches!(a.cfg.mode.as_str(), "hover" | "both") || a.busy.load(Ordering::SeqCst) {
        return;
    }
    let (x, y) = cursor();
    let moved = (x - a.last_pos.0).abs() + (y - a.last_pos.1).abs() > 6;
    a.last_pos = (x, y);
    if moved {
        a.dwell = Some(Instant::now());
        if a.shown_for.take().is_some() {
            hide(a);
        }
        return;
    }
    if a.shown_for.is_some() {
        return;
    }
    if let Some(t) = a.dwell {
        if t.elapsed() >= Duration::from_millis(a.cfg.hover_ms) {
            a.dwell = None; // do not retrigger while the cursor stays still
            let _ = a.tx.send(Probe { pos: (x, y), hotkey: false });
        }
    }
}

// ---------------------------------------------------------------- window procs

unsafe extern "system" fn main_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_TIMER => {
                match wp.0 {
                    T_HOVER => {
                        with(hover_tick);
                    }
                    T_HIDE => {
                        with(|a| {
                            a.shown_for = None;
                            hide(a)
                        });
                    }
                    T_ANIM => {
                        with(|a| {
                            if let Some(s) = a.shown.as_mut() {
                                s.frame = (s.frame + 1) % 3;
                            }
                            render(a)
                        });
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_HOTKEY => {
                let pos = cursor();
                with(|a| {
                    let _ = a.tx.send(Probe { pos, hotkey: true });
                });
                LRESULT(0)
            }
            WM_PROBE => {
                let b = Box::from_raw(wp.0 as *mut (Option<String>, Probe));
                let (url, probe) = *b;
                with(|a| match url {
                    Some(u) => lookup(a, u, probe.pos),
                    None if probe.hotkey => show(a, &Verdict::new(Level::Err, "No link found", "Put the cursor on a link and try again"), probe.pos),
                    None => {}
                });
                LRESULT(0)
            }
            WM_RESULT => {
                let r = Box::from_raw(wp.0 as *mut Res);
                with(|a| {
                    a.shown_for = r.url.clone();
                    show(a, &r.verdict, r.pos)
                });
                LRESULT(0)
            }
            WM_TRAY => {
                match (lp.0 as u32) & 0xFFFF {
                    0x0202 | 0x0203 => open_settings(), // left click / double click
                    0x0205 => tray_menu(h),            // right click
                    _ => {}
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = wp.0 & 0xFFFF;
                match id {
                    ID_OPEN => open_settings(),
                    ID_QUIT => {
                        let _ = DestroyWindow(h);
                    }
                    i if (ID_MODE + 1..=ID_MODE + 3).contains(&i) => {
                        with(|a| {
                            a.cfg.mode = MODES[i - ID_MODE - 1].to_string();
                            a.cfg.save();
                        });
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() };
                let _ = Shell_NotifyIconW(NIM_DELETE, &mut nid);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

fn tray_menu(owner: HWND) {
    let mode = with(|a| a.cfg.mode.clone()).unwrap_or_default();
    unsafe {
        let menu = CreatePopupMenu().unwrap();
        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN, w!("Open Desktop Link Scanner"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        for (i, (key, label)) in [("both", "Hover or hotkey"), ("hover", "Hover only"), ("hotkey", "Hotkey only")].iter().enumerate() {
            let flags = if mode == *key { MF_STRING | MF_CHECKED } else { MF_STRING };
            let l = wide(label);
            let _ = AppendMenuW(menu, flags, ID_MODE + 1 + i, PCWSTR(l.as_ptr()));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(owner);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, None, owner, None);
        let _ = DestroyMenu(menu);
    }
}

// ---------------------------------------------------------------- settings window

fn child(parent: HWND, class: PCWSTR, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: i32, font: HFONT) -> HWND {
    unsafe {
        let t = wide(text);
        let hi = GetModuleHandleW(None).unwrap();
        let c = CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR(t.as_ptr()), WINDOW_STYLE(style | WS_CHILD.0 | WS_VISIBLE.0), x, y, w, h, Some(parent), Some(HMENU(id as isize as *mut _)), Some(hi.into()), None).unwrap();
        SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        c
    }
}

unsafe extern "system" fn settings_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COMMAND => {
                let id = (wp.0 & 0xFFFF) as i32;
                if id == C_LINK {
                    ShellExecuteW(None, w!("open"), w!("https://www.virustotal.com/gui/my-apikey"), None, None, SW_SHOWNORMAL);
                } else if id == C_SAVE {
                    let edit = GetDlgItem(Some(h), C_EDIT).unwrap();
                    let mut buf = [0u16; 256];
                    let n = GetWindowTextW(edit, &mut buf) as usize;
                    let key = String::from_utf16_lossy(&buf[..n]).trim().to_string();
                    let mut mode = "both";
                    for i in 0..3 {
                        let r = GetDlgItem(Some(h), C_RADIO + i).unwrap();
                        if SendMessageW(r, BM_GETCHECK, None, None).0 == 1 {
                            mode = MODES[i as usize];
                        }
                    }
                    let compact = SendMessageW(GetDlgItem(Some(h), C_COMPACT).unwrap(), BM_GETCHECK, None, None).0 == 1;
                    with(|a| {
                        a.cfg.api_key = key;
                        a.cfg.mode = mode.to_string();
                        a.cfg.compact = compact;
                        a.cfg.save();
                    });
                    let _ = ShowWindow(h, SW_HIDE);
                }
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let hdc = HDC(wp.0 as *mut _);
                SetBkMode(hdc, TRANSPARENT);
                if GetDlgCtrlID(HWND(lp.0 as *mut _)) == C_LINK {
                    SetTextColor(hdc, COLORREF(0x00EB6325));
                }
                LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
            }
            WM_CLOSE => {
                let _ = ShowWindow(h, SW_HIDE); // keep running in the tray
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

fn open_settings() {
    let (hwnd, main) = match with(|a| (a.settings, a.main)) {
        Some(x) => x,
        None => return,
    };
    unsafe {
        let hwnd = if hwnd.0.is_null() {
            let hi = GetModuleHandleW(None).unwrap();
            let cls = w!("LGSettings");
            let wc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(settings_proc), hInstance: hi.into(), lpszClassName: cls, hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassExW(&wc);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let mut rc = RECT { left: 0, top: 0, right: 424, bottom: 376 };
            let _ = AdjustWindowRectEx(&mut rc, style, false, WINDOW_EX_STYLE(0));
            let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
            let win = CreateWindowExW(WINDOW_EX_STYLE(0), cls, w!("Desktop Link Scanner"), style, (sw - ww) / 2, (sh - wh) / 3, ww, wh, Some(main), None, Some(hi.into()), None).unwrap();
            let font = CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, w!("Segoe UI"));
            let big = CreateFontW(-24, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, w!("Segoe UI Semibold"));
            let (cfg_key, mode, compact, hk) = with(|a| (a.cfg.api_key.clone(), a.cfg.mode.clone(), a.cfg.compact, a.cfg.hotkey.clone())).unwrap();
            let st = WS_TABSTOP.0;
            child(win, w!("STATIC"), "Desktop Link Scanner", 0, 20, 14, 380, 34, 0, big);
            child(win, w!("STATIC"), "Checks links on VirusTotal before you click them.", 0, 22, 50, 380, 20, 0, font);
            child(win, w!("STATIC"), "VirusTotal API key", 0, 22, 84, 380, 20, 0, font);
            let e = child(win, w!("EDIT"), &cfg_key, st | WS_BORDER.0 | 0x20 | 0x80, 22, 106, 380, 26, C_EDIT, font);
            let _ = e;
            child(win, w!("STATIC"), "Get a free key", 0x100, 22, 138, 200, 20, C_LINK, font); // SS_NOTIFY
            child(win, w!("STATIC"), "How to check a link", 0, 22, 170, 380, 20, 0, font);
            for (i, label) in ["Hover or hotkey", "Hover only", "Hotkey only"].iter().enumerate() {
                let grp = if i == 0 { WS_GROUP.0 } else { 0 };
                let r = child(win, w!("BUTTON"), label, st | grp | 0x9, 30, 194 + i as i32 * 24, 300, 22, C_RADIO + i as i32, font); // BS_AUTORADIOBUTTON
                if MODES[i] == mode {
                    SendMessageW(r, BM_SETCHECK, Some(WPARAM(1)), None);
                }
            }
            let c = child(win, w!("BUTTON"), "Small dot instead of the bubble", st | 0x3, 22, 272, 380, 22, C_COMPACT, font); // BS_AUTOCHECKBOX
            if compact {
                SendMessageW(c, BM_SETCHECK, Some(WPARAM(1)), None);
            }
            child(win, w!("STATIC"), &format!("Hotkey: {}  (edit config.json to change)", pretty_hotkey(&hk)), 0, 22, 302, 380, 20, 0, font);
            child(win, w!("BUTTON"), "Save", st | 0x1, 302, 334, 100, 30, C_SAVE, font); // BS_DEFPUSHBUTTON
            with(|a| a.settings = win);
            win
        } else {
            hwnd
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

// ---------------------------------------------------------------- tray icon

fn add_tray(hwnd: HWND) {
    use gfx::{Canvas, hex};
    unsafe {
        let mut cv = Canvas::new(32, 32);
        let s = |p: (f32, f32)| (p.0 * 0.5, p.1 * 0.5);
        let shield: Vec<(f32, f32)> = [(32.0, 4.0), (58.0, 14.0), (54.0, 40.0), (32.0, 60.0), (10.0, 40.0), (6.0, 14.0)].iter().map(|p| s(*p)).collect();
        cv.polygon(&shield, hex("3DDC97"), true);
        cv.line(s((20.0, 32.0)), s((29.0, 42.0)), 3.0, hex("04150E"));
        cv.line(s((29.0, 42.0)), s((46.0, 22.0)), 3.0, hex("04150E"));
        cv.finish();
        let screen = GetDC(None);
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: 32, biHeight: -32, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        std::ptr::copy_nonoverlapping(cv.px.as_ptr(), bits as *mut u8, 32 * 32 * 4);
        let mask = CreateBitmap(32, 32, 1, 1, None);
        let ii = ICONINFO { fIcon: TRUE, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        ReleaseDC(None, screen);
        let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, hIcon: icon, ..Default::default() };
        for (i, c) in "Desktop Link Scanner".encode_utf16().enumerate() {
            nid.szTip[i] = c;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &mut nid);
    }
}

// ---------------------------------------------------------------- main

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--test") {
        let v = Client::new().check(&Config::load(), &args[i + 1]);
        println!("{:?} {} {}", v.level, v.text, v.detail);
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--at") {
        let (x, y): (i32, i32) = (args[i + 1].parse().unwrap_or(0), args[i + 2].parse().unwrap_or(0));
        let u = uia::Uia::new();
        println!("{:?}", u.and_then(|u| u.url_at(x, y)));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--dump") {
        dump(&args[i + 1]);
        return;
    }
    unsafe {
        let _m = CreateMutexW(None, false, w!("DesktopLinkScanner_single_instance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            MessageBoxW(None, w!("Desktop Link Scanner is already running.\nLook for its icon in the system tray (near the clock)."), w!("Desktop Link Scanner"), MB_OK | MB_ICONINFORMATION);
            return;
        }
        let hi = GetModuleHandleW(None).unwrap();
        let cls = w!("LGMain");
        let wc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(main_proc), hInstance: hi.into(), lpszClassName: cls, ..Default::default() };
        RegisterClassExW(&wc);
        let main = CreateWindowExW(WINDOW_EX_STYLE(0), cls, w!("Desktop Link Scanner"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(hi.into()), None).unwrap();

        let cfg = Config::load();
        // UIA worker: one long-lived thread with its own COM apartment
        let (tx, rx) = mpsc::channel::<Probe>();
        let mh = main.0 as isize;
        std::thread::spawn(move || {
            let uia = uia::Uia::new();
            while let Ok(p) = rx.recv() {
                let mut url = uia.as_ref().and_then(|u| u.url_at(p.pos.0, p.pos.1));
                if url.is_none() && p.hotkey {
                    url = clipboard_text().filter(|t| vt::looks_like_url(t)).map(|t| t.trim().to_string());
                }
                let b = Box::new((url, p));
                let _ = PostMessageW(Some(HWND(mh as *mut _)), WM_PROBE, WPARAM(Box::into_raw(b) as usize), LPARAM(0));
            }
        });
        let hotkey = cfg.hotkey.clone();
        let have_key = !cfg.api_key.is_empty();
        let app = App { cfg, vt: Arc::new(Client::new()), busy: Arc::new(AtomicBool::new(false)), overlay: overlay::Overlay::new(), main, settings: HWND::default(), tx, last_pos: (0, 0), dwell: None, shown_for: None, shown: None };
        APP.with(|a| *a.borrow_mut() = Some(app));
        if let Some((m, k)) = parse_hotkey(&hotkey) {
            let _ = RegisterHotKey(Some(main), 1, m, k);
        }
        add_tray(main);
        SetTimer(Some(main), T_HOVER, 250, None);
        if !args.iter().any(|a| a == "--tray") || !have_key {
            open_settings();
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if IsDialogMessageW(with(|a| a.settings).unwrap_or_default(), &msg).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = Mutex::new(0);
}

/// Writes every overlay state, rendered by the live drawing code, as raw premultiplied BGRA
/// (`<name>_<w>x<h>.bgra`). Used to build the README images.
fn dump(dir: &str) {
    let _ = std::fs::create_dir_all(dir);
    let ov = overlay::Overlay::new();
    let pills: [(&str, Level, &str, usize); 8] = [
        ("ok", Level::Ok, "Safe", 0),
        ("warn", Level::Warn, "Suspicious  1/93", 0),
        ("bad", Level::Bad, "DANGEROUS  14/93", 0),
        ("wait0", Level::Wait, "Checking...", 0),
        ("wait1", Level::Wait, "Checking...", 1),
        ("wait2", Level::Wait, "Checking...", 2),
        ("never", Level::Unk, "Never seen by VirusTotal", 0),
        ("err", Level::Err, "No API key  Open Desktop Link Scanner and paste your VirusTotal key", 0),
    ];
    for (name, level, text, frame) in pills {
        let (w, h, px) = ov.snapshot(level, text, frame, false);
        let _ = std::fs::write(format!("{dir}/pill_{name}_{w}x{h}.bgra"), px);
        let (w, h, px) = ov.snapshot(level, text, frame, true);
        let _ = std::fs::write(format!("{dir}/dot_{name}_{w}x{h}.bgra"), px);
    }
}
