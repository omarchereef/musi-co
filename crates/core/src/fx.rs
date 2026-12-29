//! The mixer's effects. Each one is made on the window's side and then only run by the audio thread.
use crate::defs::{num, text};
use crate::dsp::*;
use crate::model::Params;
use crate::voice::BLOCK;
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f32::consts::TAU;
use std::sync::Arc;

/// What an effect may need besides its input.
pub struct Ctx<'a> { pub when: crate::plug::When, pub bpm: f32, pub side: Option<(&'a [f32], &'a [f32])>,
    /// The keys held on the channel it follows, one bit each.
    pub keys: Option<u128> }

pub trait Proc: Send {
    /// New knob positions. Must not allocate.
    fn set(&mut self, p: &Params, bpm: f32);
    fn run(&mut self, l: &mut [f32], r: &mut [f32], cx: &Ctx);
    /// Its button was pressed (the looper's effects).
    fn start(&mut self) {}
    /// Decibels taken away right now, for the meters.
    fn reduction(&self) -> f32 { 0.0 }
    /// What its window draws besides the levels: a pitch heard and the one it became, or a threshold.
    fn look(&self) -> [f32; 2] { [0.0; 2] }
}

/// Changing any of these needs a freshly made effect.
pub fn rebuild_key(kind: &str, p: &Params) -> String {
    if kind == "reverb" { format!("reverb {:.3} {:.3}", num(p, "decay"), num(p, "size")) } else { kind.to_string() }
}

pub fn make(kind: &str, p: &Params, sr: f32, bpm: f32) -> Option<Box<dyn Proc>> {
    let mut f: Box<dyn Proc> = match kind {
        "eq" => Box::new(Eq { f: [Biquad::default(); 5], sr }),
        "comp" => Box::new(Comp::new(sr, false)),
        "limiter" => Box::new(Comp::new(sr, true)),
        "reverb" => Box::new(Reverb::new(num(p, "decay"), num(p, "size"), sr)),
        "delay" => Box::new(Delay::new(sr)),
        "chorus" => Box::new(Chorus { b: [vec![0.0; (sr * 0.05) as usize], vec![0.0; (sr * 0.05) as usize]], w: 0, ph: [0.0; 2], p: [0.0; 3], sr }),
        "dist" => Box::new(Drive { tone: Biquad::default(), k: 1.0, dry: 0.0, wet: 1.0, last: [0.0; 2], down: [Biquad::default(); 2], sr }),
        "filter" => Box::new(Filter { f: Biquad::default(), sr }),
        "ducker" => Box::new(Ducker { env: 0.0, peak: 0.25, amt: 0.0, a: 0.0, r: 0.0, now: 0.0, sr }),
        "widener" => Box::new(Widener { w: 1.0 }),
        "autotune" => Box::new(Tune::new(sr, true)),
        "pitch" => Box::new(Tune::new(sr, false)),
        "deesser" => Box::new(DeEsser { f: Biquad::default(), env: 0.0, th: 1.0, cut: 0.0, now: 0.0, sr }),
        "gate" => Box::new(Gate { env: 0.0, g: 0.0, held: 0.0, p: [0.0; 5], sr }),
        "multiband" => Box::new(Multiband::new(sr)),
        "phaser" => Box::new(Phaser { f: [Biquad::default(); 6], fb: [0.0; 2], ph: 0.0, p: [0.0; 5], sr }),
        "flanger" => Box::new(Flanger { b: [vec![0.0; (sr * 0.06) as usize], vec![0.0; (sr * 0.06) as usize]], w: 0, ph: 0.0, p: [0.0; 5], sr }),
        "tremolo" => Box::new(Tremolo { ph: 0.0, inc: 0.0, depth: 0.0, pan: 0.0, shape: 0, sr }),
        "pressure" => Box::new(crate::press::Pressure::new(sr)),
        "sweet" => Box::new(Sweet::new(sr)),
        "rider" => Box::new(crate::rider::Rider::new(sr)),
        "lofi" => Box::new(Lofi { ph: 0.0, hold: [0.0; 2], q: 1.0, step: 1.0, mix: 1.0, sr }),
        _ => return None,
    };
    f.set(p, bpm);
    Some(f)
}

/* ---- tone */
struct Eq { f: [Biquad; 5], sr: f32 }
pub fn eq_coefs(p: &Params, sr: f32) -> [Coef; 5] {
    let g = |k| num(p, k);
    [
        Coef::new(Shape::High, if g("hp") <= 21.0 { 5.0 } else { g("hp") }, 0.707, 0.0, sr),
        Coef::new(Shape::LowShelf, g("low_freq"), 1.0, g("low_gain"), sr),
        Coef::new(Shape::Peak, g("mid_freq"), g("mid_q"), g("mid_gain"), sr),
        Coef::new(Shape::HighShelf, g("high_freq"), 1.0, g("high_gain"), sr),
        Coef::new(Shape::Low, if g("lp") >= 19999.0 { 30000.0 } else { g("lp") }, 0.707, 0.0, sr),
    ]
}
pub fn filter_coef(p: &Params, sr: f32) -> Coef { Coef::new(Shape::named(text(p, "type")), num(p, "freq"), num(p, "q"), 0.0, sr) }
impl Proc for Eq {
    fn set(&mut self, p: &Params, _: f32) { for (f, c) in self.f.iter_mut().zip(eq_coefs(p, self.sr)) { f.c = c; } }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        for f in &mut self.f { for i in 0..l.len() { l[i] = f.tick(0, l[i]); r[i] = f.tick(1, r[i]); } f.flush(); }
    }
}
struct Filter { f: Biquad, sr: f32 }
impl Proc for Filter {
    fn set(&mut self, p: &Params, _: f32) { self.f.c = filter_coef(p, self.sr); }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) { for i in 0..l.len() { l[i] = self.f.tick(0, l[i]); r[i] = self.f.tick(1, r[i]); } self.f.flush(); }
}

/* ---- dynamics: a compressor with 6 ms of look-ahead and automatic makeup, like the browser's */
#[derive(Clone)]
struct Squeeze { th: f32, ratio: f32, knee: f32, at: f32, rl: f32, gr: f32, makeup: f32, b: [Vec<f32>; 2], w: usize, look: usize }
impl Squeeze {
    fn new(sr: f32) -> Squeeze { let look = (sr * 0.006) as usize; Squeeze { th: 0.0, ratio: 1.0, knee: 0.0, at: 0.1, rl: 0.01, gr: 0.0, makeup: 1.0, b: [vec![0.0; look + 1], vec![0.0; look + 1]], w: 0, look } }
    fn set(&mut self, th: f32, ratio: f32, knee: f32, at: f32, rl: f32, sr: f32) {
        (self.th, self.ratio, self.knee) = (th, ratio.max(1.0), knee.max(0.0));
        (self.at, self.rl) = (approach(at, sr), approach(rl.max(0.005), sr));
        self.makeup = db(self.cut(0.0) * 0.6);
    }
    /// How many dB to take from a level.
    fn cut(&self, x: f32) -> f32 {
        let s = 1.0 - 1.0 / self.ratio;
        let over = x - self.th;
        if over <= 0.0 { 0.0 } else if over < self.knee { s * over * over / (2.0 * self.knee) } else { s * (over - self.knee / 2.0) }
    }
    #[inline]
    fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let lvl = 20.0 * l.abs().max(r.abs()).max(1e-6).log10();
        let want = self.cut(lvl);
        self.gr += (want - self.gr) * if want > self.gr { self.at } else { self.rl };
        let g = db(-self.gr) * self.makeup;
        let n = self.look + 1;
        self.b[0][self.w] = l; self.b[1][self.w] = r;
        self.w = (self.w + 1) % n;
        (self.b[0][self.w] * g, self.b[1][self.w] * g)
    }
}
/// Sees peaks come while they wait in the limiter, and has the gain down by the time they leave: a peak never gets over `top`.
/// The lowest gain that the waiting samples need, then its mean over the same stretch, so it moves without a click.
struct Wall { look: usize, low: Vec<(u32, f32)>, from: usize, n: usize, mean: Vec<f32>, sum: f64, at: usize, t: u32, g: f32 }
impl Wall {
    fn new(look: usize) -> Wall { Wall { look, low: vec![(0, 0.0); look + 2], from: 0, n: 0, mean: vec![1.0; look], sum: look as f64, at: 0, t: 0, g: 1.0 } }
    /// `need`: the gain that brings the sample now coming in under the top. Returns the gain for the one that leaves.
    fn tick(&mut self, need: f32, back: f32) -> f32 {
        let cap = self.low.len();
        while self.n > 0 && self.low[(self.from + self.n - 1) % cap].1 >= need { self.n -= 1; }
        self.low[(self.from + self.n) % cap] = (self.t, need);
        self.n += 1;
        while self.t.wrapping_sub(self.low[self.from].0) as usize > self.look { self.from = (self.from + 1) % cap; self.n -= 1; }
        self.t = self.t.wrapping_add(1);
        let low = self.low[self.from].1;
        self.g = if low < self.g { low } else { self.g + (low - self.g) * back };
        self.sum += f64::from(self.g) - f64::from(self.mean[self.at]);
        self.mean[self.at] = self.g;
        self.at = (self.at + 1) % self.mean.len();
        (self.sum / self.mean.len() as f64) as f32
    }
}
struct Comp { s: Squeeze, wall: Option<Wall>, top: f32, limit: bool, pre: f32, post: f32, sr: f32 }
impl Comp { fn new(sr: f32, limit: bool) -> Comp { let s = Squeeze::new(sr); Comp { wall: limit.then(|| Wall::new(s.look)), s, top: 1.0, limit, pre: 1.0, post: 1.0, sr } } }
impl Proc for Comp {
    fn set(&mut self, p: &Params, _: f32) {
        let g = |k| num(p, k);
        if self.limit { self.pre = db(g("gain")); self.s.set(g("threshold"), 20.0, 0.0, 0.001, g("release"), self.sr); self.top = db(g("threshold").max(-1.0)); }
        else { self.post = db(g("makeup")); self.s.set(g("threshold"), g("ratio"), g("knee"), g("attack"), g("release"), self.sr); }
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        for i in 0..l.len() {
            let (x, y) = (l[i] * self.pre, r[i] * self.pre);
            let (a, b) = self.s.tick(x, y);
            // what the squeeze lets through too loud is brought under the top; everything else passes as it is
            let g = self.wall.as_mut().map_or(self.post, |w| {
                let full = self.s.makeup;
                let g = w.tick((self.top / (x.abs().max(y.abs()) * full).max(1e-9)).min(1.0), self.s.rl);
                (g / db(-self.s.gr)).min(1.0)
            });
            l[i] = a * g; r[i] = b * g;
        }
    }
    fn reduction(&self) -> f32 { self.s.gr }
}

struct Multiband { lo: [Biquad; 2], hi_a: [Biquad; 2], mid: [Biquad; 2], hi: [Biquad; 2], ap: Biquad, s: [Squeeze; 3], g: [f32; 3], sr: f32 }
impl Multiband { fn new(sr: f32) -> Self { let z = [Biquad::default(); 2]; Multiband { lo: z, hi_a: z, mid: z, hi: z, ap: Biquad::default(), s: [Squeeze::new(sr), Squeeze::new(sr), Squeeze::new(sr)], g: [1.0; 3], sr } } }
impl Multiband {
    fn knobs(&mut self, a: f32, b: f32, ratio: f32, th: [f32; 3], gain: [f32; 3]) {
        let (sr, q) = (self.sr, -3.0103);
        for f in &mut self.lo { f.c = Coef::new(Shape::Low, a, q, 0.0, sr); }
        for f in &mut self.hi_a { f.c = Coef::new(Shape::High, a, q, 0.0, sr); }
        for f in &mut self.mid { f.c = Coef::new(Shape::Low, b, q, 0.0, sr); }
        for f in &mut self.hi { f.c = Coef::new(Shape::High, b, q, 0.0, sr); }
        self.ap.c = Coef::new(Shape::All, b, std::f32::consts::FRAC_1_SQRT_2, 0.0, sr);
        let ratio = ratio.max(1.0);
        for i in 0..3 {
            self.s[i].set(th[i], ratio, 6.0, if i > 0 { 0.005 } else { 0.02 }, if i > 0 { 0.12 } else { 0.2 }, sr);
            self.s[i].makeup = 1.0;
            self.g[i] = db(gain[i]);
        }
    }
}
impl Proc for Multiband {
    fn set(&mut self, p: &Params, _: f32) { let g = |k| num(p, k); self.knobs(g("low_x"), g("high_x"), g("ratio"), [g("low_th"), g("mid_th"), g("high_th")], [g("low_gain"), g("mid_gain"), g("high_gain")]); }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        for i in 0..l.len() {
            let mut x = [[0f32; 2]; 3];
            for (c, v) in [l[i], r[i]].into_iter().enumerate() {
                let lo = self.lo[0].tick(c, v); let lo = self.lo[1].tick(c, lo); x[0][c] = self.ap.tick(c, lo);
                let up = self.hi_a[0].tick(c, v); let up = self.hi_a[1].tick(c, up);
                let m = self.mid[0].tick(c, up); x[1][c] = self.mid[1].tick(c, m);
                let h = self.hi[0].tick(c, up); x[2][c] = self.hi[1].tick(c, h);
            }
            (l[i], r[i]) = (0.0, 0.0);
            for b in 0..3 { let (a, c) = self.s[b].tick(x[b][0], x[b][1]); l[i] += a * self.g[b]; r[i] += c * self.g[b]; }
        }
        for f in self.lo.iter_mut().chain(&mut self.hi_a).chain(&mut self.mid).chain(&mut self.hi) { f.flush(); }
    }
    fn reduction(&self) -> f32 { self.s.iter().fold(0.0, |a, s| a.max(s.gr)) }
}

/// One knob for louder and brighter: three bands pressed together, then warmed. Four characters.
struct Sweet { mb: Multiband, amt: f32, warm: f32, air: Biquad, low: Biquad, last: [f32; 2], down: [Biquad; 2], sr: f32 }
impl Sweet { fn new(sr: f32) -> Sweet { Sweet { mb: Multiband::new(sr), amt: 0.0, warm: 0.0, air: Biquad::default(), low: Biquad::default(), last: [0.0; 2], down: [Biquad::default(); 2], sr } } }
impl Proc for Sweet {
    fn set(&mut self, p: &Params, _: f32) {
        let a = num(p, "amount").clamp(0.0, 1.0);
        self.amt = a;
        // threshold and makeup of each band, warmth, low and high lift, at full
        let (th, up, warm, low, air) = match text(p, "mode") { "b" => ([-22.0, -26.0, -30.0], [5.0, 4.0, 6.5], 0.25, 0.0, 3.5), "c" => ([-28.0, -24.0, -24.0], [8.0, 4.5, 4.0], 0.5, 3.0, 0.5), "d" => ([-32.0, -32.0, -32.0], [9.0, 9.0, 9.0], 0.8, 1.5, 2.0), _ => ([-20.0, -20.0, -20.0], [4.5, 4.0, 4.5], 0.15, 1.0, 1.0) };
        self.mb.knobs(160.0, 3200.0, 1.0 + 3.0 * a, th, up.map(|x: f32| x * a));
        self.warm = warm * a;
        self.low.c = Coef::new(Shape::LowShelf, 90.0, 1.0, low * a, self.sr);
        self.air.c = Coef::new(Shape::HighShelf, 9000.0, 1.0, air * a, self.sr);
        for f in &mut self.down { f.c = Coef::new(Shape::Low, self.sr * 0.45, -1.0, 0.0, self.sr * 4.0); }
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], cx: &Ctx) {
        self.mb.run(l, r, cx);
        for i in 0..l.len() { for (c, x) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
            let v = self.air.tick(c, self.low.tick(c, *x));
            let mut y = 0.0;
            for s in 1..=4 { let z = self.last[c] + (v - self.last[c]) * s as f32 / 4.0; let z = self.down[0].tick(c, z + (soft(z * 1.6) / 1.35 - z) * self.warm); y = self.down[1].tick(c, z); }
            self.last[c] = v;
            // nothing leaves it above the top
            *x = if y.abs() > 0.8 { y.signum() * (0.8 + 0.19 * ((y.abs() - 0.8) / 0.19).tanh()) } else { y };
        } }
        self.air.flush(); self.low.flush(); for f in &mut self.down { f.flush(); }
    }
    fn reduction(&self) -> f32 { self.mb.reduction() * self.amt }
}
/// A rounded top, as tubes and tape have.
pub(crate) fn soft(x: f32) -> f32 { x.tanh() }

struct Ducker { env: f32, peak: f32, amt: f32, a: f32, r: f32, now: f32, sr: f32 }
impl Proc for Ducker {
    fn set(&mut self, p: &Params, _: f32) { self.amt = num(p, "amount"); self.a = approach(num(p, "attack").max(0.0005), self.sr); self.r = approach(num(p, "release").max(0.005), self.sr); }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], cx: &Ctx) {
        for i in 0..l.len() {
            let s = cx.side.map_or(0.0, |(a, b)| a[i].abs().max(b[i].abs()));
            self.env += (s - self.env) * if s > self.env { self.a } else { self.r };
            self.peak = (self.peak * 0.99999).max(self.env);
            self.now = self.amt * (self.env / self.peak.max(0.05)).min(1.0);
            let g = db(-self.now);
            l[i] *= g; r[i] *= g;
        }
    }
    fn reduction(&self) -> f32 { self.now }
}
struct Gate { env: f32, g: f32, held: f32, p: [f32; 5], sr: f32 }
impl Proc for Gate {
    fn set(&mut self, p: &Params, _: f32) {
        self.p = [db(num(p, "threshold")), db(-num(p, "range")), approach(num(p, "attack").max(0.0002), self.sr), num(p, "hold") * self.sr, approach(num(p, "release").max(0.005), self.sr)];
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let [th, floor, a, hold, rel] = self.p;
        let det = approach(0.002, self.sr);
        for i in 0..l.len() {
            let s = l[i].abs().max(r[i].abs());
            self.env += (s - self.env) * if s > self.env { det } else { det * 0.1 };
            let mut open = self.env > th;
            if open { self.held = hold; } else if self.held > 0.0 { self.held -= 1.0; open = true; }
            let t = if open { 1.0 } else { floor };
            self.g += (t - self.g) * if t > self.g { a } else { rel };
            l[i] *= self.g; r[i] *= self.g;
        }
    }
    fn reduction(&self) -> f32 { -20.0 * self.g.max(1e-4).log10() }
}
struct DeEsser { f: Biquad, env: f32, th: f32, cut: f32, now: f32, sr: f32 }
impl Proc for DeEsser {
    fn set(&mut self, p: &Params, _: f32) { self.f.c = Coef::new(Shape::High, num(p, "freq").min(self.sr * 0.45), -3.0103, 0.0, self.sr); self.th = db(num(p, "threshold")); self.cut = num(p, "amount"); }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let (at, rl) = (approach(0.001, self.sr), approach(0.06, self.sr));
        for i in 0..l.len() {
            let (a, b) = (self.f.tick(0, l[i]), self.f.tick(1, r[i]));
            let s = a.abs().max(b.abs());
            self.env += (s - self.env) * if s > self.env { at } else { rl };
            self.now = if self.env > self.th { (20.0 * (self.env / self.th).log10() * 0.8).min(self.cut) } else { 0.0 };
            let g = 1.0 - db(-self.now);
            l[i] -= a * g; r[i] -= b * g;
        }
        self.f.flush();
    }
    fn reduction(&self) -> f32 { self.now }
}

/* ---- space: the reverb is a convolution with fading noise, done in pieces so its cost stays flat */
const PART: usize = 512;
pub struct Reverb {
    fwd: Arc<dyn RealToComplex<f32>>, inv: Arc<dyn ComplexToReal<f32>>,
    ir: [Vec<Vec<Complex32>>; 2], hist: [Vec<Vec<Complex32>>; 2], at: usize,
    inb: [Vec<f32>; 2], out: [Vec<f32>; 2], n: usize, time: Vec<f32>, spec: Vec<Complex32>, acc: Vec<Complex32>, sc_f: Vec<Complex32>, sc_i: Vec<Complex32>,
    /// The older pieces of the next block are summed little by little while this one plays, so no moment pays for all.
    ahead: [Vec<Complex32>; 2], done: usize,
    pre: [Vec<f32>; 2], pw: usize, pre_n: usize, damp: Biquad, dry: f32, wet: f32, sr: f32,
}
impl Reverb {
    fn new(decay: f32, size: f32, sr: f32) -> Reverb {
        let decay = decay.clamp(0.2, 12.0);
        let len = (sr * decay) as usize;
        let mut pl = RealFftPlanner::<f32>::new();
        let (fwd, inv) = (pl.plan_fft_forward(PART * 2), pl.plan_fft_inverse(PART * 2));
        // Web Audio levels the noise by its power so every length sounds as loud
        let mut raw = [vec![0f32; len], vec![0f32; len]];
        for (c, d) in raw.iter_mut().enumerate() {
            let mut seed = 12345u64 + c as u64 * 777;
            for (i, x) in d.iter_mut().enumerate() {
                seed = (seed * 1_103_515_245 + 12345) & 0x7fff_ffff;
                let t = i as f32 / sr;
                *x = (seed as f32 / 0x7fff_ffff as f32 * 2.0 - 1.0) * (-6.9 * t / decay).exp() * if t < 0.08 * size { 1.2 } else { 1.0 };
            }
        }
        let power = (raw.iter().flatten().map(|x| x * x).sum::<f32>() / (2 * len) as f32).sqrt().max(0.000125);
        let scale = 1.0 / power * 0.00125 * (44100.0 / sr);
        let parts = len.div_ceil(PART);
        let ir = raw.map(|d| {
            (0..parts).map(|k| {
                let mut t = vec![0f32; PART * 2];
                for (i, x) in d[k * PART..((k + 1) * PART).min(len)].iter().enumerate() { t[i] = x * scale / (PART * 2) as f32; }
                let mut s = fwd.make_output_vec(); fwd.process(&mut t, &mut s).expect("fft size"); s
            }).collect::<Vec<_>>()
        });
        let z = vec![Complex32::default(); PART + 1];
        let hist = [vec![z.clone(); parts], vec![z.clone(); parts]];
        let ahead = [z.clone(), z.clone()];
        let (sc_f, sc_i) = (fwd.make_scratch_vec(), inv.make_scratch_vec());
        let b = || [vec![0f32; PART * 2], vec![0f32; PART * 2]];
        let pre = (sr * 0.25) as usize;
        Reverb { fwd, inv, ir, hist, at: 0, inb: b(), out: b(), n: 0, time: vec![0.0; PART * 2], spec: z.clone(), acc: z, sc_f, sc_i, ahead, done: 1, pre: [vec![0.0; pre], vec![0.0; pre]], pw: 0, pre_n: 0, damp: Biquad::default(), dry: 1.0, wet: 0.0, sr }
    }
    /// Adds pieces 1.. up to `to` of the block that comes next.
    fn prepare(&mut self, to: usize) {
        let parts = self.ir[0].len();
        while self.done < to.min(parts) {
            let k = self.done;
            for c in 0..2 {
                let (h, x) = (&self.ir[c][k], &self.hist[c][(self.at + k - 1) % parts]);
                for ((a, h), x) in self.ahead[c].iter_mut().zip(h).zip(x) { *a += h * x; }
            }
            self.done += 1;
        }
    }
    fn piece(&mut self) {
        let parts = self.ir[0].len();
        self.prepare(parts);
        self.done = 1;
        self.at = (self.at + parts - 1) % parts;
        for c in 0..2 {
            self.time.copy_from_slice(&self.inb[c]);
            let _ = self.fwd.process_with_scratch(&mut self.time, &mut self.spec, &mut self.sc_f);
            self.hist[c][self.at].copy_from_slice(&self.spec);
            for (((a, p), h), x) in self.acc.iter_mut().zip(&mut self.ahead[c]).zip(&self.ir[c][0]).zip(&self.spec) { *a = *p + h * x; *p = Complex32::default(); }
            self.acc[0].im = 0.0; self.acc[PART].im = 0.0;
            let _ = self.inv.process_with_scratch(&mut self.acc, &mut self.time, &mut self.sc_i);
            self.out[c][..PART].copy_from_slice(&self.time[PART..]);
            self.inb[c].copy_within(PART.., 0);
        }
    }
}
impl Proc for Reverb {
    fn set(&mut self, p: &Params, _: f32) {
        let mix = num(p, "mix");
        (self.dry, self.wet) = (1.0 - mix * 0.5, mix * 1.4);
        // the pieces already add 512 samples: take them from the pre-delay
        self.pre_n = ((num(p, "predelay") * self.sr) as usize).saturating_sub(PART).min(self.pre[0].len() - 1);
        self.damp.c = Coef::new(Shape::Low, num(p, "damp"), 1.0, 0.0, self.sr);
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let m = self.pre[0].len();
        for i in 0..l.len() {
            self.pre[0][self.pw] = l[i]; self.pre[1][self.pw] = r[i];
            let rd = (self.pw + m - self.pre_n) % m;
            self.inb[0][PART + self.n] = self.pre[0][rd]; self.inb[1][PART + self.n] = self.pre[1][rd];
            self.pw = (self.pw + 1) % m;
            let (a, b) = (self.damp.tick(0, self.out[0][self.n]), self.damp.tick(1, self.out[1][self.n]));
            l[i] = l[i] * self.dry + a * self.wet; r[i] = r[i] * self.dry + b * self.wet;
            self.n += 1;
            if self.n == PART { self.n = 0; self.piece(); }
        }
        self.prepare(1 + self.ir[0].len() * self.n / PART);
        self.damp.flush();
    }
}

struct Delay { b: [Vec<f32>; 2], w: usize, t: f32, now: f32, fb: f32, wet: f32, pp: bool, lp: Biquad, sr: f32 }
impl Delay { fn new(sr: f32) -> Self { let n = (sr * 2.1) as usize; Delay { b: [vec![0.0; n], vec![0.0; n]], w: 0, t: 1.0, now: 0.0, fb: 0.0, wet: 0.0, pp: true, lp: Biquad::default(), sr } } }
impl Proc for Delay {
    fn set(&mut self, p: &Params, bpm: f32) {
        self.t = (num(p, "time") * 60.0 / bpm.max(1.0)).min(2.0) * self.sr;
        if self.now == 0.0 { self.now = self.t; }
        self.fb = num(p, "feedback").min(0.97); self.wet = num(p, "mix"); self.pp = num(p, "pingpong") > 0.5;
        self.lp.c = Coef::new(Shape::Low, num(p, "lowpass"), 1.0, 0.0, self.sr);
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        for i in 0..l.len() {
            self.now += (self.t - self.now) * 0.0008;
            let x = self.lp.tick(0, (l[i] + r[i]) * 0.5);
            // left repeats first, right answers (or both together when ping-pong is off)
            let a = tap(&self.b[0], self.w, self.now);
            let b = if self.pp { tap(&self.b[1], self.w, self.now) } else { a };
            self.w = (self.w + 1) % self.b[0].len();
            self.b[0][self.w] = x + b * self.fb + 1e-20;
            self.b[1][self.w] = a;
            l[i] += a * self.wet; r[i] += b * self.wet;
        }
        self.lp.flush();
    }
}
struct Widener { w: f32 }
impl Proc for Widener {
    fn set(&mut self, p: &Params, _: f32) { self.w = num(p, "width"); }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let (a, b) = ((1.0 + self.w) / 2.0, (1.0 - self.w) / 2.0);
        for (x, y) in l.iter_mut().zip(r) { (*x, *y) = (*x * a + *y * b, *y * a + *x * b); }
    }
}

/* ---- movement */
struct Chorus { b: [Vec<f32>; 2], w: usize, ph: [f32; 2], p: [f32; 3], sr: f32 }
impl Proc for Chorus {
    fn set(&mut self, p: &Params, _: f32) { self.p = [num(p, "rate"), num(p, "depth"), num(p, "mix")]; }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let [rate, depth, mix] = self.p;
        for i in 0..l.len() {
            self.w = (self.w + 1) % self.b[0].len();
            let x = (l[i] + r[i]) * 0.5;
            let mut o = [0.0; 2];
            for c in 0..2 {
                self.b[c][self.w] = x;
                let d = 0.012 + c as f32 * 0.006 + depth * (self.ph[c] * TAU).sin();
                o[c] = tap(&self.b[c], self.w, (d * self.sr).max(1.0));
                self.ph[c] = (self.ph[c] + rate * (1.0 + c as f32 * 0.13) / self.sr).fract();
            }
            l[i] = l[i] * (1.0 - mix * 0.4) + o[0] * mix; r[i] = r[i] * (1.0 - mix * 0.4) + o[1] * mix;
        }
    }
}
struct Flanger { b: [Vec<f32>; 2], w: usize, ph: f32, p: [f32; 5], sr: f32 }
impl Proc for Flanger {
    fn set(&mut self, p: &Params, _: f32) { self.p = [num(p, "rate"), num(p, "delay") / 1000.0, num(p, "depth"), num(p, "feedback").clamp(-0.95, 0.95), num(p, "mix")]; }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let [rate, dl, depth, fb, mix] = self.p;
        for i in 0..l.len() {
            let d = ((dl + dl * depth * 0.9 * (self.ph * TAU).sin()) * self.sr).max(1.0);
            self.ph = (self.ph + rate / self.sr).fract();
            for (c, x) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                let y = tap(&self.b[c], self.w, d - 1.0);
                let w = (self.w + 1) % self.b[c].len();
                self.b[c][w] = *x + y * fb + 1e-20;
                *x = *x * (1.0 - mix * 0.4) + y * mix * 0.7;
            }
            self.w = (self.w + 1) % self.b[0].len();
        }
    }
}
struct Phaser { f: [Biquad; 6], fb: [f32; 2], ph: f32, p: [f32; 5], sr: f32 }
impl Proc for Phaser {
    fn set(&mut self, p: &Params, _: f32) { self.p = [num(p, "rate"), num(p, "center"), num(p, "depth"), num(p, "feedback").min(0.9), num(p, "mix")]; }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let [rate, center, depth, fb, mix] = self.p;
        for i in 0..l.len() {
            if i % 16 == 0 {
                let c = Coef::new(Shape::All, center * (1.0 + depth * 0.9 * (self.ph * TAU).sin()), 0.5, 0.0, self.sr);
                for f in &mut self.f { f.c = c; }
                self.ph = (self.ph + rate * 16.0 / self.sr).fract();
            }
            for (c, x) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                let mut y = *x + self.fb[c] * fb;
                for f in &mut self.f { y = f.tick(c, y); }
                self.fb[c] = y;
                *x = *x * (1.0 - mix * 0.5) + y * mix * 0.5;
            }
        }
        for f in &mut self.f { f.flush(); }
    }
}
struct Tremolo { ph: f32, inc: f32, depth: f32, pan: f32, shape: u8, sr: f32 }
impl Proc for Tremolo {
    fn set(&mut self, p: &Params, bpm: f32) {
        let s = num(p, "sync");
        self.inc = if s > 0.0 { bpm / 60.0 / s } else { 4.0 } / self.sr;
        self.depth = num(p, "depth"); self.pan = num(p, "pan");
        self.shape = match text(p, "shape") { "triangle" => 1, "square" => 2, _ => 0 };
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        for i in 0..l.len() {
            let x = match self.shape { 1 => 1.0 - 4.0 * ((self.ph + 0.25).fract() - 0.5).abs(), 2 => if self.ph < 0.5 { 1.0 } else { -1.0 }, _ => (self.ph * TAU).sin() };
            let x = if self.shape == 1 { -x } else { x };
            self.ph = (self.ph + self.inc).fract();
            let g = 1.0 - self.depth / 2.0 + x * self.depth / 2.0;
            let (k, law) = crate::voice::strip_pan(x * self.pan, false);
            (l[i], r[i]) = law.apply(k, l[i] * g, r[i] * g);
        }
    }
}

/* ---- color */
struct Drive { tone: Biquad, k: f32, dry: f32, wet: f32, last: [f32; 2], down: [Biquad; 2], sr: f32 }
impl Proc for Drive {
    fn set(&mut self, p: &Params, _: f32) {
        let d = num(p, "drive");
        self.k = db(d);
        self.tone.c = Coef::new(Shape::Low, num(p, "tone"), 1.0, 0.0, self.sr);
        let mix = num(p, "mix");
        (self.dry, self.wet) = (1.0 - mix, mix * 10f32.powf(-d / 60.0));
        for f in &mut self.down { f.c = Coef::new(Shape::Low, self.sr * 0.45, -1.0, 0.0, self.sr * 4.0); }
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let (k, t) = (self.k, 1.0 / self.k.tanh());
        for i in 0..l.len() {
            for (c, x) in [&mut l[i], &mut r[i]].into_iter().enumerate() {
                // four steps between samples keep the distortion from folding back as false notes
                let mut y = 0.0;
                for s in 1..=4 {
                    let v = self.last[c] + (*x - self.last[c]) * s as f32 / 4.0;
                    let v = self.down[0].tick(c, (k * v.clamp(-1.0, 1.0)).tanh() * t);
                    y = self.down[1].tick(c, v);
                }
                self.last[c] = *x;
                *x = *x * self.dry + self.tone.tick(c, y) * self.wet;
            }
        }
        self.tone.flush(); for f in &mut self.down { f.flush(); }
    }
}
struct Lofi { ph: f32, hold: [f32; 2], q: f32, step: f32, mix: f32, sr: f32 }
impl Proc for Lofi {
    fn set(&mut self, p: &Params, _: f32) { self.q = 2f32.powf(num(p, "bits").max(1.0) - 1.0); self.step = (num(p, "rate") / self.sr).min(1.0); self.mix = num(p, "mix"); }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        for i in 0..l.len() {
            self.ph += self.step;
            if self.ph >= 1.0 { self.ph -= 1.0; self.hold = [(l[i] * self.q).round() / self.q, (r[i] * self.q).round() / self.q]; }
            l[i] += (self.hold[0] - l[i]) * self.mix; r[i] += (self.hold[1] - r[i]) * self.mix;
        }
    }
}

/* ---- voice: autotune and pitch shift. Two read heads drift through a short delay and jump back by whole periods. */
const TN: usize = 16384;
const TA: usize = 2048;
/// Listens for the pitch of one voice: YIN over the last 20 ms, on half the sample rate.
pub(crate) struct Ear { sr: f32, ab: Vec<f32>, aw: usize, half: f32, odd: bool, hop: usize, filled: usize, win: usize, max_lag: usize, min_lag: usize, d: Vec<f32>, lag: usize, frame: Vec<f32>, energy: f32 }
impl Ear {
    pub fn new(sr: f32) -> Ear { let mut e = Ear { sr, ab: vec![0.0; TA], aw: 0, half: 0.0, odd: false, hop: 0, filled: 0, win: (sr / 2.0 * 0.0174) as usize, max_lag: 0, min_lag: 0, d: vec![], lag: usize::MAX, frame: vec![], energy: 0.0 }; e.max_lag = (sr / 2.0 / 75.0) as usize; e.d = vec![0.0; e.max_lag + 2]; e.frame = vec![0.0; e.win + e.max_lag + 1]; e.range(1100.0); e }
    /// The highest pitch to expect.
    pub fn range(&mut self, high: f32) { self.min_lag = ((self.sr / 2.0 / high) as usize).max(2); }
    /// Takes the next sample (both sides added). After each look: the pitch, or none when there is no clear one.
    pub fn hear(&mut self, x: f32) -> Option<Option<f32>> {
        self.half += x * 0.25;
        self.odd ^= true;
        if self.odd { return None; }
        self.aw = (self.aw + 1) % TA; self.ab[self.aw] = self.half; self.half = 0.0; self.filled += 1; self.hop += 1;
        let need = self.win + self.max_lag + 1;
        if self.hop >= 192 && self.filled > need && self.lag == usize::MAX {
            self.hop = 0;
            for (j, x) in self.frame.iter_mut().enumerate() { *x = self.ab[(self.aw + TA + 1 - need + j) % TA]; }
            self.energy = self.frame.iter().map(|x| x * x).sum::<f32>() / need as f32;
            self.lag = 1;
        }
        if self.hop % 4 == 0 { self.step() } else { None }
    }
    /// The work is split over the hop, so no single block pays for all of it.
    fn step(&mut self) -> Option<Option<f32>> {
        if self.lag > self.max_lag { return None; }
        let end = (self.lag + 14).min(self.max_lag + 1);
        while self.lag < end {
            let (a, b) = (&self.frame[..self.win], &self.frame[self.lag..self.lag + self.win]);
            self.d[self.lag] = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
            self.lag += 1;
        }
        if self.lag <= self.max_lag { return None; }
        self.lag = usize::MAX;
        Some(self.pick())
    }
    fn pick(&mut self) -> Option<f32> {
        if self.energy < 1e-5 { return None; }
        let mut run = 0.0;
        self.d[0] = 1.0;
        for l in 1..=self.max_lag { run += self.d[l]; self.d[l] = if run > 0.0 { self.d[l] * l as f32 / run } else { 1.0 }; }
        let mut l = self.min_lag;
        while l < self.max_lag {
            if self.d[l] < 0.2 {
                while l + 1 < self.max_lag && self.d[l + 1] < self.d[l] { l += 1; }
                let (a, b, c) = (self.d[l - 1], self.d[l], self.d[l + 1]);
                let den = a + c - 2.0 * b;
                return Some(self.sr / 2.0 / (l as f32 + if den != 0.0 { (a - c) / (2.0 * den) } else { 0.0 }));
            }
            l += 1;
        }
        None
    }
}
/// The notes of a scale, one bit each.
pub fn scale_bits(name: &str) -> u16 {
    let s: &[u8] = match name {
        "major" => &[0, 2, 4, 5, 7, 9, 11], "minor" => &[0, 2, 3, 5, 7, 8, 10], "harmonic" => &[0, 2, 3, 5, 7, 8, 11], "hijaz" => &[0, 1, 4, 5, 7, 8, 10],
        "majpenta" => &[0, 2, 4, 7, 9], "minpenta" => &[0, 3, 5, 7, 10], "blues" => &[0, 3, 5, 6, 7, 10], "dorian" => &[0, 2, 3, 5, 7, 9, 10], _ => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    };
    s.iter().fold(0, |a, n| a | 1 << n)
}

struct Tune {
    correct: bool, sr: f32, key: i32, scale: u16, speed: f32, hum: f32, shift: f32, mix: f32,
    b: [Vec<f32>; 2], w: usize, jn: f32, per: f32, per_at: u64, t: u64, h: [(f32, f32); 2],
    ear: Ear, cur: f32, target: f32, unvoiced: u32, last: Option<i32>,
}
impl Tune {
    fn new(sr: f32, correct: bool) -> Self {
        let jn = (sr * 0.03).round();
        Tune { correct, sr, key: 0, scale: 0xFFF, speed: 0.03, hum: 0.0, shift: 0.0, mix: 1.0, b: [vec![0.0; TN], vec![0.0; TN]], w: 0, jn, per: 0.0, per_at: 0, t: 0, h: [(2.0, jn), (2.0 + jn / 2.0, jn)],
            ear: Ear::new(sr), cur: 0.0, target: 0.0, unvoiced: 0, last: None }
    }
    fn found(&mut self, f: Option<f32>) {
        let Some(f) = f else { self.unvoiced += 1; if self.unvoiced > 8 { self.target *= 0.8; self.last = None; } return };
        self.unvoiced = 0; self.per = self.sr / f; self.per_at = self.t;
        if !self.correct { return; }
        let m = 69.0 + 12.0 * (f / 440.0).log2();
        let ok = |n: i32| self.scale >> (n - self.key).rem_euclid(12) & 1 == 1;
        // a little stickiness, so a note held between two scale notes does not flip back and forth
        let n = match self.last {
            Some(n) if (m - n as f32).abs() < 0.58 && ok(n) => n,
            _ => { let c = m.round() as i32; (c - 6..=c + 6).filter(|n| ok(*n)).min_by(|a, b| (*a as f32 - m).abs().total_cmp(&(*b as f32 - m).abs())).unwrap_or(c) }
        };
        self.last = Some(n);
        let mut s = n as f32 - m;
        if self.hum > 0.0 && s.abs() < 0.25 * self.hum { s *= 1.0 - self.hum; }
        self.target = s.clamp(-12.0, 12.0);
    }
}
impl Proc for Tune {
    fn set(&mut self, p: &Params, _: f32) {
        self.mix = num(p, "mix");
        if !self.correct { self.shift = num(p, "semis") + num(p, "fine") / 100.0; return; }
        self.key = num(p, "key") as i32; self.speed = (num(p, "speed") / 1000.0).max(0.0005); self.hum = num(p, "humanize"); self.shift = num(p, "shift");
        self.scale = scale_bits(text(p, "scale"));
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], _: &Ctx) {
        let k = approach(self.speed, self.sr);
        for i in 0..l.len() {
            self.b[0][self.w] = l[i]; self.b[1][self.w] = r[i];
            if let Some(f) = self.ear.hear(l[i] + r[i]) { self.found(f); }
            self.cur += (if self.correct { self.target } else { 0.0 } - self.cur) * k;
            let step = 1.0 - 2f32.powf((self.cur + self.shift) / 12.0);
            let (mut gs, mut o) = (0.0, [0.0; 2]);
            for j in 0..2 {
                self.h[j].0 += step;
                let (d, jl) = self.h[j];
                if d < 2.0 || d > 2.0 + jl {
                    let fresh = self.per > 0.0 && (self.t - self.per_at) as f32 / self.sr < 0.15;
                    let jump = if fresh { 2.0 * (self.jn / (2.0 * self.per)).round().max(1.0) * self.per } else { self.jn };
                    let other = self.h[1 - j].0;
                    self.h[j] = ((other + if d < 2.0 { jump / 2.0 } else { -jump / 2.0 }).clamp(2.0, 2.0 + jump), jump);
                }
                let (d, jl) = self.h[j];
                let g = (std::f32::consts::PI * (d - 2.0) / jl).sin().powi(2);
                gs += g;
                o[0] += tap(&self.b[0], self.w, d) * g; o[1] += tap(&self.b[1], self.w, d) * g;
            }
            let n = 1.0 / gs.max(0.35);
            l[i] += (o[0] * n - l[i]) * self.mix; r[i] += (o[1] * n - r[i]) * self.mix;
            self.t += 1;
            self.w = (self.w + 1) % TN;
        }
    }
}

/// Runs an effect over a whole recording, for making sounds and for tests.
pub fn offline(f: &mut dyn Proc, l: &mut [f32], r: &mut [f32], bpm: f32) {
    for (a, b) in l.chunks_mut(BLOCK).zip(r.chunks_mut(BLOCK)) { f.run(a, b, &Ctx { when: Default::default(), bpm, side: None, keys: None }); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{defs, resolve};
    const SR: f32 = 48000.0;
    fn sine(f: f32, n: usize, a: f32) -> Vec<f32> { (0..n).map(|i| (TAU * f * i as f32 / SR).sin() * a).collect() }
    fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() }
    fn freq(x: &[f32]) -> f32 { x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * SR / x.len() as f32 }

    #[test]
    fn every_effect_runs_and_stays_sane() {
        for (k, u) in &defs().effects {
            for preset in u.presets.keys().map(|s| Some(s.as_str())).chain([None]) {
                let p = resolve(u, preset, &Params::new());
                let mut f = make(k, &p, SR, 120.0).unwrap_or_else(|| panic!("{k} is missing"));
                let mut l = sine(220.0, 48000, 0.5); let mut r = l.clone();
                offline(&mut *f, &mut l, &mut r, 120.0);
                assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 8.0), "{k}");
                assert!(rms(&l[24000..]) > 0.01, "{k} is silent");
                l.fill(0.0); r.fill(0.0);
                for _ in 0..12 { l.fill(0.0); r.fill(0.0); offline(&mut *f, &mut l, &mut r, 120.0); }
                assert!(rms(&l) < 0.01, "{k} never ends: {}", rms(&l));
            }
        }
    }
    /// Nothing gets out over the ceiling, however sudden, and what is quieter passes as it always did.
    #[test]
    fn the_limiter_is_a_wall() {
        let u = crate::defs::effect("limiter").unwrap();
        let bursts = |a: f32| (0..96000).map(|i| { let t = i as f32 / SR; 0.2 * (TAU * 220.0 * t).sin() + if (t * 4.0).fract() < 0.004 { a * (TAU * 1500.0 * t).sin() } else { 0.0 } }).collect::<Vec<f32>>();
        for (th, top) in [(-1.0, -1.0), (0.0, 0.0), (-6.0, -1.0)] { for x in [sine(220.0, 96000, 4.0), sine(50.0, 96000, 1.5), bursts(4.0)] {
            let mut f = make("limiter", &resolve(u, None, serde_json::json!({"threshold": th}).as_object().unwrap()), SR, 120.0).unwrap();
            let (mut l, mut r) = (x.clone(), x);
            offline(&mut *f, &mut l, &mut r, 120.0);
            let peak = l.iter().fold(0f32, |a, x| a.max(x.abs()));
            assert!(peak <= db(top) * 1.0001 && peak > 0.5, "{th}: {peak}");
        } }
        let (mut f, mut s) = (Comp::new(SR, true), Squeeze::new(SR));
        f.set(&resolve(u, None, &Params::new()), 120.0);
        s.set(-1.0, 20.0, 0.0, 0.001, 0.05, SR);
        let (mut l, x) = (sine(220.0, 48000, 0.6), sine(220.0, 48000, 0.6));
        let mut r = l.clone();
        offline(&mut f, &mut l, &mut r, 120.0);
        for (i, x) in x.iter().enumerate() { assert!((s.tick(*x, *x).0 - l[i]).abs() < 1e-4, "{i}"); }
    }
    #[test]
    fn pitch_moves_an_octave_up() {
        let mut p = effect_params("pitch"); p.insert("semis".into(), 12.into());
        let mut f = make("pitch", &p, SR, 120.0).unwrap();
        let mut l = sine(220.0, 96000, 0.5); let mut r = l.clone();
        offline(&mut *f, &mut l, &mut r, 120.0);
        let got = freq(&l[48000..]);
        assert!((got - 440.0).abs() < 6.0, "{got}");
    }
    #[test]
    fn autotune_pulls_to_the_scale() {
        let mut p = effect_params("autotune"); p.insert("scale".into(), "major".into()); p.insert("speed".into(), 5.into()); p.insert("humanize".into(), 0.into());
        let mut f = make("autotune", &p, SR, 120.0).unwrap();
        let mut l = sine(450.0, 96000, 0.5); let mut r = l.clone(); // a bit sharp of A4
        offline(&mut *f, &mut l, &mut r, 120.0);
        let got = freq(&l[48000..]);
        assert!((got - 440.0).abs() < 3.0, "{got}");
    }
    #[test]
    fn the_compressor_reduces_loud_more_than_quiet() {
        let p = effect_params("comp");
        let run = |a: f32| { let mut f = make("comp", &p, SR, 120.0).unwrap(); let mut l = sine(200.0, 48000, a); let mut r = l.clone(); offline(&mut *f, &mut l, &mut r, 120.0); rms(&l[24000..]) };
        assert!(run(0.9) / run(0.05) < 9.0);
    }
    fn effect_params(k: &str) -> Params { resolve(crate::defs::effect(k).unwrap(), None, &Params::new()) }
}
