//! The sound map: every preset and pack sound as a point, those that sound alike side by side.
use crate::app::App;
use crate::look::*;
use crate::widgets::*;
use crate::windows::Win;
use eframe::egui::*;
use musico_core::engine::Cmd;
use musico_core::nebula::{self, KINDS, Star, Voice};
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}, mpsc};

const COLS: [&str; 7] = ["#E8B04B", "#FF5A3C", "#8C9BFF", "#5BC0F8", "#2FD3B5", "#F27BB0", "#A0A4AE"];

pub struct Sky { stars: Vec<Star>, wait: Option<(mpsc::Receiver<Vec<Star>>, Arc<AtomicUsize>, usize)>, stop: Arc<AtomicBool>, find: String, kind: Option<usize>, home: String, sel: Option<usize>, zoom: f32, at: Vec2, lit: Vec<(usize, f64)> }
impl Default for Sky { fn default() -> Self { Sky { stars: vec![], wait: None, stop: Arc::default(), find: String::new(), kind: None, home: String::new(), sel: None, zoom: 1.0, at: Vec2::ZERO, lit: vec![] } } }
impl Drop for Sky { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }

impl App {
    fn sky_begin(&mut self) {
        let (tx, rx) = mpsc::channel();
        let (n, stop, ctx) = (Arc::new(AtomicUsize::new(0)), self.sky.stop.clone(), self.ctx.clone());
        let all = nebula::all();
        self.sky.wait = Some((rx, n.clone(), all.len()));
        std::thread::spawn(move || { let v = nebula::map(all, &n, &|| stop.load(Ordering::Relaxed)); let _ = tx.send(v); ctx.request_repaint(); });
    }
    fn sky_play(&mut self, i: usize) {
        let Some(s) = self.sky.stars.get(i) else { return };
        if let Some(x) = nebula::listen(&s.voice, &self.bank, self.sr.max(22050.0)) { self.send(Cmd::Preview(Some(Arc::new(x)))); }
        self.sky.sel = Some(i);
        let now = self.ctx.input(|i| i.time);
        self.sky.lit.push((i, now));
    }
    fn sky_add(&mut self, i: usize) { match self.sky.stars.get(i).map(|s| s.voice.clone()) { Some(Voice::Preset(k, p)) => self.add_inst(&k, &p), Some(Voice::Sound(s)) => self.add_sampler(&s), None => {} } }
    /// The point that is the sound of the chosen channel now.
    fn sky_mine(&self) -> Option<usize> {
        let c = self.doc.song().channel(&self.ch)?;
        self.sky.stars.iter().position(|s| match &s.voice { Voice::Preset(k, p) => c.synth.as_deref() == Some(k) && c.preset.as_deref() == Some(p), Voice::Sound(s) => c.kind == "sampler" && c.sample.as_deref() == Some(s) })
    }

    pub fn sky_ui(&mut self, ui: &mut Ui, body: Rect) {
        let t = th();
        if self.sky.stars.is_empty() && self.sky.wait.is_none() { self.sky_begin(); }
        if let Some((rx, n, all)) = &self.sky.wait {
            let k = n.load(Ordering::Relaxed);
            if let Ok(v) = rx.try_recv() { self.sky.stars = v; self.sky.wait = None; }
            else {
                put(ui.painter(), body.center() - vec2(0.0, 16.0), Align2::CENTER_CENTER, &format!("Listening to {all} sounds…"), head(15.0), t.text);
                let r = Rect::from_center_size(body.center() + vec2(0.0, 14.0), vec2(260.0, 6.0));
                ui.painter().rect_filled(r, 3, t.sink1);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * k as f32 / (*all).max(1) as f32, 6.0)), 3, t.accent);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                return;
            }
        }
        // search, kinds, one instrument
        let top = Rect::from_min_size(body.min + vec2(10.0, 8.0), vec2(body.width() - 20.0, 26.0));
        ui.put(Rect::from_min_size(top.min, vec2(150.0, 26.0)), TextEdit::singleline(&mut self.sky.find).hint_text("Search…").margin(vec2(8.0, 5.0)));
        let mut homes: Vec<String> = vec![];
        for s in &self.sky.stars { if !homes.contains(&s.home) { homes.push(s.home.clone()); } }
        let now = if self.sky.home.is_empty() { "Every instrument".to_string() } else { self.sky.home.clone() };
        if let Some(i) = pick(ui, Rect::from_min_size(pos2(top.left() + 158.0, top.top()), vec2(150.0, 26.0)), "home", &now, || std::iter::once("Every instrument".to_string()).chain(homes.iter().cloned()).collect()) { self.sky.home = if i == 0 { String::new() } else { homes[i - 1].clone() }; }
        let mut x = top.left() + 318.0;
        for (i, k) in KINDS.iter().enumerate() {
            let w = line(ui.painter(), k, ui_font(11.5), t.text, 200.0).size().x + 26.0;
            if x + w > top.right() { break; }
            let r = Rect::from_min_size(pos2(x, top.top()), vec2(w, 26.0));
            let b = ui.interact(r, ui.scope_id().with(("kind", i)), Sense::click());
            let on = self.sky.kind == Some(i);
            if on { ui.painter().rect_filled(r, 13, hex(COLS[i])); } else if b.hovered() { ui.painter().rect_filled(r, 13, alpha(t.text, 0.08)); }
            ui.painter().circle_filled(pos2(x + 11.0, r.center().y), 4.0, if on { t.ink } else { hex(COLS[i]) });
            put(ui.painter(), pos2(x + 20.0, r.center().y), Align2::LEFT_CENTER, k, ui_font(11.5), if on { t.ink } else { t.muted });
            if b.clicked() { self.sky.kind = if on { None } else { Some(i) }; }
            x += w + 2.0;
        }

        let foot = Rect::from_min_max(pos2(body.left() + 10.0, body.bottom() - 44.0), body.max - vec2(10.0, 8.0));
        let r = Rect::from_min_max(pos2(body.left() + 10.0, top.bottom() + 8.0), pos2(body.right() - 10.0, foot.top() - 8.0));
        let resp = ui.interact(r, ui.scope_id().with("sky"), Sense::click_and_drag());
        shade(ui.painter(), r, 9, hex("#171A2B"), hex("#0B0C14"));
        let p = ui.painter().with_clip_rect(r.shrink(1.0));
        let ptr = ui.ctx().pointer_latest_pos().unwrap_or_default();
        let inner = r.shrink2(vec2(46.0, 34.0));
        if resp.contains_pointer() {
            let (d, z) = ui.input_mut(|i| (std::mem::take(&mut i.smooth_scroll_delta), i.zoom_delta()));
            let k = (z * (d.y * 0.004).exp()).clamp(0.5, 2.0);
            let new = (self.sky.zoom * k).clamp(1.0, 8.0);
            let k = new / self.sky.zoom;
            let c = ptr - r.center();
            self.sky.at = c - (c - self.sky.at) * k;
            self.sky.zoom = new;
        }
        if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) { self.sky.at += resp.drag_delta(); }
        let most = r.size() * (self.sky.zoom - 1.0) * 0.5;
        self.sky.at = self.sky.at.clamp(-most, most);
        let (z, off) = (self.sky.zoom, self.sky.at);
        let place = |s: &Star| r.center() + (inner.min + vec2(s.x * inner.width(), (1.0 - s.y) * inner.height()) - r.center()) * z + off;
        let words = self.sky.find.to_lowercase();
        let shown: Vec<bool> = self.sky.stars.iter().map(|s| (words.is_empty() || words.split_whitespace().all(|w| s.name.to_lowercase().contains(w) || s.home.to_lowercase().contains(w) || s.kind.to_lowercase().contains(w))) && self.sky.kind.is_none_or(|k| s.kind == KINDS[k]) && (self.sky.home.is_empty() || s.home == self.sky.home)).collect();
        let at: Vec<Pos2> = self.sky.stars.iter().map(place).collect();
        let col = |s: &Star| hex(COLS[KINDS.iter().position(|k| *k == s.kind).unwrap_or(6)]);
        // soft light behind each, so kinds look like clouds
        for (i, (s, c)) in self.sky.stars.iter().zip(&at).enumerate() { if shown[i] { for (rad, a) in [(46.0, 0.016), (28.0, 0.026)] { p.circle_filled(*c, rad * z.sqrt(), alpha(col(s), a)); } } }
        for (a, s, al) in [(pos2(r.left() + 10.0, r.bottom() - 12.0), "dark", Align2::LEFT_CENTER), (pos2(r.right() - 10.0, r.bottom() - 12.0), "bright", Align2::RIGHT_CENTER), (pos2(r.left() + 10.0, r.top() + 12.0), "long", Align2::LEFT_CENTER)] { put(&p, a, al, s, ui_font(10.0), Color32::from_white_alpha(70)); }
        let near = resp.contains_pointer().then(|| at.iter().enumerate().filter(|(i, c)| shown[*i] && c.distance(ptr) < 20.0).min_by(|a, b| a.1.distance(ptr).total_cmp(&b.1.distance(ptr))).map(|x| x.0)).flatten();
        let mine = self.sky_mine();
        let time = ui.input(|i| i.time);
        self.sky.lit.retain(|l| time - l.1 < 1.2);
        for (i, since) in &self.sky.lit { let k = ((time - since) / 1.2) as f32; p.circle_stroke(at[*i], 8.0 + 34.0 * k, Stroke::new(2.0, alpha(col(&self.sky.stars[*i]), 1.0 - k))); }
        if !self.sky.lit.is_empty() { ui.ctx().request_repaint(); }
        let mut names: Vec<Rect> = vec![];
        for (i, s) in self.sky.stars.iter().enumerate() {
            let on = shown[i];
            let hot = near == Some(i) || self.sky.sel == Some(i);
            let rad = if hot { 8.0 } else { 4.6 } * z.powf(0.3);
            if !on { p.circle_filled(at[i], 2.2, Color32::from_white_alpha(22)); continue; }
            p.circle_filled(at[i], rad, col(s));
            if matches!(s.voice, Voice::Sound(_)) { p.circle_filled(at[i], rad * 0.45, hex("#12141E")); }
            if hot || mine == Some(i) { p.circle_stroke(at[i], rad + 3.0, Stroke::new(1.6, if mine == Some(i) { Color32::WHITE } else { alpha(Color32::WHITE, 0.6) })); }
        }
        // names: the ones pointed at and chosen first, then as many as there is room for
        let few = shown.iter().filter(|s| **s).count() < 40;
        let order = near.into_iter().chain(self.sky.sel).chain(mine).chain(0..at.len());
        for (k, i) in order.enumerate() {
            let s = &self.sky.stars[i];
            let first = near == Some(i) || self.sky.sel == Some(i) || mine == Some(i);
            if !shown[i] || !(first || few || z > 1.7) || !r.contains(at[i]) { continue; }
            if k > 3 && first { continue; }
            let g = p.layout_no_wrap(s.name.clone(), if first { bold(12.5) } else { ui_font(10.5) }, if first { Color32::WHITE } else { Color32::from_white_alpha(150) });
            let q = Rect::from_min_size(at[i] + vec2(12.0, -g.size().y / 2.0), g.size());
            if !first && names.iter().any(|n| n.expand(2.0).intersects(q)) { continue; }
            if first { p.rect_filled(q.expand2(vec2(5.0, 2.0)), 5, Color32::from_black_alpha(190)); }
            p.galley(q.min, g, t.text);
            names.push(q);
        }
        p.rect_stroke(r, 9, Stroke::new(1.0, t.line), StrokeKind::Inside);
        if resp.contains_pointer() { self.hint = "Click a point to hear it, or press and glide over many · double-click adds it · wheel zooms, right-drag moves".into(); if near.is_some() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); } }
        // a press plays; gliding with the button down plays what it passes
        let press = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
        if let Some(i) = near && press && (ui.input(|i| i.pointer.primary_pressed()) || self.sky.sel != Some(i)) { self.sky_play(i); }
        if resp.double_clicked() && let Some(i) = near { self.sky_add(i); }

        // the chosen sound
        sunken(ui.painter(), foot, 8);
        let Some(i) = self.sky.sel.or(mine) else { put(ui.painter(), foot.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "Sounds that are alike lie side by side. Click one to hear it.", ui_font(12.0), t.muted); return };
        let s = self.sky.stars[i].clone();
        ui.painter().circle_filled(foot.left_center() + vec2(15.0, 0.0), 5.0, col(&s));
        put_in(ui.painter(), Rect::from_min_max(pos2(foot.left() + 28.0, foot.top()), pos2(foot.right() - 380.0, foot.bottom())), Align::Min, &format!("{} · {} · {}", s.name, s.home, s.kind), bold(12.5), t.text);
        let cell = |k: f32, w: f32| Rect::from_min_size(pos2(foot.right() - k, foot.top() + 4.0), vec2(w, foot.height() - 8.0));
        if btn(ui, cell(374.0, 62.0), "near", "Similar", false).on_hover_text("Goes to the nearest sound that you have not heard just now").clicked() {
            let c = &self.sky.stars[i];
            let heard: Vec<usize> = ui.data(|d| d.get_temp(Id::unique("skyheard"))).unwrap_or_default();
            let next = (0..self.sky.stars.len()).filter(|k| *k != i && !heard.contains(k) && shown[*k]).min_by(|a, b| { let d = |k: usize| { let s = &self.sky.stars[k]; (s.x - c.x).hypot(s.y - c.y) }; d(*a).total_cmp(&d(*b)) });
            let mut heard = heard; heard.push(i); if heard.len() > 12 { heard.remove(0); }
            ui.data_mut(|d| d.insert_temp(Id::unique("skyheard"), heard));
            if let Some(k) = next { self.sky_play(k); }
        }
        let ch = self.doc.song().channel(&self.ch).filter(|c| c.kind != "audio" && c.kind != "vst").cloned();
        if btn(ui, cell(306.0, 190.0), "swap", &ch.as_ref().map_or("No channel chosen".into(), |c| format!("Use it for {}", c.name)), false).on_hover_text("Gives the chosen channel this sound. Its notes stay").clicked() && let Some(c) = ch {
            self.edit(|d| if let Some(x) = d.channel_mut(&c.id) { x.params.clear(); match &s.voice { Voice::Preset(k, p) => { x.kind = "synth".into(); x.synth = Some(k.clone()); x.preset = Some(p.clone()); x.sample = None; } Voice::Sound(f) => { x.kind = "sampler".into(); x.synth = None; x.preset = None; x.sample = Some(f.clone()); } } });
            self.say(format!("{} plays “{}” now", c.name, s.name));
        }
        if btn(ui, cell(110.0, 104.0), "add", "Add a channel", true).clicked() { self.sky_add(i); self.wins.open(&self.ctx.clone(), Win::Sky); }
    }
}
