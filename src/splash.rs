//! A non-activating owned window. Its lifetime never gates the browser's event loop.
use super::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

const W: i32 = 448;
const H: i32 = 248;
const FADE_MS: u64 = 360;
const FADE_TIMER: usize = 1;

fn paint(c: &mut Canvas) {
    c.rect((0, 0, W, H), 0, 0xff090910);
    // A very thin atmosphere, sampled at the actual monitor resolution.
    if let Some((bits, stride)) = c.raster() {
        let scale = stride as f32 / (4. * W as f32);
        let mut seed = 193u32;
        for x in 0..stride / 4 {
            let dx = ((x as f32 + 0.5) / scale - W as f32 * 0.5) / 224.;
            let horizon = 184. + 48. * dx * dx;
            let sun = (-5. * dx * dx).exp();
            let strength = 0.12 + 0.88 * sun;
            for (row, scan) in bits.chunks_exact_mut(stride).enumerate() {
                let height = horizon - (row as f32 + 0.5) / scale;
                let haze = if height >= 0. {
                    (-height / 41.).exp()
                } else {
                    (height / 3.).exp() * 0.22
                };
                let edge = (-height.abs() * 1.35).exp();
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 24) as f32 / 128. - 1.;
                let light = strength * haze;
                let rim = (0.32 + 0.68 * sun) * edge;
                let p = &mut scan[x * 4..x * 4 + 4];
                p[0] = (15. + noise + 132. * light + 220. * rim) as u8;
                p[1] = (7. + noise + 66. * light + 202. * rim) as u8;
                p[2] = (8. + noise + 83. * light + 202. * rim) as u8;
                p[3] = 255;
            }
        }
    }
    let mut seed = 0x5c82a397u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for _ in 0..96 {
        let x = 9 + (next() % 430) as i32;
        let y = 7 + (next() % 171) as i32;
        if (101..348).contains(&x) && (62..139).contains(&y) {
            continue;
        }
        c.rect((x, y, 1, 1), 0, ((55 + next() % 150) << 24) | 0x00e6dfff);
    }
    for (x, y, r) in [
        (63, 112, 4),
        (355, 48, 5),
        (395, 151, 3),
        (127, 39, 2),
        (224, 184, 5),
    ] {
        c.poly(
            &[
                (x - r, y),
                (x - 1, y - 1),
                (x, y - r - 1),
                (x + 1, y - 1),
                (x + r, y),
                (x + 1, y + 1),
                (x, y + r + 1),
                (x - 1, y + 1),
            ],
            0xffe6dcff,
        );
    }
    art::wordmark(c, W / 2, 80, 202);
}

pub unsafe fn save_preview(dc: HDC, path: &str) {
    let mut c = Canvas::new(dc, W * 2, H * 2, 2., Action::None);
    paint(&mut c);
    c.save(path);
}

fn opacity(elapsed: u64) -> u8 {
    let t = (elapsed as f32 / FADE_MS as f32).min(1.);
    (255. * (1. - t * t * (3. - 2. * t))).round() as u8
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(h, &mut rect);
            if rect.right > 0 && rect.bottom > 0 {
                let mut c = Canvas::new(
                    dc,
                    rect.right,
                    rect.bottom,
                    rect.right as f32 / W as f32,
                    Action::None,
                );
                paint(&mut c);
                GdipFlush(c.g, 1);
                BitBlt(dc, 0, 0, rect.right, rect.bottom, c.dc, 0, 0, SRCCOPY);
            }
            EndPaint(h, &ps);
            0
        }
        WM_TIMER if wp == FADE_TIMER => {
            let start = GetWindowLongPtrW(h, GWLP_USERDATA) as u64;
            let alpha = opacity(GetTickCount64().saturating_sub(start));
            if alpha == 0 || SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA) == 0 {
                KillTimer(h, FADE_TIMER);
                DestroyWindow(h);
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub struct Splash(HWND);
#[cfg(feature = "smoke")]
pub unsafe fn test_start(owner: HWND) -> Option<HWND> {
    let mut work = RECT::default();
    GetWindowRect(owner, &mut work);
    let focus = GetActiveWindow();
    let instant = Splash::show(owner, work)?;
    let first = instant.0;
    instant.finish(false);
    if IsWindow(first) != 0 {
        return None;
    }
    let animated = Splash::show(owner, work)?;
    let win = animated.0;
    let shown = IsWindowVisible(win) != 0
        && GetActiveWindow() == focus
        && GetWindow(win, GW_OWNER) == owner
        && SendMessageW(win, WM_NCHITTEST, 0, 0) == HTTRANSPARENT as isize;
    animated.finish(true);
    (shown && IsWindow(win) != 0).then_some(win)
}
impl Splash {
    pub unsafe fn show(owner: HWND, work: RECT) -> Option<Self> {
        let class = wide("Lira.Startup");
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return None;
        }
        let scale = GetDpiForWindow(owner) as f32 / 96.;
        let px = |x: i32| (x as f32 * scale).round() as i32;
        let (w, h) = (px(W), px(H));
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class.as_ptr(),
            null(),
            WS_POPUP,
            (work.left + work.right - w) / 2,
            (work.top + work.bottom - h) / 2,
            w,
            h,
            owner,
            null_mut(),
            inst,
            null(),
        );
        if win.is_null() {
            return None;
        }
        let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, px(36), px(36));
        if SetWindowRgn(win, region, 0) == 0 {
            DeleteObject(region);
        }
        if SetLayeredWindowAttributes(win, 0, 255, LWA_ALPHA) == 0 {
            DestroyWindow(win);
            return None;
        }
        ShowWindow(win, SW_SHOWNOACTIVATE);
        UpdateWindow(win);
        Some(Self(win))
    }
    pub unsafe fn finish(self, motion: bool) {
        let win = self.0;
        SetWindowLongPtrW(win, GWLP_USERDATA, GetTickCount64() as isize);
        if !motion || SetTimer(win, FADE_TIMER, 16, None) == 0 {
            DestroyWindow(win);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fade_finishes_and_never_reverses() {
        use super::*;
        assert_eq!(opacity(0), 255);
        assert_eq!(opacity(FADE_MS), 0);
        assert_eq!(opacity(u64::MAX), 0);
        assert!((1..=FADE_MS).all(|t| opacity(t) <= opacity(t - 1)));
    }
}
