//! A song taken apart into drums, bass, voice and the rest, on this computer. The model runs in a process of its own,
//! so it can be stopped at any moment and its memory goes back at the end.
use crate::app::App;
use crate::look::*;
use crate::net;
use crate::widgets::*;
use crate::windows::Win;
use eframe::egui::*;
use musico_core::stems::{self, PARTS, Place, RATE, SLICE};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

struct File { name: &'static str, url: &'static str, size: u64, sha: &'static str }
/// ONNX Runtime by Microsoft (MIT), as the package that Python also uses: a zip with the library in it.
#[cfg(windows)]
const RUNTIME: File = File { name: "onnxruntime-1.32.0.zip", url: "https://files.pythonhosted.org/packages/07/ff/c797464da311c580ec477077a5c65d7841599a46c35392b5978c0a5ae9a4/onnxruntime-1.32.0-cp311-cp311-win_amd64.whl", size: 16_695_880, sha: "d7e0c45cc5f456ad7805e6dd256a7662736cda9c2fd17becae194eb3c2f6df72" };
#[cfg(not(windows))]
const RUNTIME: File = File { name: "onnxruntime-1.32.0.zip", url: "https://files.pythonhosted.org/packages/1d/46/e6f356c9539d2eed44126de3421a81e217da2ad91b22dc11b379cb1e384f/onnxruntime-1.32.0-cp311-cp311-manylinux_2_28_x86_64.whl", size: 27_773_237, sha: "5a34fc4dfeb5a7b4a74c95dcba1e773d722abda720b474edf1b0c419dc6d163d" };
/// Hybrid Transformer Demucs by Meta (MIT), in the ONNX form by StemSplit. A fixed revision, so the files cannot change under us.
const FOUR: File = File { name: "demucs-4.onnx", url: "https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/d54ed9eb60e258ea82131c6ee14578628816456a/htdemucs_fp16weights.onnx", size: 165_612_636, sha: "d05c269d0178d2a72ad484b10b11dd370193fc923201c3b27a99f848745db70a" };
const SIX: File = File { name: "demucs-6.onnx", url: "https://huggingface.co/StemSplitio/htdemucs-6s-onnx/resolve/49df9b6989cf2150840ea65b0bef77a2e471b678/htdemucs_6s_fp16weights.onnx", size: 136_428_532, sha: "7ce55792e2231c93fbf92de95f5fd5b3a5e6c89f7db690dfd693e8f1dce56869" };

enum Msg { Now(String, f32), Done(Result<Vec<(usize, String, f64)>, String>) }
struct Job { rx: mpsc::Receiver<Msg>, stop: Arc<AtomicBool>, clip: String, home: PathBuf, how: Place, what: String, part: f32, since: f64 }
impl Drop for Job { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }
#[derive(Default)]
pub struct Split { clip: String, job: Option<Job>, note: Option<(String, bool)> }

fn whole(p: &Path, f: &File) -> bool {
    let Ok(mut x) = std::fs::File::open(p) else { return false };
    let (mut h, mut buf) = (Sha256::new(), vec![0u8; 1 << 20]);
    loop { match x.read(&mut buf) { Ok(0) => break, Ok(n) => h.update(&buf[..n]), Err(_) => return false } }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() == f.sha
}
/// A file of the engine, downloaded and checked if it is not there yet.
fn have(dir: &Path, f: &File, stop: &AtomicBool, tell: &dyn Fn(f32)) -> Result<PathBuf, String> {
    let to = dir.join(f.name);
    // it got its name only after the check
    if to.is_file() { return Ok(to); }
    let new = dir.join(format!("{}.new", f.name));
    let mut last = 0;
    net::file_while(f.url, &new, |a, _| { let k = a * 200 / f.size; if k != last { last = k; tell((a as f32 / f.size as f32).min(1.0)); } !stop.load(Ordering::Relaxed) })?;
    if !whole(&new, f) { let _ = std::fs::remove_file(&new); return Err("What was downloaded is not the file that Musi-Co knows, so it was thrown away.".into()); }
    std::fs::rename(&new, &to).map_err(|e| e.to_string())?;
    Ok(to)
}
/// The library out of its package.
fn runtime(dir: &Path, stop: &AtomicBool, tell: &dyn Fn(f32)) -> Result<PathBuf, String> {
    let lib = dir.join(if cfg!(windows) { "onnxruntime-1.32.0.dll" } else { "libonnxruntime-1.32.0.so" });
    if lib.is_file() { return Ok(lib); }
    let pack = have(dir, &RUNTIME, stop, tell)?;
    let e = |e: &dyn std::fmt::Display| format!("The engine could not be unpacked ({e}).");
    let mut z = zip::ZipArchive::new(std::fs::File::open(&pack).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    let is = |n: &str| if cfg!(windows) { n == "onnxruntime/capi/onnxruntime.dll" } else { n.starts_with("onnxruntime/capi/libonnxruntime.so") };
    let name = z.file_names().flatten().find(|n| is(n)).map(|n| n.to_string()).ok_or_else(|| e(&"it is not in its package"))?;
    let part = dir.join("engine.part");
    std::io::copy(&mut z.by_name(&name).map_err(|x| e(&x))?, &mut std::fs::File::create(&part).map_err(|x| e(&x))?).map_err(|x| e(&x))?;
    std::fs::rename(&part, &lib).map_err(|x| e(&x))?;
    let _ = std::fs::remove_file(pack);
    Ok(lib)
}

/// The process that does the work: `--split <library> <model> <sound> <folder> <number of parts>`. It says how far it is, line by line.
pub fn child(a: &[String]) -> i32 {
    let go = || -> Result<(), String> {
        let [lib, model, from, to, parts] = a else { return Err("Not enough was said.".into()) };
        let parts: usize = parts.parse().ok().filter(|n| (1..=PARTS.len()).contains(n)).ok_or("How many parts?")?;
        let bad = |e: ort::Error| format!("The model could not be run ({e}).");
        let s = musico_core::sample::decode(Path::new(from))?;
        let l = stems::resample(&s.l, f64::from(s.sr), f64::from(RATE));
        let r = s.r.as_ref().map_or_else(|| l.clone(), |r| stems::resample(r, f64::from(s.sr), f64::from(RATE)));
        drop(s);
        let env = ort::init_from(lib).map_err(|e| if cfg!(windows) { format!("The engine did not start ({e}). It needs Microsoft's Visual C++ Redistributable (x64).") } else { format!("The engine did not start ({e}).") })?.with_telemetry(false).build().map_err(bad)?;
        // one core stays free, so the song can go on playing
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(1).clamp(1, 16);
        let mut m = ort::session::Session::builder(&env).map_err(bad)?.with_intra_threads(threads).map_err(|e| bad(e.into()))?.commit_from_file(model).map_err(bad)?;
        println!("part 0");
        let v = stems::separate(&l, &r, parts, |x| {
            let t = ort::value::TensorRef::from_array_view(([1usize, 2, SLICE], x)).map_err(bad)?;
            let o = m.run(ort::inputs![t]).map_err(bad)?;
            let (_, d) = o[0].try_extract_tensor::<f32>().map_err(bad)?;
            Ok(d.to_vec())
        }, |x| println!("part {x}"))?;
        for (i, [l, r]) in v.iter().enumerate() { musico_core::sample::write_wav(&Path::new(to).join(format!("{i}.wav")), l, Some(r), RATE)?; }
        println!("done");
        Ok(())
    };
    match go() { Ok(()) => 0, Err(e) => { println!("error {}", e.replace('\n', " ")); 1 } }
}
/// Runs the child and listens to it. The parts are in `to` afterwards.
fn work(lib: &Path, model: &Path, from: &Path, to: &Path, parts: usize, stop: &AtomicBool, tell: &dyn Fn(f32)) -> Result<(), String> {
    let mut c = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    c.arg("--split").args([lib, model, from, to]).arg(parts.to_string()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_4000); } // no console window, and it lets others go first
    let mut p = c.spawn().map_err(|e| format!("The engine did not start ({e})."))?;
    let (tx, rx) = mpsc::channel();
    let out = p.stdout.take().unwrap();
    std::thread::spawn(move || for l in BufReader::new(out).lines().map_while(Result::ok) { if tx.send(l).is_err() { break; } });
    let mut end = Err("The engine stopped before the end. The computer may not have enough free memory.".to_string());
    loop {
        if stop.load(Ordering::Relaxed) { let _ = p.kill(); end = Err(String::new()); break; }
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(l) => match l.split_once(' ') { Some(("part", x)) => tell(x.parse().unwrap_or(0.0)), Some(("error", e)) => end = Err(e.into()), _ if l == "done" => end = Ok(()), _ => {} },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = p.wait();
    end
}

impl App {
    fn split_dir(&self) -> PathBuf { self.dirs.own.join("engines").join("stems") }
    /// Opens the window for an audio clip.
    pub fn split_open(&mut self, clip: &str) {
        if self.split.job.is_none() { (self.split.clip, self.split.note) = (clip.into(), None); }
        self.wins.open(&self.ctx.clone(), Win::Split);
    }
    fn split_start(&mut self) {
        let s = self.song();
        let Some(ch) = s.playlist.clips.iter().find(|c| c.id == self.split.clip).and_then(|c| s.channel(&c.target)) else { return };
        let Some(from) = ch.file.as_ref().and_then(|f| musico_core::sample::file_of(f, &self.bank.roots())) else { self.split.note = Some(("The file of this clip is not on the disk.".into(), true)); return };
        let parts = if self.set.flag("split_six") { 6 } else { 4 };
        let how = Place { mute: !self.set.flag("split_keep"), tracks: !self.set.flag("split_one") };
        let (dir, home, ctx) = (self.split_dir(), self.doc.folder.clone(), self.ctx.clone());
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.split.note = None;
        self.split.job = Some(Job { rx, stop: stop.clone(), clip: self.split.clip.clone(), home: home.clone(), how, what: "Getting ready".into(), part: 0.0, since: self.ctx.input(|i| i.time) });
        std::thread::spawn(move || {
            let tell = |what: &str, x: f32| { let _ = tx.send(Msg::Now(what.into(), x)); ctx.request_repaint(); };
            let out = std::env::temp_dir().join(format!("musico-stems-{}-{}", std::process::id(), musico_core::model::uid()));
            let go = || -> Result<Vec<(usize, String, f64)>, String> {
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::create_dir_all(&out)).map_err(|e| e.to_string())?;
                let lib = runtime(&dir, &stop, &|x| tell("Downloading the engine (once)", x))?;
                let model = have(&dir, if parts == 6 { &SIX } else { &FOUR }, &stop, &|x| tell("Downloading the model (once)", x))?;
                tell("Listening", 0.0);
                work(&lib, &model, &from, &out, parts, &stop, &|x| tell("Taking it apart", x))?;
                tell("Saving the parts", 1.0);
                (0..parts).map(|i| {
                    let (a, name) = (out.join(format!("{i}.wav")), format!("{}_{}.wav", musico_core::model::uid(), PARTS[i]));
                    let secs = hound::WavReader::open(&a).map_err(|e| e.to_string())?.duration() as f64 / f64::from(RATE);
                    std::fs::copy(&a, home.join("media").join(&name)).map_err(|e| e.to_string())?;
                    Ok((i, format!("media:{name}"), secs))
                }).collect()
            };
            let r = go();
            let _ = std::fs::remove_dir_all(&out);
            let _ = tx.send(Msg::Done(r));
            ctx.request_repaint();
        });
    }
    /// Listens to the work every frame, whether its window is open or not.
    pub fn split_frame(&mut self) {
        let mut done = None;
        if let Some(j) = &mut self.split.job { while let Ok(m) = j.rx.try_recv() { match m { Msg::Now(w, x) => { if j.what != w { j.since = self.ctx.input(|i| i.time); } (j.what, j.part) = (w, x); } Msg::Done(r) => done = Some(r) } } }
        let Some(r) = done else { return };
        let Some(j) = self.split.job.take() else { return };
        let r = r.and_then(|files| {
            if self.doc.folder != j.home { return Err("The parts are ready, but another song is open now. They are in the media folder of the first one.".into()); }
            let n = self.edit(|d| d.place_stems(&j.clip, &files, j.how));
            if n == 0 { return Err("The clip is gone, so the parts were not placed.".into()); }
            Ok(n)
        });
        match r {
            Ok(n) => { self.say(format!("{n} parts are in the playlist, under the clip")); self.split.note = Some((format!("Done: {n} parts under the clip."), false)); }
            Err(e) => { self.fail(e.clone()); self.split.note = Some((e, true)); }
        }
    }
    /// How far it is, for the bell at the top.
    pub fn split_part(&self) -> Option<(String, f32)> { self.split.job.as_ref().map(|j| (j.what.clone(), j.part)) }

    pub fn split_ui(&mut self, ui: &mut Ui, body: Rect) {
        let t = th();
        let s = self.song();
        let p = ui.painter().clone();
        let r = body.shrink2(vec2(16.0, 12.0));
        let name = s.playlist.clips.iter().find(|c| c.id == self.split.clip && c.kind == "audio").and_then(|c| s.channel(&c.target)).map(|c| (c.name.clone(), hex(&c.color)));
        // the sound
        let top = Rect::from_min_size(r.min, vec2(r.width(), 38.0));
        p.rect(top, 8, t.sink1, Stroke::new(1.0, t.line), StrokeKind::Inside);
        match &name {
            Some((n, c)) => { p.rect_filled(Rect::from_min_size(top.min + vec2(8.0, 8.0), vec2(4.0, 22.0)), 2, *c); put_in(&p, Rect::from_min_max(top.min + vec2(20.0, 0.0), top.max - vec2(8.0, 0.0)), Align::Min, n, bold(13.0), t.text); }
            None => { put_in(&p, top.shrink2(vec2(12.0, 0.0)), Align::Min, "Right-click an audio clip in the playlist, or choose a file", ui_font(12.0), t.muted); }
        }
        let busy = self.split.job.is_some();
        if !busy && btn(ui, Rect::from_min_size(pos2(top.right() - 116.0, top.top() + 6.0), vec2(110.0, 26.0)), "file", "Choose a file…", false).clicked()
            && let Some(f) = rfd::FileDialog::new().add_filter("Sound", &["wav", "mp3", "flac", "ogg", "m4a", "aiff", "aif"]).pick_file() {
            let had: Vec<String> = s.playlist.clips.iter().map(|c| c.id.clone()).collect();
            self.import(&f);
            if let Some(c) = self.song().playlist.clips.iter().rev().find(|c| c.kind == "audio" && !had.contains(&c.id)) { self.split.clip = c.id.clone(); self.split.note = None; }
        }
        // four or six
        let six = self.set.flag("split_six");
        let y = top.bottom() + 12.0;
        let w = (r.width() - 10.0) / 2.0;
        for (i, (title, parts)) in [("4 parts", &[0usize, 1, 3, 2][..]), ("6 parts", &[0, 1, 3, 4, 5, 2][..])].into_iter().enumerate() {
            let c = Rect::from_min_size(pos2(r.left() + i as f32 * (w + 10.0), y), vec2(w, 74.0));
            let b = ui.interact(c, ui.scope_id().with(("parts", i)), if busy { Sense::hover() } else { Sense::click() });
            let on = six == (i == 1);
            p.rect(c, 8, if on { alpha(t.accent, 0.12) } else if b.hovered() && !busy { alpha(t.text, 0.05) } else { t.sink1 }, Stroke::new(1.0, if on { t.accent } else { t.line }), StrokeKind::Inside);
            put(&p, c.min + vec2(12.0, 17.0), Align2::LEFT_CENTER, title, bold(13.0), t.text);
            let names: Vec<&str> = parts.iter().map(|k| PARTS[*k]).collect();
            for (k, l) in names.chunks(4).enumerate() { put(&p, c.min + vec2(12.0, 38.0 + k as f32 * 17.0), Align2::LEFT_CENTER, &l.join(", "), ui_font(11.5), t.muted); }
            if b.clicked() { self.set.set("split_six", i == 1); }
        }
        // what happens afterwards
        let mut at = y + 74.0 + 14.0;
        for (key, label, hint) in [("split_keep", "Mute the whole clip", "Only the parts are heard then."), ("split_one", "A mixer track for each part", "They still pass through the track of the whole clip, so its effects are kept.")] {
            let on = !self.set.flag(key);
            let c = Rect::from_min_size(pos2(r.left(), at), vec2(r.width(), 22.0));
            let b = ui.interact(c, ui.scope_id().with(key), if busy { Sense::hover() } else { Sense::click() }).on_hover_text(hint);
            let q = Rect::from_center_size(pos2(c.left() + 9.0, c.center().y), vec2(16.0, 16.0));
            p.rect(q, 4, if on { t.accent } else { t.sink1 }, Stroke::new(1.0, if on { t.accent } else { t.line2 }), StrokeKind::Inside);
            if on { p.line(vec![q.min + vec2(4.0, 8.5), q.min + vec2(7.0, 11.5), q.min + vec2(12.5, 5.0)], Stroke::new(2.0, t.ink)); }
            put(&p, pos2(c.left() + 26.0, c.center().y), Align2::LEFT_CENTER, label, ui_font(12.5), t.text);
            if b.clicked() { self.set.set(key, on); }
            at += 26.0;
        }
        let foot = Rect::from_min_size(pos2(r.left(), r.bottom() - 34.0), vec2(r.width(), 34.0));
        let line_at = Rect::from_min_max(pos2(r.left(), at + 4.0), pos2(r.right(), foot.top() - 6.0));
        if let Some((what, x)) = self.split_part() {
            let bar = Rect::from_min_size(pos2(foot.left(), foot.top() + 20.0), vec2(foot.width() - 90.0, 8.0));
            p.rect_filled(bar, 4, t.sink1);
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * x.clamp(0.0, 1.0), 8.0)), 4, t.accent);
            let since = self.split.job.as_ref().map_or(0.0, |j| ui.input(|i| i.time) - j.since);
            let left = if x > 0.04 && x < 1.0 && since > 3.0 { let s = (since / f64::from(x) * f64::from(1.0 - x)).round() as u64; if s >= 90 { format!(", about {} minutes left", (s + 30) / 60) } else { format!(", about {s} seconds left") } } else { String::new() };
            put(&p, pos2(foot.left(), foot.top() + 6.0), Align2::LEFT_CENTER, &format!("{what}… {:.0}%{left}", x * 100.0), ui_font(12.0), t.text);
            if btn(ui, Rect::from_min_size(pos2(foot.right() - 78.0, foot.top() + 2.0), vec2(78.0, 28.0)), "stop", "Stop", false).clicked() { self.split.job = None; self.split.note = Some(("Stopped.".into(), false)); }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        let dir = self.split_dir();
        let f = if six { &SIX } else { &FOUR };
        let need = if dir.join(f.name).is_file() { 0 } else { f.size } + if dir.join(if cfg!(windows) { "onnxruntime-1.32.0.dll" } else { "libonnxruntime-1.32.0.so" }).is_file() { 0 } else { RUNTIME.size };
        let (text, col) = match &self.split.note { Some((n, bad)) => (n.clone(), if *bad { t.amber } else { t.pulse }), None if need > 0 => (format!("The first time downloads {:.0} MB: Demucs by Meta, and ONNX Runtime by Microsoft. After that no internet is needed.", need as f64 / 1e6), t.muted), None => ("Everything happens on this computer.".into(), t.muted) };
        let g = p.layout(text, ui_font(11.5), col, line_at.width());
        p.galley(line_at.min, g, col);
        ui.add_enabled_ui(name.is_some(), |ui| if btn(ui, Rect::from_min_size(pos2(foot.right() - 150.0, foot.top() + 2.0), vec2(150.0, 30.0)), "go", "Take it apart", name.is_some()).clicked() { self.split_start(); });
    }
}
