//! Pitch Rider: pulls a voice to the notes of a scale or of an instrument, sings chords with it, and changes its size.
//! Each voice is laid out again from short pieces, one for every turn of the vocal cords, so the pitch can move while
//! the throat stays the same, or the throat can change alone.
use crate::defs::{num, text};
use crate::dsp::*;
use crate::fx::{Ctx, Ear, Proc};
use crate::model::Params;
use std::f32::consts::{PI, TAU};

const RING: usize = 16384;
/// Voices at once: the one that leads and three more.
const VOICES: usize = 4;
const GRAINS: usize = 12;

#[derive(Clone, Copy, Default)]
struct Grain { on: bool, /** where its middle lies in the past, and the sample it has reached */ mid: f32, u: f32, half: f32, rate: f32, gain: f32 }
#[derive(Clone, Copy)]
struct Singer { g: [Grain; GRAINS], next: f32, /** where it is now, and where it goes, in notes */ now: f32, to: f32, amp: f32, want: f32, pan: f32, off: f32 }
const SINGER: Singer = Singer { g: [Grain { on: false, mid: 0.0, u: 0.0, half: 1.0, rate: 1.0, gain: 0.0 }; GRAINS], next: 0.0, now: 0.0, to: 0.0, amp: 0.0, want: 0.0, pan: 0.0, off: 0.0 };

pub const MODES: [&str; 8] = ["mono", "third", "fifth", "triad", "octave_up", "octave_down", "octaves", "choir"];

pub struct Rider {
    sr: f32, ear: Ear, b: [Vec<f32>; 2], t: u64,
    key: i32, scale: u16, low: f32, high: f32, speed: f32, steady: f32, response: f32, amount: f32, sibil: f32, octave: bool, glide: f32, human: f32, vib: f32, vib_rate: f32, detune: f32, spread: f32, formant: f32, keep: bool, mode: u8, transpose: f32,
    arp: u8, arp_step: f64, arp_span: u8,
    /** the length of one turn, in samples, and the last turn's middle */ per: f32, mark: f64, voiced: bool, quiet: u32,
    heard: f32, smooth: f32, held: Option<i32>, wait: u32, last_f: f32, jump: u32, leapt: bool,
    v: [Singer; VOICES], ph: f32, seed: u32, wobble: f32, wob_to: f32, clock: f64, beat: f64, out: f32,
}
impl Rider {
    pub fn new(sr: f32) -> Rider {
        Rider { sr, ear: Ear::new(sr), b: [vec![0.0; RING], vec![0.0; RING]], t: 0, key: 0, scale: 0xFFF, low: 70.0, high: 1100.0, speed: 0.02, steady: 0.0, response: 0.0, amount: 1.0, sibil: 1.0, octave: true, glide: 0.0, human: 0.0, vib: 0.0, vib_rate: 5.0, detune: 0.0, spread: 0.0, formant: 1.0, keep: true, mode: 0, transpose: 0.0,
            arp: 0, arp_step: 0.25, arp_span: 1, per: sr * 0.005, mark: 0.0, voiced: false, quiet: 99, heard: 0.0, smooth: 0.0, held: None, wait: 0, last_f: 0.0, jump: 0, leapt: false, v: [SINGER; VOICES], ph: 0.0, seed: 0x1234_5678, wobble: 0.0, wob_to: 0.0, clock: 0.0, beat: 0.0, out: 0.0 }
    }
    fn rnd(&mut self) -> f32 { self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (self.seed >> 8) as f32 / 8_388_608.0 - 1.0 }
    fn ok(&self, n: i32) -> bool { self.scale >> (n - self.key).rem_euclid(12) & 1 == 1 }
    fn nearest(&self, m: f32) -> i32 { let c = m.round() as i32; (c - 6..=c + 6).filter(|n| self.ok(*n)).min_by(|a, b| (*a as f32 - m).abs().total_cmp(&(*b as f32 - m).abs())).unwrap_or(c) }
    /// So many steps of the scale up.
    fn above(&self, n: i32, steps: i32) -> i32 { let (mut n, mut k) = (n, steps); while k > 0 { n += 1; if self.ok(n) { k -= 1; } } n }

    /// A pitch was heard, or none.
    fn found(&mut self, f: Option<f32>) {
        let Some(mut f) = f.filter(|f| (self.low..self.high).contains(f)) else { self.quiet += 1; if self.quiet > 3 { self.voiced = false; if self.quiet > 30 { self.held = None; self.last_f = 0.0; } } return };
        self.quiet = 0;
        // a sudden leap of just an octave is nearly always a mistake: believe it when it lasts
        if self.octave && self.last_f > 0.0 {
            let r = f / self.last_f;
            if (r - 2.0).abs() < 0.12 || (r - 0.5).abs() < 0.03 { self.jump += 1; if self.jump < 12 { f = self.last_f; } else { self.jump = 0; } } else { self.jump = 0; }
        }
        self.last_f = f; self.per = self.sr / f;
        let m = 69.0 + 12.0 * (f / 440.0).log2();
        // Correcting is about the way from the voice to the note, so what the voice does by itself goes along: a leap at once,
        // and small movements such as vibrato the more, the slower the correction is. A new sound starts where the voice is.
        let by = if self.voiced { m - self.heard } else { m - self.v[0].now };
        let leap = !self.voiced || by.abs() > 0.8 && self.glide < 0.001;
        self.v[0].now += if leap { by } else if self.glide < 0.001 { by * (self.speed / 0.15).min(1.0) } else { 0.0 };
        if leap { self.leapt = true; self.v[0].to = self.v[0].now; if !self.voiced || by.abs() > 3.0 { self.held = None; } }
        self.heard = m;
        self.smooth = if self.voiced && !leap { self.smooth + (m - self.smooth) * (1.0 - self.response * 0.92) } else { m };
        self.voiced = true;
    }
    /// The note to lead to. It is not left for a neighbour before the voice has clearly gone there.
    fn note(&mut self, keys: Option<u128>) -> i32 {
        let m = self.smooth;
        let new = match keys {
            // the held key nearest to the voice, in any octave
            Some(k) if k != 0 => (0..128).filter(|p| k >> p & 1 == 1).map(|p| p + 12 * ((m - p as f32) / 12.0).round() as i32).min_by(|a, b| (*a as f32 - m).abs().total_cmp(&(*b as f32 - m).abs())).unwrap_or(m.round() as i32),
            _ => self.nearest(m),
        };
        match self.held {
            Some(h) if h == new => { self.wait = 0; h }
            Some(h) if (match keys { Some(k) if k != 0 => (0..128).any(|p| k >> p & 1 == 1 && (p - h).rem_euclid(12) == 0), _ => self.ok(h) }) && (m - h as f32).abs() < (h - new).abs() as f32 * 0.5 + 0.35 * self.steady + 0.05 || self.wait < (self.steady * 14.0) as u32 => { self.wait += 1; h }
            _ => { self.wait = 0; self.held = Some(new); new }
        }
    }
    /// What the voices sing, first the leading one. Returns how many.
    fn chord(&self, lead: i32, keys: Option<u128>, out: &mut [i32; VOICES]) -> usize {
        if let Some(k) = keys.filter(|k| *k != 0 && self.mode != 0) {
            // the keys as they are held; the octave modes and the choir add to the lead instead
            if self.mode < 4 { let mut n = 0; for p in (0..128).filter(|p| k >> p & 1 == 1) { if n < VOICES { out[n] = p; n += 1; } } return n; }
        }
        let v: &[i32] = match self.mode { 1 => &[self.above(lead, 2)], 2 => &[self.above(lead, 4)], 3 => &[self.above(lead, 2), self.above(lead, 4)], 4 => &[lead + 12], 5 => &[lead - 12], 6 => &[lead - 12, lead + 12], 7 => &[lead, lead, lead], _ => &[] };
        out[0] = lead;
        for (i, x) in v.iter().enumerate() { out[i + 1] = *x; }
        v.len() + 1
    }
    /// Once a block: what everyone sings.
    fn plan(&mut self, cx: &Ctx, n: usize) {
        let block = f64::from(cx.bpm) / 60.0 / f64::from(self.sr) * n as f64;
        self.clock += block;
        self.beat = if cx.when.playing { cx.when.beat } else { self.clock };
        let lead = self.note(cx.keys);
        let mut notes = [lead; VOICES];
        let mut count = self.chord(lead, cx.keys, &mut notes);
        if self.arp > 0 {
            // one voice, that walks through the chord (a triad of the scale when nothing else says)
            let (mut c, mut k) = if count > 1 { (notes, count) } else { ([lead, self.above(lead, 2), self.above(lead, 4), lead], 3) };
            c[..k].sort_unstable();
            let mut u = 1; for i in 1..k { if c[i] != c[u - 1] { c[u] = c[i]; u += 1; } } k = u;
            let all = k * usize::from(self.arp_span);
            let step = (self.beat / self.arp_step + 1e-6).floor() as usize;
            let i = match self.arp { 2 => all - 1 - step % all, 3 if all > 1 => { let x = step % (2 * all - 2); if x < all { x } else { 2 * all - 2 - x } } 4 => (step.wrapping_mul(2_654_435_761) >> 7) % all, _ => step % all };
            notes[0] = c[i % k] + 12 * (i / k) as i32;
            count = 1;
        }
        self.wob_to = if self.rnd() > 0.97 { self.rnd() } else { self.wob_to };
        self.wobble += (self.wob_to - self.wobble) * 0.02;
        for i in 0..VOICES {
            let on = i < count;
            let more = if i == 0 { 0.0 } else { (i as f32 - 1.0) * 0.5 + 0.5 };
            let side = [0.0, 1.0, -1.0, 0.55][i];
            let choir = if self.mode == 7 && i > 0 { [0.0, 0.09, -0.11, 0.05][i] } else { 0.0 };
            let s = &mut self.v[i];
            s.want = if on { [1.0, 0.72, 0.55, 0.5][count - 1] } else { 0.0 };
            s.pan = if count > 1 { if i == 0 { -self.spread * 0.15 } else { side * self.spread } } else { 0.0 };
            s.off = side * self.detune * 0.5 * more.max(0.4) + choir;
            if on { s.to = notes[i] as f32 + self.transpose; if s.amp < 0.01 || i > 0 && self.leapt { s.now = s.to; } }
        }
        self.leapt = false;
    }
}
impl Proc for Rider {
    fn set(&mut self, p: &Params, _: f32) {
        let g = |k| num(p, k);
        self.key = g("key") as i32;
        self.scale = crate::fx::scale_bits(text(p, "scale"));
        (self.low, self.high) = match text(p, "range") { "bass" => (65.0, 400.0), "tenor" => (90.0, 700.0), "alto" => (140.0, 1100.0), "instrument" => (78.0, 1800.0), _ => (78.0, 1100.0) };
        self.ear.range(self.high);
        self.speed = (g("speed") / 1000.0).max(0.0004); self.steady = g("steady"); self.response = g("response"); self.amount = g("amount"); self.sibil = g("sibilants"); self.octave = g("octave") > 0.5;
        self.glide = g("glide") / 1000.0; self.human = g("human"); self.vib = g("vibrato"); self.vib_rate = g("vib_rate"); self.detune = g("detune") / 100.0; self.spread = g("spread");
        self.formant = 2f32.powf(g("formant") / 12.0); self.keep = g("keep") > 0.5; self.transpose = g("transpose");
        self.mode = MODES.iter().position(|m| *m == text(p, "mode")).unwrap_or(0) as u8;
        self.arp = match text(p, "arp") { "up" => 1, "down" => 2, "updown" => 3, "random" => 4, _ => 0 };
        self.arp_step = f64::from(g("arp_rate")).max(0.03); self.arp_span = (g("arp_span") as u8).clamp(1, 3);
    }
    fn run(&mut self, l: &mut [f32], r: &mut [f32], cx: &Ctx) {
        self.plan(cx, l.len());
        let (pull, slide, fade) = (approach(self.speed, self.sr), approach(self.glide.max(self.speed).max(0.0004), self.sr), approach(0.012, self.sr));
        for i in 0..l.len() {
            let w = (self.t % RING as u64) as usize;
            self.b[0][w] = l[i]; self.b[1][w] = r[i];
            if let Some(f) = self.ear.hear(l[i] + r[i]) { self.found(f); }
            self.ph = (self.ph + self.vib_rate / self.sr).fract();
            let per = if self.voiced { self.per } else { self.sr * 0.006 };
            // the middles of the turns: one length on, then the strongest point near there
            while self.mark + f64::from(per) * 1.2 <= self.t as f64 {
                let to = self.mark + f64::from(per);
                self.mark = if self.voiced && to > RING as f64 / 2.0 {
                    let reach = (per * 0.12) as i64;
                    let mut best = (f32::MIN, to);
                    for d in (-reach..=reach).step_by(2) { let at = to as i64 + d; let j = (at as u64 % RING as u64) as usize; let v = (self.b[0][j] + self.b[1][j]) * (1.0 - 0.3 * (d as f32 / reach.max(1) as f32).abs()); if v > best.0 { best = (v, at as f64); } }
                    // gently, so noise does not make it stumble
                    to + (best.1 - to) * 0.35
                } else { to };
            }
            let mut o = [0f32; 2];
            for k in 0..VOICES {
                if self.v[k].amp < 1e-4 && self.v[k].want == 0.0 { continue; }
                let more = if self.voiced { 1.0 } else if k == 0 { 1.0 } else { 1.0 - 0.75 * self.sibil };
                let s = &mut self.v[k];
                s.amp += (s.want * more - s.amp) * fade;
                s.now += (s.to - s.now) * if k == 0 { pull.min(slide) } else { slide };
                s.next -= 1.0;
                if s.next <= 0.0 {
                    let (shift, form) = if self.voiced {
                        // from where the voice is to where it should be, and a part of the way when asked
                        let aim = s.now + s.off + self.wobble * self.human * 0.3 + (self.ph * TAU + k as f32 * 0.7).sin() * self.vib * 0.5;
                        let lead = (aim - self.heard) * if k == 0 && self.arp == 0 { self.amount } else { 1.0 };
                        let r = 2f32.powf(lead.clamp(-24.0, 24.0) / 12.0);
                        (r, if self.keep { self.formant } else { self.formant * r })
                    } else { (1.0, 1.0 + (self.formant - 1.0) * (1.0 - self.sibil)) };
                    let form = form.clamp(0.4, 2.5);
                    s.next += (per / shift).max(8.0);
                    if let Some(g) = s.g.iter_mut().find(|g| !g.on) {
                        // two turns long; when pieces lie closer together, each is quieter
                        *g = Grain { on: true, mid: (self.t as f64 - self.mark) as f32, u: 0.0, half: per / form.clamp(1.0, 2.0).sqrt(), rate: form, gain: 1.0 / shift.max(0.5).sqrt() };
                    }
                }
                let mut y = [0f32; 2];
                for g in s.g.iter_mut().filter(|g| g.on) {
                    let x = g.u / g.half; // 0 to 2
                    if x >= 2.0 { g.on = false; continue; }
                    let win = 0.5 - 0.5 * (PI * x).cos();
                    // behind the newest sample; it moves away as time goes on
                    let back = (g.mid + g.u - (g.u - g.half) * g.rate).clamp(1.0, RING as f32 - 4.0);
                    y[0] += tap(&self.b[0], w, back) * win * g.gain; y[1] += tap(&self.b[1], w, back) * win * g.gain;
                    g.u += 1.0;
                }
                let (a, b) = ((1.0 - s.pan).min(1.0), (1.0 + s.pan).min(1.0));
                o[0] += y[0] * s.amp * a; o[1] += y[1] * s.amp * b;
            }
            (l[i], r[i]) = (o[0], o[1]);
            self.t += 1;
        }
        self.out = if self.voiced { self.heard + (self.v[0].now - self.heard) * self.amount } else { 0.0 };
    }
    /// The pitch heard and the pitch sung, in notes; 0 while there is none.
    fn look(&self) -> [f32; 2] { [if self.voiced { self.heard } else { 0.0 }, self.out] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defs::{effect, resolve};
    const SR: f32 = 48000.0;
    /// Something like a sung "ah": a buzz through two resonances.
    fn voice(f: f32, n: usize) -> Vec<f32> {
        let (mut a, mut b) = (Biquad::default(), Biquad::default());
        a.c = Coef::new(Shape::Band, 700.0, 5.0, 0.0, SR); b.c = Coef::new(Shape::Band, 1200.0, 6.0, 0.0, SR);
        let mut ph = 0f32;
        (0..n).map(|_| { ph = (ph + f / SR).fract(); let x = (1..12).map(|h| (ph * h as f32 * TAU).sin() / h as f32).sum::<f32>() * 0.4; a.tick(0, x) + b.tick(0, x) * 0.7 + x * 0.15 }).collect()
    }
    fn go(set: serde_json::Value, x: &[f32], keys: Option<u128>) -> (Vec<f32>, Vec<f32>) {
        let p = resolve(effect("rider").unwrap(), None, set.as_object().unwrap());
        let mut f = Rider::new(SR); f.set(&p, 120.0);
        let (mut l, mut r) = (x.to_vec(), x.to_vec());
        for (a, b) in l.chunks_mut(64).zip(r.chunks_mut(64)) { f.run(a, b, &Ctx { when: Default::default(), bpm: 120.0, side: None, keys }); }
        (l, r)
    }
    /// How much of a pitch there is, over its first harmonics, against all.
    fn has(x: &[f32], f: f32) -> f32 {
        let all = x.iter().map(|v| v * v).sum::<f32>().max(1e-9);
        (1..8).map(|h| { let w = TAU * f * h as f32 / SR; let (mut a, mut b) = (0f32, 0f32); for (i, v) in x.iter().enumerate() { let (s, c) = (w * i as f32).sin_cos(); a += v * s; b += v * c; } (a * a + b * b) * 2.0 / x.len() as f32 }).sum::<f32>() / all
    }
    #[test]
    fn it_pulls_to_the_scale() {
        for (f, to) in [(226.0, 220.0), (112.0, 110.0), (452.0, 440.0)] {
            let x = voice(f, 72_000);
            let (l, _) = go(serde_json::json!({"key": 9, "scale": "minor", "speed": 0, "human": 0}), &x, None);
            let y = &l[48_000..60_000];
            assert!(has(y, to) > 0.8, "{f} to {to}: {} (still {})", has(y, to), has(y, f));
        }
    }
    #[test]
    fn it_follows_held_keys_and_sings_the_chord() {
        let x = voice(220.0, 72_000);
        let (l, _) = go(serde_json::json!({"speed": 0, "human": 0, "notes": "x"}), &x, Some(1 << 60));
        assert!(has(&l[48_000..60_000], 261.63) > 0.8);
        let (l, r) = go(serde_json::json!({"speed": 0, "human": 0, "mode": "triad", "spread": 0}), &x, Some(1 << 57 | 1 << 61 | 1 << 64));
        let y: Vec<f32> = l[48_000..60_000].iter().zip(&r[48_000..60_000]).map(|(a, b)| a + b).collect();
        for f in [220.0, 277.18, 329.63] { assert!(has(&y, f) > 0.1, "{f}: {}", has(&y, f)); }
        assert!(has(&y, 246.94) < 0.03, "{}", has(&y, 246.94));
    }
    #[test]
    fn nothing_to_do_changes_little() {
        let x = voice(220.0, 72_000);
        let (l, _) = go(serde_json::json!({"key": 9, "scale": "minor", "human": 0}), &x, None);
        let e = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        let k = e(&l[48_000..60_000]) / e(&x[48_000..60_000]);
        assert!((0.6..1.5).contains(&k), "{k}");
        // noise has no pitch and stays noise
        let mut s = 1u32; let n: Vec<f32> = (0..48_000).map(|_| { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (s >> 8) as f32 / 8_388_608.0 * 0.3 - 0.3 }).collect();
        assert!(e(&go(serde_json::json!({}), &n, None).0[24_000..]) > 0.3 * e(&n[24_000..]));
    }
    #[test]
    fn the_throat_moves_alone() {
        // the balance of high against low harmonics rises with the formant, the pitch stays
        let x = voice(150.0, 72_000);
        let tone = |st: i32| { let (l, _) = go(serde_json::json!({"scale": "chromatic", "amount": 0, "human": 0, "formant": st}), &x, None); let y = &l[48_000..60_000]; assert!(has(y, 150.0) > 0.7, "{st}: {}", has(y, 150.0)); let z = y.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / y.iter().map(|v| v * v).sum::<f32>(); z };
        let (a, b, c) = (tone(-6), tone(0), tone(6));
        assert!(a < b && b < c, "{a} {b} {c}");
    }
    #[test]
    fn every_mode_holds() {
        let x = voice(180.0, 30_000);
        for m in MODES { for a in ["off", "up", "down", "updown", "random"] { let (l, r) = go(serde_json::json!({"mode": m, "arp": a, "formant": 12, "detune": 50, "spread": 1, "vibrato": 1, "transpose": 12, "arp_span": 3}), &x, None); assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 4.0), "{m} {a}"); } }
    }
    #[test]
    fn a_new_phrase_starts_where_the_voice_is() {
        let u = effect("rider").unwrap();
        let mut f = Rider::new(48000.0);
        f.set(&resolve(u, None, &Params::default()), 120.0);
        let tone = |hz: f32, n: usize| -> Vec<f32> { (0..n).map(|i| { let p = (i as f32 * hz / 48000.0).fract(); (p * 2.0 - 1.0) * 0.4 }).collect() };
        let mut x = tone(130.8, 24000); x.extend(vec![0.0; 24000]); x.extend(tone(523.3, 24000));
        for (k, b) in x.chunks(256).enumerate() { let (mut l, mut r) = (b.to_vec(), b.to_vec()); f.run(&mut l, &mut r, &Ctx { when: Default::default(), bpm: 120.0, side: None, keys: None }); let [h, o] = f.look(); if k > 190 && h > 0.0 { assert!((o - h).abs() < 1.5, "{k}: hears {h}, sings {o}"); } }
    }
}
