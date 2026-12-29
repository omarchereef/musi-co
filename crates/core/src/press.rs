//! Pressure: a stereo compressor for whole mixes, with eleven characters, attack and release that follow the music, and
//! a threshold and a gain that can set themselves.
use crate::defs::{num, text};
use crate::dsp::*;
use crate::fx::{Ctx, Proc, soft};
use crate::model::Params;

/// What makes one character different from another.
#[derive(Clone, Copy)]
struct Kind { knee: f32, /** 0 hears peaks, 1 hears loudness */ rms: f32, /** how much faster it lets go of short peaks */ quick: f32, /** the more it takes, the harder it presses */ curve: f32, at: f32, rl: f32, warm: f32, even: f32, up: bool }
const fn kind(knee: f32, rms: f32, quick: f32, curve: f32, at: f32, rl: f32, warm: f32, even: f32) -> Kind { Kind { knee, rms, quick, curve, at, rl, warm, even, up: false } }
pub const KINDS: [&str; 11] = ["neutral", "smooth", "glue", "punch", "opto", "tube", "fet", "tape", "dense", "wall", "upward"];
fn named(s: &str) -> Kind {
    match s {
        "smooth" => kind(18.0, 0.8, 0.0, 0.0, 1.5, 1.4, 0.0, 0.0),
        "glue" => kind(8.0, 0.5, 0.5, 0.0, 1.0, 1.0, 0.12, 0.05),
        "punch" => kind(3.0, 0.0, 0.7, 0.0, 1.8, 0.6, 0.05, 0.0),
        "opto" => kind(14.0, 0.9, 0.35, 0.02, 1.3, 2.2, 0.1, 0.12),
        "tube" => kind(16.0, 0.6, 0.2, 0.05, 1.2, 1.3, 0.3, 0.2),
        "fet" => kind(2.0, 0.0, 0.3, 0.0, 0.35, 0.5, 0.35, 0.03),
        "tape" => kind(20.0, 0.7, 0.3, 0.03, 1.0, 1.2, 0.5, 0.08),
        "dense" => kind(10.0, 0.3, 0.8, 0.04, 0.6, 0.45, 0.2, 0.0),
        "wall" => kind(0.0, 0.0, 0.6, 0.12, 0.15, 0.7, 0.0, 0.0),
        "upward" => Kind { up: true, ..kind(10.0, 0.7, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0) },
        _ => kind(6.0, 0.35, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0),
    }
}

const FLOOR: f32 = -90.0;
fn todb(x: f32) -> f32 { 20.0 * x.max(3e-5).log10() }

pub struct Pressure {
    k: Kind, th: f32, ratio: f32, at: f32, rl: f32, slow_rl: f32, link: f32, gain: f32, back: bool, side: bool, mode: u8, auto_th: bool, auto_gain: bool, delta: bool, over: bool, dc: bool, ms: u8,
    hp: Biquad, lp: Biquad, mean: [f32; 2], fast: [f32; 2], slow: [f32; 2], last: [f32; 2], mean_k: f32,
    /// How loud the music has been lately, before and after, in power.
    long: [f32; 2], long_k: f32, now_th: f32, make: f32, make_k: f32,
    prev: [f32; 2], down: [Biquad; 2], block: Biquad, sr: f32,
}
impl Pressure {
    pub fn new(sr: f32) -> Pressure {
        let z = Biquad::default();
        Pressure { k: named(""), th: 0.0, ratio: 1.0, at: 1.0, rl: 1.0, slow_rl: 1.0, link: 1.0, gain: 1.0, back: false, side: false, mode: 0, auto_th: false, auto_gain: false, delta: false, over: false, dc: false, ms: 0,
            hp: z, lp: z, mean: [0.0; 2], fast: [0.0; 2], slow: [0.0; 2], last: [0.0; 2], mean_k: approach(0.01, sr), long: [0.0; 2], long_k: approach(1.5, sr), now_th: 0.0, make: 0.0, make_k: approach(0.4, sr), prev: [0.0; 2], down: [z; 2], block: z, sr }
    }
    /// How many dB the gain goes down (or up, below zero) at a level.
    fn cut(&self, x: f32) -> f32 {
        let (s, w) = (1.0 - 1.0 / self.ratio, self.k.knee);
        let bend = |over: f32| if over <= -w / 2.0 { 0.0 } else if over < w / 2.0 { (over + w / 2.0).powi(2) / (2.0 * w) } else { over };
        // what is under the threshold comes up; near silence stays silent
        if self.k.up { return -(s * bend(self.now_th - x)).min(18.0) * ((x + 66.0) / 18.0).clamp(0.0, 1.0); }
        let over = bend(x - self.now_th);
        (s * over * (1.0 + self.k.curve * over)).min(over)
    }
    /// Colour that grows with how hard it works.
    fn warm(&self, x: f32, w: f32) -> f32 { let y = soft(x * 1.5) / 1.5; x + (y - x) * w + self.k.even * w * (x * x - y * y * 0.5).clamp(-0.25, 0.25) }
}
impl Proc for Pressure {
    fn set(&mut self, p: &Params, _: f32) {
        let (g, sr) = (|k| num(p, k), self.sr);
        let on = |k| num(p, k) > 0.5;
        self.k = named(text(p, "algo"));
        self.th = g("threshold"); self.ratio = g("ratio").max(1.0);
        self.at = approach((g("attack") / 1000.0 * self.k.at).max(0.00003), sr);
        let r = (g("release") / 1000.0 * self.k.rl).max(0.003);
        (self.rl, self.slow_rl) = (approach(r, sr), approach(r * 5.0, sr));
        self.mode = match text(p, "rel_mode") { "adaptive" => 1, "two" => 2, _ => 0 };
        self.link = g("link").clamp(0.0, 1.0); self.gain = g("gain");
        (self.back, self.side) = (text(p, "detector") == "feedback", text(p, "detector") == "side");
        (self.auto_th, self.auto_gain, self.delta, self.over, self.dc) = (on("auto_th"), on("auto_gain"), on("delta"), on("over"), on("dc"));
        self.ms = match text(p, "channels") { "mid" => 1, "sides" => 2, _ => 0 };
        self.hp.c = Coef::new(Shape::High, if g("hp") <= 20.5 { 3.0 } else { g("hp") }, -3.0103, 0.0, sr);
        self.lp.c = Coef::new(Shape::Low, if g("lp") >= 20000.0 { 40000.0 } else { g("lp") }, -3.0103, 0.0, sr);
        self.block.c = Coef::new(Shape::High, 8.0, -3.0103, 0.0, sr);
        for f in &mut self.down { f.c = Coef::new(Shape::Low, sr * 0.45, -1.0, 0.0, sr * 4.0); }
        if !self.auto_th { self.now_th = self.th; }
        if !self.auto_gain { self.make = 0.0; }
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], cx: &Ctx) {
        // the automatic threshold keeps its distance to how loud the music is: at -18 dB it sits right on it
        if self.auto_th { let t = (10.0 * self.long[0].max(1e-9).log10() + self.th + 18.0).clamp(-60.0, 0.0); self.now_th += (t - self.now_th) * approach(0.25, self.sr / l.len().max(1) as f32); }
        let gain = db(self.gain);
        for i in 0..l.len() {
            let mut x = [l[i], r[i]];
            if self.dc { x = [self.block.tick(0, x[0]), self.block.tick(1, x[1])]; }
            if self.ms > 0 { x = [(x[0] + x[1]) * 0.5, (x[0] - x[1]) * 0.5]; }
            let hear = match (cx.side.filter(|_| self.side), self.back) { (Some((a, b)), _) => [a[i], b[i]], (None, true) => self.last, _ => x };
            let mut want = [0f32; 2];
            for c in 0..2 {
                let v = self.lp.tick(c, self.hp.tick(c, hear[c]));
                self.mean[c] += (v * v - self.mean[c]) * self.mean_k;
                let peak = todb(v.abs());
                let lvl = peak + (10.0 * self.mean[c].max(1e-9).log10() + 3.0 - peak).max(0.0) * self.k.rms;
                want[c] = self.cut(lvl.max(FLOOR));
            }
            // linked, both sides move together, so the picture stays where it is
            let both = want[0].max(want[1]);
            let mut g = [0f32; 2];
            for c in 0..2 {
                let w = want[c] + (both - want[c]) * self.link;
                // a level that swings through zero must not let go between two peaks: rising is quick, falling is the release
                let k = if w > self.fast[c] { self.at } else {
                    let far = ((self.fast[c] - w) / 12.0).clamp(0.0, 1.0);
                    match self.mode { 1 => self.rl * (0.5 + 2.5 * far) * (1.0 + self.k.quick), _ => self.rl * (1.0 + self.k.quick * far) }
                };
                self.fast[c] += (w - self.fast[c]) * k.min(1.0);
                self.slow[c] += (self.fast[c] - self.slow[c]) * self.slow_rl;
                g[c] = if self.mode == 2 { self.fast[c].max(self.slow[c] * 0.6) } else { self.fast[c] };
            }
            // in mid or sides only, the other part goes past untouched
            let act = [self.ms != 2, self.ms != 1];
            let mut y = x;
            for c in 0..2 { if act[c] { y[c] = x[c] * db(-g[c]); } }
            self.last = y;
            if self.k.warm > 0.0 {
                let w = self.k.warm;
                for c in 0..2 { if !act[c] { continue; } let v = y[c]; y[c] = if self.over { let mut o = 0.0; for s in 1..=4 { let z = self.prev[c] + (v - self.prev[c]) * s as f32 / 4.0; let z = self.warm(z, w); let z = self.down[0].tick(c, z); o = self.down[1].tick(c, z); } o } else { self.warm(v, w) }; self.prev[c] = v; }
            }
            if self.ms > 0 { (x, y) = ([x[0] + x[1], x[0] - x[1]], [y[0] + y[1], y[0] - y[1]]); }
            self.long[0] += ((x[0] * x[0] + x[1] * x[1]) * 0.5 - self.long[0]) * self.long_k;
            self.long[1] += ((y[0] * y[0] + y[1] * y[1]) * 0.5 - self.long[1]) * self.long_k;
            if self.auto_gain && self.long[0] > 1e-7 { let t = (10.0 * (self.long[0] / self.long[1].max(1e-9)).log10()).clamp(-18.0, 24.0); self.make += (t - self.make) * self.make_k; }
            let k = gain * if self.auto_gain { db(self.make) } else { 1.0 };
            (l[i], r[i]) = if self.delta { (x[0] - y[0], x[1] - y[1]) } else { (y[0] * k, y[1] * k) };
        }
        for f in [&mut self.hp, &mut self.lp, &mut self.block].into_iter().chain(&mut self.down) { f.flush(); }
    }
    fn reduction(&self) -> f32 { let (a, b) = (self.fast[0], self.fast[1]); match self.ms { 1 => a, 2 => b, _ => if a.abs() > b.abs() { a } else { b } } }
    fn look(&self) -> [f32; 2] { [self.now_th, self.make + self.gain] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{effect, resolve};
    const SR: f32 = 48000.0;
    fn go(set: serde_json::Value, a: f32) -> Vec<f32> {
        let p = resolve(effect("pressure").unwrap(), None, set.as_object().unwrap());
        let mut f = Pressure::new(SR); f.set(&p, 120.0);
        let mut l: Vec<f32> = (0..144_000).map(|i| (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin() * a).collect();
        let mut r = l.clone();
        crate::fx::offline(&mut f, &mut l, &mut r, 120.0);
        l
    }
    fn lvl(x: &[f32]) -> f32 { let x = &x[96_000..]; 20.0 * ((x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() * 2f32.sqrt()).max(1e-6).log10() }
    #[test]
    fn it_takes_what_the_ratio_says() {
        // a sine at -6 dB, 12 dB over the threshold: at 4 to 1 it should come out near 3 dB over it
        let got = lvl(&go(serde_json::json!({"threshold": -18, "ratio": 4, "attack": 0.1, "release": 400}), 0.5));
        assert!((got + 15.0).abs() < 1.2, "{got}");
        assert!((lvl(&go(serde_json::json!({"threshold": -18}), 0.05)) + 26.0).abs() < 0.3, "below the threshold nothing changes");
    }
    #[test]
    fn upward_lifts_the_quiet_and_leaves_the_loud() {
        let quiet = lvl(&go(serde_json::json!({"algo": "upward", "threshold": -18, "ratio": 2}), 0.032));
        assert!(quiet > -25.0 && quiet < -17.0, "{quiet}");
        assert!((lvl(&go(serde_json::json!({"algo": "upward", "threshold": -18, "ratio": 2}), 0.7)) + 3.1).abs() < 0.4);
        assert!(lvl(&go(serde_json::json!({"algo": "upward", "threshold": -18, "ratio": 8}), 0.0001)) < -76.0, "noise stays down");
    }
    #[test]
    fn auto_gain_brings_the_loudness_back_and_auto_threshold_follows() {
        let got = lvl(&go(serde_json::json!({"threshold": -30, "ratio": 6, "auto_gain": 1}), 0.5));
        assert!((got + 6.0).abs() < 1.0, "{got}");
        // the same music, quieter: pressed as much
        let cut = |a: f32| 20.0 * a.log10() - lvl(&go(serde_json::json!({"threshold": -24, "ratio": 4, "auto_th": 1}), a));
        assert!((cut(0.5) - cut(0.1)).abs() < 1.0 && cut(0.1) > 2.0, "{} {}", cut(0.5), cut(0.1));
    }
    #[test]
    fn every_character_and_detector_holds() {
        for k in KINDS { for d in ["forward", "feedback", "side"] { for m in ["steady", "adaptive", "two"] {
            let y = go(serde_json::json!({"algo": k, "detector": d, "rel_mode": m, "threshold": -30, "ratio": 20, "attack": 0.05, "over": 1, "dc": 1}), 0.9);
            assert!(y.iter().all(|x| x.is_finite() && x.abs() < 2.0), "{k} {d} {m}");
        } } }
    }
}
