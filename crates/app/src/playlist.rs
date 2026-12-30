//! The playlist: patterns and recordings along the song.
use crate::app::{App, Drag, Tool};
use crate::curves::{BAR, Grab, Held, Plot, draw, named};
use crate::look::*;
use crate::widgets::*;
use crate::windows::Win;
use eframe::egui::*;
use musico_core::engine::Cmd;
use musico_core::model::*;
use std::collections::HashSet;

enum Act {
    /// The clips being moved, as they were, and where they were taken: beat, track.
    Move(Vec<Clip>, f64, i64),
    /// Which clip, as it was, and whether its left edge moves.
    Size(Clip, bool),
    /// The right button: a menu when it is let go, deleting once it moves.
    Right(Pos2, Option<String>),
    /// The same on a point of a curve: always a menu.
    RightPoint(Pos2, String, usize),
    Curve(Held), /** a track's lower edge: which one, its height, where it was taken */ High(usize, f32, f32),
    Paint(f64), Erase, Mute(HashSet<String>),
    /// A rectangle: where it began, from the top left of the song, and what was selected before.
    Box(Vec2, HashSet<String>),
    /// Shift on a clip: moved, it is a copy; let go, everything up to it is selected. Which clip, and where it was taken: place, beat, track.
    Shift(String, Pos2, f64, i64),
    /// A track being moved, and the line it would go to.
    Track(usize, usize),
    Seek, Pan(Pos2, Vec2),
}
pub struct List { pub mark: f64, pub sel: HashSet<String>, pub clip: Vec<Clip>, /// The clip that was clicked last: a range with Shift begins there.
    from: Option<String>, /// The sound that a click places, instead of the pattern.
    pub brush: Option<String>, /// A clip to scroll to, up or down.
    pub reveal: Option<String>, zoom: f32, at: Vec2, /// Where the song's first beat and first track are on the screen.
    corner: Pos2, act: Option<Act> }
impl Default for List { fn default() -> Self { List { mark: 0.0, sel: HashSet::new(), clip: vec![], from: None, brush: None, reveal: None, zoom: 22.0, at: Vec2::ZERO, corner: Pos2::ZERO, act: None } } }

impl List { /// Scrolls so that this beat is near the left edge.
    pub fn show(&mut self, beat: f64) { self.at.x = (beat as f32 * self.zoom - 40.0).max(0.0); } }

const PICK: f32 = 134.0;
const HEADS: f32 = 156.0;
const RULER: f32 = 24.0;
/// The room under the last track, for the button that adds one.
const ADD: f32 = 40.0;

/// Where each track begins, from the top of the first, and at the end where the last one ends.
fn tops(s: &Song) -> Vec<f32> { let mut y = 0.0; std::iter::once(0.0).chain((0..s.playlist.tracks.len()).map(|k| { y += s.track_height(k); y })).collect() }

impl App {
    pub fn playlist_ui(&mut self, ui: &mut Ui, head: Rect, body: Rect) {
        let t = th();
        let s = self.song();
        let mut x = head.left();
        let tools = [Tool::Draw, Tool::Select, Tool::Paint, Tool::Delete, Tool::Mute];
        let b: Vec<(&str, bool)> = ["t:draw|Draw", "t:select|Select", "t:paint|Paint", "t:erase|Delete", "t:mute|Mute"].into_iter().zip(tools.iter().map(|k| *k == self.tool)).collect();
        if let Some(i) = self.head_btns(ui, &mut x, head, &b) { self.tool = tools[i]; }
        x += 8.0;
        if let Some(i) = self.head_btns(ui, &mut x, head, &[("−", false), ("+", false)]) { self.list.zoom = (self.list.zoom * if i == 0 { 0.75 } else { 1.333 }).clamp(3.0, 300.0); }

        let mut left = body.left();
        if body.width() > 620.0 { self.pattern_list(ui, Rect::from_min_size(body.min, vec2(PICK, body.height()))); left += PICK; }
        let grid = Rect::from_min_max(pos2(left + HEADS, body.top() + RULER), body.max);
        let ruler = Rect::from_min_max(pos2(grid.left(), body.top()), pos2(body.right(), grid.top()));
        let resp = ui.interact(grid, ui.scope_id().with("grid"), Sense::click_and_drag());
        let rr = ui.interact(ruler, ui.scope_id().with("ruler"), Sense::click_and_drag());
        let ptr = ui.ctx().pointer_latest_pos().unwrap_or_default();

        if ui.rect_contains_pointer(body) {
            let (d, ctrl, shift, zoom) = ui.input_mut(|i| (std::mem::take(&mut i.smooth_scroll_delta), i.modifiers.command, i.modifiers.shift, i.zoom_delta()));
            if ctrl || zoom != 1.0 {
                let old = self.list.zoom;
                self.list.zoom = (old * zoom).clamp(3.0, 300.0);
                let b = (ptr.x - grid.left() + self.list.at.x) / old; // the beat under the pointer stays there
                self.list.at.x += b * (self.list.zoom - old);
            } else { self.list.at -= if shift && d.x == 0.0 { vec2(d.y, 0.0) } else { d }; }
        }
        let z = self.list.zoom;
        let tops = tops(&s);
        let th_of = |k: usize| tops.get(k + 1).map_or(46.0, |b| b - tops[k]);
        if let Some(k) = self.list.reveal.take().and_then(|id| s.playlist.clips.iter().find(|c| c.id == id).map(|c| c.track)) { self.list.at.y = self.list.at.y.max(tops[k + 1] - grid.height()).min(tops[k]); }
        let end = s.song_beats().max(64.0) as f32 + 64.0;
        self.list.at = self.list.at.clamp(Vec2::ZERO, vec2((end * z - grid.width()).max(0.0), (tops[tops.len() - 1] + ADD - grid.height()).max(0.0)));
        // while playing, turn the page when the playhead leaves the view
        let live = s.song_mode() && self.playing();
        let now = if s.song_mode() { self.pos() } else { self.list.mark };
        if live && self.list.act.is_none() { let x = now as f32 * z - self.list.at.x; if x > grid.width() - 20.0 || x < 0.0 { self.list.at.x = (now as f32 * z - 40.0).max(0.0); } }
        let at = self.list.at;
        self.list.corner = grid.min - at;
        let bx = |b: f64| grid.left() + b as f32 * z - at.x;
        let ty = |k: usize| grid.top() + tops[k.min(tops.len() - 1)] - at.y;

        // the grid
        let p = ui.painter().with_clip_rect(grid.intersect(ui.clip_rect()));
        p.rect_filled(grid, 0, t.cv_bg);
        for k in 0..s.playlist.tracks.len() { let y = ty(k); if y > grid.bottom() || y + th_of(k) < grid.top() { continue; } p.rect_filled(Rect::from_min_size(pos2(grid.left(), y), vec2(grid.width(), th_of(k) - 1.0)), 0, if k % 2 == 0 { t.row_a } else { t.row_b }); }
        let from = f64::from(at.x / z);
        let step = if z > 60.0 { 0.25 } else if z > 12.0 { 1.0 } else { s.sig };
        let mut b = (from / step).floor() * step;
        while bx(b) < grid.right() { let bar = (b / s.sig).fract().abs() < 1e-6; p.vline(bx(b), grid.y_range(), Stroke::new(1.0, if bar { t.grid_bar } else if b.fract() == 0.0 { t.grid_beat } else { alpha(t.grid_beat, 0.5) })); b += step; }

        // the clips
        let ids: Vec<Rect> = s.playlist.clips.iter().map(|c| Rect::from_min_size(pos2(bx(c.start), ty(c.track) + 1.0), vec2((c.len as f32 * z).max(3.0), th_of(c.track) - 3.0))).collect();
        // while a point of a curve is held, only that curve answers to the mouse
        let held = match &self.list.act { Some(Act::Curve(Held::Point(id, _) | Held::Bend(id, _) | Held::Pen(id, _))) => Some(id.clone()), _ => None };
        let over = |c: &Clip| held.as_ref().map_or(resp.contains_pointer() && self.list.act.is_none(), |h| *h == c.id).then_some(ptr);
        let mice: Vec<Option<Pos2>> = s.playlist.clips.iter().map(over).collect();
        for ((c, r), m) in s.playlist.clips.iter().zip(&ids).zip(mice) {
            if !r.intersects(grid) { continue; }
            let off = c.mute || s.playlist.tracks.get(c.track).is_some_and(|t| t.mute);
            self.clip(&p, &s, c, *r, off, self.list.sel.contains(&c.id), m, s.song_mode().then_some(now));
        }

        // what the mouse does
        let hit = resp.contains_pointer().then(|| ids.iter().rposition(|r| r.contains(ptr))).flatten();
        let beat = f64::from((ptr.x - grid.left() + at.x) / z).max(0.0);
        let track = tops.partition_point(|y| *y <= ptr.y - grid.top() + at.y).saturating_sub(1).min(s.playlist.tracks.len().saturating_sub(1));
        let (down, press, sec, mid, dbl, m) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed(), i.pointer.secondary_down(), i.pointer.button_down(PointerButton::Middle), i.pointer.button_double_clicked(PointerButton::Primary), i.modifiers));
        let edge = hit.map(|i| { let r = ids[i]; let e = (r.width() * 0.25).min(8.0); (ptr.x > r.right() - e, ptr.x < r.left() + e && r.width() > 24.0) });
        // the part of a curve that is under the mouse; its name bar is the clip as usual
        let part = hit.map(|i| (i, &s.playlist.clips[i])).filter(|x| x.1.kind == "auto").and_then(|(i, c)| { let g = Plot::new(ids[i], c, z); Some((c, g, g.grab(c, ptr)?)) });
        if resp.contains_pointer() {
            ui.ctx().set_cursor_icon(match (hit, edge) { _ if part.is_some() && matches!(self.tool, Tool::Draw | Tool::Paint) => match part { Some((_, _, Grab::Bend(_))) => CursorIcon::ResizeVertical, Some((_, _, Grab::Point(_))) if self.tool == Tool::Draw => CursorIcon::Grab, _ => CursorIcon::Crosshair }, (_, Some((a, b))) if (a || b) && self.tool == Tool::Draw => CursorIcon::ResizeHorizontal, (Some(_), _) if matches!(self.tool, Tool::Draw | Tool::Select) => CursorIcon::Move, _ if self.tool == Tool::Select => CursorIcon::Crosshair, _ => CursorIcon::Default });
            self.hint = if hit.is_some_and(|i| s.playlist.clips[i].kind == "auto") { "Click adds a point, drag moves it, the small dot on a line bends it, the Paint tool draws by hand, right-click a point for more. Its name bar moves the curve" } else if self.tool == Tool::Select { "Drag over the clips to select them. Shift+click selects from the last one clicked to this one, Ctrl+click adds one. Then drag, copy or delete them together" } else { "Click places the pattern, drag moves, edges change the length, right-click shows more, right-drag deletes, Ctrl+drag selects, Shift+click selects up to here, Shift+drag copies" }.into();
            if let Some((c, g, grab)) = part.filter(|_| press && !m.command && matches!(self.tool, Tool::Draw | Tool::Paint)) {
                self.wins.open(&self.ctx.clone(), Win::Playlist);
                self.list.sel = [c.id.clone()].into();
                let h = self.curve_press(c, g, grab, self.tool == Tool::Paint, ptr);
                self.list.act = Some(Act::Curve(h));
            } else if dbl && let Some(i) = hit {
                let c = &s.playlist.clips[i];
                if c.kind == "pattern" { self.go_pattern(&c.target.clone()); self.wins.open(&self.ctx.clone(), Win::Rack); }
                if c.kind == "auto" { self.wins.open(&self.ctx.clone(), Win::Fx(c.target.clone())); }
                self.list.act = None;
            } else if press { self.press(&s, hit, edge, beat, track, m, ptr); }
            if ui.input(|i| i.pointer.secondary_pressed()) && self.list.act.is_none() { self.list.act = Some(match part { Some((c, _, Grab::Point(i))) => Act::RightPoint(ptr, c.id.clone(), i), _ => Act::Right(ptr, hit.map(|i| s.playlist.clips[i].id.clone())) }); }
            if mid && self.list.act.is_none() { self.list.act = Some(Act::Pan(ptr, at)); }
        }
        if rr.contains_pointer() && press { self.list.act = Some(Act::Seek); }
        if !down && !sec && !mid { if matches!(self.list.act, Some(Act::Move(..) | Act::Size(..))) && ui.input(|i| i.pointer.any_released()) { self.edit(|d| { let n = d.playlist.clips.iter().map(|c| c.track + 1).max().unwrap_or(0); while d.playlist.tracks.len() < n { d.add_track(); } }); }
            let done = self.list.act.take();
            if let Some(Act::Curve(h)) = &done { self.curve_done(h); }
            if let Some(Act::Shift(id, ..)) = &done {
                let from = self.list.from.clone().unwrap_or_else(|| id.clone());
                let v = s.clips_between(&from, id);
                self.list.sel = if v.is_empty() { [id.clone()].into() } else { v.into_iter().collect() };
            }
            if let Some(Act::Track(k, gap)) = &done && *gap != *k && *gap != *k + 1 { let (k, gap) = (*k, *gap); self.edit(|d| d.move_track(k, gap)); }
            if let Some(Act::RightPoint(at, id, i)) = done { self.spot = Some((at, crate::menus::Spot::Point(id, i), false)); }
            else if let Some(Act::Right(at, id)) = done {
                if let Some(id) = &id && !self.list.sel.contains(id) { self.list.sel = [id.clone()].into(); }
                let b = self.snapped(beat);
                self.spot = Some((at, id.map_or(crate::menus::Spot::Line(track, b), crate::menus::Spot::Clip), false));
            } }
        self.drag(ui, &s, grid, hit, beat, track, ptr, &ids);

        // drop from the browser
        if resp.dnd_hover_payload::<Drag>().is_some_and(|d| matches!(*d, Drag::Fx(_))) { if let Some(i) = hit { p.rect_stroke(ids[i], 4, Stroke::new(2.5, t.accent), StrokeKind::Inside); } }
        else if resp.dnd_hover_payload::<Drag>().is_some() { let b = self.snapped(beat); p.rect_stroke(Rect::from_min_size(pos2(bx(b), ty(track) + 1.0), vec2(4.0 * z, th_of(track) - 3.0)), 4, Stroke::new(1.5, t.accent), StrokeKind::Inside); }
        if let Some(d) = resp.dnd_release_payload::<Drag>() {
            let b = self.snapped(beat);
            match &*d { Drag::Pattern(id) => { self.edit(|d| { d.place_pattern(id, b, track); d.mode = "song".into(); }); } Drag::Sound(x) => self.add_clip(x, Some((b, track))), Drag::Inst(k, p) => self.add_inst(k, p), Drag::Fx(k) => if let Some(i) = hit { self.drop_fx(&s, &s.playlist.clips[i].id, k); } else { self.fail("Drop an effect on a pattern or a sound in the playlist."); }, Drag::Slot(..) => {} }
        }

        // ruler, track heads, playhead
        let rp = ui.painter().with_clip_rect(ruler.intersect(ui.clip_rect()));
        rp.rect_filled(ruler, 0, t.ruler);
        let every = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0].into_iter().find(|e| *e as f32 * s.sig as f32 * z > 36.0).unwrap_or(64.0);
        let mut bar = (from / s.sig / every).floor() * every;
        while bx(bar * s.sig) < ruler.right() { let x = bx(bar * s.sig); rp.vline(x, (ruler.bottom() - 9.0)..=ruler.bottom(), Stroke::new(1.0, t.dim)); put(&rp, pos2(x + 4.0, ruler.center().y), Align2::LEFT_CENTER, &format!("{}", bar as i64 + 1), mono(10.5), t.muted); bar += every; }
        let mx = bx(self.list.mark);
        rp.add(Shape::convex_polygon(vec![pos2(mx - 1.0, ruler.top()), pos2(mx + 8.0, ruler.top()), pos2(mx - 1.0, ruler.top() + 10.0)], t.accent, Stroke::NONE));
        let hp = ui.painter().with_clip_rect(ui.clip_rect());
        hp.rect_filled(Rect::from_min_max(pos2(left, body.top()), pos2(grid.left(), grid.top())), 0, t.ruler);
        put(&hp, pos2(left + 10.0, ruler.center().y), Align2::LEFT_CENTER, "SONG", bold(10.5), t.muted);
        self.heads(ui, &s, Rect::from_min_max(pos2(left, grid.top()), pos2(grid.left(), grid.bottom())), at.y, &tops);
        let x = bx(now);
        if s.song_mode() || self.list.mark > 0.0 { p.vline(x, grid.y_range(), Stroke::new(1.5, if live { hex("#FFFFFF") } else { alpha(t.text, 0.7) })); }
    }

    fn press(&mut self, s: &Song, hit: Option<usize>, edge: Option<(bool, bool)>, beat: f64, track: usize, m: Modifiers, ptr: Pos2) {
        self.wins.open(&self.ctx.clone(), Win::Playlist);
        let spot = ptr - self.list.corner;
        if m.command && let Some(i) = hit {
            // one more, or one less
            let id = s.playlist.clips[i].id.clone();
            if !self.list.sel.remove(&id) { self.list.sel.insert(id.clone()); self.list.from = Some(id); }
            self.list.act = Some(Act::Box(spot, self.list.sel.clone()));
            return;
        }
        if m.command || hit.is_none() && self.tool == Tool::Select { if !m.shift { self.list.sel.clear(); } self.list.act = Some(Act::Box(spot, self.list.sel.clone())); return; }
        match (self.tool, hit) {
            (Tool::Delete, _) => self.list.act = Some(Act::Erase),
            (Tool::Mute, _) => self.list.act = Some(Act::Mute(HashSet::new())),
            (_, Some(i)) => {
                let c = s.playlist.clips[i].clone();
                if m.shift && self.tool != Tool::Paint { self.list.act = Some(Act::Shift(c.id, ptr, beat, track as i64)); return; }
                self.list.from = Some(c.id.clone());
                if !self.list.sel.contains(&c.id) { self.list.sel = [c.id.clone()].into(); }
                if c.kind == "pattern" { self.go_pattern(&c.target); }
                if let Some((r, l)) = edge.filter(|(r, l)| (*r || *l) && self.tool != Tool::Select) { let _ = r; self.list.act = Some(Act::Size(c, l)); return; }
                let v: Vec<Clip> = s.playlist.clips.iter().filter(|c| self.list.sel.contains(&c.id)).cloned().collect();
                self.list.act = Some(Act::Move(v, beat, track as i64));
            }
            (tool, None) => {
                self.list.sel.clear();
                let b = self.snapped(beat);
                let new = self.stamp(b, track);
                if tool == Tool::Paint { self.list.act = Some(Act::Paint(b)); }
                else if let Some(c) = new.and_then(|id| self.doc.song().playlist.clips.iter().find(|c| c.id == id).cloned()) { self.list.sel = [c.id.clone()].into(); self.list.from = Some(c.id.clone()); self.list.act = Some(Act::Move(vec![c], beat, track as i64)); }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn drag(&mut self, ui: &Ui, s: &Song, grid: Rect, hit: Option<usize>, beat: f64, track: usize, ptr: Pos2, ids: &[Rect]) {
        let Some(mut act) = self.list.act.take() else { return };
        match &mut act {
            Act::Seek => { let b = self.rounded(beat); if (b - self.list.mark).abs() > 1e-9 || ui.input(|i| i.pointer.primary_pressed()) { self.list.mark = b; if s.song_mode() { self.send(Cmd::Seek(b)); } } }
            Act::Pan(from, at) => self.list.at = *at - (ptr - *from),
            Act::RightPoint(..) | Act::Track(..) => {}
            Act::Shift(id, from, b0, t0) => if (ptr - *from).length() > 5.0 {
                if !self.list.sel.contains(id) { self.list.sel = [id.clone()].into(); }
                let mut v: Vec<Clip> = s.playlist.clips.iter().filter(|c| self.list.sel.contains(&c.id)).cloned().collect();
                for c in &mut v { c.id = uid(); }
                self.list.sel = v.iter().map(|c| c.id.clone()).collect();
                let n = v.clone();
                self.edit(|d| d.playlist.clips.extend(n));
                act = Act::Move(v, *b0, *t0);
            },
            Act::Curve(h) => self.curve_drag(s, h, ptr, |c| s.playlist.clips.iter().position(|x| x.id == c.id).map_or(Rect::ZERO, |i| ids[i]), self.list.zoom),
            Act::High(k, h, y) => { let (k, h) = (*k, (*h + ptr.y - *y).clamp(30.0, 400.0)); if (s.track_height(k) - h).abs() > 0.5 { self.edit(|d| if let Some(t) = d.playlist.tracks.get_mut(k) { t.h = Some(h); }); } }
            Act::Right(from, id) => if (ptr - *from).length() > 5.0 { let id = id.take(); act = Act::Erase; if let Some(id) = id { self.list.sel.remove(&id); self.edit(|d| d.playlist.clips.retain(|c| c.id != id)); } },
            Act::Erase => if let Some(i) = hit { let id = s.playlist.clips[i].id.clone(); self.list.sel.remove(&id); self.edit(|d| d.playlist.clips.retain(|c| c.id != id)); },
            Act::Mute(done) => if let Some(i) = hit { let id = s.playlist.clips[i].id.clone(); if done.insert(id.clone()) { self.edit(|d| for c in &mut d.playlist.clips { if c.id == id { c.mute ^= true; } }); } },
            Act::Paint(last) => {
                let len = self.brush_len();
                let b = *last + ((beat - *last) / len).floor() * len;
                let taken = s.playlist.clips.iter().any(|c| c.track == track && c.start < b + len - 1e-6 && b < c.start + c.len - 1e-6);
                if b >= 0.0 && !taken { self.stamp(b, track); }
            }
            Act::Move(v, b0, t0) => {
                let lead = v.iter().map(|c| c.start).fold(f64::MAX, f64::min);
                let first = v.first().map_or(0.0, |c| c.start);
                let by = (self.rounded(first + beat - *b0) - first).max(-lead);
                let dt = (track as i64 - *t0).max(-(v.iter().map(|c| c.track).min().unwrap_or(0) as i64));
                let moved = v.iter().filter_map(|c| s.playlist.clips.iter().find(|x| x.id == c.id).map(|x| (x.start - c.start - by).abs() > 1e-9 || x.track as i64 != c.track as i64 + dt)).any(|x| x);
                if moved { self.edit(|d| for c in v.iter() { if let Some(x) = d.playlist.clips.iter_mut().find(|x| x.id == c.id) { x.start = c.start + by; x.track = (c.track as i64 + dt) as usize; } }); }
            }
            Act::Size(c, left) => {
                let b = self.rounded(beat);
                let least = if self.snap_beats() > 0.0 { self.snap_beats().min(c.len) } else { 0.05 };
                let audio = c.kind == "audio";
                let bps = s.bpm / 60.0;
                let mut n = c.clone();
                if *left {
                    let mut by = b.min(c.start + c.len - least) - c.start;
                    if audio { by = by.max(-c.off * bps); }
                    by = by.max(-c.start);
                    n.start += by; n.len -= by;
                    n.off = if audio { c.off + by / bps } else if c.kind == "auto" { c.off + by } else { let l = s.pattern(&c.target).map_or(4.0, |p| s.pattern_beats(p)); (c.off + by).rem_euclid(l) };
                } else {
                    n.len = (b - c.start).max(least);
                    if let (true, Some(d)) = (audio, c.dur_sec) { n.len = n.len.min(((d - c.off) * bps).max(0.05)); }
                }
                if s.playlist.clips.iter().any(|x| x.id == n.id && ((x.len - n.len).abs() > 1e-9 || (x.start - n.start).abs() > 1e-9)) { self.edit(|d| if let Some(x) = d.playlist.clips.iter_mut().find(|x| x.id == n.id) { *x = n; }); }
            }
            Act::Box(from, had) => {
                // past the edge, the song moves along
                let by = |a: f32, lo: f32, hi: f32| (a - hi).max(0.0) - (lo - a).max(0.0);
                let push = vec2(by(ptr.x, grid.left(), grid.right()), by(ptr.y, grid.top(), grid.bottom()));
                if push != Vec2::ZERO { self.list.at += push * ui.input(|i| i.stable_dt).min(0.05) * 8.0; ui.ctx().request_repaint(); }
                let r = Rect::from_two_pos(self.list.corner + *from, ptr);
                if r.width().max(r.height()) < 5.0 { self.list.sel = had.clone(); self.list.act = Some(act); return; }
                let p = ui.painter().with_clip_rect(grid);
                p.rect(r, 2, alpha(th().accent, 0.12), Stroke::new(1.0, th().accent), StrokeKind::Inside);
                self.list.sel = s.playlist.clips.iter().zip(ids).filter(|(c, b)| b.intersects(r) || had.contains(&c.id)).map(|(c, _)| c.id.clone()).collect();
            }
        }
        self.list.act = Some(act);
    }

    /// The sound chosen for placing: its channel, and how long it is in seconds.
    fn sound_brush(&self) -> Option<(String, f64)> {
        let s = self.doc.song();
        let c = s.channel(self.list.brush.as_deref()?).filter(|c| c.kind == "audio")?;
        let d = s.playlist.clips.iter().filter(|x| x.target == c.id).find_map(|x| x.dur_sec).or_else(|| Some(self.bank.wait(c.file.as_deref()?).ok()?.secs()))?;
        Some((c.id.clone(), d))
    }
    fn brush_len(&self) -> f64 { let s = self.doc.song(); self.sound_brush().map_or_else(|| s.pattern_beats(s.cur()), |b| b.1 * s.bpm / 60.0) }
    /// Places the chosen pattern or sound; its id.
    fn stamp(&mut self, start: f64, track: usize) -> Option<String> {
        let b = self.sound_brush();
        self.edit(|d| {
            d.mode = "song".into();
            let Some((id, secs)) = b else { let id = d.current_pattern.clone(); return d.place_pattern(&id, start, track) };
            let c = Clip { id: uid(), track, kind: "audio".into(), target: id, start, len: secs * d.bpm / 60.0, dur_sec: Some(secs), ..Default::default() };
            let id = c.id.clone();
            d.playlist.clips.push(c);
            Some(id)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn clip(&mut self, p: &Painter, s: &Song, c: &Clip, r: Rect, off: bool, sel: bool, mouse: Option<Pos2>, now: Option<f64>) {
        let t = th();
        let curve = (c.kind == "auto").then(|| named(s, c));
        let (name, color) = if let Some((n, k)) = &curve { (n.as_str(), *k) } else if c.kind == "pattern" { s.pattern(&c.target).map_or(("?", t.dim), |x| (x.name.as_str(), hex(&x.color))) } else { s.channel(&c.target).map_or(("?", t.dim), |x| (x.name.as_str(), hex(&x.color))) };
        let color = if off { mix(color, t.dim, 0.75) } else { color };
        p.rect_filled(r, 4, mix(color, t.cv_bg, if curve.is_some() { 0.86 } else { 0.72 }));
        let top = Rect::from_min_size(r.min, vec2(r.width(), BAR));
        p.rect_filled(top, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, color);
        if r.width() > 14.0 { let g = line(p, name, ui_font(10.0), hex("#101216"), r.width() - 8.0); p.galley(top.min + vec2(5.0, 0.5), g, hex("#101216")); }
        let b = Rect::from_min_max(pos2(r.left() + 1.0, top.bottom() + 2.0), r.max - vec2(1.0, 3.0));
        let vis = b.intersect(p.clip_rect());
        let z = r.width() / c.len as f32;
        let ink = mix(color, Color32::WHITE, 0.62);
        if vis.width() <= 0.0 {}
        else if curve.is_some() { draw(p, s, c, r, z, color, mouse, now); }
        else if c.kind == "pattern" {
            if let Some(pt) = s.pattern(&c.target) {
                let len = s.pattern_beats(pt);
                let q = p.with_clip_rect(vis);
                let rows = pt.data.len().max(1) as f32;
                let (lo, hi) = pt.data.values().flat_map(|c| &c.notes).fold((127, 0), |(a, b), n| (a.min(n.p), b.max(n.p)));
                let nh = (b.height() / ((hi - lo) as f32 + 1.0).max(8.0)).min(4.0);
                let mut base = -c.off.rem_euclid(len);
                while base < c.len {
                    let x0 = r.left() + base as f32 * z;
                    if x0 < vis.right() && x0 + len as f32 * z > vis.left() {
                        for (k, d) in pt.data.values().enumerate() {
                            let y = b.top() + (k as f32 + 0.5) / rows * b.height();
                            for (i, _) in d.steps.iter().enumerate().filter(|(_, s)| s.is_on()) { q.rect_filled(Rect::from_min_size(pos2(x0 + i as f32 * 0.25 * z, y - 1.0), vec2((0.25 * z - 1.0).max(1.0), 2.5)), 0, ink); }
                            for n in &d.notes { let y = b.bottom() - ((n.p - lo) as f32 + 1.0) * b.height() / ((hi - lo) as f32 + 1.0).max(8.0); q.rect_filled(Rect::from_min_size(pos2(x0 + n.s as f32 * z, y), vec2((n.d as f32 * z - 1.0).max(1.0), nh.max(1.5))), 0, ink); }
                        }
                    }
                    base += len;
                }
            }
        } else if let Some(w) = s.channel(&c.target).and_then(|x| x.file.clone()).and_then(|f| self.wave(&f)) {
            let dur = c.dur_sec.unwrap_or(1.0).max(0.01);
            let per = w.len() as f64 / dur; // points a second
            let secs = |x: f32| c.off + f64::from((x - r.left()) / z) * 60.0 / s.bpm;
            let mut m = Mesh::default();
            let mut x = vis.left().floor();
            while x < vis.right() {
                let (i0, i1) = ((secs(x) * per) as usize, (secs(x + 1.0) * per) as usize + 1);
                if i0 >= w.len() { break; }
                let v = w[i0..i1.min(w.len())].iter().fold(0f32, |a, b| a.max(*b)).min(1.0);
                m.add_colored_rect(Rect::from_center_size(pos2(x + 0.5, b.center().y), vec2(1.0, (v * b.height()).max(1.0))), ink);
                x += 1.0;
            }
            p.add(m);
        }
        if sel { p.rect_filled(r, 4, Color32::from_white_alpha(38)); }
        p.rect_stroke(r, 4, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { Color32::WHITE } else { mix(color, Color32::BLACK, 0.25) }), StrokeKind::Inside);
    }

    fn heads(&mut self, ui: &mut Ui, s: &Song, r: Rect, y: f32, tops: &[f32]) {
        let t = th();
        let mut u = ui.new_child(UiBuilder::new().max_rect(r).id_salt("heads"));
        u.set_clip_rect(r.intersect(ui.clip_rect()));
        u.painter().rect_filled(r, 0, t.panel);
        for (k, tr) in s.playlist.tracks.iter().enumerate() {
            let h = Rect::from_min_size(pos2(r.left(), r.top() + tops[k] - y), vec2(r.width(), tops[k + 1] - tops[k] - 1.0));
            if !h.intersects(r) { continue; }
            let c = tr.color.as_deref().map(|c| if tr.mute { mix(hex(c), t.dim, 0.75) } else { hex(c) });
            shade(u.painter(), h, 0, c.map_or(t.panel3, |c| mix(c, t.panel3, 0.62)), c.map_or(t.panel, |c| mix(c, t.panel, 0.78)));
            if let Some(c) = c { u.painter().rect_filled(Rect::from_min_size(h.min, vec2(4.0, h.height())), 0, c); }
            let x = u.interact(h, u.scope_id().with(k), Sense::click_and_drag());
            let ink = if tr.mute { t.dim } else { t.text };
            if let Some(i) = &tr.icon { icon(u.painter(), h.min + vec2(20.0, 14.0), 16.0, i, if tr.mute { t.dim } else { c.map_or(t.text, |c| mix(c, Color32::WHITE, 0.35)) }); }
            let from = if tr.icon.is_some() { 33.0 } else { 10.0 };
            put_in(u.painter(), Rect::from_min_size(h.min + vec2(from, 5.0), vec2(h.width() - from - 28.0, 18.0)), Align::Min, &tr.name, ui_font(12.0), ink);
            let q = Rect::from_center_size(pos2(h.left() + 20.0, h.top() + 33.0), vec2(22.0, 16.0));
            if h.height() > 42.0 {
                let m = u.interact(q, u.scope_id().with(("more", k)), Sense::click()).on_hover_text("Colour, icon, name and more");
                let open = Popup::is_id_open(u.ctx(), Popup::default_response_id(&m));
                if m.hovered() || open { u.painter().rect_filled(q, 4, t.panel3); }
                icon(u.painter(), q.center(), 14.0, "more", if x.hovered() || m.hovered() || open { t.text } else { alpha(t.muted, 0.6) });
                Popup::menu(&m).show(|ui| self.track_menu(ui, k));
            }
            if led(&mut u, pos2(h.right() - 14.0, h.center().y), 4.5, ("tm", k), !tr.mute, t.pulse, "Track on or off").clicked() { self.edit(|d| d.playlist.tracks[k].mute ^= true); }
            let e = u.interact(Rect::from_min_max(pos2(h.left(), h.bottom() - 5.0), pos2(h.right(), h.bottom() + 1.0)), u.scope_id().with(("high", k)), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical).on_hover_text("Drag to make the track higher. Double-click: as usual");
            if e.double_clicked() { self.edit(|d| d.playlist.tracks[k].h = None); }
            else if e.is_pointer_button_down_on() && self.list.act.is_none() && u.input(|i| i.pointer.primary_pressed()) { self.list.act = Some(Act::High(k, tops[k + 1] - tops[k], u.ctx().pointer_latest_pos().unwrap_or_default().y)); }
            if x.drag_started_by(PointerButton::Primary) && self.list.act.is_none() { self.list.act = Some(Act::Track(k, k)); }
            if x.hovered() { self.hint = "Drag a track up or down to move it, double-click renames it, right-click shows colour, icon and more".into(); }
            x.context_menu(|ui| self.track_menu(ui, k));
            if x.double_clicked() { self.ask = Some(crate::app::Ask::Name("Rename the track".into(), tr.name.clone(), Box::new(move |a, s| a.edit(|d| if let Some(t) = d.playlist.tracks.get_mut(k) { t.name = s; })))); }
        }
        let b = Rect::from_min_size(pos2(r.left() + 8.0, r.top() + tops[tops.len() - 1] - y + 7.0), vec2(r.width() - 16.0, 26.0));
        if b.intersects(r) && btn(&mut u, b, "newtrack", "+ Track", false).on_hover_text("Add a track. Double-click its name to rename it").clicked() {
            self.edit(|d| { d.add_track(); });
            self.list.at.y = f32::MAX; // down to the new one
        }
        if let Some(Act::Track(k, gap)) = &mut self.list.act {
            let at = u.ctx().pointer_latest_pos().unwrap_or_default().y;
            let f = at - r.top() + y;
            *gap = (0..tops.len()).min_by(|a, b| (tops[*a] - f).abs().total_cmp(&(tops[*b] - f).abs())).unwrap_or(0);
            u.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(h) = tops.get(*k + 1) { u.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.top() + tops[*k] - y), pos2(r.right(), r.top() + h - y)), 0, alpha(t.accent, 0.22)); }
            // no line where nothing would change
            if *gap != *k && *gap != *k + 1 { let l = r.top() + tops[*gap] - y; ui.painter().hline(r.left()..=ui.max_rect().right(), l.clamp(r.top() + 1.0, r.bottom() - 1.0), Stroke::new(3.0, t.accent)); }
            let push = (at - r.bottom()).max(0.0) - (r.top() - at).max(0.0);
            if push != 0.0 { self.list.at.y += push * u.input(|i| i.stable_dt).min(0.05) * 8.0; u.ctx().request_repaint(); }
        }
    }

    fn pattern_list(&mut self, ui: &mut Ui, r: Rect) {
        let t = th();
        shade(ui.painter(), r, 0, t.panel, t.bg2);
        put(ui.painter(), r.min + vec2(9.0, 16.0), Align2::LEFT_CENTER, "Patterns", bold(10.0), t.dim);
        let s = self.song();
        let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(r.min + vec2(6.0, 28.0), r.max - vec2(2.0, 4.0))).id_salt("plpat"));
        ScrollArea::vertical().auto_shrink(false).show(&mut c, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for p in &s.patterns {
                let (b, x) = ui.allocate_exact_size(vec2(r.width() - 20.0, 26.0), Sense::click_and_drag());
                let on = p.id == s.current_pattern && self.list.brush.is_none();
                ui.painter().rect_filled(b, 5, if on { t.panel3 } else if x.hovered() { t.panel2 } else { t.sink2 });
                ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(3.0, b.height())), 1, hex(&p.color));
                put_in(ui.painter(), b.shrink2(vec2(9.0, 0.0)), Align::Min, &p.name, ui_font(12.0), if on { t.text } else { t.muted });
                x.dnd_set_drag_payload(Drag::Pattern(p.id.clone()));
                if x.clicked() { self.go_pattern(&p.id); }
                if x.double_clicked() { self.wins.open(&self.ctx.clone(), Win::Rack); }
                x.context_menu(|ui| self.pattern_menu(ui, &p.id));
            }
            let (b, _) = ui.allocate_exact_size(vec2(r.width() - 20.0, 26.0), Sense::hover());
            if btn(ui, b, "newpat", "+ Pattern", false).clicked() { self.new_pattern(); }
            let sounds: Vec<&Channel> = s.channels.iter().filter(|c| c.kind == "audio").collect();
            if !sounds.is_empty() { ui.add_space(6.0); ui.label(RichText::new("Sounds").font(bold(10.0)).color(t.dim)); }
            for c in sounds {
                let (b, x) = ui.allocate_exact_size(vec2(r.width() - 20.0, 26.0), Sense::click());
                let on = self.list.brush.as_ref() == Some(&c.id);
                ui.painter().rect_filled(b, 5, if on { t.panel3 } else if x.hovered() { t.panel2 } else { t.sink2 });
                ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(3.0, b.height())), 1, hex(&c.color));
                put_in(ui.painter(), b.shrink2(vec2(9.0, 0.0)), Align::Min, &c.name, ui_font(12.0), if on { t.text } else { t.muted });
                if x.on_hover_text("Click it, then click in the playlist to place it again").clicked() { self.list.brush = Some(c.id.clone()); }
            }
        });
    }
}
