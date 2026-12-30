//! The song document. Same JSON as Musi-Co 0.2 to 0.7 (format 2), so songs open in both. Fields this version does not
//! know are kept as they are and written back.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const FORMAT: u32 = 2;
pub const N_INSERTS: usize = 16;
pub const N_TRACKS: usize = 24;
/// Effects a mixer track can hold.
pub const SLOTS: usize = 25;
pub const COLORS: [&str; 10] = [
    "#FF5A3C", "#2FD3B5", "#E8B04B", "#8C9BFF", "#C98BFF", "#5BC0F8", "#F27BB0", "#9BD36A", "#F2994A", "#56CCF2",
];

pub type Params = Map<String, Value>;

/// A short random id, like the ones Musi-Co has always written.
pub fn uid() -> String {
    let mut b = [0u8; 4];
    let _ = getrandom::fill(&mut b);
    format!("{:08x}", u32::from_le_bytes(b))
}

/// Marks a song made, or once opened, by a version that evens out the recorded instruments ("Even level").
const EVEN: &str = "even_hits";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Song {
    pub format: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "d_bpm")]
    pub bpm: f64,
    #[serde(default = "d_sig")]
    pub sig: f64,
    #[serde(default)]
    pub version: u64,
    #[serde(default = "d_mode")]
    pub mode: String,
    #[serde(default)]
    pub channels: Vec<Channel>,
    #[serde(default)]
    pub patterns: Vec<Pattern>,
    #[serde(default)]
    pub mixer: Vec<Insert>,
    #[serde(default)]
    pub playlist: Playlist,
    #[serde(default)]
    pub current_pattern: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default = "d_vol")]
    pub vol: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub mute: bool,
    #[serde(default = "d_root")]
    pub root: i32,
    #[serde(default)]
    pub insert: Option<usize>,
    #[serde(default)]
    pub params: Params,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synth: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pattern {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<f64>,
    #[serde(default)]
    pub data: BTreeMap<String, Cell>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cell {
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A step is off, on, or on with its own velocity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Step {
    On(bool),
    Vel(f64),
    Empty(()),
}
impl Step {
    pub const OFF: Step = Step::On(false);
    pub fn vel(self) -> Option<f32> {
        match self {
            Step::On(true) => Some(100.0),
            Step::Vel(v) if v > 0.0 => Some(v as f32),
            _ => None,
        }
    }
    pub fn is_on(self) -> bool {
        self.vel().is_some()
    }
}

/// Start `s` and length `d` in beats, pitch `p` (MIDI), velocity `v`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub s: f64,
    pub d: f64,
    pub p: i32,
    #[serde(default = "d_vel")]
    pub v: f32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Insert {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vol_db: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub fx: Vec<Fx>,
    #[serde(default)]
    pub route: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub armed: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fx {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default = "d_true")]
    pub enabled: bool,
    #[serde(default = "d_mix")]
    pub mix: f32,
    #[serde(default)]
    pub params: Params,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Playlist {
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub clips: Vec<Clip>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Track {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mute: bool,
    /// Its height in the playlist, when it was changed by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f32>,
    /// Its label's colour ("#RRGGBB") and icon, when they were chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Takes of the microphone go here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub takes: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A point of a curve: beats since the curve began, height from 0 to 1, and how the line to the next point bends (-1 to 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub t: f64,
    pub v: f64,
    #[serde(default)]
    pub c: f64,
}

/// A pattern, a sound (its channel), or a curve that turns a knob of an effect: `kind` is "pattern", "audio" or "auto".
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    #[serde(default)]
    pub track: usize,
    pub kind: String,
    #[serde(rename = "ref")]
    pub target: String,
    pub start: f64,
    pub len: f64,
    /// Beats for a pattern or a curve, seconds for an audio clip.
    #[serde(default)]
    pub off: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dur_sec: Option<f64>,
    /// Of a curve: the knob it turns, and its points in order.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub param: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Point>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn d_bpm() -> f64 { 130.0 }
fn d_sig() -> f64 { 4.0 }
fn d_mode() -> String { "pat".into() }
fn d_vol() -> f32 { 0.78 }
fn d_root() -> i32 { 60 }
fn d_vel() -> f32 { 100.0 }
fn d_true() -> bool { true }
fn d_mix() -> f32 { 1.0 }

pub fn color_at(i: usize) -> String {
    COLORS[i % COLORS.len()].to_string()
}

impl Insert {
    pub fn new(i: usize) -> Self {
        Insert { id: uid(), name: if i == 0 { "Master".into() } else { format!("Insert {i}") }, route: Some(0), ..Default::default() }
    }
}

impl Fx {
    /// What the person calls it: a plugin's own name, or its label in Musi-Co.
    pub fn label(&self) -> &str {
        if self.kind == "vst" { return self.extra.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("VST3 plugin"); }
        crate::defs::effect(&self.kind).map_or("Unknown effect", |u| &u.label)
    }
    pub fn plugin(path: &str, name: &str) -> Self {
        let mut f = Fx::new("vst");
        f.extra = plugin(path, name);
        f.extra.insert("name".into(), name.into());
        f
    }
    pub fn new(kind: &str) -> Self {
        Fx { id: uid(), kind: kind.into(), enabled: true, mix: 1.0, params: Map::new(), extra: Map::new() }
    }
}

/// How a song names a plugin, in a channel or an effect.
pub fn plugin(path: &str, name: &str) -> Map<String, Value> { [("path", path.into()), ("plugin_name", name.into()), ("state", Value::Null)].map(|(k, v): (&str, Value)| (k.to_string(), v)).into_iter().collect() }

/// What a new channel is made of.
pub enum NewChannel<'a> {
    Sampler(&'a str),
    Synth(&'a str, &'a str),
    Audio(&'a str),
    /// A plugin: its file and its name in there.
    Plugin(&'a str, &'a str),
}

impl Song {
    /// A song with nothing in the rack, and one empty pattern.
    pub fn new(name: &str, bpm: f64) -> Song {
        let mut d = Song {
            format: FORMAT,
            id: String::new(),
            name: name.into(),
            bpm,
            sig: 4.0,
            version: 0,
            mode: "pat".into(),
            channels: vec![],
            patterns: vec![],
            mixer: (0..=N_INSERTS).map(Insert::new).collect(),
            playlist: Playlist {
                tracks: (1..=N_TRACKS).map(|i| Track { id: uid(), name: format!("Track {i}"), ..Default::default() }).collect(),
                ..Default::default()
            },
            current_pattern: String::new(),
            extra: Map::from_iter([(EVEN.to_string(), Value::Bool(true))]),
        };
        d.current_pattern = d.add_pattern(None);
        d
    }
    /// What a new project starts with: the four basic drums in the rack, and no steps yet.
    pub fn with_drums(name: &str, bpm: f64) -> Song {
        let mut d = Song::new(name, bpm);
        for (n, s) in [("Kick", "Kick"), ("Snare", "Snare"), ("Hi-Hat", "Hat"), ("Clap", "Clap")] { d.add_channel(n, NewChannel::Sampler(&format!("pack:Musi Trap/{s}.wav"))); }
        d
    }
    /// A song from before "Even level" keeps its sound: the recorded instruments it already has stay as loud, note by note, as they were mixed.
    pub fn keep_old_levels(&mut self) {
        if self.extra.insert(EVEN.into(), Value::Bool(true)).is_some() { return; }
        for c in &mut self.channels { if c.kind == "synth" && c.synth.as_deref() == Some("real") { c.params.entry("even".to_string()).or_insert(0.into()); } }
    }
    /// A song with a drum kit and four beats, for the tests.
    pub fn starter(name: &str, bpm: f64) -> Song {
        let mut d = Song::new(name, bpm);
        d.patterns.clear();
        let mut ids = BTreeMap::new();
        for (n, s) in [("Kick", "Kick"), ("Clap", "Clap"), ("Hat", "Hat"), ("Snare", "Snare"), ("Open Hat", "Hat Open")] {
            ids.insert(n, d.add_channel(n, NewChannel::Sampler(&format!("pack:Musi Trap/{s}.wav"))));
        }
        let beats: [(&str, &[(&str, &str)]); 4] = [
            ("Beat 1 · Basic", &[("Kick", "x.......x......."), ("Snare", "....x.......x..."), ("Hat", "x.x.x.x.x.x.x.x.")]),
            ("Beat 2 · Trap", &[("Kick", "x......x..x....."), ("Clap", "....x.......x..."), ("Hat", "xxxxxxxxxxxxxxxx"), ("Open Hat", "..............x.")]),
            ("Beat 3 · Boom Bap", &[("Kick", "x......x.x......"), ("Snare", "....x.......x..."), ("Hat", "x.x.x.x.x.x.x.x."), ("Open Hat", "...............x")]),
            ("Beat 4 · House", &[("Kick", "x...x...x...x..."), ("Clap", "....x.......x..."), ("Hat", "..x...x...x...x."), ("Open Hat", "..x...x...x...x.")]),
        ];
        for (name, rows) in beats {
            let id = d.add_pattern(Some(name));
            let p = d.pattern_mut(&id).unwrap();
            for (ch, row) in rows {
                p.data.insert(ids[ch].clone(), Cell { steps: steps_from(row), ..Default::default() });
            }
        }
        d.current_pattern = d.patterns[0].id.clone();
        d
    }

    /// Repairs what a damaged or hand-edited file could miss, so the rest of the app can rely on it.
    pub fn normalize(&mut self) {
        if !(self.bpm.is_finite() && self.bpm >= 10.0) { self.bpm = 130.0; }
        self.bpm = self.bpm.min(999.0);
        if !(self.sig.is_finite() && self.sig >= 1.0) { self.sig = 4.0; }
        if self.mixer.is_empty() { self.mixer.push(Insert::new(0)); }
        if self.patterns.is_empty() { self.add_pattern(None); }
        if self.pattern(&self.current_pattern).is_none() { self.current_pattern = self.patterns[0].id.clone(); }
        let n = self.mixer.len();
        for (i, m) in self.mixer.iter_mut().enumerate() {
            if m.route.is_some_and(|r| r >= n || r == i) { m.route = Some(0); }
        }
        for c in &mut self.channels {
            if c.insert.is_some_and(|i| i >= n) { c.insert = Some(0); }
        }
        for p in &mut self.patterns {
            for c in p.data.values_mut() {
                c.notes.retain(|n| n.s.is_finite() && n.d.is_finite() && n.s >= 0.0 && n.d > 0.0);
            }
        }
        self.playlist.clips.retain(|c| c.start.is_finite() && c.len.is_finite() && c.off.is_finite() && c.len > 0.0 && c.start >= 0.0);
        for c in &mut self.playlist.clips {
            c.points.retain(|p| p.t.is_finite() && p.v.is_finite() && p.c.is_finite());
            for p in &mut c.points { (p.v, p.c) = (p.v.clamp(0.0, 1.0), p.c.clamp(-1.0, 1.0)); }
            c.points.sort_by(|a, b| a.t.total_cmp(&b.t));
        }
        let need = self.playlist.clips.iter().map(|c| c.track.min(511) + 1).max().unwrap_or(0).max(1);
        while self.playlist.tracks.len() < need { self.add_track(); }
    }

    pub fn add_track(&mut self) -> usize {
        let i = self.playlist.tracks.len();
        self.playlist.tracks.push(Track { id: uid(), name: format!("Track {}", i + 1), ..Default::default() });
        i
    }

    /// A new track in the place of track `k`, which moves down with everything below it.
    pub fn insert_track(&mut self, k: usize) {
        let n = self.add_track();
        let t = self.playlist.tracks.remove(n);
        self.playlist.tracks.insert(k, t);
        for c in &mut self.playlist.clips { if c.track >= k { c.track += 1; } }
    }

    pub fn channel(&self, id: &str) -> Option<&Channel> { self.channels.iter().find(|c| c.id == id) }
    pub fn channel_mut(&mut self, id: &str) -> Option<&mut Channel> { self.channels.iter_mut().find(|c| c.id == id) }
    pub fn pattern(&self, id: &str) -> Option<&Pattern> { self.patterns.iter().find(|p| p.id == id) }
    pub fn pattern_mut(&mut self, id: &str) -> Option<&mut Pattern> { self.patterns.iter_mut().find(|p| p.id == id) }
    pub fn cur(&self) -> &Pattern { self.pattern(&self.current_pattern).unwrap_or(&self.patterns[0]) }
    pub fn cur_mut(&mut self) -> &mut Pattern {
        let i = self.patterns.iter().position(|p| p.id == self.current_pattern).unwrap_or(0);
        &mut self.patterns[i]
    }
    pub fn song_mode(&self) -> bool { self.mode == "song" }

    pub fn free_insert(&mut self) -> usize {
        for i in 1..self.mixer.len() {
            if !self.channels.iter().any(|c| c.insert == Some(i)) { return i; }
        }
        self.mixer.push(Insert::new(self.mixer.len()));
        self.mixer.len() - 1
    }

    /// Something other than takes of the microphone goes through this mixer track: an instrument, a sound, another track.
    pub fn insert_in_use(&self, i: usize) -> bool {
        let take = |c: &Channel| c.kind == "audio" && c.file.as_deref().is_some_and(|f| f.ends_with("_Recording.wav"));
        self.channels.iter().any(|c| c.insert == Some(i) && !take(c)) || self.mixer.iter().any(|m| m.route == Some(i))
    }
    /// The mixer track for takes: the one named "Vocals", or else the one of the earlier takes, or else one that nothing uses and that has no effects.
    pub fn insert_for_takes(&self) -> Option<usize> {
        let free = || (1..self.mixer.len()).filter(|i| !self.insert_in_use(*i));
        free().find(|i| self.mixer[*i].name == "Vocals").or_else(|| free().find(|i| self.channels.iter().any(|c| c.insert == Some(*i)))).or_else(|| free().find(|i| self.mixer[*i].fx.is_empty()))
    }

    pub fn add_channel(&mut self, name: &str, what: NewChannel) -> String {
        let ins = self.free_insert();
        let mut c = Channel {
            id: uid(), name: name.into(), color: color_at(self.channels.len()), vol: 0.78, root: 60, insert: Some(ins), ..Default::default()
        };
        match what {
            NewChannel::Sampler(s) => { c.kind = "sampler".into(); c.sample = Some(s.into()); }
            NewChannel::Synth(s, p) => { c.kind = "synth".into(); c.synth = Some(s.into()); c.preset = Some(p.into()); }
            NewChannel::Audio(f) => { c.kind = "audio".into(); c.file = Some(f.into()); }
            NewChannel::Plugin(path, n) => { c.kind = "vst".into(); c.extra = plugin(path, n); }
        }
        let m = &mut self.mixer[ins];
        if m.name.starts_with("Insert ") { m.name = name.chars().take(16).collect(); }
        let id = c.id.clone();
        self.channels.push(c);
        id
    }

    pub fn delete_channel(&mut self, id: &str) {
        self.channels.retain(|c| c.id != id);
        for p in &mut self.patterns { p.data.remove(id); }
        self.playlist.clips.retain(|c| !(c.kind == "audio" && c.target == id));
    }

    pub fn add_pattern(&mut self, name: Option<&str>) -> String {
        let n = self.patterns.len();
        let p = Pattern { id: uid(), name: name.map(str::to_string).unwrap_or_else(|| format!("Pattern {}", n + 1)), color: color_at(n), ..Default::default() };
        let id = p.id.clone();
        self.patterns.push(p);
        id
    }

    pub fn delete_pattern(&mut self, id: &str) {
        if self.patterns.len() < 2 { return; }
        self.patterns.retain(|p| p.id != id);
        self.playlist.clips.retain(|c| !(c.kind == "pattern" && c.target == id));
        if self.current_pattern == id { self.current_pattern = self.patterns[0].id.clone(); }
    }

    /// The parts of a MIDI file in a new pattern: a piano or bass for every tune, and drums from the packs. Returns the first channel.
    pub fn add_midi(&mut self, name: &str, t: crate::midifile::Tune) -> String {
        let pat = self.add_pattern(Some(name));
        let end = t.parts.iter().flat_map(|p| &p.notes).map(|n| n.s + n.d).fold(0.0, f64::max);
        let mut first = None;
        for p in t.parts {
            let mut put = |d: &mut Song, id: String, notes: Vec<Note>| { if let Some(x) = d.pattern_mut(&pat) { x.data.entry(id.clone()).or_default().notes = notes; } first.get_or_insert(id); };
            if p.drums {
                let mut kit: BTreeMap<&str, Vec<Note>> = BTreeMap::new();
                for n in p.notes { let k = match n.p { 35 | 36 => "Kick", 37 | 38 | 40 => "Snare", 39 => "Clap", 46 | 51 | 59 => "Hat Open", 49 | 52 | 55 | 57 => "Crash", 41 | 43 | 45 | 47 | 48 | 50 => "Tom Hi", 56 | 75..=77 => "Perc", _ => "Hat" }; kit.entry(k).or_default().push(Note { p: 60, d: n.d.max(0.25), ..n }); }
                for (k, v) in kit { let id = self.add_channel(k, NewChannel::Sampler(&format!("pack:Musi {}/{k}.wav", if matches!(k, "Crash" | "Tom Hi") { "Rock" } else { "Trap" }))); put(self, id, v); }
            } else {
                let mid = p.notes.iter().map(|n| n.p).sum::<i32>() / p.notes.len().max(1) as i32;
                let id = self.add_channel(&p.name, if mid < 47 { NewChannel::Synth("osc3", "Sub Bass") } else { NewChannel::Synth("keys", "Electric Piano") });
                put(self, id, p.notes);
            }
        }
        let bars = (end / self.sig - 1e-6).ceil().max(1.0);
        if let Some(p) = self.pattern_mut(&pat) { p.bars = Some(bars); }
        self.current_pattern = pat;
        first.unwrap_or_default()
    }

    /// Takes a pattern apart: a new one for every channel that plays in it. Where it lies in the playlist, the new ones
    /// lie together, each on a track of its own (`below`: right under the first, or else after the last track), and the
    /// first stays where it was. Returns the new patterns.
    pub fn split_pattern(&mut self, id: &str, below: bool) -> Vec<String> {
        let Some(p) = self.pattern(id).cloned() else { return vec![] };
        let parts: Vec<(&Channel, &Cell)> = self.channels.iter().filter_map(|c| Some((c, p.data.get(&c.id)?))).filter(|(_, c)| !c.notes.is_empty() || c.steps.iter().any(|s| s.is_on())).collect();
        if parts.len() < 2 { return vec![]; }
        let bars = self.pattern_beats(&p) / self.sig;
        let new: Vec<Pattern> = parts.iter().map(|(ch, c)| Pattern { id: uid(), name: format!("{} · {}", p.name, ch.name), color: ch.color.clone(), bars: Some(bars), data: [(ch.id.clone(), (*c).clone())].into(), extra: p.extra.clone() }).collect();
        let names: Vec<String> = parts.iter().map(|x| x.0.name.clone()).collect();
        let ids: Vec<String> = new.iter().map(|p| p.id.clone()).collect();
        let at = self.patterns.iter().position(|x| x.id == id).unwrap_or(0);
        self.patterns.splice(at..=at, new);
        if self.current_pattern == id { self.current_pattern.clone_from(&ids[0]); }
        let mine = |c: &Clip| c.kind == "pattern" && c.target == id;
        let mut lines: Vec<usize> = self.playlist.clips.iter().filter(|c| mine(c)).map(|c| c.track).collect();
        lines.sort_unstable(); lines.dedup();
        // from the bottom up, so the tracks above keep their places
        for line in lines.into_iter().rev() {
            let first = if below { line + 1 } else { self.playlist.tracks.iter().enumerate().rposition(|(i, t)| !t.name.starts_with("Track ") || self.playlist.clips.iter().any(|c| c.track == i)).map_or(0, |i| i + 1).max(line + 1) };
            for (k, n) in names.iter().enumerate().skip(1) {
                let t = Track { id: uid(), name: n.clone(), ..Default::default() };
                let to = first + k - 1;
                if below || to >= self.playlist.tracks.len() { self.playlist.tracks.insert(to.min(self.playlist.tracks.len()), t); if below { for c in &mut self.playlist.clips { if c.track >= to { c.track += 1; } } } } else { self.playlist.tracks[to] = t; }
            }
            if let Some(t) = self.playlist.tracks.get_mut(line) && t.name.starts_with("Track ") { t.name.clone_from(&names[0]); }
            let old: Vec<Clip> = self.playlist.clips.iter().filter(|c| mine(c) && c.track == line).cloned().collect();
            self.playlist.clips.retain(|c| !(mine(c) && c.track == line));
            for c in old { for (k, i) in ids.iter().enumerate() { self.playlist.clips.push(Clip { id: uid(), target: i.clone(), track: if k == 0 { line } else { first + k - 1 }, ..c.clone() }); } }
        }
        ids
    }

    /// Length of a pattern in beats: whole bars, at least one.
    pub fn pattern_beats(&self, p: &Pattern) -> f64 {
        let mut end = 4f64.max(p.bars.unwrap_or(0.0) * self.sig);
        for c in p.data.values() {
            if let Some(i) = c.steps.iter().rposition(|s| s.is_on()) { end = end.max((i + 1) as f64 / 4.0); }
            for n in &c.notes { end = end.max(n.s + n.d); }
        }
        self.sig.max((end / self.sig - 1e-6).ceil() * self.sig)
    }

    pub fn song_beats(&self) -> f64 {
        let end = self.playlist.clips.iter().map(|c| c.start + c.len).fold(0.0, f64::max);
        self.sig.max((end / self.sig - 1e-6).ceil() * self.sig)
    }

    pub fn track_free_at(&mut self, start: f64, len: f64) -> usize {
        for i in 0..self.playlist.tracks.len() {
            if !self.playlist.clips.iter().any(|c| c.track == i && c.start < start + len - 1e-6 && start < c.start + c.len - 1e-6) { return i; }
        }
        self.add_track()
    }

    /// Moves track `k`, with its clips, to the line above track `gap` (the number of tracks: below the last one).
    pub fn move_track(&mut self, k: usize, gap: usize) {
        if k >= self.playlist.tracks.len() { return; }
        let to = if gap > k { gap - 1 } else { gap }.min(self.playlist.tracks.len() - 1);
        let t = self.playlist.tracks.remove(k);
        self.playlist.tracks.insert(to, t);
        for c in &mut self.playlist.clips {
            if c.track == k { c.track = to; } else if c.track > k && c.track <= to { c.track -= 1; } else if c.track < k && c.track >= to { c.track += 1; }
        }
    }

    /// Takes a track out, with the clips on it. The last one stays.
    pub fn delete_track(&mut self, k: usize) {
        if k >= self.playlist.tracks.len() || self.playlist.tracks.len() < 2 { return; }
        self.playlist.tracks.remove(k);
        self.playlist.clips.retain(|c| c.track != k);
        for c in &mut self.playlist.clips { if c.track > k { c.track -= 1; } }
    }

    /// The clips from one to another: in time between the two, and on their tracks and those between them.
    pub fn clips_between(&self, a: &str, b: &str) -> Vec<String> {
        let get = |id: &str| self.playlist.clips.iter().find(|c| c.id == id);
        let (Some(a), Some(b)) = (get(a), get(b)) else { return vec![] };
        let (from, to) = (a.start.min(b.start), (a.start + a.len).max(b.start + b.len));
        let on = a.track.min(b.track)..=a.track.max(b.track);
        self.playlist.clips.iter().filter(|c| on.contains(&c.track) && c.start < to - 1e-6 && c.start + c.len > from + 1e-6).map(|c| c.id.clone()).collect()
    }

    /// The track for a take of the microphone, never one that holds the music: the track of the earlier takes while it is
    /// free there, or else an empty one below everything, or else a new one. A muted track is left alone: the take would be silent.
    pub fn track_for_take(&mut self, start: f64, len: f64) -> usize {
        let on = |i: usize| self.playlist.clips.iter().filter(move |c| c.track == i);
        let tracks = &self.playlist.tracks;
        let mine = |i: usize| tracks[i].takes && on(i).all(|c| c.kind == "audio");
        let free = |i: usize| on(i).all(|c| c.start >= start + len - 1e-6 || start >= c.start + c.len - 1e-6);
        if let Some(i) = (0..tracks.len()).find(|i| mine(*i) && !tracks[*i].mute && free(*i)) { return i; }
        let last = (0..tracks.len()).rev().find(|i| mine(*i) && on(*i).next().is_some());
        let below = self.playlist.clips.iter().map(|c| c.track + 1).max().unwrap_or(0);
        let empty = (below..tracks.len()).find(|i| !tracks[*i].mute);
        let i = match (last, empty) {
            // the takes stay together
            (Some(k), _) => { self.insert_track(k + 1); k + 1 }
            (None, Some(i)) => i,
            (None, None) => self.add_track(),
        };
        let name = (1..).map(|n| if n == 1 { "Vocals".to_string() } else { format!("Vocals {n}") }).find(|n| self.playlist.tracks.iter().all(|t| t.name != *n)).unwrap_or_default();
        let t = &mut self.playlist.tracks[i];
        t.takes = true;
        // a name given by hand stays
        if t.name.is_empty() || t.name.strip_prefix("Track ").is_some_and(|n| n.parse::<u32>().is_ok()) { t.name = name; }
        i
    }

    /// Puts an audio file in the playlist as a new channel and clip.
    pub fn add_audio(&mut self, file: &str, name: &str, start: f64, dur_sec: f64, insert: Option<usize>, track: Option<usize>) -> String {
        let ch = self.add_channel(name, NewChannel::Audio(file));
        if let Some(i) = insert.filter(|i| *i < self.mixer.len()) { self.channel_mut(&ch).unwrap().insert = Some(i); }
        let len = (dur_sec * self.bpm / 60.0).max(0.01);
        let track = track.unwrap_or_else(|| self.track_free_at(start, len));
        self.playlist.clips.push(Clip { id: uid(), track, kind: "audio".into(), target: ch.clone(), start, len, dur_sec: Some(dur_sec), ..Default::default() });
        ch
    }

    pub fn place_pattern(&mut self, id: &str, start: f64, track: usize) -> Option<String> {
        let len = self.pattern_beats(self.pattern(id)?);
        while track >= self.playlist.tracks.len() { self.add_track(); }
        let c = Clip { id: uid(), track, kind: "pattern".into(), target: id.into(), start, len, ..Default::default() };
        let cid = c.id.clone();
        self.playlist.clips.push(c);
        Some(cid)
    }
}

pub fn steps_from(s: &str) -> Vec<Step> {
    s.chars().filter(|c| !c.is_whitespace()).map(|c| Step::On(c != '.')).collect()
}

pub fn note_name(p: i32) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[p.rem_euclid(12) as usize], p.div_euclid(12))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pattern_comes_apart_and_plays_the_same() {
        for below in [true, false] {
            let mut d = Song::starter("t", 120.0);
            let (a, b) = (d.patterns[1].id.clone(), d.patterns[0].id.clone());
            for (p, at, t) in [(&a, 0.0, 0), (&a, 8.0, 0), (&b, 0.0, 1), (&a, 4.0, 2)] { d.place_pattern(p, at, t); }
            d.playlist.tracks[1].name = "Mine".into();
            d.current_pattern = a.clone();
            d.mode = "song".into();
            let what = |d: &Song| { let mut v: Vec<(i64, u32)> = crate::plan::events(d).iter().map(|e| ((e.beat * 96.0) as i64, e.ch)).collect(); v.sort_unstable(); v };
            let before = what(&d);
            let ids = d.split_pattern(&a, below);
            assert_eq!(ids.len(), 4);
            assert_eq!(what(&d), before);
            assert!(d.pattern(&a).is_none() && d.current_pattern == ids[0]);
            // every clip of a track belongs to one pattern, and nothing lies on top of anything
            for (i, x) in d.playlist.clips.iter().enumerate() { for y in &d.playlist.clips[i + 1..] { assert!(x.track != y.track || x.start >= y.start + y.len || y.start >= x.start + x.len, "{below}"); } }
            let other = d.playlist.clips.iter().find(|c| c.target == b).unwrap();
            assert_eq!(d.playlist.tracks[other.track].name, "Mine");
        }
    }
    #[test]
    fn takes_have_tracks_of_their_own() {
        let mut d = Song::new("t", 120.0);
        d.playlist = Default::default();
        let beat = d.patterns[0].id.clone();
        for (k, at) in [(0, 16.0), (1, 0.0)] { d.place_pattern(&beat, at, k); }
        d.playlist.tracks[0].name = "Drums".into();
        d.playlist.tracks[1].name = "Bass".into();
        // the drums are silent at the beginning, and still the take is not put there
        let take = |d: &mut Song, at: f64| { let t = d.track_for_take(at, 8.0); d.add_audio("media:v.wav", "Recording", at, 4.0, None, Some(t)); t };
        assert_eq!(take(&mut d, 0.0), 2);
        assert_eq!(d.playlist.tracks[2].name, "Vocals");
        // later in the song: the same track. Over the first one: the track under it, and what was there moves down
        assert_eq!(take(&mut d, 8.0), 2);
        let c = d.add_track();
        d.playlist.tracks[c].name = "Curve".into();
        d.place_pattern(&beat, 0.0, c);
        assert_eq!(take(&mut d, 4.0), 3);
        assert_eq!(d.playlist.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Drums", "Bass", "Vocals", "Vocals 2", "Curve"]);
        assert_eq!(d.playlist.clips.iter().find(|c| c.target == beat && c.track > 1).unwrap().track, 4);
        // a muted track would swallow the take
        d.playlist.tracks[2].mute = true;
        assert_eq!(take(&mut d, 40.0), 3);
        // the mark is kept in the file
        let d: Song = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert!(d.playlist.tracks[2].takes && !d.playlist.tracks[0].takes);
    }
    #[test]
    fn tracks_move_and_go_with_their_clips() {
        let mut d = Song::new("t", 120.0);
        d.playlist = Default::default();
        let beat = d.patterns[0].id.clone();
        for (k, n) in ["a", "b", "c", "d"].iter().enumerate() { d.place_pattern(&beat, k as f64 * 4.0, k); d.playlist.tracks[k].name = n.to_string(); }
        // every clip still lies on the track it was put on
        let look = |d: &Song| { let mut v: Vec<(i64, String)> = d.playlist.clips.iter().map(|c| (c.start as i64 / 4, d.playlist.tracks[c.track].name.clone())).collect(); v.sort(); (d.playlist.tracks.iter().map(|t| t.name.as_str()).collect::<String>(), v.into_iter().map(|x| x.1).collect::<String>()) };
        for (k, gap, want) in [(0, 3, "bcad"), (3, 0, "dbca"), (1, 1, "dbca"), (1, 2, "dbca"), (0, 4, "bcad")] { d.move_track(k, gap); assert_eq!(look(&d), (want.to_string(), "abcd".to_string())); }
        d.delete_track(1);
        assert_eq!(look(&d), ("bad".into(), "abd".into()));
    }
    #[test]
    fn a_range_of_clips() {
        let mut d = Song::new("t", 120.0);
        d.playlist = Default::default();
        let beat = d.patterns[0].id.clone();
        let mut put = |at: f64, k: usize| d.place_pattern(&beat, at, k).unwrap();
        let v = [put(0.0, 0), put(4.0, 0), put(8.0, 0), put(12.0, 0), put(4.0, 1), put(4.0, 2)];
        assert_eq!(d.clips_between(&v[0], &v[2]), v[0..3]);
        assert_eq!(d.clips_between(&v[2], &v[0]), v[0..3]);
        assert_eq!(d.clips_between(&v[1], &v[4]), [v[1].clone(), v[4].clone()]);
    }
    #[test]
    fn a_take_does_not_go_through_the_bass() {
        let mut d = Song::new("t", 120.0);
        d.channels.clear();
        d.mixer = (0..4).map(Insert::new).collect();
        d.add_audio("media:bass.wav", "Bass", 0.0, 4.0, Some(1), None);
        d.mixer[1].route = Some(2);
        assert_eq!(d.insert_for_takes(), Some(3));
        d.add_audio("media:x_Recording.wav", "Mine", 0.0, 4.0, Some(3), None);
        assert_eq!(d.insert_for_takes(), Some(3));
        d.add_audio("media:s.wav", "Sax", 0.0, 4.0, Some(3), None);
        assert_eq!(d.insert_for_takes(), None);
    }
    #[test]
    fn a_take_uses_the_empty_track_made_for_it() {
        let mut d = Song::new("t", 120.0);
        d.playlist = Default::default();
        let beat = d.patterns[0].id.clone();
        d.place_pattern(&beat, 16.0, 0);
        let t = d.add_track();
        d.playlist.tracks[t].name = "My rap".into();
        assert_eq!(d.track_for_take(0.0, 8.0), t);
        assert_eq!((d.playlist.tracks.len(), d.playlist.tracks[t].name.as_str()), (2, "My rap"));
    }
    #[test]
    fn a_midi_file_becomes_a_pattern() {
        let mut d = Song::new("t", 120.0);
        let n = |s: f64, p: i32| Note { s, d: 0.5, p, v: 100.0, ..Default::default() };
        let part = |name: &str, drums, notes| crate::midifile::Part { name: name.into(), drums, notes };
        let first = d.add_midi("Tune", crate::midifile::Tune { bpm: None, parts: vec![part("Lead", false, vec![n(0.0, 72), n(6.0, 74)]), part("Drums", true, vec![n(0.0, 36), n(1.0, 38), n(2.0, 36), n(3.0, 49)])] });
        assert_eq!(d.channel(&first).unwrap().name, "Lead");
        assert_eq!((d.cur().name.as_str(), d.pattern_beats(d.cur()), d.cur().data.len()), ("Tune", 8.0, 4));
        for c in &d.channels { if let Some(s) = &c.sample { let (p, n) = s.trim_start_matches("pack:").split_once('/').unwrap(); assert!(crate::packs::make(p, n.trim_end_matches(".wav")).is_some(), "{s}"); } }
        assert_eq!(crate::plan::events(&d).len(), 6);
    }
}
