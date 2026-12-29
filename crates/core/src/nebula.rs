//! A map of the sounds: every preset and pack sound is listened to, and those that sound alike lie side by side.
use crate::defs::{defs, instrument};
use crate::model::*;
use crate::sample::{Bank, Sample};
use realfft::RealFftPlanner;
use std::sync::atomic::{AtomicUsize, Ordering};

const SR: f32 = 32000.0;
const BANDS: usize = 14;
const WIN: usize = 2048;

/// What a point plays: a preset of an instrument, or a sound of a pack.
#[derive(Clone, PartialEq, Debug)]
pub enum Voice { Preset(String, String), Sound(String) }
#[derive(Clone, Debug)]
pub struct Star { pub voice: Voice, pub name: String, /** instrument or pack */ pub home: String, /** "Bass", "Pad", "Drum"… */ pub kind: &'static str, pub color: String, /** 0 to 1 */ pub x: f32, pub y: f32 }

/// Everything that can be on the map.
pub fn all() -> Vec<Star> {
    let mut v = vec![];
    for (k, u) in &defs().instruments {
        if k == "sampler" || k == "real" { continue; }
        for p in u.presets.keys() { v.push(Star { voice: Voice::Preset(k.clone(), p.clone()), name: p.clone(), home: u.label.clone(), kind: "", color: u.color.clone(), x: 0.0, y: 0.0 }); }
    }
    for (p, files) in crate::packs::list() {
        let c = defs().pack_icons.iter().find(|(k, _)| p.to_lowercase().contains(k.as_str())).and_then(|(_, v)| v[1].as_str()).unwrap_or("#8C9BFF").to_string();
        for f in files { v.push(Star { name: f.rsplit('/').next().unwrap_or("").trim_end_matches(".wav").into(), home: p.clone(), voice: Voice::Sound(f), kind: "", color: c.clone(), x: 0.0, y: 0.0 }); }
    }
    v
}

/// How a point sounds: a preset holds one note for a second. Deep instruments get a low one.
pub fn listen(v: &Voice, bank: &Bank, sr: f32) -> Option<Sample> {
    match v {
        Voice::Sound(s) => { let (p, n) = s.strip_prefix("pack:")?.split_once('/')?; crate::packs::make(p, n.trim_end_matches(".wav")) }
        Voice::Preset(k, p) => {
            instrument(k)?;
            let mut d = Song::new("", 120.0);
            let id = d.add_channel("", NewChannel::Synth(k, p));
            if let Some(c) = d.channel_mut(&id) { c.insert = Some(0); }
            d.cur_mut().data.entry(id).or_default().notes.push(Note { s: 0.0, d: 2.0, p: if k == "bass808" { 36 } else { 60 }, v: 100.0, ..Default::default() });
            d.cur_mut().bars = Some(0.5);
            let (l, r) = crate::engine::render(&d, bank, None, sr, 0.6, |_| true)?;
            Some(Sample { l, r: Some(r), sr })
        }
    }
}

struct Heard { f: Vec<f32>, bright: f32, long: f32, rise: f32, low: f32, noise: f32 }
/// What makes a sound what it is: how loud each band is, and how it comes and goes.
fn hear(s: &Sample) -> Heard {
    let x: Vec<f32> = match &s.r { Some(r) => s.l.iter().zip(r).map(|(a, b)| (a + b) * 0.5).collect(), None => s.l.clone() };
    let hop = (s.sr * 0.01) as usize;
    let env: Vec<f32> = x.chunks(hop).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let top = env.iter().fold(1e-9f32, |a, b| a.max(*b));
    let start = env.iter().position(|e| *e > top * 0.05).unwrap_or(0);
    let peak = env.iter().position(|e| *e > top * 0.9).unwrap_or(0);
    let rise = (peak.saturating_sub(start) as f32 * 0.01).min(1.0);
    let long = (env.iter().filter(|e| **e > top * 0.2).count() as f32 * 0.01).min(1.6);
    let late = env.get(peak + 40).copied().unwrap_or(0.0) / top;
    let mut plan = RealFftPlanner::<f32>::new();
    let fft = plan.plan_fft_forward(WIN);
    let (mut a, mut b) = (fft.make_input_vec(), fft.make_output_vec());
    let mut pow = vec![0f32; WIN / 2 + 1];
    let from = start * hop;
    for k in 0..12 {
        let at = from + k * WIN;
        if at >= x.len() { break; }
        for (i, v) in a.iter_mut().enumerate() { *v = x.get(at + i).copied().unwrap_or(0.0) * (0.5 - 0.5 * (i as f32 / WIN as f32 * std::f32::consts::TAU).cos()); }
        if fft.process(&mut a, &mut b).is_ok() { for (p, c) in pow.iter_mut().zip(&b) { *p += c.norm_sqr(); } }
    }
    let hz = s.sr / WIN as f32;
    let sum = pow.iter().skip(1).sum::<f32>().max(1e-12);
    let mut bands = [0f32; BANDS];
    let (mut centre, mut low) = (0f32, 0f32);
    for (i, p) in pow.iter().enumerate().skip(1) {
        let f = i as f32 * hz;
        let k = ((f / 40.0).max(1.0).log2() / 8.6 * BANDS as f32) as usize;
        bands[k.min(BANDS - 1)] += p / sum;
        centre += f.log2() * p / sum;
        if f < 160.0 { low += p / sum; }
    }
    // noise spreads over all frequencies, a tone does not
    let some: Vec<f32> = pow[4..WIN / 3].iter().map(|p| p + sum * 1e-9).collect();
    let noise = ((some.iter().map(|p| p.ln()).sum::<f32>() / some.len() as f32).exp() / (some.iter().sum::<f32>() / some.len() as f32)).powf(0.4);
    let mut f: Vec<f32> = bands.iter().map(|b| ((b + 1e-4).log10() + 4.0) / 4.0 * 0.8).collect();
    let bright = ((centre - 6.0) / 7.0).clamp(0.0, 1.0);
    f.extend([bright * 2.0, long * 1.3, late * 1.2, rise.sqrt() * 1.4, noise * 1.6]);
    Heard { f, bright, long, rise, low, noise }
}
fn kind(v: &Voice, n: &str, h: &Heard) -> &'static str {
    let l = n.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| l.contains(w));
    if has(&["loop", "riser", "impact", "tape", "vinyl", "swell"]) { return "Loops & FX"; }
    match v {
        Voice::Preset(k, _) if k == "membrane" => "Drums",
        Voice::Preset(k, _) if k == "mallets" => "Keys & bells",
        Voice::Preset(k, _) if k == "bass808" => "Bass",
        _ if has(&["bass", "808", "sub", "tuba"]) || l.starts_with("bass") => "Bass",
        _ if has(&["pad", "string", "choir", "ensemble"]) => "Pads & strings",
        _ if has(&["bell", "piano", "rhodes", "organ", "marimba", "kalimba", "celesta", "vibes", "keys", "gospel", "church"]) => "Keys & bells",
        _ if has(&["lead", "saw", "chip", "brass", "horn", "trumpet", "sax", "flute", "violin", "mezwed", "zokra", "gasba", "clarinet", "oboe", "ney"]) => "Leads & winds",
        _ if has(&["guitar", "pluck", "oud", "harp", "koto", "chord", "chug"]) => "Plucked",
        Voice::Sound(_) => "Drums",
        _ if h.low > 0.6 => "Bass",
        _ if h.noise > 0.5 => "Loops & FX",
        _ if h.rise > 0.12 && h.long > 0.8 => "Pads & strings",
        _ if h.long < 0.7 => "Plucked",
        _ => "Leads & winds",
    }
}
pub const KINDS: [&str; 7] = ["Bass", "Leads & winds", "Pads & strings", "Keys & bells", "Plucked", "Drums", "Loops & FX"];

/// Listens to them all, on a few threads, and lays them out. `done` counts the sounds heard; `stop` ends it early.
pub fn map(mut v: Vec<Star>, done: &AtomicUsize, stop: &(dyn Fn() -> bool + Sync)) -> Vec<Star> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 6));
    let mut heard: Vec<(usize, Heard)> = std::thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(|| {
            let bank = Bank::new();
            let mut out = vec![];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(x) = v.get(i).filter(|_| !stop()) else { return out };
                if let Some(s) = listen(&x.voice, &bank, SR) { out.push((i, hear(&s))); }
                done.fetch_add(1, Ordering::Relaxed);
            }
        })).collect();
        all.into_iter().filter_map(|t| t.join().ok()).flatten().collect()
    });
    heard.sort_by_key(|h| h.0);
    let at = lay(&heard.iter().map(|h| h.1.f.as_slice()).collect::<Vec<_>>(), &heard.iter().map(|h| [h.1.bright, h.1.long * 0.5 + h.1.rise]).collect::<Vec<_>>());
    heard.iter().zip(at).map(|((i, h), [x, y])| { let s = &mut v[*i]; s.kind = kind(&s.voice, &s.name, h); (s.x, s.y) = (x, y); s.clone() }).collect()
}

/// t-SNE: points that are alike stay together, on a plane. It starts from `first`, so bright sounds end up on the right and
/// long ones at the top, the same every time.
fn lay(f: &[&[f32]], first: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let n = f.len();
    if n < 3 { return first.to_vec(); }
    let far: Vec<f32> = (0..n * n).map(|k| f[k / n].iter().zip(f[k % n]).map(|(a, b)| (a - b) * (a - b)).sum()).collect();
    // how near counts as near, for every point: so that about 14 others do
    let want = 14f32.min(n as f32 / 3.0).ln();
    let mut p = vec![0f32; n * n];
    for i in 0..n {
        let (mut b, mut lo, mut hi) = (1f32, 0f32, f32::MAX);
        for _ in 0..40 {
            let (mut s, mut e) = (1e-12f32, 0f32);
            for j in 0..n { if j != i { let w = (-far[i * n + j] * b).exp(); p[i * n + j] = w; s += w; e += w * far[i * n + j]; } }
            let h = s.ln() + b * e / s;
            for j in 0..n { p[i * n + j] /= s; }
            if (h - want).abs() < 1e-3 { break; }
            if h > want { lo = b; b = if hi == f32::MAX { b * 2.0 } else { (b + hi) / 2.0 }; } else { hi = b; b = (b + lo) / 2.0; }
        }
        p[i * n + i] = 0.0;
    }
    let q: Vec<f32> = (0..n * n).map(|k| ((p[k] + p[(k % n) * n + k / n]) / (2.0 * n as f32)).max(1e-12)).collect();
    let mut y: Vec<[f32; 2]> = first.iter().enumerate().map(|(i, a)| [(a[0] - 0.5) * 4.0 + (i as f32 * 0.618).fract() * 0.05, (a[1] - 0.5) * 4.0 + (i as f32 * 0.414).fract() * 0.05]).collect();
    let mut go = vec![[0f32; 2]; n];
    let mut w = vec![0f32; n * n];
    for step in 0..420 {
        let more = if step < 90 { 5.0 } else { 1.0 };
        let mut sum = 1e-12f32;
        for i in 0..n { for j in i + 1..n { let d = 1.0 / (1.0 + (y[i][0] - y[j][0]).powi(2) + (y[i][1] - y[j][1]).powi(2)); w[i * n + j] = d; w[j * n + i] = d; sum += 2.0 * d; } }
        for i in 0..n {
            let mut g = [0f32; 2];
            for j in 0..n { if j != i { let d = w[i * n + j]; let k = (more * q[i * n + j] - d / sum) * d; g[0] += k * (y[i][0] - y[j][0]); g[1] += k * (y[i][1] - y[j][1]); } }
            for c in 0..2 { go[i][c] = go[i][c] * if step < 90 { 0.5 } else { 0.8 } - (g[c] * 4.0 * n as f32 / 12.0).clamp(-2.0, 2.0); }
        }
        for i in 0..n { y[i][0] += go[i][0]; y[i][1] += go[i][1]; }
    }
    // into the square, and turned the way it began
    for c in 0..2 {
        let (lo, hi) = y.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v[c]), a.1.max(v[c])));
        for v in &mut y { v[c] = (v[c] - lo) / (hi - lo).max(1e-6); }
        let turn: f32 = y.iter().zip(first).map(|(a, b)| (a[c] - 0.5) * (b[c] - 0.5)).sum();
        if turn < 0.0 { for v in &mut y { v[c] = 1.0 - v[c]; } }
    }
    // nothing right on top of anything else
    for _ in 0..30 { for i in 0..n { for j in 0..n { if i == j { continue; } let d = [y[i][0] - y[j][0], y[i][1] - y[j][1]]; let l = d[0].hypot(d[1]).max(1e-5); if l < 0.018 { let k = (0.018 - l) * 0.25 / l; for c in 0..2 { y[i][c] = (y[i][c] + d[c] * k).clamp(0.0, 1.0); } } } } }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alike_lies_together() {
        let v: Vec<Star> = all();
        assert!(v.len() > 180, "{}", v.len());
        let n = v.len();
        let done = AtomicUsize::new(0);
        let t = std::time::Instant::now();
        let m = map(v, &done, &|| false);
        eprintln!("{n} sounds in {:?}", t.elapsed());
        assert_eq!((m.len(), done.load(Ordering::Relaxed)), (n, n));
        assert!(m.iter().all(|s| (0.0..=1.0).contains(&s.x) && (0.0..=1.0).contains(&s.y) && KINDS.contains(&s.kind)));
        let at = |n: &str| { let s = m.iter().find(|s| s.name == n && matches!(s.voice, Voice::Preset(..))).unwrap(); (s.x, s.y) };
        let far = |a: &str, b: &str| { let (a, b) = (at(a), at(b)); (a.0 - b.0).hypot(a.1 - b.1) };
        assert!(far("Wide Pad", "Dark Pad") < far("Wide Pad", "Darbuka Tak"));
        assert!(far("Violin", "Viola") < far("Violin", "Timpani"));
        assert!(far("Trap 808", "Long 808") < far("Trap 808", "Piccolo"));
    }
}
