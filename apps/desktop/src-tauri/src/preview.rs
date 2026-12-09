use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IsIconic, RegisterClassW, SetWindowPos,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

#[derive(Clone, Copy)]
pub struct CssRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub struct Placement {
    pub hwnd: isize,
    pub width: u32,
    pub height: u32,
    pub visible: bool,
    pub changed: bool,
}

/// Owned popup that sits over the webview placeholder. OBS draws into this HWND.
/// The handle is stored as `isize` so the app state can cross Tauri's threads.
pub struct PreviewPopup {
    hwnd: isize,
    css: Option<CssRect>,
    applied: Option<(u32, u32, bool)>,
}

impl PreviewPopup {
    pub fn create(owner: isize) -> Result<Self, String> {
        register_class();
        let instance = unsafe { GetModuleHandleW(None) }.map_err(|err| err.to_string())?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("RustLabsPreview"),
                w!("RustLabs preview"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                Some(as_hwnd(owner)),
                None,
                Some(instance.into()),
                None,
            )
        }
        .map_err(|err| format!("Couldn't create the preview window: {err}"))?;
        Ok(Self {
            hwnd: hwnd.0 as isize,
            css: None,
            applied: None,
        })
    }

    pub fn set_css(&mut self, css: CssRect) {
        self.css = Some(css);
    }

    /// Moves the popup to the placeholder. `scale` converts CSS pixels to physical pixels.
    pub fn place(&mut self, owner: isize, scale: f64) -> Placement {
        let hwnd = self.hwnd;
        let Some(css) = self.css else {
            return Placement {
                hwnd,
                width: 0,
                height: 0,
                visible: false,
                changed: false,
            };
        };
        let width = (css.width * scale).round().max(0.0) as u32;
        let height = (css.height * scale).round().max(0.0) as u32;
        let iconic = unsafe { IsIconic(as_hwnd(owner)).as_bool() };
        let visible = !iconic && width > 0 && height > 0;
        if visible {
            let mut origin = POINT {
                x: (css.x * scale).round() as i32,
                y: (css.y * scale).round() as i32,
            };
            unsafe {
                let _ = ClientToScreen(as_hwnd(owner), &mut origin);
                let _ = SetWindowPos(
                    as_hwnd(self.hwnd),
                    Some(HWND_TOP),
                    origin.x,
                    origin.y,
                    width as i32,
                    height as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        } else {
            unsafe {
                let _ = ShowWindow(as_hwnd(self.hwnd), SW_HIDE);
            }
        }
        let next = (width, height, visible);
        let changed = self.applied != Some(next);
        self.applied = Some(next);
        Placement {
            hwnd,
            width,
            height,
            visible,
            changed,
        }
    }
}

impl Drop for PreviewPopup {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                let _ = DestroyWindow(as_hwnd(self.hwnd));
            }
        }
    }
}

fn as_hwnd(value: isize) -> HWND {
    HWND(value as *mut std::ffi::c_void)
}

fn register_class() {
    let instance = match unsafe { GetModuleHandleW(None) } {
        Ok(instance) => instance,
        Err(_) => return,
    };
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(preview_proc),
        hInstance: instance.into(),
        hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
        lpszClassName: w!("RustLabsPreview"),
        ..Default::default()
    };
    // A second launch in the same process gets ERROR_CLASS_ALREADY_EXISTS. That is fine.
    unsafe {
        let _ = RegisterClassW(&class);
    }
}

unsafe extern "system" fn preview_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, message, wparam, lparam)
}
