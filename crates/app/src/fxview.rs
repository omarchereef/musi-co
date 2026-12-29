//! The moving pictures in the windows of effects: the compressor's levels, the pitch of a voice, one large knob.
use crate::app::App;
use crate::look::*;
use crate::widgets::*;
use eframe::egui::*;
use musico_core::defs::{Unit, num, text};
use musico_core::engine::LENSES;
use musico_core::model::*;
use musico_core::plan::key;
use serde_json::{Value, json};

/// The effects whose windows are open, as many as the engine can look at.
#[derive(Default)]
pub struct Looks { asked: Vec<String>, now: [Option<String>; LENSES] }

fn db(x: f32) -> f32 { 20.0 * x.max(1e-6).log10() }

impl App {
    /// Tells the engine which effects to look at.
    pub fn looks_frame(&mut self) {
        let asked = std::mem::take(&mut self.looks.asked);
        for s in &mut self.looks.now { if s.as_ref().is_some_and(|s| !asked.contains(s)) { *s = None; } }
        for id in asked { if !self.looks.now.iter().flatten().any(|s| *s == id) && let Some(free) = self.looks.now.iter_mut().find(|s| s.is_none()) { *free = Some(id); } }
        if let Some(r) = &self.remote { for (l, s) in r.shared.lenses.iter().zip(&self.looks.now) { l.watch(s.as_deref().map_or(0, key)); } }
    }
    fn look_into(&mut self, id: &str) -> Vec<[f32; 5]> {
        self.looks.asked.push(id.into());
        let k = self.looks.now.iter().position(|s| s.as_deref() == Some(id));
        match (k, &self.remote) { (Some(k), Some(r)) => r.shared.lenses[k].points(), _ => vec![] }
    }

    /// The picture on top of an effect's knobs, if it has one, and what was changed on it.
    pub fn fx_picture(&mut self, ui: &mut Ui, id: &str, kind: &str, p: &Params, w: f32) -> Vec<(String, Value)> {
        match kind { "pressure" => self.pressure_view(ui, id, p, w), "rider" => { self.rider_view(ui, id, p, w); vec![] } _ => vec![] }
    }

    /// What goes in (grey), what comes out (coloured), what is taken away (from the top), and the threshold, to be dragged.
    fn pressure_view(&mut self, ui: &mut Ui, id: &str, p: &Params, w: f32) -> Vec<(String, Value)> {
        let t = th();
        let v = self.look_into(id);
        let (all, _) = ui.allocate_exact_size(vec2(w, 186.0), Sense::hover());
        let r = Rect::from_min_max(all.min, pos2(all.right() - 196.0, all.bottom()));
        let x = ui.interact(r, ui.scope_id().with("hist"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
        let q = ui.painter().with_clip_rect(r.shrink(1.0));
        ui.painter().rect_filled(r, 7, hex("#12141A"));
        const LOW: f32 = -60.0;
        let y = |d: f32| r.top() + 4.0 + (-d / -LOW).clamp(0.0, 1.0) * (r.height() - 8.0);
        for d in [-12, -24, -36, -48] { q.hline(r.x_range(), y(d as f32), Stroke::new(1.0, Color32::from_white_alpha(14))); put(&q, pos2(r.right() - 6.0, y(d as f32) - 6.0), Align2::RIGHT_CENTER, &d.to_string(), mono(8.5), Color32::from_white_alpha(80)); }
        let n = v.len().max(1);
        let px = |i: usize| r.left() + i as f32 / (n - 1).max(1) as f32 * r.width();
        let area = |k: usize, c: Color32| {
            let mut m = Mesh::default();
            for (i, s) in v.iter().enumerate() { let a = pos2(px(i), y(db(s[k]))); m.colored_vertex(a, c); m.colored_vertex(pos2(a.x, r.bottom()), alpha(c, 0.25)); if i > 0 { let b = i as u32 * 2; m.add_triangle(b - 2, b - 1, b); m.add_triangle(b - 1, b, b + 1); } }
            q.add(m);
        };
        area(0, Color32::from_white_alpha(46));
        area(1, alpha(t.accent, 0.5));
        q.line(v.iter().enumerate().map(|(i, s)| pos2(px(i), y(db(s[1])))).collect(), Stroke::new(1.2, t.accent));
        let gr = hex("#6FC3FF");
        q.line(v.iter().enumerate().map(|(i, s)| pos2(px(i), y(-s[2].abs()))).collect(), Stroke::new(1.8, gr));
        let auto = num(p, "auto_th") > 0.5;
        let last = v.last().copied().unwrap_or_default();
        let live = self.playing() || last[0] > 1e-5;
        let set = num(p, "threshold");
        let mut out = vec![];
        let mut now = if auto && live { last[3] } else { set };
        if (x.dragged() || x.clicked()) && let Some(at) = x.interact_pointer_pos() {
            now = (LOW * ((at.y - r.top() - 4.0) / (r.height() - 8.0)).clamp(0.0, 1.0) * 10.0).round() / 10.0;
            out.push(("threshold".into(), json!(now)));
            if auto { out.push(("auto_th".into(), json!(0))); }
        }
        let gold = hex("#F2D94E");
        for k in 0..(r.width() / 8.0) as usize { q.hline(r.left() + k as f32 * 8.0..=r.left() + k as f32 * 8.0 + 4.5, y(now), Stroke::new(1.4, gold)); }
        put(&q, pos2(r.left() + 7.0, y(now) + if now > -8.0 { 9.0 } else { -8.0 }), Align2::LEFT_CENTER, &format!("{}{now:.1} dB", if auto { "Auto " } else { "Threshold " }), mono(9.0), gold);
        ui.painter().rect_stroke(r, 7, Stroke::new(1.0, t.line), StrokeKind::Inside);
        x.on_hover_text("Grey: what goes in. Coloured: what comes out. Blue: how much is taken away. Drag up or down to set the threshold.");

        // the curve, and where the sound is on it
        let c = Rect::from_min_size(pos2(r.right() + 8.0, r.top()), Vec2::splat(116.0));
        ui.painter().rect_filled(c, 7, hex("#12141A"));
        ui.painter().rect_stroke(c, 7, Stroke::new(1.0, t.line), StrokeKind::Inside);
        let g = c.shrink(5.0);
        let cq = ui.painter().with_clip_rect(c.shrink(1.0));
        let at = |i: f32, o: f32| pos2(g.left() + (1.0 + i / 60.0) * g.width(), g.bottom() - (1.0 + o / 60.0) * g.height());
        cq.line_segment([at(-60.0, -60.0), at(0.0, 0.0)], Stroke::new(1.0, Color32::from_white_alpha(35)));
        let up = text(p, "algo") == "upward";
        let ratio = num(p, "ratio").max(1.0);
        let shape = |i: f32| if up == (i < now) { now + (i - now) / ratio } else { i };
        cq.line((0..=60).map(|k| { let i = k as f32 - 60.0; at(i, shape(i)) }).collect(), Stroke::new(1.8, t.accent));
        if live && last[0] > 1e-3 { let i = db(last[0]).min(0.0); cq.circle_filled(at(i, shape(i)), 4.0, Color32::WHITE); }
        put_in(ui.painter(), Rect::from_min_max(pos2(c.left(), c.bottom() + 4.0), pos2(c.right(), c.bottom() + 20.0)), Align::Center, &format!("{} · {:.1}:1", musico_core::defs::effect("pressure").and_then(|u| u.defs.iter().find(|d| d.k == "algo")).and_then(|d| Some(d.labels.get(d.opts.iter().position(|o| o.as_str() == Some(text(p, "algo")))?)?.clone())).unwrap_or_default(), ratio), ui_font(10.5), t.muted);
        let recent = |k: usize| v[v.len().saturating_sub(24)..].iter().fold(0f32, |a, s| if s[k].abs() > a.abs() { s[k] } else { a });
        let taken = if live { recent(2) } else { 0.0 };
        put_in(ui.painter(), Rect::from_min_max(pos2(c.left(), c.bottom() + 22.0), pos2(c.right(), c.bottom() + 46.0)), Align::Center, &format!("{:+.1} dB", if taken.abs() < 0.05 { 0.0 } else { -taken }), mono(17.0), gr);
        put_in(ui.painter(), Rect::from_min_max(pos2(c.left(), c.bottom() + 48.0), pos2(c.right(), c.bottom() + 64.0)), Align::Center, "gain change", ui_font(10.0), t.dim);
        for (k, (n, l)) in [("IN", recent(0)), ("OUT", recent(1))].into_iter().enumerate() {
            let m = Rect::from_min_max(pos2(c.right() + 14.0 + k as f32 * 32.0, r.top()), pos2(c.right() + 30.0 + k as f32 * 32.0, r.bottom() - 16.0));
            meter(ui.painter(), m, if live { l } else { 0.0 });
            put(ui.painter(), pos2(m.center().x, r.bottom() - 6.0), Align2::CENTER_CENTER, n, mono(8.5), t.dim);
        }
        ui.add_space(8.0);
        out
    }

    /// The pitch heard (grey) and the pitch sung (coloured), over the keys, and how far off the singer is.
    fn rider_view(&mut self, ui: &mut Ui, id: &str, p: &Params, w: f32) {
        let t = th();
        let v = self.look_into(id);
        let (all, _) = ui.allocate_exact_size(vec2(w, 196.0), Sense::hover());
        let r = Rect::from_min_max(all.min, pos2(all.right() - 118.0, all.bottom()));
        ui.painter().rect_filled(r, 7, hex("#12141A"));
        const KEYS: f32 = 34.0;
        const SPAN: f32 = 18.0;
        let heard: Vec<f32> = v.iter().flat_map(|s| [s[3], s[4]]).filter(|x| *x > 0.0).collect();
        // the picture follows the voice, slowly
        let mid = if heard.is_empty() { 60.0 } else { let mut h = heard.clone(); h.sort_by(f32::total_cmp); h[h.len() / 2] };
        let mem = ui.scope_id().with("mid");
        let was = ui.data(|d| d.get_temp::<f32>(mem)).unwrap_or(mid);
        let mid = if (mid - was).abs() > 14.0 { mid } else { was + (mid - was) * 0.06 };
        ui.data_mut(|d| d.insert_temp(mem, mid));
        let (lo, one) = (mid - SPAN / 2.0, r.height() / SPAN);
        let y = |n: f32| r.bottom() - (n - lo) * one;
        let q = ui.painter().with_clip_rect(r.shrink(1.0));
        let scale = musico_core::fx::scale_bits(text(p, "scale"));
        let root = num(p, "key") as i32;
        for n in lo.floor() as i32..=(lo + SPAN).ceil() as i32 {
            let row = Rect::from_min_max(pos2(r.left(), y(n as f32 + 0.5)), pos2(r.right(), y(n as f32 - 0.5)));
            let black = matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let inside = scale >> (n - root).rem_euclid(12) & 1 == 1;
            if inside { q.rect_filled(row, 0, Color32::from_white_alpha(if n.rem_euclid(12) == root { 20 } else { 9 })); }
            q.hline(r.x_range(), row.bottom(), Stroke::new(1.0, Color32::from_white_alpha(12)));
            q.rect_filled(Rect::from_min_max(row.min + vec2(0.0, 0.5), pos2(r.left() + if black { KEYS * 0.62 } else { KEYS }, row.bottom() - 0.5)), 1, if black { t.key_b } else { t.key_w });
            if n.rem_euclid(12) == 0 { put(&q, pos2(r.left() + KEYS - 3.0, row.center().y), Align2::RIGHT_CENTER, &note_name(n), mono(7.5), hex("#444A57")); }
        }
        let n = v.len().max(2);
        let px = |i: usize| r.left() + KEYS + 4.0 + i as f32 / (n - 1) as f32 * (r.width() - KEYS - 8.0);
        let line = |k: usize, s: Stroke| {
            let mut run: Vec<Pos2> = vec![];
            for (i, x) in v.iter().enumerate() { if x[k] > 0.0 { let a = pos2(px(i), y(x[k])); if run.last().is_some_and(|b| (b.y - a.y).abs() > one * 7.0) { q.line(std::mem::take(&mut run), s); } run.push(a); } else if !run.is_empty() { q.line(std::mem::take(&mut run), s); } }
            if run.len() > 1 { q.line(run, s); }
        };
        line(3, Stroke::new(2.0, Color32::from_white_alpha(120)));
        line(4, Stroke::new(2.8, t.accent));
        if heard.is_empty() { put(&q, pos2(r.center().x + KEYS / 2.0, r.center().y), Align2::CENTER_CENTER, "Play or sing one voice through it to see its pitch here", ui_font(12.0), Color32::from_white_alpha(130)); }
        ui.painter().rect_stroke(r, 7, Stroke::new(1.0, t.line), StrokeKind::Inside);

        // the tuner
        let c = Rect::from_min_max(pos2(r.right() + 8.0, r.top()), all.max);
        sunken(ui.painter(), c, 7);
        let last = v.last().copied().unwrap_or_default();
        let at = pos2(c.center().x, c.top() + 74.0);
        let a = |x: f32| (-90.0 + x * 55.0f32).to_radians();
        arc(ui.painter(), at, 44.0, a(-1.0), a(1.0), Stroke::new(4.0, t.sink1));
        arc(ui.painter(), at, 44.0, a(-0.12), a(0.12), Stroke::new(4.0, hex("#3DD47A")));
        let on = last[3] > 0.0;
        let off = if on { last[3] - last[3].round() } else { 0.0 };
        let d = Vec2::angled(a(off * 2.0));
        ui.painter().line_segment([at + d * 18.0, at + d * 46.0], Stroke::new(2.5, if on { t.text } else { t.dim }));
        put(ui.painter(), at + vec2(0.0, 14.0), Align2::CENTER_CENTER, &if on { note_name(last[3].round() as i32) } else { "–".into() }, head(24.0), if on { t.text } else { t.dim });
        put(ui.painter(), at + vec2(0.0, 36.0), Align2::CENTER_CENTER, &if on { format!("{:+.0} cents", off * 100.0) } else { "no pitch".into() }, mono(10.0), t.muted);
        put(ui.painter(), at + vec2(0.0, 66.0), Align2::CENTER_CENTER, "sings", ui_font(10.0), t.dim);
        put(ui.painter(), at + vec2(0.0, 84.0), Align2::CENTER_CENTER, &if last[4] > 0.0 { note_name(last[4].round() as i32) } else { "–".into() }, head(17.0), t.accent);
        ui.add_space(8.0);
    }

    /// The whole of the Sweetener: four characters and one knob. Returns what was changed.
    pub fn sweet_ui(&mut self, ui: &mut Ui, u: &Unit, p: &Params, w: f32) -> Vec<(String, Value)> {
        let t = th();
        let mut out = vec![];
        let (r, _) = ui.allocate_exact_size(vec2(w, 208.0), Sense::hover());
        shade(ui.painter(), r, 9, hex("#3A2C52"), hex("#1B1626"));
        let (Some(mode), Some(amount)) = (u.defs.iter().find(|d| d.k == "mode"), u.defs.iter().find(|d| d.k == "amount")) else { return out };
        let now = mode.opts.iter().position(|o| o.as_str() == Some(text(p, "mode"))).unwrap_or(0);
        let cols = ["#8FD3FF", "#F2D94E", "#FF9A5C", "#FF5E7A"].map(hex);
        let c = pos2(r.center().x, r.top() + 90.0);
        let v = num(p, "amount");
        for k in 0..5 { ui.painter().circle_filled(c, 62.0 + k as f32 * 5.0 * v, alpha(cols[now], 0.05)); }
        if let Some(x) = knob(ui, Rect::from_center_size(c, Vec2::splat(112.0)), "amount", f64::from(v), &Range::of(amount), "Amount", cols[now]) { out.push(("amount".into(), json!(x))); }
        put(ui.painter(), pos2(r.left() + 16.0, r.top() + 20.0), Align2::LEFT_CENTER, &format!("{:.0}%", v * 100.0), head(20.0), cols[now]);
        put(ui.painter(), pos2(r.right() - 16.0, r.top() + 20.0), Align2::RIGHT_CENTER, "SWEETENER", bold(9.5), Color32::from_white_alpha(120));
        let bw = (r.width() - 32.0) / 4.0;
        for (i, l) in mode.labels.iter().enumerate() {
            let b = Rect::from_min_size(pos2(r.left() + 16.0 + i as f32 * bw, r.bottom() - 42.0), vec2(bw - 6.0, 28.0));
            let x = ui.interact(b, ui.scope_id().with(("mode", i)), Sense::click());
            ui.painter().rect_filled(b, 7, if i == now { cols[i] } else { Color32::from_white_alpha(if x.hovered() { 34 } else { 16 }) });
            put_in(ui.painter(), b, Align::Center, l, bold(11.0), if i == now { hex("#17131F") } else { t.text });
            if x.clicked() { out.push(("mode".into(), mode.opts[i].clone())); }
        }
        out
    }
}
