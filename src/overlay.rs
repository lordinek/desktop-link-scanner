use crate::gfx::{Canvas, Rgb, hex};
use crate::vt::Level;
use std::ffi::c_void;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub struct Overlay {
    pub hwnd: HWND,
    font: HFONT,
    font_q: HFONT,
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

fn colors(l: Level) -> (Rgb, Rgb) {
    match l {
        Level::Ok => (hex("14532d"), hex("bbf7d0")),
        Level::Warn => (hex("78350f"), hex("fde68a")),
        Level::Bad => (hex("7f1d1d"), hex("fecaca")),
        _ => (hex("1e293b"), hex("cbd5e1")),
    }
}

fn dot_color(l: Level) -> Rgb {
    match l {
        Level::Ok => hex("22C55E"),
        Level::Warn => hex("FACC15"),
        Level::Bad => hex("EF4444"),
        _ => hex("94A3B8"),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn mk_font(px: i32, weight: i32) -> HFONT {
    unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, DEFAULT_PITCH.0 as u32, w!("Segoe UI Semibold")) }
}

impl Overlay {
    pub fn new() -> Overlay {
        unsafe {
            let hi = GetModuleHandleW(None).unwrap();
            let cls = w!("LGOverlay");
            let wc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: cls, ..Default::default() };
            RegisterClassExW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(ex, cls, w!(""), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi.into()), None).unwrap();
            Overlay { hwnd, font: mk_font(12, 600), font_q: mk_font(14, 700) }
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn text_width(&self, dc: HDC, s: &str) -> i32 {
        unsafe {
            let old = SelectObject(dc, self.font.into());
            let mut sz = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &wide(s), &mut sz);
            SelectObject(dc, old);
            sz.cx
        }
    }

    fn draw_pill(&self, level: Level, text: &str, frame: usize, tw: i32) -> (Canvas, impl Fn(HDC) + '_) {
        let (icon, h) = (18.0f32, 26);
        let w = (6.0 + icon + 7.0 + tw as f32 + 12.0).ceil() as i32;
        let (bg, fg) = colors(level);
        let mut cv = Canvas::new(w, h);
        cv.rrect(0.0, 0.0, w as f32, h as f32, h as f32 / 2.0, bg, true);
        let (cx, cy) = (6.0 + icon / 2.0, h as f32 / 2.0);
        cv.circle(cx, cy, icon / 2.0, fg, false);
        let u = icon / 28.0;
        let (ox, oy) = (cx - icon / 2.0, cy - icon / 2.0);
        let p = |x: f32, y: f32| (ox + x * u, oy + y * u);
        let lw = 3.2 * u;
        let mut q_glyph = false;
        match level {
            Level::Ok => {
                cv.line(p(8.0, 14.5), p(12.3, 18.8), lw, bg);
                cv.line(p(12.3, 18.8), p(20.0, 9.6), lw, bg);
            }
            Level::Bad => {
                cv.line(p(9.2, 9.2), p(18.8, 18.8), lw, bg);
                cv.line(p(18.8, 9.2), p(9.2, 18.8), lw, bg);
            }
            Level::Warn | Level::Err => {
                cv.line(p(14.0, 7.5), p(14.0, 15.2), lw, bg);
                let d = p(14.0, 20.0);
                cv.circle(d.0, d.1, 1.9 * u, bg, false);
            }
            Level::Unk => q_glyph = true,
            Level::Wait => {
                for (i, x) in [8.5f32, 14.0, 19.5].iter().enumerate() {
                    let d = p(*x, 14.0);
                    cv.circle(d.0, d.1, if i == frame % 3 { 2.6 } else { 1.6 } * u, bg, false);
                }
            }
        }
        let text = text.to_string();
        let draw = move |dc: HDC| unsafe {
            let old = SelectObject(dc, self.font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF((fg.0 as u32) | ((fg.1 as u32) << 8) | ((fg.2 as u32) << 16)));
            let _ = TextOutW(dc, (6.0 + icon + 7.0) as i32, (h - 16) / 2, &wide(&text));
            if q_glyph {
                SetTextColor(dc, COLORREF((bg.0 as u32) | ((bg.1 as u32) << 8) | ((bg.2 as u32) << 16)));
                SelectObject(dc, self.font_q.into());
                let _ = TextOutW(dc, (cx - 3.5) as i32, (cy - 9.0) as i32, &wide("?"));
            }
            SelectObject(dc, old);
        };
        (cv, draw)
    }

    fn draw_dot(level: Level, frame: usize) -> Canvas {
        let size = 22;
        let mut cv = Canvas::new(size, size);
        let c = size as f32 / 2.0;
        let rim = hex("0A0E0D");
        cv.circle(c, c, c, rim, true);
        let inner = c - 2.2;
        match level {
            Level::Unk => cv.ring(c, c, inner, 2.4, dot_color(level)),
            _ => cv.circle(c, c, inner, dot_color(level), false),
        }
        if level == Level::Wait {
            for (i, f) in [0.27f32, 0.5, 0.73].iter().enumerate() {
                cv.circle(f * size as f32, c, if i == frame % 3 { 0.105 } else { 0.065 } * size as f32, rim, false);
            }
        }
        cv
    }

    pub fn show_pill(&self, level: Level, text: &str, frame: usize, cur: (i32, i32)) {
        unsafe {
            let screen = GetDC(None);
            let tw = self.text_width(screen, text);
            let (mut cv, draw) = self.draw_pill(level, text, frame, tw);
            self.present(&mut cv, screen, cur, 8, 22, draw);
            ReleaseDC(None, screen);
        }
    }

    pub fn show_dot(&self, level: Level, frame: usize, cur: (i32, i32)) {
        unsafe {
            let screen = GetDC(None);
            let mut cv = Self::draw_dot(level, frame);
            self.present(&mut cv, screen, cur, 6, 18, |_| {});
            ReleaseDC(None, screen);
        }
    }

    /// Renders a state with the exact same code path as the live window and returns (w, h, premultiplied BGRA).
    pub fn snapshot(&self, level: Level, text: &str, frame: usize, dot: bool) -> (i32, i32, Vec<u8>) {
        unsafe {
            let screen = GetDC(None);
            let (mut cv, out) = if dot {
                (Self::draw_dot(level, frame), None)
            } else {
                let tw = self.text_width(screen, text);
                let (cv, draw) = self.draw_pill(level, text, frame, tw);
                (cv, Some(draw))
            };
            let mem = CreateCompatibleDC(Some(screen));
            self.compose(&mut cv, mem, screen, out.as_ref().map(|d| d as &dyn Fn(HDC)));
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            (cv.w, cv.h, cv.px.clone())
        }
    }

    /// Draw shapes + GDI text into a DIB and leave premultiplied pixels in `cv.px`.
    unsafe fn compose(&self, cv: &mut Canvas, mem: HDC, screen: HDC, text: Option<&dyn Fn(HDC)>) -> (HBITMAP, HGDIOBJ, *mut c_void) {
        unsafe {
            let (w, h) = (cv.w, cv.h);
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(mem, bmp.into());
            let n = (w * h * 4) as usize;
            std::ptr::copy_nonoverlapping(cv.px.as_ptr(), bits as *mut u8, n);
            if let Some(t) = text {
                t(mem);
            }
            std::ptr::copy_nonoverlapping(bits as *const u8, cv.px.as_mut_ptr(), n);
            cv.finish();
            std::ptr::copy_nonoverlapping(cv.px.as_ptr(), bits as *mut u8, n);
            (bmp, old, bits)
        }
    }

    unsafe fn present(&self, cv: &mut Canvas, screen: HDC, cur: (i32, i32), above: i32, below: i32, text: impl Fn(HDC)) {
        unsafe {
            let (w, h) = (cv.w, cv.h);
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let px = (cur.0 + 14).min(sw - w - 4);
            let mut py = cur.1 - h - above;
            if py < 4 {
                py = (cur.1 + below).min(sh - h - 4);
            }
            let mem = CreateCompatibleDC(Some(screen));
            let (bmp, old, _bits) = self.compose(cv, mem, screen, Some(&text));
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), px, py, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(self.hwnd, Some(screen), Some(&POINT { x: px, y: py }), Some(&SIZE { cx: w, cy: h }), Some(mem), Some(&POINT { x: 0, y: 0 }), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
        }
    }
}

#[allow(dead_code)]
pub fn unused(_: PCWSTR) {}
