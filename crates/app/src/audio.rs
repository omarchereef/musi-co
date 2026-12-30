//! The sound card: ASIO or Windows (WASAPI) output, the microphone, and recording to a file. Everything that can block
//! happens on its own thread, so a slow driver never freezes the window.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, FromSample, Host, SampleFormat, SizedSample, Stream, StreamConfig};
use musico_core::engine::{Engine, Remote};
use musico_core::model::Song;
use musico_core::plan::Planner;
use musico_core::sample::Bank;
use rtrb::{Consumer, Producer};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Which inputs of the interface to use.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Pick { #[default] First, Second, Both }

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Want { pub asio: bool, pub out: String, pub mic_on: bool, pub mic: String, pub pick: Pick, pub rate: u32, pub buffer: u32,
    /// Send the sound to a second device as well, for other programs to listen to; no name: the first virtual cable.
    pub send_on: bool, pub send: String }

pub struct Opened { pub remote: Remote, pub sr: f32, pub device: String, pub buffer: u32, pub mic: Option<String>, pub trouble: Option<String>, pub silent: bool,
    /// Where the sound for other programs goes, or why it does not.
    pub send: Option<String>, pub send_trouble: Option<String>,
    /// The loudest of each input since last asked, before the gain.
    pub inputs: Arc<[AtomicU32; 2]> }
#[derive(Default, Clone, Debug)]
pub struct Lists { pub outs: Vec<String>, pub mics: Vec<String>, pub asio: Vec<String> }

enum Msg { Open(Want), List, Look, Lost, Close }
pub enum News { Opened(Box<Opened>), Lists(Lists),
    /// What Windows has now: outputs and microphones.
    Devices(Vec<String>, Vec<String>) }
pub struct Audio { tx: Sender<Msg>, pub news: Receiver<News>, closed: Receiver<()> }

impl Audio {
    /// `wake` is called when there is news, so the window looks.
    pub fn start(wake: impl Fn() + Send + 'static) -> Audio {
        let (tx, rx) = mpsc::channel();
        let (ntx, news) = mpsc::channel();
        let back = tx.clone();
        let (ctx, closed) = mpsc::channel();
        std::thread::Builder::new().name("sound card".into()).spawn(move || { run(&rx, &back, &ntx, &wake); let _ = ctx.send(()); }).expect("a thread");
        Audio { tx, news, closed }
    }
    pub fn open(&self, w: Want) { let _ = self.tx.send(Msg::Open(w)); }
    pub fn list(&self) { let _ = self.tx.send(Msg::List); }
    /// Only what can be plugged in and out: leaves the ASIO drivers alone, as one of them may be playing.
    pub fn look(&self) { let _ = self.tx.send(Msg::Look); }
}
/// An ASIO driver that is still running when the program ends takes it down with a crash, and can stay busy.
impl Drop for Audio { fn drop(&mut self) { let _ = self.tx.send(Msg::Close); let _ = self.closed.recv_timeout(Duration::from_secs(3)); } }

/// What keeps the sound going: dropping it closes the device.
#[derive(Default)]
struct Running { streams: Vec<Stream>, silent: Option<Arc<AtomicBool>> }
impl Drop for Running { fn drop(&mut self) { if let Some(s) = &self.silent { s.store(true, Ordering::Relaxed); } self.streams.clear(); } }

fn run(rx: &Receiver<Msg>, back: &Sender<Msg>, news: &Sender<News>, wake: &(impl Fn() + Send + 'static)) {
    let mut now = Running::default();
    let mut want = Want::default();
    let mut last_loss: Option<Instant> = None;
    while let Ok(m) = rx.recv() {
        match m {
            Msg::List => { let _ = news.send(News::Lists(lists())); wake(); continue; }
            Msg::Look => { let (o, m) = devices(); let _ = news.send(News::Devices(o, m)); wake(); continue; }
            Msg::Close => break,
            Msg::Open(w) => want = w,
            Msg::Lost => {
                // one device can report its loss many times; give Windows a moment before trying again
                if last_loss.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) || now.streams.is_empty() { continue; }
                now = Running::default();
                std::thread::sleep(Duration::from_millis(700));
                last_loss = Some(Instant::now());
            }
        }
        drop(std::mem::take(&mut now));
        let mut trouble = None;
        let (r, o) = open(&want, back).or_else(|e| {
            trouble = Some(e);
            open(&Want { mic_on: false, ..want.clone() }, back).or_else(|_| open(&Want::default(), back))
        }).unwrap_or_else(|_| silent());
        now = r;
        let trouble = elsewhere(&want, &o, o.trouble.clone().or(trouble));
        if news.send(News::Opened(Box::new(Opened { trouble, ..o }))).is_err() { break; }
        wake();
    }
}

fn host(asio: bool) -> Result<Host, String> {
    #[cfg(windows)]
    if asio { return cpal::host_from_id(cpal::HostId::Asio).map_err(|e| format!("ASIO: {e}")); }
    if asio { return Err("ASIO is only on Windows.".into()); }
    Ok(cpal::default_host())
}
fn name(d: &Device) -> String { d.description().map(|x| x.name().to_string()).unwrap_or_default() }
fn asio_names() -> Vec<String> {
    #[cfg(windows)]
    return asio_sys::Asio::new().driver_names();
    #[cfg(not(windows))]
    vec![]
}
fn tidy(mut v: Vec<String>) -> Vec<String> { v.retain(|n| !n.is_empty()); v.dedup(); v }
fn devices() -> (Vec<String>, Vec<String>) {
    let h = cpal::default_host();
    (tidy(h.output_devices().map(|d| d.map(|d| name(&d)).collect()).unwrap_or_default()), tidy(h.input_devices().map(|d| d.map(|d| name(&d)).collect()).unwrap_or_default()))
}
fn lists() -> Lists { let (outs, mics) = devices(); Lists { outs, mics, asio: tidy(asio_names()) } }

/// Everywhere the sound can go, whichever driver is in use: whether it is an ASIO driver, and its name (none: the one Windows uses).
pub fn places(l: &Lists) -> Vec<(bool, String)> {
    std::iter::once((false, String::new())).chain(l.outs.iter().map(|n| (false, n.clone()))).chain(l.asio.iter().map(|n| (true, n.clone()))).collect()
}
/// Says so when the sound does not come from where it was sent.
fn elsewhere(w: &Want, o: &Opened, trouble: Option<String>) -> Option<String> {
    if w.out.is_empty() || o.silent || o.device == w.out { return trouble; }
    Some(match trouble { Some(e) => format!("{e} Playing through {} instead.", o.device), None => format!("{} is not connected. Playing through {} instead.", w.out, o.device) })
}

/// Nothing chosen: an interface's own driver before the general ones.
pub fn best_asio(names: &[String]) -> Option<&String> {
    let general = ["asio4all", "fl studio", "realtek", "voicemeeter"];
    names.iter().find(|n| !general.iter().any(|g| n.to_lowercase().contains(g))).or_else(|| names.first())
}

/// A device whose sound comes out as a microphone in other programs.
pub fn is_cable(n: &str) -> bool { let n = n.to_lowercase(); ["cable input", "cable output", "cable in ", "cable-", "vb-audio", "voicemeeter", "virtual"].iter().any(|x| n.contains(x)) }
/// The cable to send through: the plain one before those with many channels.
pub fn best_cable(outs: &[String]) -> Option<&String> { outs.iter().find(|n| n.to_lowercase().starts_with("cable input")).or_else(|| outs.iter().find(|n| is_cable(n))) }
/// Whether what goes into one comes out of the other: both ends carry the name of their driver, in brackets.
fn same_cable(a: &str, b: &str) -> bool { let of = |n: &str| n.split_once('(').map(|x| x.1.to_string()); is_cable(a) && is_cable(b) && of(a).is_some() && of(a) == of(b) }
/// The other end of a cable: what other programs call their microphone.
pub fn far_end(n: &str) -> Option<String> { (n.starts_with("CABLE") && n.contains(" Input")).then(|| n.replacen(" Input", " Output", 1)) }

fn empty_engine(sr: f32) -> (Engine, Remote) {
    Engine::new(sr, Planner::new(sr).plan(&Song::new("", 120.0), &Bank::new()))
}

fn open(w: &Want, back: &Sender<Msg>) -> Result<(Running, Opened), String> {
    let h = host(w.asio)?;
    let dev = if w.asio {
        let names = asio_names();
        let n = names.iter().find(|n| **n == w.out).or_else(|| best_asio(&names)).ok_or("Windows has no ASIO driver. Install the driver of your audio interface, then start Musi-Co again.")?;
        h.devices().map_err(|e| e.to_string())?.find(|d| name(d) == *n).ok_or_else(|| format!("{n} did not start. Another program may be using it."))?
    } else {
        let found = if w.out.is_empty() { None } else { h.output_devices().map_err(|e| e.to_string())?.find(|d| name(d) == w.out) };
        // a virtual cable likes to make itself the default when it is installed: nobody would hear anything
        found.or_else(|| h.default_output_device().filter(|d| !(w.send_on && is_cable(&name(d))))).or_else(|| h.output_devices().ok()?.find(|d| !is_cable(&name(d)))).or_else(|| h.default_output_device()).ok_or("There is no sound device.")?
    };
    let dname = name(&dev);
    let err = |e: cpal::Error| format!("{dname}: {e}");
    let def = dev.default_output_config().map_err(err)?;
    let can = |r: u32| dev.supported_output_configs().is_ok_and(|mut c| c.any(|c| c.min_sample_rate() <= r && r <= c.max_sample_rate()));
    let mut rate = if w.rate != 0 && can(w.rate) { w.rate } else { def.sample_rate() };
    if rate == 0 { rate = [48000, 44100].into_iter().find(|r| can(*r)).unwrap_or(48000); }
    let ch = if w.asio { def.channels().min(2) } else { def.channels() };
    let sizes = if w.buffer != 0 { vec![BufferSize::Fixed(w.buffer), BufferSize::Default] } else { vec![BufferSize::Default] };
    let mut last = String::new();
    for size in sizes {
        let cfg = StreamConfig { channels: ch, sample_rate: rate, buffer_size: size };
        let (engine, mut remote) = empty_engine(rate as f32);
        let mut run = Running::default();
        let inputs = Arc::new([AtomicU32::new(0), AtomicU32::new(0)]);
        let (mut mic, mut trouble) = (None, None);
        // ASIO: the microphone comes through the same driver, and has to be asked for first
        if w.mic_on {
            match open_mic(w, &h, &dev, rate, size, remote.mic.take(), &inputs, back) {
                Ok((s, n)) => { run.streams.push(s); mic = Some(n); }
                Err(e) => trouble = Some(format!("The microphone did not start. {e}")),
            }
        }
        let (mut feed, mut send, mut send_trouble) = (None, None, None);
        if w.send_on {
            match send_to(w, (!w.asio).then_some(dname.as_str()), rate, back) {
                Ok((s, f, n)) => { run.streams.push(s); feed = Some(f); send = Some(n); }
                Err(e) => send_trouble = Some(e),
            }
        }
        match output(&dev, cfg, def.sample_format(), engine, feed, back) {
            Ok(s) => {
                run.streams.push(s);
                for s in &run.streams { s.play().map_err(err)?; }
                let buffer = run.streams.last().and_then(|s| s.buffer_size().ok()).unwrap_or(match size { BufferSize::Fixed(n) => n, _ => 0 });
                return Ok((run, Opened { remote, sr: rate as f32, device: dname, buffer, mic, trouble, silent: false, send, send_trouble, inputs }));
            }
            Err(e) => last = format!("{dname}: {e}"),
        }
    }
    Err(last)
}

fn lost(back: &Sender<Msg>) -> impl FnMut(cpal::Error) + Send + 'static {
    let back = back.clone();
    move |e| {
        use cpal::ErrorKind::*;
        if matches!(e.kind(), DeviceNotAvailable | StreamInvalidated | DeviceChanged) { let _ = back.send(Msg::Lost); }
    }
}

fn output(dev: &Device, cfg: StreamConfig, f: SampleFormat, engine: Engine, feed: Option<Feed>, back: &Sender<Msg>) -> Result<Stream, cpal::Error> {
    fn go<T: SizedSample + FromSample<f32>>(dev: &Device, cfg: StreamConfig, mut e: Engine, mut feed: Option<Feed>, back: &Sender<Msg>) -> Result<Stream, cpal::Error> {
        let ch = usize::from(cfg.channels);
        let mut tmp = vec![0f32; 1024 * ch];
        dev.build_output_stream(cfg, move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            if let Some(f) = &mut feed { f.begin(out.len() / ch); }
            for part in out.chunks_mut(1024 * ch) {
                let t = &mut tmp[..part.len()];
                match &mut feed { Some(f) => e.fill_and_send(t, ch, |x| f.push(x)), None => e.fill(t, ch) }
                for (o, x) in part.iter_mut().zip(t) { *o = T::from_sample(*x); }
            }
        }, lost(back), None)
    }
    match f {
        SampleFormat::I16 => go::<i16>(dev, cfg, engine, feed, back),
        SampleFormat::I24 => go::<cpal::I24>(dev, cfg, engine, feed, back),
        SampleFormat::I32 => go::<i32>(dev, cfg, engine, feed, back),
        SampleFormat::F64 => go::<f64>(dev, cfg, engine, feed, back),
        _ => go::<f32>(dev, cfg, engine, feed, back),
    }
}

/// Opens the second device. Its clock is not the first one's, so a `Feed` keeps the two together.
fn send_to(w: &Want, main: Option<&str>, rate: u32, back: &Sender<Msg>) -> Result<(Stream, Feed, String), String> {
    let all: Vec<Device> = cpal::default_host().output_devices().map_err(|e| e.to_string())?.collect();
    let names: Vec<String> = all.iter().map(name).collect();
    let n = if w.send.is_empty() { best_cable(&names).ok_or("There is no virtual cable on this computer yet.")? } else { names.iter().find(|n| **n == w.send).ok_or_else(|| format!("{} is not there.", w.send))? };
    if main == Some(n.as_str()) { return Err(format!("Musi-Co already plays through {n}. Choose your headphones under Output, so you hear it too.")); }
    let dev = all.iter().find(|d| name(d) == *n).ok_or("")?;
    let err = |e: cpal::Error| format!("{n}: {e}");
    let def = dev.default_output_config().map_err(err)?;
    let cfg = StreamConfig { channels: def.channels(), sample_rate: def.sample_rate(), buffer_size: BufferSize::Default };
    let (to, from) = rtrb::RingBuffer::new(cfg.sample_rate as usize / 2);
    let need = Arc::new(AtomicU32::new(cfg.sample_rate / 50));
    let feed = Feed { need: Some(need.clone()), ..Feed::new(to, rate as f32, cfg.sample_rate as f32, false, Pick::Both) };
    let tail = Tail { from, need, going: false, up: 0.0, last: [0.0; 2] };
    let s = match def.sample_format() {
        SampleFormat::I16 => sender::<i16>(dev, cfg, tail, back),
        SampleFormat::I24 => sender::<cpal::I24>(dev, cfg, tail, back),
        SampleFormat::I32 => sender::<i32>(dev, cfg, tail, back),
        SampleFormat::F64 => sender::<f64>(dev, cfg, tail, back),
        _ => sender::<f32>(dev, cfg, tail, back),
    };
    s.map(|s| (s, feed, n.clone())).map_err(err)
}
fn sender<T: SizedSample + FromSample<f32>>(dev: &Device, cfg: StreamConfig, mut tail: Tail, back: &Sender<Msg>) -> Result<Stream, cpal::Error> {
    let ch = usize::from(cfg.channels.max(1));
    dev.build_output_stream(cfg, move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        tail.begin(out.len() / ch);
        for f in out.chunks_exact_mut(ch) {
            let [l, r] = tail.next();
            f.fill(T::from_sample(0.0));
            if ch == 1 { f[0] = T::from_sample((l + r) * 0.5); } else { f[0] = T::from_sample(l); f[1] = T::from_sample(r); }
        }
    }, lost(back), None)
}
/// The far end of a `Feed` that goes to a device: waits until there is enough to play without a gap, and after a gap waits again.
struct Tail { from: Consumer<[f32; 2]>, need: Arc<AtomicU32>, going: bool, up: f32, last: [f32; 2] }
impl Tail {
    fn begin(&mut self, frames: usize) {
        let need = self.need.fetch_max(frames as u32 * 2, Ordering::Relaxed).max(frames as u32 * 2);
        if !self.going && self.from.slots() >= need as usize { self.going = true; self.up = 0.0; }
    }
    fn next(&mut self) -> [f32; 2] {
        match if self.going { self.from.pop().ok() } else { None } {
            Some(x) => { self.up = (self.up + 1.0 / 256.0).min(1.0); self.last = x.map(|v| v * self.up); }
            None => { self.going = false; self.last = self.last.map(|v| v * 0.97); }
        }
        self.last
    }
}

fn open_mic(w: &Want, h: &Host, out: &Device, rate: u32, size: BufferSize, to: Option<Producer<[f32; 2]>>, inputs: &Arc<[AtomicU32; 2]>, back: &Sender<Msg>) -> Result<(Stream, String), String> {
    let to = to.ok_or("")?;
    let dev = if w.asio { out.clone() } else {
        let found = if w.mic.is_empty() { None } else { h.input_devices().map_err(|e| e.to_string())?.find(|d| name(d) == w.mic) };
        // the far end of the cable is not a microphone: Musi-Co would hear itself, over and over
        let own = |d: &Device| w.send_on && is_cable(&name(d));
        let to = if w.send_on && w.send.is_empty() { cpal::default_host().output_devices().ok().and_then(|d| best_cable(&d.map(|d| name(&d)).collect::<Vec<_>>()).cloned()) } else { w.send_on.then(|| w.send.clone()) };
        if found.as_ref().is_some_and(|d| to.is_some_and(|t| same_cable(&t, &name(d)))) { return Err(format!("{} is where Musi-Co sends its sound. Choose your own microphone.", w.mic)); }
        found.or_else(|| h.default_input_device().filter(|d| !own(d))).or_else(|| h.input_devices().ok()?.find(|d| !own(d))).ok_or("Windows has no microphone.")?
    };
    let n = name(&dev);
    let def = dev.default_input_config().map_err(|e| format!("{n}: {e}"))?;
    let ch = if w.asio { def.channels().min(2) } else { def.channels() };
    let r = if w.asio { rate } else { def.sample_rate() };
    let cfg = StreamConfig { channels: ch, sample_rate: r, buffer_size: if w.asio { size } else { BufferSize::Default } };
    let feed = Feed::new(to, r as f32, rate as f32, w.asio, w.pick);
    let inputs = inputs.clone();
    let s = match def.sample_format() {
        SampleFormat::I16 => input::<i16>(&dev, cfg, feed, inputs, back),
        SampleFormat::I24 => input::<cpal::I24>(&dev, cfg, feed, inputs, back),
        SampleFormat::I32 => input::<i32>(&dev, cfg, feed, inputs, back),
        SampleFormat::F64 => input::<f64>(&dev, cfg, feed, inputs, back),
        _ => input::<f32>(&dev, cfg, feed, inputs, back),
    };
    s.map(|s| (s, n.clone())).map_err(|e| format!("{n}: {e}"))
}
fn input<T: SizedSample>(dev: &Device, cfg: StreamConfig, mut feed: Feed, inputs: Arc<[AtomicU32; 2]>, back: &Sender<Msg>) -> Result<Stream, cpal::Error> where f32: FromSample<T> {
    let ch = usize::from(cfg.channels.max(1));
    dev.build_input_stream(cfg, move |data: &[T], _: &cpal::InputCallbackInfo| {
        feed.begin(data.len() / ch);
        let mut top = [0f32; 2];
        for f in data.chunks_exact(ch) {
            let a = f[0].to_sample::<f32>();
            let b = f.get(1).map_or(a, |x| x.to_sample::<f32>());
            top = [top[0].max(a.abs()), if ch > 1 { top[1].max(b.abs()) } else { 0.0 }];
            feed.push(match feed.pick { Pick::First => [a, a], Pick::Second => [b, b], Pick::Both => [a, b] });
        }
        for (l, v) in inputs.iter().zip(top) { if v > f32::from_bits(l.load(Ordering::Relaxed)) { l.store(v.to_bits(), Ordering::Relaxed); } }
    }, lost(back), None)
}

/// Carries the microphone to the engine. When it comes from another device, its clock is never quite the same as the
/// speakers': the sound is stretched by a hair to keep the delay short and steady.
pub struct Feed { to: Producer<[f32; 2]>, size: usize, ratio: f64, same: bool, pub pick: Pick, last: [[f32; 2]; 4], at: f64, step: f64, target: f64, level: f64, skip: bool,
    /// How much is to be waiting between the two sides: each raises it to what its own blocks need.
    need: Option<Arc<AtomicU32>> }
impl Feed {
    pub fn new(to: Producer<[f32; 2]>, from_sr: f32, to_sr: f32, same: bool, pick: Pick) -> Feed {
        let size = to.buffer().capacity();
        Feed { to, size, ratio: f64::from(from_sr / to_sr), same, pick, last: [[0.0; 2]; 4], at: 0.0, step: 1.0, target: 0.0, level: 0.0, skip: false, need: None }
    }
    pub fn begin(&mut self, frames: usize) {
        let fill = (self.size - self.to.slots()) as f64;
        let block = frames as f64 / self.ratio;
        self.target = self.target.max(block * 1.5).max(if self.same { 0.0 } else { 480.0 });
        if let Some(n) = &self.need { let t = self.target.ceil() as u32; self.target = f64::from(n.fetch_max(t, Ordering::Relaxed).max(t)); }
        self.level += (fill - self.level) * 0.02;
        self.step = self.ratio * (1.0 + ((self.level - self.target) / 48000.0 * 0.5).clamp(-0.004, 0.004));
        self.skip = fill > self.target * 4.0 + 1024.0; // far behind (the window or the computer slept): catch up at once
    }
    pub fn push(&mut self, x: [f32; 2]) {
        if self.skip { return; }
        if self.same { let _ = self.to.push(x); return; }
        self.last = [self.last[1], self.last[2], self.last[3], x];
        while self.at < 1.0 {
            let t = self.at as f32;
            let l = &self.last;
            let y = std::array::from_fn(|c| {
                let (a, b, d, e) = (l[0][c], l[1][c], l[2][c], l[3][c]);
                let (c1, c2, c3) = ((d - a) * 0.5, a - 2.5 * b + 2.0 * d - 0.5 * e, 0.5 * (e - a) + 1.5 * (b - d));
                ((c3 * t + c2) * t + c1) * t + b
            });
            let _ = self.to.push(y);
            self.at += self.step;
        }
        self.at -= 1.0;
    }
}

/// No sound device: time still passes, so songs play on the screen and can be edited and exported.
fn silent() -> (Running, Opened) {
    let (mut e, mut remote) = empty_engine(48000.0);
    // for trying things without a sound card: a WAV file, over and over, as the microphone
    let wav: Vec<f32> = std::env::var_os("MUSICO_MIC").and_then(|p| musico_core::sample::decode(std::path::Path::new(&p)).ok()).map(|s| s.l.to_vec()).unwrap_or_default();
    let mic = (!wav.is_empty()).then(|| "A sound file".to_string());
    let mut to = remote.mic.take();
    let inputs: Arc<[AtomicU32; 2]> = Default::default();
    let seen = inputs.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    std::thread::spawn(move || {
        let (mut buf, t0, mut done) = ([0f32; 960], Instant::now(), 0u64);
        while !s.load(Ordering::Relaxed) {
            let due = (t0.elapsed().as_secs_f64() * 48000.0) as u64;
            if due > done + 24000 { done = due; }
            while done < due {
                if !wav.is_empty() && let Some(m) = &mut to { for i in 0..480 { let v = wav[(done as usize + i) % wav.len()]; let _ = m.push([v; 2]); seen[0].fetch_max(v.abs().to_bits(), Ordering::Relaxed); } }
                e.fill(&mut buf, 2); done += 480;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    (Running { streams: vec![], silent: Some(stop) }, Opened { remote, sr: 48000.0, device: "No sound device".into(), buffer: 480, mic, trouble: Some("No sound device was found: you can work, but you will hear nothing.".into()), silent: true, send: None, send_trouble: None, inputs })
}

enum RecMsg { Start { path: PathBuf, sr: u32, stereo: bool }, Stop }
/// Writes the microphone to a WAV file as it comes in.
pub struct Recorder { tx: Sender<RecMsg>, 
    /// The file, its seconds and its loudest sound.
    pub done: Receiver<Result<(PathBuf, f64, f32), String>> }
impl Recorder {
    pub fn new(mut from: Consumer<f32>, wake: impl Fn() + Send + 'static) -> Recorder {
        let (tx, rx) = mpsc::channel();
        let (dtx, done) = mpsc::channel();
        std::thread::spawn(move || {
            let mut file: Option<(hound::WavWriter<std::io::BufWriter<std::fs::File>>, PathBuf, u32, f32, bool, u64)> = None;
            let mut ending = false;
            loop {
                match rx.recv_timeout(Duration::from_millis(40)) {
                    Ok(RecMsg::Start { path, sr, stereo }) => {
                        while from.pop().is_ok() {}
                        let spec = hound::WavSpec { channels: 1 + u16::from(stereo), sample_rate: sr, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
                        match hound::WavWriter::create(&path, spec) { Ok(w) => file = Some((w, path, sr, 0.0, stereo, 0)), Err(e) => { let _ = dtx.send(Err(format!("The recording could not be written: {e}"))); wake(); } }
                    }
                    // the engine may still be handing over its last blocks: write once more, then close
                    Ok(RecMsg::Stop) => { std::thread::sleep(Duration::from_millis(80)); ending = true; }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => ending = true,
                }
                if let Some((w, _, _, top, stereo, n)) = &mut file {
                    let q = |x: f32| (x.clamp(-1.0, 1.0) * 8_388_607.0) as i32;
                    let mut bad = None;
                    while from.slots() >= 2 && bad.is_none() {
                        let (Ok(a), Ok(b)) = (from.pop(), from.pop()) else { break };
                        bad = w.write_sample(q(a)).and_then(|()| if *stereo { w.write_sample(q(b)) } else { Ok(()) }).err();
                        *top = top.max(a.abs()).max(b.abs());
                        *n += 1;
                    }
                    if bad.is_none() { bad = w.flush().err(); } // what is recorded survives a crash
                    if let Some(e) = bad { let _ = dtx.send(Err(format!("The recording stopped: {e}"))); file = None; wake(); }
                }
                if std::mem::take(&mut ending) {
                    if let Some((w, path, sr, top, _, n)) = file.take() { let _ = dtx.send(w.finalize().map(|()| (path, n as f64 / f64::from(sr), top)).map_err(|e| e.to_string())); wake(); }
                    if matches!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)) { break; }
                }
            }
        });
        Recorder { tx, done }
    }
    pub fn start(&self, path: PathBuf, sr: u32, stereo: bool) { let _ = self.tx.send(RecMsg::Start { path, sr, stereo }); }
    pub fn stop(&self) { let _ = self.tx.send(RecMsg::Stop); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_interfaces_own_driver_comes_first() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(best_asio(&n(&["ASIO4ALL v2", "UMC ASIO Driver", "Realtek ASIO"])).unwrap(), "UMC ASIO Driver");
        assert_eq!(best_asio(&n(&["Realtek ASIO"])).unwrap(), "Realtek ASIO");
        assert!(best_asio(&[]).is_none());
    }
    #[test]
    fn the_speakers_are_there_with_an_asio_driver_too() {
        let s = |s: &str| s.to_string();
        let l = Lists { outs: vec![s("Speakers (fifine Microphone)")], mics: vec![], asio: vec![s("UMC ASIO Driver")] };
        assert_eq!(places(&l), [(false, s("")), (false, s("Speakers (fifine Microphone)")), (true, s("UMC ASIO Driver"))]);
    }
    #[test]
    fn a_missing_output_is_told() {
        let o = Opened { device: "Realtek".into(), silent: false, ..silent().1 };
        let w = |out: &str| Want { out: out.into(), ..Default::default() };
        assert_eq!(elsewhere(&w(""), &o, None), None);
        assert_eq!(elsewhere(&w("Realtek"), &o, None), None);
        assert_eq!(elsewhere(&w("fifine"), &o, None).unwrap(), "fifine is not connected. Playing through Realtek instead.");
        assert_eq!(elsewhere(&w("fifine"), &o, Some("fifine: busy.".into())).unwrap(), "fifine: busy. Playing through Realtek instead.");
    }
    /// A 44.1 kHz microphone whose clock runs 0.1% fast, into 48 kHz: the delay must stay short and the pitch right.
    #[test]
    fn a_microphone_with_another_clock_stays_in_step() {
        let (p, mut c) = rtrb::RingBuffer::new(24000);
        let mut f = Feed::new(p, 44100.0, 48000.0, false, Pick::First);
        let (mut n, mut owed, mut out, mut empty, mut most) = (0u64, 0.0, vec![], 0, 0);
        for block in 0..20_000 {
            owed += 480.0 * 44100.0 / 48000.0 * 1.001;
            let k = owed as usize; owed -= k as f64;
            f.begin(k);
            for _ in 0..k { let x = (n as f32 * 440.0 / 44100.0).fract(); let x = (x * std::f32::consts::TAU).sin(); f.push([x, x]); n = (n + 1) % 44100; }
            for _ in 0..480 { match c.pop() { Ok(x) => if block > 19_800 { out.push(x[0]) }, Err(_) => if block > 2000 { empty += 1 } } }
            if block > 2000 { most = most.max(c.slots()); }
        }
        assert!(empty == 0, "{empty} gaps");
        assert!(most < 4000, "{most} frames behind");
        let hz = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * 48000.0 / out.len() as f32;
        assert!((hz - 440.0).abs() < 3.0, "{hz}");
    }
    #[test]
    fn a_cable_is_told_from_a_microphone() {
        let outs = ["Speakers (UMC202HD 192k)", "CABLE In 16ch (VB-Audio Virtual Cable)", "CABLE Input (VB-Audio Virtual Cable)"].map(String::from);
        assert_eq!(best_cable(&outs), Some(&outs[2]));
        assert!(best_cable(&outs[..1]).is_none());
        assert_eq!(far_end(&outs[2]).unwrap(), "CABLE Output (VB-Audio Virtual Cable)");
        assert!(same_cable(&outs[2], "CABLE Output (VB-Audio Virtual Cable)"));
        assert!(!same_cable(&outs[0], "IN 1-2 (UMC202HD 192k)") && !same_cable(&outs[2], "CABLE-A Output (VB-Audio Cable A)"));
    }
    /// The interface plays blocks of one size at 44.1 kHz, the cable takes others at 48 kHz, and their clocks differ: once
    /// other programs hear the sound it must have no gaps, keep its pitch and stay close behind.
    #[test]
    fn what_other_programs_hear_has_no_gaps() {
        for (block, off) in [(64usize, 1.0), (512, 1.001), (2048, 0.999)] {
            let (to, from) = rtrb::RingBuffer::new(24000);
            let need = Arc::new(AtomicU32::new(960));
            let mut f = Feed { need: Some(need.clone()), ..Feed::new(to, 44100.0, 48000.0, false, Pick::Both) };
            let mut t = Tail { from, need, going: false, up: 0.0, last: [0.0; 2] };
            let (mut made, mut due, mut out, mut stops, mut began, mut most) = (0u64, 0.0f64, vec![], 0, None, 0);
            for k in 0..6000 { // a minute, 10 ms at a time
                due += 441.0 * off;
                while due >= block as f64 {
                    due -= block as f64;
                    f.begin(block);
                    for _ in 0..block { let x = ((made % 44100) as f32 * 440.0 / 44100.0 * std::f32::consts::TAU).sin(); f.push([x, -x]); made += 1; }
                }
                t.begin(480);
                for _ in 0..480 { let x = t.next(); if k > 5800 { out.push(x[0]); } }
                if t.going { began.get_or_insert(k); most = most.max(t.from.slots()); } else if began.is_some() { stops += 1; }
            }
            assert!(began.is_some_and(|k| k < 30), "block {block}: began {began:?}");
            assert!(stops == 0, "block {block}: {stops} gaps");
            assert!(most < 9600, "block {block}: {most} frames behind");
            let hz = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * 48000.0 / out.len() as f32;
            assert!((hz - 440.0).abs() < 3.0, "block {block}: {hz} Hz");
        }
    }
    #[test]
    fn a_recording_is_written() {
        let (mut p, c) = rtrb::RingBuffer::new(200_000);
        let r = Recorder::new(c, || ());
        let path = std::env::temp_dir().join(format!("musico-rec-{}.wav", std::process::id()));
        r.start(path.clone(), 48000, false);
        std::thread::sleep(Duration::from_millis(100));
        for i in 0..48000 { let x = (i as f32 * 0.05).sin() * 0.5; p.push(x).unwrap(); p.push(x).unwrap(); }
        r.stop();
        let (f, secs, top) = r.done.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert!((top - 0.5).abs() < 1e-3);
        assert!((secs - 1.0).abs() < 1e-6);
        let s = musico_core::sample::decode(&f).unwrap();
        assert!(s.l.len() == 48000 && s.r.is_none() && (s.l[31] - (31.0f32 * 0.05).sin() * 0.5).abs() < 1e-3);
        std::fs::remove_file(f).unwrap();
    }
    /// Plays a click through the real speakers while the real microphone records. On the build machine the speakers and
    /// the microphone are the two ends of a virtual cable, so the click must be in the file.
    fn sound_goes_round(asio: bool) {
        use musico_core::engine::Cmd;
        let a = Audio::start(|| ());
        a.list();
        let there = std::cell::RefCell::new(Lists::default());
        let open = |w: Want| {
            a.open(w);
            loop { match a.news.recv_timeout(Duration::from_secs(30)).expect("the sound card answers") { News::Lists(l) => { eprintln!("{l:?}"); *there.borrow_mut() = l; } News::Devices(o, m) => { let l = there.borrow(); assert_eq!((&o, &m), (&l.outs, &l.mics)); } News::Opened(o) => break o } }
        };
        // as a person does it: the speakers first, then the other driver by mistake, then the microphone
        for w in [Want { asio, ..Default::default() }, Want { asio: !asio, mic_on: true, ..Default::default() }, Want { asio, mic_on: true, buffer: 512, ..Default::default() }] {
            let o = open(w);
            eprintln!("{} · {} Hz · {} samples · microphone {:?} · {:?}", o.device, o.sr, o.buffer, o.mic, o.trouble);
            assert!(!o.silent && o.trouble.is_none());
            std::thread::sleep(Duration::from_millis(300));
        }
        // every place in the list can be chosen by its name, back and forth between the drivers, while Musi-Co looks for new ones
        let all: Vec<_> = places(&there.borrow()).into_iter().filter(|p| !p.1.is_empty()).collect();
        assert!(!all.is_empty());
        for (asio, out) in all.iter().chain(all.iter().rev()).cloned() {
            a.look();
            let o = open(Want { asio, out: out.clone(), ..Default::default() });
            eprintln!("chose {out} (ASIO: {asio}): {} · {:?}", o.device, o.trouble);
            assert!(o.device == out && !o.silent && o.trouble.is_none());
        }
        let mut o = open(Want { asio, mic_on: true, ..Default::default() });
        eprintln!("{} · {} Hz · {} samples · microphone {:?} · {:?}", o.device, o.sr, o.buffer, o.mic, o.trouble);
        assert!(!o.silent && o.mic.is_some() && o.trouble.is_none());
        let r = Recorder::new(o.remote.rec.take().unwrap(), || ());
        let path = std::env::temp_dir().join(format!("musico-round-{asio}.wav"));
        r.start(path.clone(), o.sr as u32, true);
        std::thread::sleep(Duration::from_millis(100));
        for c in [Cmd::Metronome(true), Cmd::Play(0.0), Cmd::Record(true)] { assert!(o.remote.send(c)); }
        std::thread::sleep(Duration::from_secs(4));
        o.remote.send(Cmd::Record(false));
        r.stop();
        let (f, secs, _) = r.done.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        let s = musico_core::sample::decode(&f).unwrap();
        let peak = |v: &[f32]| v.iter().fold(0f32, |m, x| m.max(x.abs()));
        let q = s.l.len() / 4;
        eprintln!("{secs:.2} s, peaks {:?}, heard back {:?}", s.l.chunks(q.max(1)).map(peak).collect::<Vec<_>>(), o.remote.shared.take_input());
        assert!((secs - 4.0).abs() < 0.5, "{secs} s recorded in 4");
        assert!(peak(&s.l) > 0.01, "silence");
    }
    #[test]
    #[ignore = "needs a sound card with its output wired to its input"]
    fn windows_sound_goes_round() { sound_goes_round(false); }
    /// A tone goes into the virtual cable, and is listened to at the other end, as Discord does. Then the whole program
    /// does it, with its own sound on ASIO.
    #[test]
    #[ignore = "needs a virtual cable"]
    fn other_programs_hear_it() {
        let (back, _lost) = mpsc::channel();
        let (s, mut f, n) = send_to(&Want { send_on: true, ..Default::default() }, None, 44100, &back).unwrap();
        let (to, mut heard) = rtrb::RingBuffer::new(48000 * 8);
        let h = cpal::default_host();
        let (m, mic) = open_mic(&Want::default(), &h, &h.default_output_device().unwrap(), 48000, BufferSize::Default, Some(to), &Default::default(), &back).unwrap();
        eprintln!("into {n}, out of {mic}");
        s.play().unwrap(); m.play().unwrap();
        let (t0, mut made, mut x) = (Instant::now(), 0u64, vec![]);
        // five seconds from when the other end begins to listen, which can take it a while
        while x.len() < 48000 * 5 && t0.elapsed() < Duration::from_secs(15) {
            while let Ok(v) = heard.pop() { x.push(v[0]); } // a full buffer would be taken for a computer that slept
            while (made as f64) < t0.elapsed().as_secs_f64() * 44100.0 { f.begin(441); for _ in 0..441 { let x = ((made % 44100) as f32 * 440.0 / 44100.0 * std::f32::consts::TAU).sin() * 0.5; f.push([x, x]); made += 1; } }
            std::thread::sleep(Duration::from_millis(3));
        }
        assert!(x.len() >= 48000 * 5, "only {} samples heard", x.len());
        let x = &x[x.len() / 2..];
        let hz = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * 48000.0 / x.len() as f32;
        let top = x.chunks(480).map(|c| c.iter().fold(0f32, |m, v| m.max(v.abs()))).collect::<Vec<_>>();
        eprintln!("{hz} Hz, {} of {} pieces silent", top.iter().filter(|t| **t < 0.1).count(), top.len());
        assert!((hz - 440.0).abs() < 8.0 && top.iter().all(|t| *t > 0.1), "{hz} Hz");
        drop((s, m));
        let a = Audio::start(|| ());
        a.open(Want { asio: true, send_on: true, ..Default::default() });
        let Ok(News::Opened(mut o)) = a.news.recv_timeout(Duration::from_secs(30)) else { panic!("no answer") };
        eprintln!("{} and {:?} · {:?} {:?}", o.device, o.send, o.trouble, o.send_trouble);
        assert!(!o.silent && o.trouble.is_none() && o.send.is_some() && o.send_trouble.is_none());
        o.remote.send(musico_core::engine::Cmd::Preview(Some(Arc::new(musico_core::sample::Sample { l: vec![0.5; 48000].into(), r: None, sr: 48000.0 }))));
        std::thread::sleep(Duration::from_millis(500));
        assert!(o.remote.shared.take_sent()[0] > 0.3);
        // through Windows alone the only output here is the cable itself: it says so, and goes on playing
        a.open(Want { send_on: true, ..Default::default() });
        let Ok(News::Opened(o)) = a.news.recv_timeout(Duration::from_secs(30)) else { panic!("no answer") };
        eprintln!("{} and {:?} · {:?} {:?}", o.device, o.send, o.trouble, o.send_trouble);
        assert!(!o.silent && (o.send.is_some() || o.send_trouble.is_some()));
    }
    #[test]
    #[ignore = "needs an ASIO driver with its output wired to its input"]
    fn asio_sound_goes_round() { sound_goes_round(true); }
}
