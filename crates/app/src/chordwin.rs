//! Chords: the window that makes progressions, the stamp of the piano roll, and the name of the chord that sounds.
use crate::app::App;
use crate::look::*;
use crate::menus::header;
use crate::widgets::*;
use crate::windows::Win;
use eframe::egui::*;
use musico_core::chords::{self, Chord, Key as Tone, RHYTHMS};
use musico_core::model::*;

const LEN: [(f64, &str); 4] = [(1.0, "1 beat"), (2.0, "2 beats"), (4.0, "4 beats"), (8.0, "8 beats")];

pub struct Maker { from: usize, tone: Option<Tone>, count: usize, len: usize, octave: i32, daring: f32, seed: u64, turn: u64, how: usize, bass: bool, typed: String, list: Vec<Chord>, bad: Option<String>, stale: bool,
    /// What is being heard: when it began, how long each chord lasts, the chords as keys, the one now.
    heard: Option<(f64, f64, Vec<Vec<i32>>, usize)>,
    /// What the stamp put down last: into which pattern and channel, from which notes, and the turn.
    stamp: Option<(String, String, Vec<Note>, Vec<Note>, u64)> }
impl Default for Maker { fn default() -> Self { Maker { from: 0, tone: None, count: 4, len: 2, octave: 5, daring: 0.25, seed: 1, turn: 0, how: 0, bass: false, typed: "Am F C G".into(), list: vec![], bad: None, stale: true, heard: None, stamp: None } } }

/// Channels that play a tune, not drums.
fn tuned(c: &Channel) -> bool { match c.kind.as_str() { "audio" => false, "sampler" => c.params.get("track").is_some_and(|v| v.as_f64() == Some(1.0)) || c.preset.as_deref().is_some_and(|p| p != "One shot" && p != "Reverse swell"), _ => c.synth.as_deref() != Some("membrane") } }

impl App {
    /// The keys that sound now: the ones held, and what the song plays.
    fn sounding(&self) -> Vec<i32> {
        let s = self.doc.song();
        let mut v: Vec<i32> = self.held.values().map(|v| v.1).chain(self.midi.held()).chain(self.maker.heard.iter().flat_map(|h| h.2[h.3].clone())).collect();
        if !self.playing() { return v; }
        let pos = self.pos();
        let mut add = |p: &Pattern, at: f64| for (id, c) in &p.data { if s.channel(id).is_some_and(|c| !c.mute && tuned(c)) { v.extend(c.notes.iter().filter(|n| n.s <= at + 1e-6 && at < n.s + n.d).map(|n| n.p)); } };
        if s.song_mode() {
            for c in s.playlist.clips.iter().filter(|c| c.kind == "pattern" && !c.mute && c.start <= pos && pos < c.start + c.len) { if let Some(p) = s.pattern(&c.target) { add(p, (pos - c.start + c.off).rem_euclid(s.pattern_beats(p))); } }
        } else { add(s.cur(), pos.rem_euclid(s.pattern_beats(s.cur()))); }
        v
    }
    /// The name of the chord that sounds, at the right end of the song's line. A click opens the chord window.
    pub fn chord_badge(&mut self, ui: &mut Ui, r: Rect) {
        let t = th();
        let now = chords::name(&self.sounding());
        let mem = Id::unique("chordname");
        let time = ui.input(|i| i.time);
        // it stays a moment, so it can be read
        if let Some(n) = &now { ui.data_mut(|d| d.insert_temp(mem, (n.clone(), time))); }
        let was = ui.data(|d| d.get_temp::<(String, f64)>(mem)).filter(|w| time - w.1 < 1.2);
        let x = ui.interact(r, ui.scope_id().with("chord"), Sense::click()).on_hover_text("The chord that sounds now. When it could have two names, the lowest note is the root. Click for the chord window");
        ui.painter().rect_filled(r, 5, t.meter);
        match &was { Some((n, _)) => { put_in(ui.painter(), r.shrink2(vec2(4.0, 0.0)), Align::Center, n, mono(12.5), if now.is_some() { t.lcd } else { t.dim }); } None => { put_in(ui.painter(), r, Align::Center, "chord", ui_font(10.5), if x.hovered() { t.text } else { t.dim }); } }
        if x.clicked() { self.toggle(Win::Chords); }
    }

    /// The notes a chord should suit: the selected ones, or else every tune of the pattern.
    fn tune_notes(&self) -> Vec<Note> {
        let s = self.doc.song();
        let own = s.cur().data.get(&self.ch).map(|c| c.notes.as_slice()).unwrap_or(&[]);
        if !self.roll.sel.is_empty() { return own.iter().enumerate().filter(|(i, _)| self.roll.sel.contains(i)).map(|x| x.1.clone()).collect(); }
        if !own.is_empty() { return own.to_vec(); }
        s.cur().data.iter().filter(|(id, _)| s.channel(id).is_some_and(tuned)).flat_map(|(_, c)| c.notes.clone()).collect()
    }
    fn tone_of_song(&self) -> Tone {
        let s = self.doc.song();
        chords::key_of(s.patterns.iter().flat_map(|p| p.data.iter().filter(|(id, _)| s.channel(id).is_some_and(tuned)).flat_map(|(_, c)| &c.notes))).unwrap_or(Tone { root: 9, minor: true })
    }

    /// Puts chords that suit the tune under it. Again: other chords instead of the last ones.
    pub fn stamp_chords(&mut self) {
        let (pat, ch) = (self.doc.song().current_pattern.clone(), self.ch.clone());
        let all = self.doc.song().cur().data.get(&ch).map(|c| c.notes.clone()).unwrap_or_default();
        let same = |a: &Note, b: &Note| a.p == b.p && (a.s - b.s).abs() < 1e-6 && (a.d - b.d).abs() < 1e-6;
        let again = self.maker.stamp.take().filter(|(p, c, put, ..)| *p == pat && *c == ch && !put.is_empty() && put.iter().all(|n| all.iter().any(|x| same(x, n))));
        let (tune, old, turn) = match again { Some((_, _, put, tune, turn)) => (tune, put, turn + 1), None => (self.tune_notes(), vec![], 0) };
        if tune.is_empty() { return self.fail("There are no notes to find chords for. Draw or play a tune first."); }
        let sig = self.doc.song().sig;
        let len = sig;
        let from = (tune.iter().map(|n| n.s).fold(f64::MAX, f64::min) / len + 1e-6).floor() * len;
        let to = tune.iter().map(|n| n.s + n.d).fold(0.0, f64::max);
        let tone = chords::key_of(tune.iter()).unwrap_or_default();
        let list = chords::suit(&tune, tone, from, to, len, turn);
        let low = tune.iter().map(|n| n.p).min().unwrap_or(72);
        let octave = ((low - 8) / 12).clamp(3, 6);
        let mut put = chords::write(&list, from, len, octave, RHYTHMS[self.maker.how].1, false);
        for n in &mut put { n.v *= 0.85; }
        let new = put.clone();
        self.edit(|d| { let c = d.cur_mut().data.entry(ch.clone()).or_default(); for o in &old { if let Some(i) = c.notes.iter().position(|x| same(x, o)) { c.notes.remove(i); } } c.notes.extend(new); });
        self.roll.sel.clear();
        self.say(format!("{} in {}. Stamp again for other chords.", list.iter().map(Chord::name).collect::<Vec<_>>().join(" · "), tone.name()));
        self.maker.stamp = Some((pat, ch, put, tune, turn));
    }

    fn hear_chords(&mut self, v: Vec<Vec<i32>>, len: f64) {
        self.hush_chords();
        let at = self.ctx.input(|i| i.time);
        if let Some(k) = v.first() { for p in k.clone() { self.key_on(p, 92.0); } self.maker.heard = Some((at, len, v, 0)); }
    }
    fn hush_chords(&mut self) { if let Some((_, _, v, i)) = self.maker.heard.take() { for p in &v[i] { self.key_off(*p); } } }
    /// Goes on to the next chord while a progression is heard.
    pub fn chords_frame(&mut self) {
        let Some((at, len, v, i)) = &self.maker.heard else { return };
        let k = ((self.ctx.input(|i| i.time) - at) / len) as usize;
        if k != *i {
            let (old, new) = (v[*i].clone(), v.get(k).cloned());
            for p in old { self.key_off(p); }
            match new { Some(n) => { for p in n { self.key_on(p, 92.0); } if let Some(h) = &mut self.maker.heard { h.3 = k; } } None => self.maker.heard = None }
        }
        self.ctx.request_repaint_after(std::time::Duration::from_millis(15));
    }

    pub fn chords_ui(&mut self, ui: &mut Ui, body: Rect) {
        let t = th();
        let b = body.shrink(12.0);
        let auto = self.tone_of_song();
        let tone = self.maker.tone.unwrap_or(auto);
        let m = &mut self.maker;
        if let Some(i) = tabs(ui, Rect::from_min_size(b.min, vec2(b.width(), 32.0)), "from", &["New progression", "From my notes", "Type the chords"], m.from) { m.from = i; m.stale = true; }
        let mut y = b.top() + 44.0;
        let label = |ui: &Ui, x: f32, y: f32, s: &str| put(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, s, ui_font(11.0), t.muted);
        // the key, how many, how long
        let mut x = b.left();
        let col = |x: &mut f32, w: f32| { let r = Rect::from_min_size(pos2(*x, y + 16.0), vec2(w, 26.0)); *x += w + 10.0; r };
        let r = col(&mut x, 150.0); label(ui, r.left(), y + 6.0, "Key");
        let name = |k: Tone| k.name();
        let keys: Vec<Tone> = (0..24).map(|i| Tone { root: i / 2, minor: i % 2 == 1 }).collect();
        if let Some(i) = pick(ui, r, "tone", &if m.tone.is_none() { format!("Auto: {}", name(tone)) } else { name(tone) }, || std::iter::once(format!("Auto: {}", name(auto))).chain(keys.iter().map(|k| name(*k))).collect()) { m.tone = i.checked_sub(1).map(|i| keys[i]); m.stale = true; }
        if m.from == 0 { let r = col(&mut x, 74.0); label(ui, r.left(), y + 6.0, "Chords"); if let Some(i) = pick(ui, r, "count", &m.count.to_string(), || (2..=16).map(|n| n.to_string()).collect()) { m.count = i + 2; m.stale = true; } }
        let r = col(&mut x, 96.0); label(ui, r.left(), y + 6.0, "Each lasts");
        if let Some(i) = pick(ui, r, "len", LEN[m.len].1, || LEN.iter().map(|l| l.1.into()).collect()) { m.len = i; m.stale = true; }
        let r = col(&mut x, 74.0); label(ui, r.left(), y + 6.0, "Octave");
        if let Some(i) = pick(ui, r, "oct", &m.octave.to_string(), || (3..=7).map(|n| n.to_string()).collect()) { m.octave = i as i32 + 3; }
        let r = col(&mut x, 160.0); label(ui, r.left(), y + 6.0, "Played");
        if let Some(i) = pick(ui, r, "how", RHYTHMS[m.how].0, || RHYTHMS.iter().map(|l| l.0.into()).collect()) { m.how = i; }
        y += 54.0;
        match m.from {
            0 => {
                let c = Rect::from_min_size(pos2(b.left(), y), vec2(70.0, 74.0));
                if let Some(v) = labelled(ui, c, "daring", f64::from(m.daring), &Range::new(0.0, 1.0, 0.25), "Daring", t.accent) { m.daring = v as f32; m.stale = true; }
                let g = ui.painter().layout("Low: triads of the key, as in most pop songs. High: sevenths and ninths, and chords borrowed from outside the key.".into(), ui_font(12.0), t.muted, b.width() - 90.0);
                ui.painter().galley(pos2(b.left() + 84.0, y + 18.0), g, t.muted);
            }
            1 => { let g = ui.painter().layout("Chords that suit the notes in the piano roll: the selected ones, or else all of this channel. With an empty channel it listens to the whole pattern, so a bass or pads can follow a melody.".into(), ui_font(12.0), t.muted, b.width() - 10.0); ui.painter().galley(pos2(b.left() + 2.0, y + 14.0), g, t.muted); }
            _ => {
                let r = Rect::from_min_size(pos2(b.left(), y + 8.0), vec2(b.width(), 30.0));
                if ui.put(r, TextEdit::singleline(&mut m.typed).margin(vec2(9.0, 7.0)).hint_text("Am F C G7")).changed() { m.stale = true; }
                put(ui.painter(), pos2(b.left() + 2.0, y + 52.0), Align2::LEFT_CENTER, m.bad.as_deref().unwrap_or("Names such as Am7 F C/E… or steps of the key: i VI III VII, or 1 5 6 4"), ui_font(11.5), if m.bad.is_some() { t.accent2 } else { t.muted });
            }
        }
        y += 82.0;
        if m.stale {
            m.stale = false; m.bad = None;
            let len = LEN[m.len].0;
            match m.from {
                0 => m.list = chords::progression(&chords::Plan { key: tone, count: m.count, len, octave: m.octave, daring: f64::from(m.daring), seed: m.seed }),
                1 => { let turn = m.turn; let v = self.tune_notes(); let to = v.iter().map(|n| n.s + n.d).fold(0.0, f64::max).min(64.0 * len); self.maker.list = if v.is_empty() { vec![] } else { chords::suit(&v, self.maker.tone.unwrap_or_else(|| chords::key_of(v.iter()).unwrap_or(auto)), 0.0, to, len, turn) }; }
                _ => match chords::typed(&m.typed, tone) { Ok(v) => m.list = v, Err(e) => m.bad = Some(e) },
            }
        }
        // the chords, to be clicked
        let list = self.maker.list.clone();
        let now = self.maker.heard.as_ref().filter(|h| h.2.len() > 1).map(|h| h.3);
        let mut before = vec![];
        let keys: Vec<Vec<i32>> = list.iter().map(|c| { before = c.keys(&before, self.maker.octave * 12 + 5); before.clone() }).collect();
        let per = 8.min(list.len().max(4));
        let w = (b.width() - 6.0 * (per - 1) as f32) / per as f32;
        let rows = list.len().div_ceil(per).max(1);
        let h = ((b.bottom() - 46.0 - y) / rows as f32 - 6.0).clamp(40.0, 84.0);
        if list.is_empty() { put(ui.painter(), pos2(b.center().x, y + h / 2.0), Align2::CENTER_CENTER, "No notes in this pattern yet", ui_font(12.5), t.dim); }
        for (i, c) in list.iter().enumerate() {
            let r = Rect::from_min_size(pos2(b.left() + (i % per) as f32 * (w + 6.0), y + (i / per) as f32 * (h + 6.0)), vec2(w, h));
            let x = ui.interact(r, ui.scope_id().with(("ch", i)), Sense::click()).on_hover_text("Click to hear it");
            let col = hex(["#FF5A3C", "#F2994A", "#E8B04B", "#9BD36A", "#2FD3B5", "#5BC0F8", "#8C9BFF", "#C98BFF", "#F27BB0", "#FF8A3D", "#4CC38A", "#56CCF2"][c.root.rem_euclid(12) as usize]);
            let on = now == Some(i);
            shade(ui.painter(), r, 8, if on { mix(col, Color32::WHITE, 0.25) } else { mix(t.raise1, col, if x.hovered() { 0.4 } else { 0.22 }) }, if on { col } else { mix(t.raise2, col, 0.12) });
            ui.painter().rect_stroke(r, 8, Stroke::new(1.0, alpha(col, 0.7)), StrokeKind::Inside);
            put_in(ui.painter(), Rect::from_min_size(r.min, vec2(r.width(), r.height() * 0.62)), Align::Center, &c.name(), head(if w < 74.0 { 13.0 } else { 17.0 }), if on { t.ink } else { t.text });
            // its notes as a small keyboard roll
            for p in &keys[i] { let k = (p - keys.iter().flatten().min().unwrap_or(&48)) as f32 / 26.0; ui.painter().rect_filled(Rect::from_min_size(pos2(r.left() + 8.0 + k.min(1.0) * (r.width() - 22.0), r.bottom() - 13.0), vec2(6.0, 6.0)), 2, if on { t.ink } else { col }); }
            if x.clicked() { self.hear_chords(vec![keys[i].clone()], 0.9); }
        }
        // what to do with them
        let f = Rect::from_min_size(pos2(b.left(), b.bottom() - 32.0), vec2(b.width(), 32.0));
        let cell = |i: usize, n: usize| { let w = (f.width() - 8.0 * (n - 1) as f32) / n as f32; Rect::from_min_size(pos2(f.left() + i as f32 * (w + 8.0), f.top()), vec2(w, 32.0)) };
        let playing = now.is_some();
        if btn(ui, cell(0, 5), "hear", if playing { "Stop" } else { "Listen" }, playing).clicked() { if playing { self.hush_chords(); } else { let l = LEN[self.maker.len].0 * 60.0 / self.doc.song().bpm; self.hear_chords(keys, l.min(2.0)); } }
        if self.maker.from < 2 && btn(ui, cell(1, 5), "other", "Other chords", false).clicked() { self.hush_chords(); self.maker.seed += 1; self.maker.turn += 1; self.maker.stale = true; }
        let bass = self.maker.bass;
        if btn(ui, cell(2, 5), "bass", "With bass note", bass).on_hover_text("The root an octave lower under each chord").clicked() { self.maker.bass ^= true; }
        let mut to = None;
        let name = self.doc.song().channel(&self.ch).map_or(String::new(), |c| c.name.clone());
        if btn(ui, cell(3, 5), "here", &format!("Put in {name}"), false).on_hover_text("Adds them to the chosen channel in this pattern").clicked() { to = Some(self.ch.clone()); }
        if btn(ui, cell(4, 5), "new", "On a new channel", false).on_hover_text("Adds an electric piano that plays them").clicked() { to = Some(self.edit(|d| d.add_channel("Chords", NewChannel::Synth("keys", "Electric Piano")))); }
        if let Some(id) = to && !list.is_empty() {
            if self.doc.song().channel(&id).is_none_or(|c| c.kind == "audio") { return self.fail("Choose an instrument first, or put the chords on a new channel."); }
            let m = &self.maker;
            let v = chords::write(&list, 0.0, LEN[m.len].0, m.octave, RHYTHMS[m.how].1, m.bass);
            self.hush_chords();
            self.ch = id;
            self.put_notes(v);
            self.roll.sel.clear();
            self.wins.open(&self.ctx.clone(), Win::Piano);
        }
    }
    /// The chords button of the piano roll.
    pub fn chord_tools(&mut self, ui: &mut Ui) {
        header(ui, "Chords");
        if ui.add(Button::new("Stamp chords under the notes").shortcut_text("Ctrl+K")).on_hover_text("One chord for every bar that suits the notes. Again: other chords instead").clicked() { self.stamp_chords(); }
        ui.menu_button("The stamp plays them", |ui| for (i, r) in RHYTHMS.iter().enumerate() { if ui.selectable_label(self.maker.how == i, r.0).clicked() { self.maker.how = i; } });
        if ui.button("Chord progressions…").clicked() { self.maker.stale = true; self.wins.open(&self.ctx.clone(), Win::Chords); }
    }

    /// Asks how to take a pattern apart, and does it.
    pub fn split_pattern(&mut self, id: &str) {
        let id = id.to_string();
        let used = self.doc.song().playlist.clips.iter().any(|c| c.kind == "pattern" && c.target == id);
        let go = |a: &mut App, id: &str, below: bool| {
            a.roll.sel.clear();
            let n = a.edit(|d| d.split_pattern(id, below)).len();
            if n == 0 { a.fail("Only one channel plays in this pattern, so there is nothing to split."); } else { a.say(format!("Split into {n} patterns. Ctrl+Z puts it back together.")); }
        };
        if !used { return go(self, &id, true); }
        let (a, b) = (id.clone(), id);
        self.ask = Some(crate::app::Ask::Tell("Split the pattern by channel".into(), vec!["Every channel gets a pattern of its own. In the playlist each of them lies on its own track, named after the channel.".into(), "Where should the new tracks go?".into()],
            vec![("Right below", Box::new(move |x: &mut App| go(x, &a, true))), ("After the last track", Box::new(move |x: &mut App| go(x, &b, false))), ("Cancel", Box::new(|_| {}))]));
    }

    /// Puts a MIDI file into the song: a new pattern with a channel for every part.
    pub fn add_midi(&mut self, f: &std::path::Path) {
        let t = match std::fs::read(f).map_err(|e| format!("Couldn't open this file: {e}")).and_then(|b| musico_core::midifile::read(&b)) { Ok(t) => t, Err(e) => return self.fail(e) };
        let name = f.file_stem().map_or("MIDI".into(), |x| x.to_string_lossy().into_owned());
        let (parts, fresh) = (t.parts.len(), { let s = self.doc.song(); s.patterns.iter().all(|p| p.data.values().all(|c| c.notes.is_empty() && !c.steps.iter().any(|s| s.is_on()))) });
        let bpm = t.bpm.filter(|_| fresh);
        let last = self.edit(|d| d.add_midi(&name, t));
        if let Some(b) = bpm { self.edit(|d| d.bpm = b.clamp(20.0, 400.0)); }
        self.ch = last;
        self.roll.sel.clear();
        self.projects.open = false;
        self.wins.open(&self.ctx.clone(), Win::Rack);
        self.say(format!("“{name}”: {parts} part{} in a new pattern", if parts == 1 { "" } else { "s" }));
    }
}
