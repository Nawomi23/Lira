use super::*;
use windows_sys::Win32::Graphics::Dwm::*;

// Give the taskbar and Alt+Tab native icons at the monitor's DPI.
pub unsafe fn application_icons(hwnd: HWND, dpi: u32) {
    let instance = GetModuleHandleW(null());
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        let size = GetSystemMetricsForDpi(metric, dpi);
        let icon = LoadImageW(instance, 1usize as _, IMAGE_ICON, size, size, LR_SHARED);
        if !icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
        }
    }
}

pub unsafe fn borderless(hwnd: HWND) {
    // Older versions of Windows ignore unsupported DWM attributes.
    let color = DWMWA_COLOR_NONE;
    let corners = DWMWCP_DONOTROUND;
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR as u32,
        (&color as *const u32).cast(),
        4,
    );
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        (&corners as *const i32).cast(),
        4,
    );
}
pub unsafe fn monitor(hwnd: HWND) -> Option<MONITORINFO> {
    let mut m = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) != 0).then_some(m)
}
pub unsafe fn max_bounds(hwnd: HWND, b: &mut MINMAXINFO) {
    if let Some(m) = monitor(hwnd) {
        // No non-client insets. Maximize to the work area, F11 to the monitor.
        let r = if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0 {
            m.rcWork
        } else {
            m.rcMonitor
        };
        b.ptMaxPosition = POINT {
            x: r.left - m.rcMonitor.left,
            y: r.top - m.rcMonitor.top,
        };
        b.ptMaxSize = POINT {
            x: r.right - r.left,
            y: r.bottom - r.top,
        };
    }
}
pub unsafe fn edit_font(scale: f32) -> HFONT {
    CreateFontW(
        -(14. * scale).round() as i32,
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe UI").as_ptr(),
    )
}
impl App {
    pub unsafe fn refresh_font(&mut self) {
        let f = edit_font(self.scale);
        if f.is_null() {
            return;
        }
        for e in [self.bar, self.edit, self.center] {
            SendMessageW(e, WM_SETFONT, f as usize, 1);
        }
        DeleteObject(self.font);
        self.font = f;
    }
    // A site may enter fullscreen inside an existing F11 session.
    pub unsafe fn document_mode(&mut self, id: u64, on: bool) {
        if on {
            if self.document_full.is_some() || self.active() != id {
                return;
            }
            self.hide_preview();
            self.dismiss_space_context();
            let previous = self.full;
            self.set_fullscreen(true);
            if self.full {
                self.document_full = Some((id, previous));
            }
        } else if let Some((owner, previous)) = self.document_full {
            if owner == id {
                self.document_full = None;
                self.set_fullscreen(previous);
            }
        }
    }
    pub unsafe fn leave_video(&mut self) {
        if let Some((id, _)) = self.document_full {
            if let Some(view) = self.views.get(&id) {
                view.exit_document_fullscreen();
            }
            self.document_mode(id, false);
        }
    }
    pub unsafe fn set_fullscreen(&mut self, on: bool) {
        if on == self.full {
            return;
        }
        let h = self.hwnd;
        let Some(m) = monitor(h) else { return };
        if on {
            self.window_before_full.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(h, &mut self.window_before_full) == 0 {
                return;
            }
            if IsWindowVisible(h) == 0 {
                self.window_before_full.showCmd = SW_HIDE as u32;
            }
        }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        self.full = on;
        self.pressed = Action::None;
        self.hover = Action::None;
        self.hot = None;
        self.panel = Action::None;
        KillTimer(h, 2);
        ShowWindow(self.popup, SW_HIDE);
        ShowWindow(self.edit, SW_HIDE);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOCOPYBITS;
        if on {
            let r = m.rcMonitor;
            SetWindowLongW(
                h,
                GWL_STYLE,
                (style & !(WS_THICKFRAME | WS_MAXIMIZE)) as i32,
            );
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                flags,
            );
        } else {
            SetWindowLongW(h, GWL_STYLE, (style | WS_THICKFRAME) as i32);
            SetWindowPlacement(h, &self.window_before_full);
            SetWindowPos(h, null_mut(), 0, 0, 0, 0, flags | SWP_NOMOVE | SWP_NOSIZE);
        }
        // Scope the taskbar hint to this window, including on secondary monitors.
        use windows::Win32::{
            System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            UI::Shell::{ITaskbarList2, TaskbarList},
        };
        if let Ok(taskbar) =
            CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            if taskbar.HrInit().is_ok() {
                let _ = taskbar.MarkFullscreenWindow(windows::Win32::Foundation::HWND(h), on);
            }
        }
        let scale = GetDpiForWindow(h) as f32 / 96.;
        if scale != self.scale {
            self.scale = scale;
            self.refresh_font();
        }
        self.layout();
        if let Some(view) = self.views.get(&self.active()) {
            view.focus();
            let _ = view.ctrl.NotifyParentWindowPositionChanged();
        } else {
            SetFocus(h);
        }
    }
}
