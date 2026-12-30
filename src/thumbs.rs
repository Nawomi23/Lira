use super::*;
use media::Key;
use webview2_com::{
    CapturePreviewCompletedHandler,
    Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
};
use windows::{
    core::Interface,
    Win32::System::Com::{IStream, STREAM_SEEK_SET},
};
use windows_sys::Win32::UI::Shell::SHCreateMemStream;

// Only small rendered thumbnails survive the asynchronous capture. Never
// navigate a sleeping tab or retain full-resolution images on disk.
const WIDTH: i32 = 416;
const HEIGHT: i32 = 234;
const LIMIT: usize = 12;
#[derive(Default)]
pub struct Thumbs {
    pages: VecDeque<(Key, String, Canvas, Instant)>,
    pending: Vec<(Key, Instant)>,
    home: Option<Canvas>,
}
impl Thumbs {
    pub fn forget(&mut self, id: u64) {
        self.pages.retain(|(k, _, _, _)| k.id != id);
        self.pending.retain(|(k, _)| k.id != id);
    }
    pub fn retain(&mut self, m: &Session) {
        self.pages
            .retain(|(k, url, _, _)| m.get(k.id).is_some_and(|t| t.link.url == *url));
        self.pending
            .retain(|(k, t)| m.get(k.id).is_some() && t.elapsed().as_secs() < 5);
    }
    pub fn get(&self, id: u64, url: &str) -> Option<&Canvas> {
        if url.is_empty() {
            return self.home.as_ref();
        }
        self.pages
            .iter()
            .find(|(k, u, _, _)| k.id == id && u == url)
            .map(|p| &p.2)
    }
}
fn fit(w: i32, h: i32) -> (i32, i32, i32, i32) {
    let scale = (WIDTH as f64 / w.max(1) as f64).min(HEIGHT as f64 / h.max(1) as f64);
    let (a, b) = (
        (scale * w as f64).round() as i32,
        (scale * h as f64).round() as i32,
    );
    ((WIDTH - a) / 2, (HEIGHT - b) / 2, a, b)
}
impl App {
    unsafe fn thumbnail(&self) -> Canvas {
        let dc = GetDC(self.hwnd);
        let c = Canvas::new(dc, WIDTH, HEIGHT, 1., Action::None);
        ReleaseDC(self.hwnd, dc);
        c.literal_rect((0, 0, WIDTH, HEIGHT), 0, 0xff121217);
        GdipFlush(c.g, 1);
        c
    }
    pub unsafe fn preview_home(&mut self) {
        let l = self.left();
        let r = (l, 84, self.w - l, self.h - 84);
        if r.2 <= 0 || r.3 <= 0 {
            return;
        }
        let thumb = self.thumbnail();
        let (x, y, w, h) = fit(r.2, r.3);
        let source;
        let dc = if let Some(frame) = self
            .frame
            .as_ref()
            .filter(|_| self.model.current_tab().link.url.is_empty() && !self.rebuild.get())
        {
            frame.3.dc
        } else {
            source = {
                let mut c = Canvas::new(
                    thumb.dc,
                    self.px(self.w + 1),
                    self.px(self.h + 1),
                    self.scale,
                    Action::None,
                );
                c.set_look(&self.model.look);
                self.start(&mut c, r);
                GdipFlush(c.g, 1);
                c
            };
            source.dc
        };
        SetStretchBltMode(thumb.dc, HALFTONE);
        StretchBlt(
            thumb.dc,
            x,
            y,
            w,
            h,
            dc,
            self.px(l),
            self.px(84),
            self.px(r.2),
            self.px(r.3),
            SRCCOPY,
        );
        self.thumbs.home = Some(thumb);
    }
    pub unsafe fn request_thumbnail(&mut self, id: u64) {
        if self.model.hide_island {
            return;
        }
        let Some(v) = self.views.get(&id) else { return };
        if v.asleep || v.pending || v.busy {
            return;
        }
        let Some(tab) = self.model.get(id) else {
            return;
        };
        let url = tab.link.url.clone();
        if url.is_empty() {
            return;
        }
        let key = Key {
            id,
            gen: v.gen,
            epoch: v.media.epoch,
            frame: 0,
        };
        if self
            .thumbs
            .pages
            .iter()
            .any(|(k, u, _, at)| *k == key && u == &url && at.elapsed().as_millis() < 900)
        {
            return;
        }
        self.thumbs
            .pending
            .retain(|(_, t)| t.elapsed().as_secs() < 5);
        if self.thumbs.pending.len() >= 2 || self.thumbs.pending.iter().any(|(k, _)| *k == key) {
            return;
        }
        let raw = SHCreateMemStream(null(), 0);
        if raw.is_null() {
            return;
        }
        let stream = IStream::from_raw(raw);
        let out = stream.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            let image = if result.is_ok() && out.Seek(0, STREAM_SEEK_SET, None).is_ok() {
                Favicon::read(out)
            } else {
                None
            };
            post(Event::Thumbnail(key, url, image));
            Ok(())
        }));
        if v.web
            .CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
                &stream,
                &handler,
            )
            .is_ok()
        {
            self.thumbs.pending.push((key, Instant::now()));
        }
    }
    pub unsafe fn accept_thumbnail(&mut self, k: Key, url: String, image: Option<Favicon>) {
        let Some(i) = self.thumbs.pending.iter().position(|(key, _)| *key == k) else {
            return;
        };
        self.thumbs.pending.swap_remove(i);
        let Some(image) = image else { return };
        if self.model.hide_island
            || self.model.get(k.id).is_none_or(|t| t.link.url != url)
            || self
                .views
                .get(&k.id)
                .is_none_or(|v| v.gen != k.gen || v.media.epoch != k.epoch)
        {
            return;
        }
        let (mut width, mut height) = (0, 0);
        GdipGetImageWidth(image.img, &mut width);
        GdipGetImageHeight(image.img, &mut height);
        if width < 8 || height < 8 {
            return;
        }
        let mut c = self.thumbnail();
        let (x, y, w, h) = fit(width as i32, height as i32);
        GdipSetInterpolationMode(c.g, InterpolationModeBilinear);
        if GdipDrawImageRectI(c.g, image.img, x, y, w, h) != 0 {
            return;
        }
        // WebView may return a blank frame while its compositor is hidden.
        if let Some((bytes, stride)) = c.raster() {
            let mut first = None;
            let mut varied = false;
            'rows: for yy in (y..y + h).step_by(5) {
                for xx in (x..x + w).step_by(5) {
                    let i = yy as usize * stride + xx as usize * 4;
                    let p = &bytes[i..i + 3];
                    if *first.get_or_insert(p) != p {
                        varied = true;
                        break 'rows;
                    }
                }
            }
            if !varied {
                return;
            }
        }
        self.thumbs.pages.retain(|(key, _, _, _)| key.id != k.id);
        self.thumbs.pages.push_front((k, url, c, Instant::now()));
        self.thumbs.pages.truncate(LIMIT);
        self.thumbnail_changed(k.id);
    }
    pub unsafe fn draw_thumbnail(&self, c: &mut Canvas, id: u64, url: &str) -> bool {
        let Some(thumb) = self.thumbs.get(id, url) else {
            return false;
        };
        GdipFlush(c.g, 1);
        SetStretchBltMode(c.dc, HALFTONE);
        StretchBlt(
            c.dc,
            0,
            self.px(36),
            self.px(WIDTH),
            self.px(HEIGHT),
            thumb.dc,
            0,
            0,
            WIDTH,
            HEIGHT,
            SRCCOPY,
        ) != 0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_preserves_edges() {
        for (w, h) in [(640, 480), (720, 1280), (1920, 1080), (3440, 1440)] {
            let (x, y, a, b) = fit(w, h);
            assert!(x >= 0 && y >= 0 && x + a <= WIDTH && y + b <= HEIGHT);
            assert!(a == WIDTH || b == HEIGHT);
            assert!((a * h - b * w).abs() <= w.max(h));
        }
    }
}
