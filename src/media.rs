use super::{post, wide, Event};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, BOOL, PCWSTR};

#[derive(serde::Deserialize, Default)]
pub struct State {
    pub i: usize,
    pub paused: bool,
    pub pip: bool,
    pub pos: f64,
    pub duration: f64,
    #[serde(default)]
    pub unavailable: bool,
    #[serde(default)]
    pixels: String,
}
impl State {
    pub fn take_frame(&mut self) -> Option<Vec<u8>> {
        let s = std::mem::take(&mut self.pixels);
        if s.len() != 480000 {
            return None;
        }
        let mut bits = STANDARD.decode(s).ok()?;
        if bits.len() != 400 * 225 * 4 {
            return None;
        }
        for pixel in bits.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Some(bits)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Key {
    pub id: u64,
    pub gen: u64,
    pub epoch: u64,
    pub frame: u64,
}
pub struct Update(pub Key, pub Option<State>, pub &'static str, pub usize);
#[derive(Default)]
pub struct Media {
    pub epoch: u64,
    frames: Rc<RefCell<Vec<(u64, ICoreWebView2Frame2)>>>,
    busy: Rc<Cell<usize>>,
}
unsafe fn alive(f: &ICoreWebView2Frame2) -> bool {
    let mut dead = BOOL(1);
    f.IsDestroyed(&mut dead).is_ok() && !dead.as_bool()
}
impl Media {
    pub unsafe fn new(web: &ICoreWebView2) -> Self {
        let this = Self::default();
        if let Ok(w) = web.cast::<ICoreWebView2_4>() {
            let frames = this.frames.clone();
            let seq = Cell::new(0u64);
            let mut token = 0;
            let _ = w.add_FrameCreated(
                &FrameCreatedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let f = args.Frame()?.cast::<ICoreWebView2Frame2>()?;
                        let mut list = frames.borrow_mut();
                        list.retain(|(_, v)| alive(v));
                        if list.len() < 32 {
                            seq.set(seq.get() + 1);
                            list.push((seq.get(), f));
                        }
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        this
    }
    pub fn reset(&mut self) {
        self.epoch += 1;
        self.busy = Rc::default();
        self.frames.borrow_mut().clear();
    }
    pub fn valid(&self, k: Key) -> bool {
        self.epoch == k.epoch
            && (k.frame == 0 || self.frames.borrow().iter().any(|(i, _)| *i == k.frame))
    }
    pub unsafe fn probe(&self, w: &ICoreWebView2, key: Key, previous: Option<(Key, usize)>) {
        if self.busy.get() != 0 {
            return;
        }
        let probe = |k| {
            self.run(
                w,
                k,
                "probe",
                previous
                    .filter(|(p, _)| *p == k)
                    .map_or(usize::MAX, |(_, i)| i),
                0.,
            )
        };
        probe(key);
        let mut frames = self.frames.borrow_mut();
        frames.retain(|(_, v)| alive(v));
        let ids: Vec<_> = frames.iter().map(|(i, _)| *i).collect();
        drop(frames);
        for frame in ids {
            probe(Key { frame, ..key });
        }
    }
    pub unsafe fn run(
        &self,
        w: &ICoreWebView2,
        k: Key,
        mode: &'static str,
        index: usize,
        ratio: f64,
    ) {
        if !self.valid(k) || (mode == "frame" && self.busy.get() != 0) {
            return;
        }
        let script = wide(&format!(
            "{}(\"{}\",{},{})",
            include_str!("video.js"),
            mode,
            index as i64,
            ratio.clamp(0., 1.)
        ));
        let arg = PCWSTR(script.as_ptr());
        let busy = self.busy.clone();
        let cb = ExecuteScriptCompletedHandler::create(Box::new(move |ok, json| {
            busy.set(busy.get().saturating_sub(1));
            if ok.is_ok() && json.len() <= 482000 {
                let data = serde_json::from_str::<State>(&json)
                    .ok()
                    .filter(|s| s.i < 100000);
                if data.is_some() || index != usize::MAX {
                    post(Event::Video(Update(k, data, mode, index)));
                }
            }
            Ok(())
        }));
        self.busy.set(self.busy.get() + 1);
        let r = if k.frame == 0 {
            w.ExecuteScript(arg, &cb)
        } else if let Some((_, f)) = self.frames.borrow().iter().find(|(i, _)| *i == k.frame) {
            f.ExecuteScript(arg, &cb)
        } else {
            return;
        };
        if r.is_err() {
            self.busy.set(self.busy.get() - 1);
        }
    }
}
