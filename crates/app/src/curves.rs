//! Curves in the playlist: an effect seen as a line over the song, to be shaped with the mouse.
use crate::app::{App, Ask};
use crate::look::*;
use crate::top::fx_menu;
use crate::widgets::Range;
use crate::windows::Win;
use eframe::egui::*;
use musico_core::curve::{self, SHAPES, bend_through, knob, knobs, shape, simpler};
use musico_core::defs::{defs, effect, num, resolve};
use musico_core::model::*;
use serde_json::Value;

/// The bar with the name, on top of every clip.
pub const BAR: f32 = 13.0;

/// What of a curve is under the mouse.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grab { Point(usize), /** the middle of the line after this point */ Bend(usize), Free }

/// Where a curve lies on the screen.
#[derive(Clone, Copy)]
pub struct Plot { r: Rect, z: f32, off: f64, len: f64 }
impl Plot {
    pub fn new(r: Rect, c: &Clip, z: f32) -> Plot { Plot { r: Rect::from_min_max(pos2(r.left(), r.top() + BAR + 6.0), pos2(r.right(), r.bottom() - 6.0)), z, off: c.off, len: c.len } }
    fn x(&self, t: f64) -> f32 { self.r.left() + (t - self.off) as f32 * self.z }
    fn y(&self, v: f64) -> f32 { self.r.bottom() - v as f32 * self.r.height() }
    fn at(&self, p: &Point) -> Pos2 { pos2(self.x(p.t), self.y(p.v)) }
    pub fn t(&self, x: f32) -> f64 { (f64::from((x - self.r.left()) / self.z) + self.off).clamp(self.off, self.off + self.len) }
    pub fn v(&self, y: f32) -> f64 { f64::from((self.r.bottom() - y) / self.r.height().max(1.0)).clamp(0.0, 1.0) }
    /// For drawing by hand: close to an end is the end.
    fn pen(&self, m: Pos2) -> Point { let t = self.t(m.x); let end = self.off + self.len; Point { t: if self.x(t) - self.r.left() < 7.0 { self.off } else if self.r.right() - self.x(t) < 7.0 { end } else { t }, v: self.v(m.y), c: 0.0 } }
    fn shows(&self, t: f64) -> bool { t >= self.off - 1e-6 && t <= self.off + self.len + 1e-6 }
    /// The handle in the middle of a line, unless the line is too short or level.
    fn handle(&self, p: &[Point], i: usize) -> Option<Pos2> {
        let (a, b) = (p.get(i)?, p.get(i + 1)?);
        let t = (a.t + b.t) / 2.0;
        (((b.t - a.t) as f32 * self.z) > 34.0 && (a.v - b.v).abs() > 0.02 && self.shows(t)).then(|| pos2(self.x(t), self.y(curve::height(p, t))))
    }
    /// None over the bar with the name: there the clip itself is taken.
    pub fn grab(&self, c: &Clip, m: Pos2) -> Option<Grab> {
        if m.y < self.r.top() - 6.0 { return None; }
        let near = |i: usize| (self.at(&c.points[i]) - m).length();
        if let Some(i) = (0..c.points.len()).filter(|i| self.shows(c.points[*i].t)).min_by(|a, b| near(*a).total_cmp(&near(*b))).filter(|i| near(*i) < 9.0) { return Some(Grab::Point(i)); }
        Some((0..c.points.len()).find(|i| self.handle(&c.points, *i).is_some_and(|h| (h - m).length() < 8.0)).map_or(Grab::Free, Grab::Bend))
    }
}

/// Each effect has its own colour, so its curves are told apart at a glance.
fn color_of(kind: &str) -> Color32 { hex(&color_at(defs().effects.iter().position(|e| e.0 == kind).map_or(1, |i| i * 3 + 1))) }
/// Name and colour of a curve: the effect, its knob, and the mixer track they are on.
pub fn named(s: &Song, c: &Clip) -> (String, Color32) {
    let Some((i, k)) = s.find_fx(&c.target) else { return ("?".into(), th().dim) };
    let f = &s.mixer[i].fx[k];
    let on = if i == 0 { "Master" } else { &s.mixer[i].name };
    (format!("{} · {} · {on}", short(f.label()), knob(&f.kind, &c.param).map_or("?", |d| &d.label)), color_of(&f.kind))
}
fn short(s: &str) -> &str { s.strip_prefix("Musi ").unwrap_or(s) }

#[allow(clippy::too_many_arguments)]
pub fn draw(p: &Painter, s: &Song, c: &Clip, r: Rect, z: f32, color: Color32, mouse: Option<Pos2>, now: Option<f64>) {
    let g = Plot::new(r, c, z);
    let q = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(pos2(r.left() - 5.0, r.top() + BAR), r.max + vec2(5.0, 0.0))));
    let vis = q.clip_rect();
    if vis.width() <= 0.0 || c.points.is_empty() { return; }
    for v in [0.0, 0.5, 1.0] { q.hline(vis.x_range().intersection(r.x_range()), g.y(v), Stroke::new(1.0, alpha(color, if v == 0.5 { 0.10 } else { 0.18 }))); }
    // a place on the line every two pixels, and every point itself, so corners stay sharp
    let mut xs: Vec<Pos2> = vec![];
    let mut x = (vis.left() - 2.0).max(r.left());
    let end = (vis.right() + 2.0).min(r.right());
    while x < end { xs.push(pos2(x, g.y(curve::height(&c.points, g.t(x))))); x += 2.0; }
    xs.push(pos2(end, g.y(curve::height(&c.points, g.t(end)))));
    let from = xs.len();
    xs.extend(c.points.iter().filter(|x| g.shows(x.t)).map(|x| g.at(x)).filter(|x| x.x >= vis.left() - 2.0 && x.x <= end));
    let marks = xs[from..].to_vec();
    xs.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut m = Mesh::default();
    for w in &xs { let i = m.vertices.len() as u32; m.colored_vertex(*w, alpha(color, 0.42)); m.colored_vertex(pos2(w.x, g.y(0.0)), alpha(color, 0.06)); if i > 0 { m.add_triangle(i - 2, i - 1, i); m.add_triangle(i - 1, i, i + 1); } }
    q.add(m);
    let ink = mix(color, Color32::WHITE, 0.35);
    q.line(xs, Stroke::new(2.0, ink));
    let grab = mouse.filter(|m| r.contains(*m)).and_then(|m| g.grab(c, m));
    if mouse.is_some_and(|m| r.contains(m)) { for i in 0..c.points.len() { if let Some(h) = g.handle(&c.points, i) { q.circle(h, if grab == Some(Grab::Bend(i)) { 4.5 } else { 3.0 }, alpha(color, 0.5), Stroke::new(1.0, Color32::WHITE)); } } }
    for a in &marks { q.circle(*a, 3.8, ink, Stroke::new(1.2, hex("#101216"))); }
    if let Some(Grab::Point(i)) = grab { q.circle(g.at(&c.points[i]), 5.5, Color32::WHITE, Stroke::new(1.5, color)); }
    // where the knob is now
    if let Some(b) = now.filter(|b| *b >= c.start && *b <= c.start + c.len) { let t = b - c.start + c.off; let a = pos2(g.x(t), g.y(curve::height(&c.points, t))); q.circle_filled(a, 7.0, alpha(color, 0.35)); q.circle_filled(a, 3.5, Color32::WHITE); }
    if let Some(i) = match grab { Some(Grab::Point(i)) => Some(c.points[i].v), Some(Grab::Free) => mouse.map(|m| curve::height(&c.points, g.t(m.x))), _ => None } && let Some(m) = mouse {
        let text = value(s, c, i);
        let w = p.layout_no_wrap(text.clone(), mono(10.0), Color32::WHITE).size().x + 10.0;
        let b = Rect::from_min_size(pos2((m.x + 12.0).min(p.clip_rect().right() - w), (m.y - 22.0).max(r.top() + BAR + 1.0)), vec2(w, 16.0));
        p.rect_filled(b, 4, Color32::from_black_alpha(200));
        put(p, b.center(), Align2::CENTER_CENTER, &text, mono(10.0), Color32::WHITE);
    }
}
/// The height of a curve as the knob shows it: "2.4 kHz".
fn value(s: &Song, c: &Clip, v: f64) -> String { s.find_fx(&c.target).and_then(|(i, k)| knob(&s.mixer[i].fx[k].kind, &c.param)).map_or(String::new(), |d| Range::of(d).show(d.from01(v))) }

/// What the mouse does to a curve while it is held.
pub enum Held { Point(String, usize), Bend(String, usize), /** drawing by hand: where the pen was last */ Pen(String, Point) }

impl App {
    fn on_curve(&mut self, id: &str, f: impl FnOnce(&mut Clip)) { self.edit(|d| if let Some(c) = d.playlist.clips.iter_mut().find(|c| c.id == id) { f(c); }); }

    /// The mouse went down on a curve.
    pub fn curve_press(&mut self, c: &Clip, g: Plot, grab: Grab, pen: bool, m: Pos2) -> Held {
        let at = Point { t: g.t(m.x), v: g.v(m.y), c: 0.0 };
        match grab {
            _ if pen => Held::Pen(c.id.clone(), g.pen(m)),
            Grab::Point(i) => Held::Point(c.id.clone(), i),
            Grab::Bend(i) => Held::Bend(c.id.clone(), i),
            Grab::Free => {
                let t = (self.rounded(c.start + at.t - c.off) - c.start + c.off).clamp(c.off, c.off + c.len);
                let i = c.points.partition_point(|p| p.t <= t);
                self.on_curve(&c.id, |c| c.points.insert(i, Point { t, ..at }));
                Held::Point(c.id.clone(), i)
            }
        }
    }
    pub fn curve_drag(&mut self, s: &Song, h: &mut Held, m: Pos2, r: impl Fn(&Clip) -> Rect, z: f32) {
        let (Held::Point(id, _) | Held::Bend(id, _) | Held::Pen(id, _)) = &*h;
        // a point that was just added is in the song, but not yet in what this frame drew
        let now = self.song();
        let Some(c) = now.playlist.clips.iter().find(|c| c.id == *id) else { return };
        let g = Plot::new(r(s.playlist.clips.iter().find(|c| c.id == *id).unwrap_or(c)), c, z);
        match h {
            Held::Point(id, i) => {
                let Some(old) = c.points.get(*i).copied() else { return };
                let lo = if *i > 0 { c.points[*i - 1].t } else { f64::MIN }.max(c.off.min(old.t));
                let hi = c.points.get(*i + 1).map_or(f64::MAX, |p| p.t).min((c.off + c.len).max(old.t));
                // a still mouse leaves a point where it is, off the grid too
                let t = if (g.x(old.t) - m.x).abs() < 3.0 { old.t } else { (self.rounded(c.start + g.t(m.x) - c.off) - c.start + c.off).clamp(lo, hi) };
                let p = Point { t, v: g.v(m.y), c: old.c };
                if p != old { let i = *i; self.on_curve(&id.clone(), |c| c.points[i] = p); }
            }
            Held::Bend(id, i) => {
                let (Some(a), Some(b)) = (c.points.get(*i), c.points.get(*i + 1)) else { return };
                let bend = bend_through((g.v(m.y) - a.v) / (b.v - a.v));
                if (bend - a.c).abs() > 1e-6 { let i = *i; self.on_curve(&id.clone(), |c| c.points[i].c = bend); }
            }
            Held::Pen(id, last) => {
                let p = g.pen(m);
                if f64::from(((p.t - last.t).abs()) as f32 * z) < 2.0 && (p.v - last.v).abs() < 0.01 { return; }
                let (a, b) = if p.t < last.t { (p, *last) } else { (*last, p) };
                self.on_curve(&id.clone(), |c| { c.points.retain(|x| x.t < a.t - 1e-9 || x.t > b.t + 1e-9); let i = c.points.partition_point(|x| x.t < a.t); c.points.splice(i..i, if b.t > a.t { vec![a, b] } else { vec![p] }); });
                *last = p;
            }
        }
    }
    /// The mouse let go: a line drawn by hand keeps only the points it needs.
    pub fn curve_done(&mut self, h: &Held) { if let Held::Pen(id, _) = h { self.on_curve(&id.clone(), |c| c.points = simpler(&c.points, 0.02)); } }

    /// Puts an effect on a channel, with its curve right under a clip.
    pub fn clip_fx(&mut self, clip: &str, channel: &str, kind: &str) {
        let f = crate::app::new_fx(kind);
        match self.edit(|d| d.effect_with_curve(clip, channel, f)) {
            Some(id) => { self.list.reveal = Some(id.clone()); self.list.sel = [id].into(); }
            None => self.fail(format!("This mixer track already has {SLOTS} effects.")),
        }
    }
    /// The channels that sound in a clip.
    fn heard_in(s: &Song, c: &Clip) -> Vec<(String, String)> {
        let name = |id: &str| s.channel(id).map(|c| (c.id.clone(), c.name.clone()));
        if c.kind == "audio" { return name(&c.target).into_iter().collect(); }
        let Some(p) = s.pattern(&c.target).filter(|_| c.kind == "pattern") else { return vec![] };
        s.channels.iter().filter(|c| p.data.get(&c.id).is_some_and(|x| !x.notes.is_empty() || x.steps.iter().any(|s| s.is_on()))).map(|c| (c.id.clone(), c.name.clone())).collect()
    }
    /// An effect from the browser was dropped on a clip.
    pub fn drop_fx(&mut self, s: &Song, clip: &str, kind: &str) {
        let Some(c) = s.playlist.clips.iter().find(|c| c.id == clip) else { return };
        let v = Self::heard_in(s, c);
        let Some((id, name)) = v.iter().find(|x| x.0 == self.ch).or(v.first()).cloned() else { return self.fail("Drop an effect on a pattern or a sound that plays something.") };
        self.clip_fx(clip, &id, kind);
        if v.len() > 1 { self.say(format!("The effect is on “{name}”. For another channel, right-click the clip.")); }
    }
    /// In the menu of a clip: a new effect with its curve, and curves for the effects that are there.
    pub fn clip_fx_menu(&mut self, ui: &mut Ui, s: &Song, c: &Clip) {
        let v = Self::heard_in(s, c);
        ui.add_enabled_ui(!v.is_empty(), |ui| ui.menu_button("Add an effect with a curve", |ui| {
            ui.set_min_width(170.0);
            if let [(id, _)] = &v[..] { if let Some(k) = fx_menu(ui, &self.plugins(false)) { self.clip_fx(&c.id, id, &k); } return; }
            for (id, name) in &v { ui.menu_button(name, |ui| { ui.set_min_width(170.0); if let Some(k) = fx_menu(ui, &self.plugins(false)) { self.clip_fx(&c.id, id, &k); } }); }
        }));
        let mut on: Vec<usize> = v.iter().filter_map(|x| s.channel(&x.0)?.insert).collect();
        on.sort_unstable(); on.dedup();
        if on.iter().all(|i| s.mixer.get(*i).is_none_or(|m| m.fx.is_empty())) { ui.separator(); return; }
        ui.menu_button("Add a curve for", |ui| ScrollArea::vertical().max_height(460.0).show(ui, |ui| for i in on { for f in s.mixer.get(i).into_iter().flat_map(|m| &m.fx) {
            ui.menu_button(format!("{} · {}", short(f.label()), s.mixer[i].name), |ui| for d in knobs(&f.kind) { if ui.button(&d.label).clicked() {
                let hi = d.to01(set_to(f, &d.k));
                if let Some(id) = self.edit(|x| x.add_curve(&f.id, &d.k, c.start, c.len, shape(0, c.len, hi), Some(c.track))) { self.list.reveal = Some(id.clone()); self.list.sel = [id].into(); }
            } });
        } }));
        ui.separator();
    }
    /// "Shape it in the playlist" in the menu of a knob: a level curve over the whole song, at what the knob is set to.
    pub fn knob_curve(&mut self, fx: &str, k: &str) {
        let s = self.song();
        if let Some(c) = s.playlist.clips.iter().find(|c| c.kind == "auto" && c.target == fx && c.param == k) { self.list.reveal = Some(c.id.clone()); self.list.sel = [c.id.clone()].into(); self.list.show(c.start); }
        else {
            let Some((i, n)) = s.find_fx(fx) else { return };
            let f = &s.mixer[i].fx[n];
            let Some(d) = knob(&f.kind, k) else { return };
            let len = if s.playlist.clips.is_empty() { s.sig * 4.0 } else { s.song_beats() };
            let hi = d.to01(set_to(f, k));
            if let Some(id) = self.edit(|x| x.add_curve(fx, k, 0.0, len, shape(0, len, hi), None)) { self.list.reveal = Some(id.clone()); self.list.sel = [id].into(); self.list.show(0.0); }
        }
        self.wins.open(&self.ctx.clone(), Win::Playlist);
    }

    pub fn curve_menu(&mut self, ui: &mut Ui, s: &Song, c: &Clip) {
        let (name, _) = named(s, c);
        crate::menus::header(ui, &name);
        let Some((i, k)) = s.find_fx(&c.target) else { return };
        let f = &s.mixer[i].fx[k];
        if ui.button("Open the effect").clicked() { self.wins.open(&self.ctx.clone(), Win::Fx(f.id.clone())); }
        ui.menu_button("Knob", |ui| ScrollArea::vertical().max_height(460.0).show(ui, |ui| for d in knobs(&f.kind) { if ui.selectable_label(d.k == c.param, &d.label).clicked() { self.on_curve(&c.id, |c| c.param.clone_from(&d.k)); } }));
        ui.menu_button("Shape", |ui| for (n, name) in SHAPES.iter().enumerate() { if ui.button(*name).clicked() {
            let hi = c.points.iter().map(|p| p.v).fold(0.0, f64::max);
            self.on_curve(&c.id, |c| { c.off = 0.0; c.points = shape(n, c.len, if hi < 0.05 { 1.0 } else { hi }); });
        } });
        if ui.button("Upside down").clicked() { self.on_curve(&c.id, |c| for p in &mut c.points { p.v = 1.0 - p.v; }); }
    }
    pub fn point_menu(&mut self, ui: &mut Ui, id: &str, i: usize) {
        let s = self.song();
        let Some(c) = s.playlist.clips.iter().find(|c| c.id == id) else { return };
        let (Some(p), Some((a, b))) = (c.points.get(i), s.find_fx(&c.target)) else { return };
        let Some(d) = knob(&s.mixer[a].fx[b].kind, &c.param) else { return };
        crate::menus::header(ui, &format!("{} · {}", d.label, value(&s, c, p.v)));
        if ui.button("Value…").clicked() {
            let id = id.to_string();
            // percent is typed as percent
            let k = if Range::of(d).show(d.max).ends_with('%') { 100.0 } else { 1.0 };
            let now = format!("{:.2}", d.from01(p.v) * k);
            self.ask = Some(Ask::Name(format!("{} ({} to {})", d.label, Range::of(d).show(d.min), Range::of(d).show(d.max)), now.trim_end_matches('0').trim_end_matches('.').into(), Box::new(move |a, t| match t.trim().trim_end_matches('%').parse::<f64>() {
                Ok(x) if x.is_finite() => a.on_curve(&id, |c| if let Some(p) = c.points.get_mut(i) { p.v = d.to01(x / k); }),
                _ => a.fail("Type a number."),
            })));
        }
        if i + 1 < c.points.len() {
            if ui.add_enabled(p.c != 0.0, Button::new("Straight line after it")).clicked() { self.on_curve(id, |c| c.points[i].c = 0.0); }
            if ui.button("Stay level until the next point").clicked() { self.on_curve(id, |c| { let (v, t) = (c.points[i].v, c.points[i + 1].t); c.points[i].c = 0.0; c.points.insert(i + 1, Point { t, v, c: 0.0 }); }); }
        }
        ui.separator();
        if ui.add_enabled(c.points.len() > 1, Button::new("Delete this point")).clicked() { self.on_curve(id, |c| { c.points.remove(i); }); }
    }

    /// The knobs of an effect as its curves have them right now, and which ones those are.
    pub fn followed(&self, s: &Song, f: &Fx, p: &mut Params, mix: &mut f32) -> Vec<String> {
        let at = if self.playing() { self.pos() } else { self.list.mark };
        s.follows(f).iter().map(|x| { if x.def.k == curve::WET { *mix = x.value(at) as f32; } else { p.insert(x.def.k.clone(), Value::from(x.value(at))); } x.def.k.clone() }).collect()
    }
}
/// What a knob of an effect is set to by hand.
fn set_to(f: &Fx, k: &str) -> f64 { if k == curve::WET { return f64::from(f.mix); } effect(&f.kind).map_or(0.0, |u| f64::from(num(&resolve(u, None, &f.params), k))) }
