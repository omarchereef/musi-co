//! The mixer: a strip for every track, and the effects of the one chosen.
use crate::app::{App, Ask, Drag};
use crate::look::*;
use crate::top::{fx_menu, fx_stars};
use crate::widgets::*;
use crate::windows::Win;
use eframe::egui::*;
use musico_core::defs::defs;
use musico_core::model::*;

/// Rows always in sight; more come with “+”, up to `SLOTS`.
const ROWS: usize = 10;
/// What a click on an empty slot offers until the user picks other ones.
const LIKED: [&str; 7] = ["eq", "pressure", "sweet", "reverb", "delay", "limiter", "rider"];

impl App {
    pub fn mixer_ui(&mut self, ui: &mut Ui, body: Rect) {
        let t = th();
        let s = self.song();
        self.ins = self.ins.min(s.mixer.len() - 1);
        let side = 262f32.min(body.width() * 0.5);
        let left = Rect::from_min_max(body.min + vec2(6.0, 6.0), pos2(body.right() - side - 4.0, body.bottom() - 2.0));
        let h = left.height() - 12.0;
        let mut c = ui.new_child(UiBuilder::new().max_rect(left).id_salt("strips"));
        ScrollArea::horizontal().auto_shrink(false).show(&mut c, |ui| {
            let (all, _) = ui.allocate_exact_size(vec2(s.mixer.len() as f32 * 71.0 + 40.0, h), Sense::hover());
            for (i, m) in s.mixer.iter().enumerate() {
                let r = Rect::from_min_size(all.min + vec2(i as f32 * 71.0, 0.0), vec2(67.0, h));
                if ui.is_rect_visible(r) { self.strip(ui, i, m, r); }
            }
            if btn(ui, Rect::from_min_size(pos2(all.right() - 38.0, all.top()), vec2(34.0, h)), "addstrip", "+", false).on_hover_text("Another mixer track").clicked() { self.edit(|d| { let n = d.mixer.len(); d.mixer.push(Insert::new(n)); }); }
        });
        self.slots(ui, &s, Rect::from_min_max(pos2(body.right() - side, body.top()), body.max));
        ui.painter().vline(body.right() - side, body.y_range(), Stroke::new(1.0, t.line));
    }

    fn strip(&mut self, ui: &mut Ui, i: usize, m: &Insert, r: Rect) {
        let t = th();
        let sel = i == self.ins;
        let x = ui.interact(r, ui.scope_id().with(("strip", i)), Sense::click());
        let p = ui.painter();
        shade(p, r, 7, if sel { mix(t.panel3, t.text, 0.12) } else { t.panel3 }, if i == 0 { mix(t.panel, t.accent, 0.08) } else { t.panel });
        p.rect_stroke(r, 7, Stroke::new(1.0, if sel { t.accent } else { t.line }), StrokeKind::Inside);
        put(p, pos2(r.center().x, r.top() + 14.0), Align2::CENTER_CENTER, &if i == 0 { "M".to_string() } else { i.to_string() }, mono(12.0), if sel { t.lcd } else { t.muted });
        put_in(p, Rect::from_min_size(r.min + vec2(4.0, 22.0), vec2(r.width() - 8.0, 15.0)), Align::Center, &m.name, ui_font(10.5), t.text);
        if x.clicked() { self.ins = i; self.monitor(); }
        if x.double_clicked() { self.ask = Some(Ask::Name("Rename the mixer track".into(), m.name.clone(), Box::new(move |a, s| a.edit(|d| if let Some(m) = d.mixer.get_mut(i) { m.name = s; })))); }
        if let Some(d) = x.dnd_release_payload::<Drag>() { let n = m.fx.len(); match &*d { Drag::Fx(k) => self.add_fx(i, k), Drag::Slot(a, b) if *a != i => self.move_fx((*a, *b), (i, n)), _ => {} } }
        x.context_menu(|ui| { self.ins = i; self.strip_menu(ui, i); });
        let p = ui.painter();
        if let Some(c) = m.extra.get("color").and_then(serde_json::Value::as_str) { p.rect_filled(Rect::from_min_size(r.min + vec2(7.0, 1.0), vec2(r.width() - 14.0, 3.0)), 1, hex(c)); }
        if m.armed { p.circle_filled(r.min + vec2(11.0, 14.0), 4.0, hex("#FF3B30")); }
        let from = self.doc.song().channels.iter().filter(|c| c.insert.unwrap_or(0) == i).count();
        if from > 0 { put(p, pos2(r.right() - 7.0, r.top() + 14.0), Align2::RIGHT_CENTER, &format!("{from} ch"), mono(8.0), t.dim); }
        let y = r.top() + 49.0;
        if led(ui, pos2(if i == 0 { r.center().x } else { r.left() + 19.0 }, y), 5.0, ("mm", i), !m.mute, t.pulse, "On or off").clicked() { self.edit(|d| d.mixer[i].mute ^= true); }
        if i > 0 && small(ui, Rect::from_center_size(pos2(r.right() - 20.0, y), vec2(18.0, 16.0)), ("solo", i), "S", m.solo, "Only this track").clicked() { self.edit(|d| d.mixer[i].solo ^= true); }
        let mut top = r.top() + 62.0;
        if r.height() > 210.0 {
            if let Some(v) = knob(ui, Rect::from_center_size(pos2(r.center().x, top + 14.0), Vec2::splat(27.0)), ("mp", i), f64::from(m.pan), &Range::new(-1.0, 1.0, 0.0).both(), "Pan", t.pulse) { self.edit(|d| d.mixer[i].pan = v as f32); }
            top += 34.0;
        }
        let f = Rect::from_min_max(pos2(r.left(), top), pos2(r.right(), r.bottom() - 54.0));
        let lv = self.levels.get(i).copied().unwrap_or_default();
        for (c, v) in lv.iter().enumerate() { meter(ui.painter(), Rect::from_min_max(pos2(r.left() + 10.0 + 6.0 * c as f32, f.top() + 6.0), pos2(r.left() + 15.0 + 6.0 * c as f32, f.bottom() - 6.0)), *v); }
        if let Some(v) = fader(ui, Rect::from_min_max(pos2(r.left() + 28.0, f.top()), pos2(r.right() - 6.0, f.bottom())), ("mf", i), f64::from(m.vol_db), &Range::new(-48.0, 6.0, 0.0).unit("dB"), "Volume") { self.edit(|d| d.mixer[i].vol_db = v as f32); }
        let p = ui.painter();
        put(p, pos2(r.center().x, r.bottom() - 45.0), Align2::CENTER_CENTER, &format!("{:.1}", m.vol_db), mono(10.0), t.muted);
        let n = m.fx.len();
        put(p, pos2(r.center().x, r.bottom() - 32.0), Align2::CENTER_CENTER, &if n > 0 { format!("{n} FX") } else { "–".into() }, mono(9.0), if n > 0 { hex("#C98BFF") } else { t.dim });
        // where it goes
        let q = Rect::from_min_max(pos2(r.left() + 7.0, r.bottom() - 23.0), pos2(r.right() - 7.0, r.bottom() - 6.0));
        if i == 0 { put(p, q.center(), Align2::CENTER_CENTER, "OUT", mono(9.0), t.dim); return; }
        let s = self.song();
        let to = m.route.unwrap_or(0).min(s.mixer.len() - 1);
        let x = small(ui, q, ("route", i), &format!("→ {}", if to == 0 { "M".into() } else { to.to_string() }), to != 0, "Where this track goes. Click to choose another");
        let mut new = None;
        Popup::menu(&x).show(|ui| ScrollArea::vertical().max_height(320.0).show(ui, |ui| for k in (0..s.mixer.len()).filter(|k| *k != i && !feeds(&s, *k, i)) { if ui.selectable_label(k == to, if k == 0 { "Master".into() } else { format!("{k} · {}", s.mixer[k].name) }).clicked() { new = Some(k); ui.close(); } }));
        if let Some(k) = new { self.edit(|d| d.mixer[i].route = Some(k)); }
    }

    fn slots(&mut self, ui: &mut Ui, s: &Song, r: Rect) {
        let t = th();
        let i = self.ins;
        let m = &s.mixer[i];
        shade(ui.painter(), r, 0, t.panel, t.bg2);
        let name = if i == 0 { m.name.clone() } else { format!("{i} · {}", m.name) };
        put_in(ui.painter(), Rect::from_min_size(r.min + vec2(9.0, 8.0), vec2(r.width() - if i > 0 { 146.0 } else { 100.0 }, 24.0)), Align::Min, &name, bold(12.5), t.text);
        if i > 0 && btn(ui, Rect::from_min_size(pos2(r.right() - 134.0, r.top() + 8.0), vec2(41.0, 23.0)), "arm", "Arm", m.armed).on_hover_text("Record the microphone into this mixer track, whichever is chosen").clicked() { self.arm(i); self.monitor(); }
        let hear = self.set.flag("monitor");
        let b = btn(ui, Rect::from_min_size(pos2(r.right() - 88.0, r.top() + 8.0), vec2(80.0, 23.0)), "hear", "Hear mic", hear && self.mic.is_some()).on_hover_text("Hear the microphone through this mixer track and its effects. Use headphones. Recordings go to the chosen track either way.");
        if b.clicked() { self.set.set("monitor", !hear); if !hear && self.mic.is_none() { self.want.mic_on = true; self.reopen(); } self.monitor(); }
        let mut y = r.top() + 38.0;
        if i > 0 {
            put(ui.painter(), pos2(r.left() + 9.0, y + 11.0), Align2::LEFT_CENTER, "Goes to", ui_font(11.5), t.muted);
            let label = |k: usize| if k == 0 { "Master".to_string() } else { format!("{k} · {}", s.mixer[k].name) };
            let to: Vec<usize> = (0..s.mixer.len()).filter(|k| *k != i && !feeds(s, *k, i)).collect();
            if let Some(k) = pick(ui, Rect::from_min_max(pos2(r.left() + 62.0, y), pos2(r.right() - 8.0, y + 22.0)), "route", &label(m.route.unwrap_or(0).min(s.mixer.len() - 1)), || to.iter().map(|k| label(*k)).collect()) { let k = to[k]; self.edit(|d| d.mixer[i].route = Some(k)); }
            y += 28.0;
        }
        let list = Rect::from_min_max(pos2(r.left() + 5.0, y), r.max - vec2(3.0, 4.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(list).id_salt("slots"));
        c.spacing_mut().item_spacing.y = 2.0;
        let mem = Id::unique(("slots", i));
        let more = ui.data(|d| d.get_temp::<usize>(mem)).unwrap_or(0);
        let rows = (ROWS + more).max(m.fx.len()).min(SLOTS.max(m.fx.len()));
        ScrollArea::vertical().auto_shrink(false).show(&mut c, |ui| { for k in 0..rows {
            let (b, _) = ui.allocate_exact_size(vec2(list.width() - 12.0, 26.0), Sense::hover());
            self.slot(ui, i, k, m.fx.get(k), b, m.fx.len());
        }
            if rows < SLOTS {
                let (b, _) = ui.allocate_exact_size(vec2(list.width() - 12.0, 22.0), Sense::hover());
                if btn(ui, Rect::from_min_max(b.min + vec2(17.0, 0.0), b.max), "moreslots", "+", false).on_hover_text(format!("Another slot, up to {SLOTS}. Shift + click adds five")).clicked() { let by = if ui.input(|i| i.modifiers.shift) { 5 } else { 1 }; ui.data_mut(|d| d.insert_temp(mem, rows - ROWS + by)); }
            }
        });
    }

    fn slot(&mut self, ui: &mut Ui, i: usize, k: usize, f: Option<&Fx>, b: Rect, n: usize) {
        let t = th();
        let x = ui.interact(b, ui.scope_id().with(("slot", k)), if f.is_some() { Sense::click_and_drag() } else { Sense::click() });
        if let Some(d) = x.dnd_release_payload::<Drag>() { match &*d { Drag::Fx(kind) => self.add_fx(i, kind), Drag::Slot(a, b) => self.move_fx((*a, *b), (i, k)), _ => {} } }
        if let Some(d) = x.dnd_hover_payload::<Drag>() && let Drag::Slot(a, from) = &*d && (*a, *from) != (i, k) { let below = *a == i && *from < k; ui.painter().hline(b.left() + 17.0..=b.right(), if below { b.bottom() + 1.0 } else { b.top() - 1.0 }, Stroke::new(2.5, t.accent)); }
        put(ui.painter(), pos2(b.left() + 8.0, b.center().y), Align2::CENTER_CENTER, &(k + 1).to_string(), mono(9.0), t.dim);
        let Some(f) = f else {
            sunken(ui.painter(), Rect::from_min_max(b.min + vec2(17.0, 0.0), b.max), 5);
            put(ui.painter(), pos2(b.left() + 27.0, b.center().y), Align2::LEFT_CENTER, "Add an effect", ui_font(11.5), if x.hovered() { t.text } else { t.dim });
            // a click offers the favourites, Alt + click everything
            let mem = x.id.with("all");
            if x.clicked() { let all = ui.input(|i| i.modifiers.alt); ui.data_mut(|d| d.insert_temp(mem, all)); }
            let all = ui.data(|d| d.get_temp::<bool>(mem)).unwrap_or(false);
            let mut kind = None;
            let mut liked: Vec<String> = self.set.v.get("fx_favorites").and_then(serde_json::Value::as_array).map_or_else(|| LIKED.map(String::from).to_vec(), |v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect());
            let before = liked.clone();
            Popup::menu(&x).show(|ui| {
                ui.menu_button("Ready chains", |ui| for (name, v) in &defs().chains { if ui.button(name).clicked() { self.chain(i, v); } });
                let plugins = self.plugins(false);
                if all { kind = fx_stars(ui, &plugins, &mut liked); return; }
                ui.menu_button("All effects", |ui| kind = fx_stars(ui, &plugins, &mut liked)).response.on_hover_text("Alt + click on a slot opens this list at once. Its stars choose what is below");
                ui.separator();
                for k in &before { let Some(name) = crate::vst::unkey(k).map(|x| x.0.to_string()).or_else(|| Some(musico_core::defs::effect(k)?.label.clone())) else { continue }; if ui.button(name).clicked() { kind = Some(k.clone()); ui.close(); } }
            });
            if liked != before { self.set.set("fx_favorites", liked); }
            if let Some(kd) = kind { self.add_fx(i, &kd); }
            return;
        };
        let id = f.id.clone();
        let box_ = Rect::from_min_max(b.min + vec2(17.0, 0.0), b.max);
        raised(ui.painter(), box_, 5, x.hovered());
        if led(ui, pos2(box_.left() + 12.0, b.center().y), 4.5, ("fxon", &id), f.enabled, t.pulse, "Effect on or off").clicked() { self.edit(|d| d.mixer[i].fx[k].enabled ^= true); }
        put_in(ui.painter(), Rect::from_min_max(pos2(box_.left() + 24.0, b.top()), pos2(box_.right() - 50.0, b.bottom())), Align::Min, f.label(), ui_font(12.0), if f.enabled { t.text } else { t.dim });
        if let Some(v) = knob(ui, Rect::from_center_size(pos2(box_.right() - 34.0, b.center().y), Vec2::splat(19.0)), ("fxmix", &id), f64::from(f.mix), &Range::new(0.0, 1.0, 1.0), "Mix", t.accent) { self.edit(|d| d.mixer[i].fx[k].mix = v as f32); }
        if x.clicked() { self.wins.open(&self.ctx.clone(), Win::Fx(id.clone())); }
        x.dnd_set_drag_payload(Drag::Slot(i, k));
        // Shift + wheel moves it up or down
        if x.contains_pointer() {
            let by: f32 = ui.input(|i| i.events.iter().map(|e| match e { Event::MouseWheel { delta, modifiers, .. } if modifiers.shift => delta.x + delta.y, _ => 0.0 }).sum());
            let to = if by > 0.0 { k.checked_sub(1) } else if by < 0.0 && k + 1 < n { Some(k + 1) } else { None };
            if let Some(to) = to { self.edit(|d| d.mixer[i].fx.swap(k, to)); }
        }
        let more = |a: &mut App, ui: &mut Ui| {
            crate::menus::header(ui, f.label());
            if ui.button("Open").clicked() { a.wins.open(&a.ctx.clone(), Win::Fx(id.clone())); }
            if ui.button(if f.enabled { "Bypass" } else { "Enable" }).clicked() { a.edit(|d| d.mixer[i].fx[k].enabled ^= true); }
            if i > 0 && ui.button("Copy to the master").clicked() { let mut n = f.clone(); n.id = uid(); a.edit(|d| if d.mixer[0].fx.len() < SLOTS { d.mixer[0].fx.push(n); }); }
            ui.menu_button("Replace", |ui| if let Some(kd) = fx_menu(ui, &a.plugins(false)) { let nf = crate::app::new_fx(&kd); a.edit(|d| d.mixer[i].fx[k] = nf); });
            if k > 0 && ui.button("Move up").clicked() { a.edit(|d| d.mixer[i].fx.swap(k, k - 1)); }
            if k + 1 < n && ui.button("Move down").clicked() { a.edit(|d| d.mixer[i].fx.swap(k, k + 1)); }
            if ui.button("Remove").clicked() { a.edit(|d| { d.mixer[i].fx.remove(k); }); a.wins.close(&Win::Fx(id.clone())); }
        };
        let m = ui.interact(Rect::from_min_max(pos2(box_.right() - 20.0, b.top()), box_.max), ui.scope_id().with(("fxmenu", k)), Sense::click());
        let c = m.rect.center();
        ui.painter().add(Shape::convex_polygon(vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)], if m.hovered() { t.text } else { t.muted }, Stroke::NONE));
        Popup::menu(&m).show(|ui| more(self, ui));
        x.context_menu(|ui| more(self, ui));
    }

    /// Puts an effect in another place, on the same track or on another one. With Ctrl it stays, and a copy goes there.
    fn move_fx(&mut self, from: (usize, usize), to: (usize, usize)) {
        let copy = self.ctx.input(|i| i.modifiers.command);
        let ok = self.edit(|d| {
            if from.0 != to.0 && d.mixer[to.0].fx.len() >= SLOTS || copy && d.mixer[to.0].fx.len() >= SLOTS { return false; }
            let Some(mut f) = d.mixer.get(from.0).and_then(|m| m.fx.get(from.1)).cloned() else { return true };
            if copy { f.id = uid(); } else { d.mixer[from.0].fx.remove(from.1); }
            let v = &mut d.mixer[to.0].fx;
            v.insert(to.1.min(v.len()), f);
            true
        });
        if !ok { self.fail(format!("This mixer track already has {SLOTS} effects.")); }
    }

    pub fn chain(&mut self, i: usize, v: &serde_json::Value) {
        let list: Vec<Fx> = v.as_array().into_iter().flatten().filter_map(|x| {
            let mut f = Fx::new(x[0].as_str()?);
            f.params = x[1].as_object().cloned().unwrap_or_default();
            // "mix" is the slot's own knob
            if let Some(m) = f.params.remove("mix").and_then(|m| m.as_f64()) { f.mix = m as f32; }
            Some(f)
        }).collect();
        self.edit(|d| { let m = &mut d.mixer[i]; m.fx.extend(list); m.fx.truncate(SLOTS); });
    }
}

/// Whether track `a` already sends into `b`, straight or through others: sending back would make a loop.
pub fn feeds(s: &Song, mut a: usize, b: usize) -> bool {
    for _ in 0..s.mixer.len() { if a == b { return true; } if a == 0 { return false; } a = s.mixer[a].route.unwrap_or(0).min(s.mixer.len() - 1); }
    true
}
fn small(ui: &mut Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug, s: &str, on: bool, hint: &str) -> Response {
    let t = th();
    let x = ui.interact(r, ui.scope_id().with(id), Sense::click()).on_hover_text(hint);
    if on { ui.painter().rect_filled(r, 4, t.amber); } else { raised(ui.painter(), r, 4, x.hovered()); }
    put(ui.painter(), r.center(), Align2::CENTER_CENTER, s, bold(9.5), if on { t.ink } else { t.muted });
    x
}
