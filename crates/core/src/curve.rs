//! Curves in the playlist: a clip that turns one knob of an effect while the song plays. The points of a curve lie
//! between 0 and 1, the way the knob itself turns, so a curve over a frequency is as even as the knob.
use crate::defs::{Def, effect};
use crate::model::*;
use serde_json::json;
use std::sync::OnceLock;

/// The knob that every effect has, next to its own: how much of it is heard.
pub const WET: &str = "@mix";
/// How strongly the most bent line bends.
const BEND: f64 = 8.0;
/// Changing these makes the effect anew, which can't be done while it plays.
const STILL: [(&str, &str); 2] = [("reverb", "decay"), ("reverb", "size")];

fn wet() -> &'static Def {
    static D: OnceLock<Def> = OnceLock::new();
    D.get_or_init(|| serde_json::from_value(json!({"k": WET, "label": "Dry/wet", "min": 0, "max": 1, "def": 1})).expect("a knob"))
}
/// The knobs of an effect that a curve can turn. A plugin has only the last one.
pub fn knobs(kind: &str) -> Vec<&'static Def> {
    effect(kind).into_iter().flat_map(|u| &u.defs).filter(|d| d.kind.is_none() && d.max > d.min && !STILL.contains(&(kind, d.k.as_str()))).chain([wet()]).collect()
}
pub fn knob(kind: &str, k: &str) -> Option<&'static Def> { knobs(kind).into_iter().find(|d| d.k == k) }
/// The knob a new curve turns at first: the one that is heard most.
pub fn first_knob(kind: &str) -> &'static Def {
    let own = match kind { "filter" => "freq", "widener" => "width", "sweet" => "amount", _ => "mix" };
    knob(kind, own).unwrap_or_else(wet)
}

/// Where a line that bends by `c` (-1 to 1) is, a share `x` of the way along.
fn bent(x: f64, c: f64) -> f64 { let k = c * BEND; if k.abs() < 0.01 { x } else { (k * x).exp_m1() / k.exp_m1() } }
/// The bend that takes a line through the share `m` of its height when it is halfway along.
pub fn bend_through(m: f64) -> f64 { (2.0 * (1.0 / m.clamp(0.001, 0.999) - 1.0).ln() / BEND).clamp(-1.0, 1.0) }

/// The height of a curve at `t`. Before its first point and after its last one it stays level.
pub fn height(p: &[Point], t: f64) -> f64 {
    let i = p.partition_point(|p| p.t <= t);
    match (i.checked_sub(1).map(|i| &p[i]), p.get(i)) {
        (Some(a), Some(b)) => a.v + (b.v - a.v) * bent((t - a.t) / (b.t - a.t), a.c),
        (Some(a), None) | (None, Some(a)) => a.v,
        (None, None) => 0.0,
    }
}
/// Leaves out the points that a hand-drawn curve does not need.
pub fn simpler(p: &[Point], near: f64) -> Vec<Point> {
    let (Some(a), Some(b)) = (p.first(), p.last()) else { return vec![] };
    if p.len() < 3 { return p.to_vec(); }
    let off = |x: &Point| (x.v - if b.t > a.t { a.v + (b.v - a.v) * (x.t - a.t) / (b.t - a.t) } else { a.v }).abs();
    let k = (1..p.len() - 1).max_by(|i, j| off(&p[*i]).total_cmp(&off(&p[*j]))).unwrap_or(1);
    if off(&p[k]) <= near { return vec![*a, *b]; }
    let mut v = simpler(&p[..=k], near);
    v.pop();
    v.extend(simpler(&p[k..], near));
    v
}

/// Ready shapes for a clip of `len` beats: name, points. `hi` is how high they go.
pub const SHAPES: [&str; 6] = ["Level", "Rise", "Fall", "Rise and fall", "Dip", "Pump on every beat"];
pub fn shape(i: usize, len: f64, hi: f64) -> Vec<Point> {
    let p = |t: f64, v: f64, c: f64| Point { t, v, c };
    match i {
        0 => vec![p(0.0, hi, 0.0), p(len, hi, 0.0)],
        1 => vec![p(0.0, 0.0, 0.0), p(len, hi, 0.0)],
        2 => vec![p(0.0, hi, 0.0), p(len, 0.0, 0.0)],
        3 => vec![p(0.0, 0.0, 0.0), p(len / 2.0, hi, 0.0), p(len, 0.0, 0.0)],
        4 => vec![p(0.0, hi, 0.0), p(len / 2.0, 0.0, 0.0), p(len, hi, 0.0)],
        _ => (0..(len.ceil() as usize).min(256)).flat_map(|b| { let b = b as f64; [p(b, 0.0, -0.35), p((b + 0.98).min(len), hi, 0.0)] }).collect(),
    }
}

/// One knob, and all the clips of the song that turn it.
pub struct Follow { pub def: &'static Def, clips: Vec<(f64, f64, f64, Vec<Point>)>, /** where the knob is, 0 to 1; none before the first block */ now: Option<f64>, sent: bool }
impl Follow {
    /// Between clips the knob stays where the last one left it. Before the first clip it waits where that one begins.
    pub fn at(&self, beat: f64) -> f64 {
        let on = self.clips.iter().rfind(|c| c.0 <= beat && beat < c.0 + c.1);
        let past = || self.clips.iter().filter(|c| c.0 <= beat).max_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        let Some((start, len, off, p)) = on.or_else(past).or(self.clips.first()) else { return 0.0 };
        height(p, (beat - start).clamp(0.0, *len) + off)
    }
    pub fn value(&self, beat: f64) -> f64 { self.def.from01(self.at(beat)) }
    /// Moves on to `beat`; tells the new value if the knob turned. Jumps are rounded off over a few milliseconds.
    pub(crate) fn step(&mut self, beat: f64) -> Option<f64> {
        let to = self.at(beat);
        let v = self.now.map_or(to, |n| if (to - n).abs() < 1e-4 { to } else { n + (to - n) * 0.3 });
        let same = self.sent && self.now == Some(v);
        (self.now, self.sent) = (Some(v), true);
        (!same).then(|| self.def.from01(v))
    }
    /// Goes on from where the knob was in an earlier plan.
    pub(crate) fn go_on(&mut self, old: &[Follow]) { if let Some(o) = old.iter().find(|o| o.def.k == self.def.k) { self.now = o.now; } }
}

impl Song {
    /// An effect by its id: its mixer track, and its place there.
    pub fn find_fx(&self, id: &str) -> Option<(usize, usize)> { self.mixer.iter().enumerate().find_map(|(i, m)| m.fx.iter().position(|f| f.id == id).map(|k| (i, k))) }
    /// The curves that turn the knobs of an effect while the song plays.
    pub fn follows(&self, f: &Fx) -> Vec<Follow> {
        if !self.song_mode() { return vec![]; }
        let mut out: Vec<Follow> = vec![];
        for c in &self.playlist.clips {
            if c.kind != "auto" || c.target != f.id || c.mute || c.points.is_empty() || self.playlist.tracks.get(c.track).is_some_and(|t| t.mute) { continue; }
            let Some(def) = knob(&f.kind, &c.param) else { continue };
            let k = out.iter().position(|o| o.def.k == def.k).unwrap_or_else(|| { out.push(Follow { def, clips: vec![], now: None, sent: false }); out.len() - 1 });
            out[k].clips.push((c.start, c.len, c.off, c.points.clone()));
        }
        for f in &mut out { f.clips.sort_by(|a, b| a.0.total_cmp(&b.0)); }
        out
    }
    /// Curves of effects that are gone go too.
    pub fn drop_curves(&mut self) {
        if !self.playlist.clips.iter().any(|c| c.kind == "auto") { return; }
        let (mixer, clips) = (&self.mixer, &mut self.playlist.clips);
        clips.retain(|c| c.kind != "auto" || mixer.iter().flat_map(|m| &m.fx).any(|f| f.id == c.target));
    }
    /// How high a track of the playlist is: tracks with curves need room to draw in.
    pub fn track_height(&self, k: usize) -> f32 {
        self.playlist.tracks.get(k).and_then(|t| t.h).map(|h| h.clamp(30.0, 400.0)).unwrap_or(if self.playlist.clips.iter().any(|c| c.track == k && c.kind == "auto") { 104.0 } else { 46.0 })
    }
    /// Puts a curve for a knob of an effect in the playlist: right under the track `under`, or else on the first empty one.
    /// Returns the new clip.
    pub fn add_curve(&mut self, fx: &str, param: &str, start: f64, len: f64, points: Vec<Point>, under: Option<usize>) -> Option<String> {
        let (i, k) = self.find_fx(fx)?;
        let f = &self.mixer[i].fx[k];
        knob(&f.kind, param)?;
        let name = f.label().to_string();
        let free = |d: &Song, k: usize| !d.playlist.clips.iter().any(|c| c.track == k && c.start < start + len - 1e-6 && start < c.start + c.len - 1e-6);
        let empty = |d: &Song, k: usize| !d.playlist.clips.iter().any(|c| c.track == k);
        let n = self.playlist.tracks.len();
        let same = self.playlist.clips.iter().find(|c| c.kind == "auto" && c.target == fx && c.param == param).map(|c| c.track).filter(|k| free(self, *k));
        let track = same.or_else(|| {
            let mut k = under? + 1;
            // below the curves that are there already
            while k < n && !empty(self, k) && self.playlist.clips.iter().all(|c| c.track != k || c.kind == "auto") { k += 1; }
            if k < n && empty(self, k) && self.playlist.tracks[k].name.starts_with("Track ") { return Some(k); }
            self.playlist.tracks.insert(k.min(n), Track { id: uid(), name: format!("Track {}", n + 1), ..Default::default() });
            for c in &mut self.playlist.clips { if c.track >= k { c.track += 1; } }
            Some(k.min(n))
        }).or_else(|| (0..n).find(|k| empty(self, *k))).unwrap_or_else(|| self.add_track());
        let t = &mut self.playlist.tracks[track];
        if t.name.starts_with("Track ") { t.name = name; }
        let c = Clip { id: uid(), track, kind: "auto".into(), target: fx.into(), param: param.into(), points, start, len, ..Default::default() };
        let id = c.id.clone();
        self.playlist.clips.push(c);
        self.mode = "song".into();
        Some(id)
    }
    /// Puts a new effect on the mixer track of a channel, and its curve under a clip, as long as the clip. Returns the
    /// curve, or none when the track is full.
    pub fn effect_with_curve(&mut self, clip: &str, channel: &str, f: Fx) -> Option<String> {
        let c = self.playlist.clips.iter().find(|c| c.id == clip)?.clone();
        // straight into the master means no track of its own: the effect would be on everything
        let i = match self.channel(channel)?.insert.filter(|i| *i > 0 && *i < self.mixer.len()) {
            Some(i) => i,
            None => { let i = self.free_insert(); let ch = self.channel_mut(channel)?; ch.insert = Some(i); let n = ch.name.chars().take(16).collect(); self.mixer[i].name = n; i }
        };
        if self.mixer[i].fx.len() >= SLOTS { return None; }
        let (id, d) = (f.id.clone(), first_knob(&f.kind));
        let usual = d.to01(d.def.as_f64().unwrap_or(d.max));
        let points = match d.k.as_str() {
            WET => shape(3, c.len, 1.0),
            "mix" => shape(3, c.len, usual.max(0.6)),
            // the sound opens up
            "freq" => vec![Point { t: 0.0, v: 0.3, c: 0.0 }, Point { t: c.len, v: 1.0, c: 0.0 }],
            _ => shape(1, c.len, 1.0),
        };
        self.mixer[i].fx.push(f);
        self.add_curve(&id, &d.k, c.start, c.len, points, Some(c.track))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(t: f64, v: f64, c: f64) -> Point { Point { t, v, c } }
    #[test]
    fn a_curve_goes_through_its_points_and_bends() {
        let v = [p(0.0, 0.0, 0.0), p(4.0, 1.0, 0.0), p(4.0, 0.5, 0.0), p(8.0, 0.5, 0.0)];
        for (t, h) in [(-1.0, 0.0), (0.0, 0.0), (2.0, 0.5), (4.0, 0.5), (3.999, 0.999), (9.0, 0.5)] { assert!((height(&v, t) - h).abs() < 1e-3, "{t}"); }
        for m in [0.1, 0.3, 0.5, 0.8] { let v = [p(0.0, 0.2, bend_through(m)), p(2.0, 0.9, 0.0)]; assert!((height(&v, 1.0) - (0.2 + 0.7 * m)).abs() < 1e-3, "{m}"); }
    }
    #[test]
    fn a_drawn_line_keeps_only_its_corners() {
        let v: Vec<Point> = (0..=100).map(|i| { let t = f64::from(i) / 10.0; p(t, if t < 5.0 { t / 5.0 } else { 2.0 - t / 5.0 }, 0.0) }).collect();
        assert_eq!(simpler(&v, 0.01).iter().map(|p| p.t).collect::<Vec<_>>(), [0.0, 5.0, 10.0]);
    }
    #[test]
    fn a_knob_stays_where_the_last_curve_left_it() {
        let mut d = Song::starter("t", 120.0);
        d.mixer[1].fx.push(Fx::new("filter"));
        let id = d.mixer[1].fx[0].id.clone();
        d.add_curve(&id, "freq", 4.0, 4.0, shape(1, 4.0, 1.0), None).unwrap();
        d.add_curve(&id, "freq", 12.0, 4.0, shape(2, 4.0, 0.5), None).unwrap();
        // both on one track, named after the effect
        assert_eq!((d.playlist.clips[0].track, d.playlist.clips[1].track, d.playlist.tracks[0].name.as_str()), (0, 0, "Musi Filter"));
        let f = d.follows(&d.mixer[1].fx[0]);
        for (b, v) in [(0.0, 0.0), (6.0, 0.5), (10.0, 1.0), (12.0, 0.5), (14.0, 0.25), (99.0, 0.0)] { assert!((f[0].at(b) - v).abs() < 1e-9, "{b}"); }
        d.playlist.clips[0].mute = true;
        assert_eq!(d.follows(&d.mixer[1].fx[0])[0].at(6.0), 0.5);
        d.mode = "pat".into();
        assert!(d.follows(&d.mixer[1].fx[0]).is_empty());
        d.mixer[1].fx.clear(); d.drop_curves();
        assert!(d.playlist.clips.is_empty());
    }
    #[test]
    fn an_effect_and_its_curve_lie_under_the_clip() {
        let mut d = Song::starter("t", 120.0);
        let (a, b, ch) = (d.patterns[0].id.clone(), d.patterns[1].id.clone(), d.channels[0].id.clone());
        let clip = d.place_pattern(&a, 4.0, 0).unwrap();
        d.place_pattern(&b, 0.0, 1);
        d.channels[0].insert = None;
        let c = d.effect_with_curve(&clip, &ch, Fx::new("reverb")).unwrap();
        let c = d.playlist.clips.iter().find(|x| x.id == c).unwrap().clone();
        assert_eq!((c.track, c.start, c.len, c.param.as_str()), (1, 4.0, 4.0, "mix"));
        assert_eq!(d.playlist.clips.iter().find(|x| x.target == b).unwrap().track, 2);
        assert_eq!(d.find_fx(&c.target).map(|x| x.0), d.channels[0].insert);
        // the next one goes under the first
        let e = d.effect_with_curve(&clip, &ch, Fx::new("filter")).unwrap();
        assert_eq!(d.playlist.clips.iter().find(|x| x.id == e).unwrap().track, 2);
        let s: Song = serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
        assert_eq!(s.playlist.clips.iter().find(|x| x.id == e).unwrap().points.len(), 2);
    }
    #[test]
    fn every_knob_goes_from_end_to_end() {
        for (k, _) in &crate::defs::defs().effects { for d in knobs(k) {
            for v in [d.min, d.max] { assert!((d.from01(d.to01(v)) - v).abs() < 1e-6 * d.max.abs().max(1.0), "{k} {}", d.k); }
            assert!(d.to01(d.def.as_f64().unwrap()).is_finite());
        } }
        assert!(knob("reverb", "decay").is_none());
    }
}
