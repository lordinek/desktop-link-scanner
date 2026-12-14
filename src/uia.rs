use crate::vt::looks_like_url;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

pub struct Uia {
    auto: IUIAutomation,
    walker: IUIAutomationTreeWalker,
}

impl Uia {
    /// Call on the worker thread that will use it (COM apartment).
    pub fn new() -> Option<Uia> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let auto: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let walker = auto.ControlViewWalker().ok()?;
            Some(Uia { auto, walker })
        }
    }

    fn url_of(&self, el: &IUIAutomationElement) -> Option<String> {
        unsafe {
            if el.CurrentControlType().ok()? == UIA_HyperlinkControlTypeId {
                if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                    if let Ok(v) = p.CurrentValue() {
                        let v = String::from_utf16_lossy(&v);
                        if looks_like_url(&v) {
                            return Some(v.trim().to_string());
                        }
                    }
                }
            }
            let name = String::from_utf16_lossy(&el.CurrentName().ok()?);
            if looks_like_url(&name) { Some(name.trim().to_string()) } else { None }
        }
    }

    pub fn url_at(&self, x: i32, y: i32) -> Option<String> {
        unsafe {
            let mut el = self.auto.ElementFromPoint(POINT { x, y }).ok()?;
            for _ in 0..4 {
                if let Some(u) = self.url_of(&el) {
                    return Some(u);
                }
                el = self.walker.GetParentElement(&el).ok()?;
            }
            None
        }
    }
}
