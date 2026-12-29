//! Chords: their names, the key a tune is in, chords that suit a tune, and progressions, made or typed.
use crate::model::Note;

const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// The sign after the root, and the notes, best first when two fit as well.
const KINDS: [(&str, &[i32]); 22] = [
    ("", &[0, 4, 7]), ("m", &[0, 3, 7]), ("7", &[0, 4, 7, 10]), ("maj7", &[0, 4, 7, 11]), ("m7", &[0, 3, 7, 10]), ("sus4", &[0, 5, 7]), ("sus2", &[0, 2, 7]), ("dim", &[0, 3, 6]), ("aug", &[0, 4, 8]), ("6", &[0, 4, 7, 9]), ("m6", &[0, 3, 7, 9]),
    ("add9", &[0, 2, 4, 7]), ("m(add9)", &[0, 2, 3, 7]), ("9", &[0, 2, 4, 7, 10]), ("maj9", &[0, 2, 4, 7, 11]), ("m9", &[0, 2, 3, 7, 10]), ("dim7", &[0, 3, 6, 9]), ("m7b5", &[0, 3, 6, 10]), ("mMaj7", &[0, 3, 7, 11]), ("7sus4", &[0, 5, 7, 10]), ("m11", &[0, 3, 5, 7, 10]), ("5", &[0, 7]),
];
fn bits(v: &[i32], root: i32) -> u16 { v.iter().fold(0, |a, n| a | 1 << (n + root).rem_euclid(12)) }

/// The name of what sounds together. When it could be called two ways, the lowest note is the root.
pub fn name(pitches: &[i32]) -> Option<String> {
    let low = *pitches.iter().min()?;
    let set = bits(pitches, 0);
    if set.count_ones() < 2 { return None; }
    let bass = low.rem_euclid(12);
    let mut best: Option<(i32, i32, usize)> = None;
    for root in 0..12 { if set >> root & 1 == 0 { continue; } for (k, (_, v)) in KINDS.iter().enumerate() {
        // two notes are a fifth only when the lower one is its root
        if v.len() == 2 && root != bass { continue; }
        let want = bits(v, root);
        // all of it, or a chord of four or more without its fifth
        let cost = if want == set { 0 } else if v.len() > 3 && want & !(1 << (root + 7).rem_euclid(12)) == set { 3 } else { continue };
        let cost = cost * 100 + if root == bass { 0 } else { 50 } + k as i32;
        if best.is_none_or(|b| cost < b.0) { best = Some((cost, root, k)); }
    } }
    let (_, root, k) = best?;
    Some(format!("{}{}{}", N[root as usize], KINDS[k].0, if root == bass { String::new() } else { format!("/{}", N[bass as usize]) }))
}

/// A key: its first note, and whether it is minor.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Key { pub root: i32, pub minor: bool }
impl Key {
    pub fn name(self) -> String { format!("{} {}", N[self.root.rem_euclid(12) as usize], if self.minor { "minor" } else { "major" }) }
    fn steps(self) -> [i32; 7] { if self.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] } }
    /// The chord on a step of the scale (0 to 6), with so many thirds on top of each other.
    fn chord(self, step: usize, size: usize) -> Chord {
        let s = self.steps();
        let at = |k: usize| s[k % 7] + 12 * (k / 7) as i32;
        let mut v: Vec<i32> = (0..size).map(|k| at(step + 2 * k) - at(step)).collect();
        if self.minor && step == 4 { v[1] = 4; } // the fifth step pulls home with a major third
        Chord { root: (self.root + s[step]).rem_euclid(12), notes: v }
    }
}
/// The key that fits the notes best, by how long each one sounds (Krumhansl's profiles).
pub fn key_of<'a>(notes: impl Iterator<Item = &'a Note>) -> Option<Key> {
    const MAJ: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut w = [0f64; 12];
    for n in notes { w[n.p.rem_euclid(12) as usize] += n.d.clamp(0.1, 4.0); }
    if w.iter().sum::<f64>() <= 0.0 { return None; }
    let fit = |p: &[f64; 12], root: usize| { let (mw, mp) = (w.iter().sum::<f64>() / 12.0, p.iter().sum::<f64>() / 12.0); let (mut a, mut b, mut c) = (0.0, 0.0, 0.0); for i in 0..12 { let (x, y) = (w[(i + root) % 12] - mw, p[i] - mp); a += x * y; b += x * x; c += y * y; } a / (b * c).sqrt().max(1e-9) };
    (0..24).map(|i| (Key { root: i % 12, minor: i >= 12 }, fit(if i < 12 { &MAJ } else { &MIN }, i as usize % 12))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Chord { pub root: i32, pub notes: Vec<i32> }
impl Chord {
    pub fn name(&self) -> String { let v: Vec<i32> = self.notes.iter().map(|n| 36 + self.root + n).collect(); name(&v).unwrap_or_else(|| N[self.root.rem_euclid(12) as usize].into()) }
    /// Its keys around `mid`, moving as little as it can from the chord before.
    pub fn keys(&self, before: &[i32], mid: i32) -> Vec<i32> {
        let mut best: (i32, Vec<i32>) = (i32::MAX, vec![]);
        for inv in 0..self.notes.len() { for oct in -1..=1 {
            let base = mid - (mid - self.root).rem_euclid(12) + 12 * oct;
            let mut v: Vec<i32> = self.notes.iter().enumerate().map(|(i, n)| base + n + if i < inv { 12 } else { 0 }).collect();
            v.sort_unstable();
            let far = if before.is_empty() { (v.iter().sum::<i32>() / v.len() as i32 - mid).abs() * 2 + inv as i32 * 3 } else { v.iter().map(|x| before.iter().map(|b| (b - x).abs()).min().unwrap_or(0)).sum::<i32>() * 2 + (v.iter().sum::<i32>() / v.len() as i32 - mid).abs() };
            if v.iter().all(|p| (0..128).contains(p)) && far < best.0 { best = (far, v); }
        } }
        best.1
    }
}

/// Small steady chance: the same seed gives the same chords.
struct Dice(u64);
impl Dice { fn roll(&mut self) -> f64 { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (self.0 >> 33) as f64 / f64::from(1u32 << 31) } }

/// Where each step of the scale likes to go next.
const NEXT: [[f64; 7]; 7] = [[0.2, 1.0, 0.6, 2.0, 2.0, 1.8, 0.1], [0.4, 0.1, 0.3, 0.7, 2.5, 0.4, 0.6], [0.3, 0.6, 0.1, 1.6, 0.3, 2.0, 0.1], [1.6, 1.0, 0.2, 0.2, 2.0, 0.6, 0.3], [2.6, 0.2, 0.3, 0.7, 0.2, 1.5, 0.1], [0.5, 1.2, 0.6, 2.0, 1.4, 0.1, 0.1], [2.2, 0.1, 0.8, 0.2, 0.4, 0.5, 0.0]];

/// How the chords are played: when each hit comes and how long it lasts, as parts of the chord's own length; which notes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rhythm { Held, Pulse, Offbeat, Pushed, Broken, BrokenUpDown }
pub const RHYTHMS: [(&str, Rhythm); 6] = [("Held", Rhythm::Held), ("On every beat", Rhythm::Pulse), ("Off the beat", Rhythm::Offbeat), ("Syncopated", Rhythm::Pushed), ("Broken, upwards", Rhythm::Broken), ("Broken, up and down", Rhythm::BrokenUpDown)];

pub struct Plan { pub key: Key, pub count: usize, /** beats of each chord */ pub len: f64, pub octave: i32, /** 0 to 1 */ pub daring: f64, pub seed: u64 }
/// A new progression. Daring brings sevenths, ninths, and chords from outside the key.
pub fn progression(p: &Plan) -> Vec<Chord> {
    let mut d = Dice(p.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5);
    for _ in 0..4 { d.roll(); }
    let mut step = if d.roll() < 0.75 - 0.35 * p.daring { 0 } else { [5, 3, 1][(d.roll() * 3.0) as usize % 3] };
    let mut out = vec![];
    for i in 0..p.count {
        if i > 0 {
            let last = i + 1 == p.count;
            let w: Vec<f64> = (0..7).map(|k| { let x: f64 = NEXT[step][k]; let x = x.powf(1.6 - 1.2 * p.daring); if last { x * [0.4, 1.0, 0.3, 1.6, 2.4, 0.8, 1.0][k] } else { x } }).collect();
            let mut r = d.roll() * w.iter().sum::<f64>();
            step = w.iter().position(|x| { r -= x; r <= 0.0 }).unwrap_or(0);
        }
        let size = if d.roll() < p.daring * 0.9 { if d.roll() < p.daring * 0.45 { 5 } else { 4 } } else { 3 };
        let mut c = p.key.chord(step, size);
        let x = d.roll();
        if x < p.daring * 0.28 && i > 0 {
            // borrowed from the parallel key, or the fifth of what may follow
            c = if x < p.daring * 0.16 { Key { minor: !p.key.minor, ..p.key }.chord([3, 5, 6, 1][(d.roll() * 4.0) as usize % 4], size.min(4)) } else { Chord { root: (c.root + 7) % 12, notes: vec![0, 4, 7, 10] } };
        } else if x > 1.0 - p.daring * 0.12 && size == 3 { c.notes[1] = if d.roll() < 0.5 { 2 } else { 5 }; }
        out.push(c);
    }
    out
}

/// Reads "Am F C G7", or steps of the key such as "i VI III VII" or "1 5 6 4".
pub fn typed(s: &str, key: Key) -> Result<Vec<Chord>, String> {
    const ROMAN: [&str; 7] = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
    let mut out = vec![];
    for w in s.split(|c: char| c.is_whitespace() || matches!(c, ',' | '|' | '-' | '–')).filter(|w| !w.is_empty()) {
        let err = || format!("“{w}” is not a chord. Write such as Am F C G7, or i VI III VII.");
        if let Ok(n @ 1..=7) = w.parse::<usize>() { out.push(key.chord(n - 1, 3)); continue; }
        let head: String = w.chars().take_while(|c| matches!(c, 'i' | 'v' | 'I' | 'V')).collect();
        if let Some(k) = ROMAN.iter().position(|r| *r == head.to_lowercase()) {
            let rest = &w[head.len()..];
            let mut c = key.chord(k, if rest.contains('7') { 4 } else { 3 });
            c.notes[1] = if head.starts_with(char::is_uppercase) { 4 } else { 3 };
            if rest.starts_with(['°', 'o']) { c.notes[2] = 6; } else if c.notes[2] == 6 { c.notes[2] = 7; }
            match rest.trim_start_matches(['°', 'o']) { "" | "7" => {} _ => return Err(err()) }
            out.push(c);
            continue;
        }
        let mut ch = w.chars();
        let mut root: i32 = match ch.next().map(|c| c.to_ascii_uppercase()) { Some('C') => 0, Some('D') => 2, Some('E') => 4, Some('F') => 5, Some('G') => 7, Some('A') => 9, Some('B') => 11, _ => return Err(err()) };
        let mut rest = ch.as_str();
        for (sign, by) in [("#", 1), ("♯", 1), ("b", -1), ("♭", -1)] { if let Some(r) = rest.strip_prefix(sign) { root += by; rest = r; break; } }
        let rest = match rest { "min" | "-" => "m", "M7" | "Maj7" => "maj7", "min7" => "m7", "°" => "dim", "+" => "aug", "maj" | "M" => "", r => r };
        let k = KINDS.iter().find(|k| k.0 == rest).ok_or_else(err)?;
        out.push(Chord { root: root.rem_euclid(12), notes: k.1.to_vec() });
    }
    if out.is_empty() { Err("Type some chords first, such as Am F C G.".into()) } else { Ok(out) }
}

/// Chords as notes, from `at` on.
pub fn write(chords: &[Chord], at: f64, len: f64, octave: i32, how: Rhythm, bass: bool) -> Vec<Note> {
    let mut before = vec![];
    let mut out = vec![];
    for (i, c) in chords.iter().enumerate() {
        let k = c.keys(&before, octave * 12 + 5);
        let s = at + i as f64 * len;
        let mut put = |t: f64, d: f64, p: i32, v: f32| if t < len - 1e-6 && (0..128).contains(&p) { out.push(Note { s: s + t, d: d.min(len - t), p, v, ..Default::default() }); };
        if bass { put(0.0, len, (octave - 1) * 12 + c.root, 92.0); }
        let n = |x: f64| (len / x).round().max(1.0) as usize;
        match how {
            Rhythm::Held => for p in &k { put(0.0, len, *p, 90.0); },
            Rhythm::Pulse => for t in 0..n(1.0) { for p in &k { put(t as f64, 0.9, *p, if t % 4 == 0 { 98.0 } else { 82.0 }); } },
            Rhythm::Offbeat => for t in 0..n(1.0) { for p in &k { put(t as f64 + 0.5, 0.4, *p, 90.0); } },
            Rhythm::Pushed => for b in 0..n(4.0) { for (t, d) in [(0.0, 1.4), (1.5, 1.4), (3.0, 0.9)] { for p in &k { put(b as f64 * 4.0 + t, d, *p, if t == 0.0 { 98.0 } else { 86.0 }); } } },
            Rhythm::Broken | Rhythm::BrokenUpDown => { let m = k.len(); for t in 0..n(0.5) { let j = if how == Rhythm::Broken || m < 2 { t % m } else { let x = t % (2 * m - 2); if x < m { x } else { 2 * m - 2 - x } }; put(t as f64 * 0.5, 0.5, k[j], if t % 2 == 0 { 94.0 } else { 80.0 }); } }
        }
        before = k;
    }
    out
}

/// A chord for every stretch of `len` beats between `from` and `to` that suits the notes there. `turn` picks another good
/// choice each time.
pub fn suit(notes: &[Note], key: Key, from: f64, to: f64, len: f64, turn: u64) -> Vec<Chord> {
    let mut d = Dice(turn.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5A5A);
    for _ in 0..4 { d.roll(); }
    let n = ((to - from) / len - 1e-6).ceil().max(1.0) as usize;
    let mut last: Option<usize> = None;
    (0..n).map(|i| {
        let (a, b) = (from + i as f64 * len, from + (i + 1) as f64 * len);
        let mut w = [0f64; 12];
        for x in notes { let long = (x.s + x.d).min(b) - x.s.max(a); if long > 0.0 { w[x.p.rem_euclid(12) as usize] += long * if (x.s - a).abs() < 0.05 { 1.6 } else { 1.0 }; } }
        let all = w.iter().sum::<f64>();
        let score = |k: usize| {
            let set = bits(&{ let c = key.chord(k, 3); c.notes.iter().map(|n| n + c.root).collect::<Vec<_>>() }, 0);
            let hit = (0..12).filter(|p| set >> p & 1 == 1).map(|p| w[p]).sum::<f64>() / all.max(1e-9);
            // a semitone against a note of the chord hurts
            let rub = (0..12usize).filter(|p| set >> p & 1 == 0 && (set >> ((p + 11) % 12) & 1 == 1)).map(|p| w[p]).sum::<f64>() / all.max(1e-9);
            let flow = last.map_or(if k == 0 { 0.25 } else { 0.0 }, |l| NEXT[l][k] * 0.08 - if l == k { 0.15 } else { 0.0 });
            hit - 0.4 * rub + flow + [0.06, 0.02, 0.0, 0.03, 0.05, 0.05, 0.0][k] - if k == 6 || key.minor && k == 1 { 0.3 } else { 0.0 }
        };
        let mut v: Vec<(usize, f64)> = (0..7).map(|k| (k, score(k) + if turn == 0 { 0.0 } else { d.roll() * 0.4 })).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        let k = v[0].0;
        last = Some(k);
        key.chord(k, if turn > 0 && d.roll() < 0.3 { 4 } else { 3 })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tune(v: &[(f64, f64, i32)]) -> Vec<Note> { v.iter().map(|(s, d, p)| Note { s: *s, d: *d, p: *p, v: 100.0, ..Default::default() }).collect() }
    #[test]
    fn chords_have_names() {
        for (v, n) in [(&[60, 64, 67][..], "C"), (&[57, 60, 64, 67], "Am7"), (&[60, 64, 67, 69], "C6"), (&[64, 67, 72], "C/E"), (&[62, 65, 69, 72, 76], "Dm9"), (&[55, 59, 65], "G7"), (&[60, 67], "C5"), (&[60, 62, 67], "Csus2"), (&[67, 72, 74], "Gsus4")] { assert_eq!(name(v).as_deref(), Some(n), "{v:?}"); }
        assert_eq!(name(&[60, 72]), None);
    }
    #[test]
    fn keys_are_found() {
        let scale = |r: i32, v: [i32; 7]| tune(&v.iter().enumerate().map(|(i, n)| (i as f64, if i == 0 || i == 4 { 2.0 } else { 1.0 }, r + n)).collect::<Vec<_>>());
        assert_eq!(key_of(scale(62, [0, 2, 4, 5, 7, 9, 11]).iter()), Some(Key { root: 2, minor: false }));
        assert_eq!(key_of(scale(65, [0, 2, 3, 5, 7, 8, 10]).iter()), Some(Key { root: 5, minor: true }));
        assert_eq!(key_of([].iter()), None);
    }
    #[test]
    fn chords_suit_the_tune() {
        let k = Key { root: 0, minor: false };
        let t = tune(&[(0.0, 2.0, 72), (2.0, 2.0, 76), (4.0, 2.0, 77), (6.0, 2.0, 81), (8.0, 2.0, 79), (10.0, 2.0, 74)]);
        assert_eq!(suit(&t, k, 0.0, 12.0, 4.0, 0).iter().map(Chord::name).collect::<Vec<_>>(), ["C", "F", "G"]);
        assert!((1..20).any(|s| suit(&t, k, 0.0, 12.0, 4.0, s) != suit(&t, k, 0.0, 12.0, 4.0, 0)));
    }
    #[test]
    fn typed_chords_are_read() {
        let k = Key { root: 9, minor: true };
        let n = |s| typed(s, k).map(|v| v.iter().map(Chord::name).collect::<Vec<_>>().join(" "));
        assert_eq!(n("Am, F  C G7").unwrap(), "Am F C G7");
        assert_eq!(n("i VI III VII").unwrap(), "Am F C G");
        assert_eq!(n("1 6").unwrap(), "Am F");
        assert_eq!(n("Bbmaj7 F#m").unwrap(), "A#maj7 F#m");
        assert!(n("Am hello").unwrap_err().contains("hello"));
        assert!(n("  ").is_err());
    }
    #[test]
    fn progressions_repeat_and_stay_in_range() {
        for seed in 0..60 { for daring in [0.0, 0.5, 1.0] { for minor in [false, true] {
            let p = Plan { key: Key { root: 5, minor }, count: 8, len: 4.0, octave: 5, daring, seed };
            let c = progression(&p);
            assert_eq!(c, progression(&p));
            assert_eq!(c.len(), 8);
            for (_, r) in RHYTHMS { let v = write(&c, 0.0, 4.0, 5, r, true); assert!(v.iter().all(|n| (36..96).contains(&n.p) && n.d > 0.0 && n.s + n.d <= 32.0 + 1e-9), "{r:?}"); }
        } } }
        // calm ones keep to the scale
        let c = progression(&Plan { key: Key::default(), count: 32, len: 4.0, octave: 5, daring: 0.0, seed: 3 });
        assert!(c.iter().all(|c| c.notes.iter().all(|n| [0, 2, 4, 5, 7, 9, 11].contains(&((c.root + n) % 12)))));
    }
}
