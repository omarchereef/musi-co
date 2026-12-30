//! Shortcuts that can be changed: what each does, its usual keys, and the user's own ones.
use crate::app::App;
use crate::look::*;
use crate::widgets::*;
use crate::windows::Win;
use eframe::egui::*;
use serde_json::{Value, json};

type Combo = (Key, bool, bool, bool); // key, Ctrl, Shift, Alt
/// Its name in the settings, where it is listed, what it does, its usual keys.
type Deed = (&'static str, &'static str, &'static str, Option<Combo>);
const fn on(k: Key) -> Option<Combo> { Some((k, false, false, false)) }
const fn sh(k: Key) -> Option<Combo> { Some((k, false, true, false)) }
const fn ct(k: Key) -> Option<Combo> { Some((k, true, false, false)) }
const fn cs(k: Key) -> Option<Combo> { Some((k, true, true, false)) }
const DEEDS: [Deed; 56] = [
    ("play", "Playing", "Play and stop", on(Key::Space)), ("mode", "Playing", "Pattern or song", on(Key::L)), ("record", "Playing", "Record", None), ("metronome", "Playing", "Metronome", None), ("typing", "Playing", "The keyboard plays notes", ct(Key::T)), ("repeat", "Playing", "Note repeat", None), ("panic", "Playing", "Silence everything", None),
    ("playlist", "Windows", "Playlist", on(Key::F5)), ("rack", "Windows", "Channel rack", on(Key::F6)), ("piano", "Windows", "Piano roll", on(Key::F7)), ("mixer", "Windows", "Mixer", on(Key::F9)), ("library", "Windows", "Plugin library", on(Key::F8)), ("browser", "Windows", "Browser", Some((Key::F8, false, false, true))), ("sounds", "Windows", "Sound library", sh(Key::F8)), ("sky", "Windows", "Sound map", None), ("chords", "Windows", "Chords", None),
    ("patterns", "Windows", "Patterns", sh(Key::F4)), ("beats", "Windows", "Pattern templates", None), ("pads", "Windows", "Drum pad", on(Key::F3)), ("voice", "Windows", "Voice Live", sh(Key::F3)), ("looper", "Windows", "Looper", sh(Key::F2)), ("recorder", "Windows", "Recorder", None), ("copilot", "Windows", "AI Co-pilot", on(Key::F11)), ("mix", "Windows", "Mix assistant", sh(Key::F9)), ("settings", "Windows", "Settings", on(Key::F10)), ("keys", "Windows", "Shortcuts", on(Key::F1)), ("arrange", "Windows", "Reset window layout", None),
    ("projects", "Song", "Project library", ct(Key::O)), ("new", "Song", "New project", ct(Key::N)), ("save", "Song", "Save", ct(Key::S)), ("savefile", "Song", "Save as a .musico file", cs(Key::S)), ("openfile", "Song", "Open a .musico file", cs(Key::O)), ("export", "Song", "Export WAV", ct(Key::R)), ("master", "Song", "Master and export", cs(Key::R)), ("undo", "Song", "Undo", ct(Key::Z)), ("redo", "Song", "Redo", ct(Key::Y)),
    ("newpattern", "Patterns", "New pattern", on(Key::F4)), ("rename", "Patterns", "Rename the pattern", on(Key::F2)), ("nextpattern", "Patterns", "Next pattern", on(Key::Plus)), ("prevpattern", "Patterns", "Previous pattern", on(Key::Minus)), ("clone", "Patterns", "Clone the pattern", None), ("split", "Patterns", "Split the pattern by channel", None),
    ("all", "Editing", "Select all", ct(Key::A)), ("duplicate", "Editing", "Repeat what is selected right after itself", ct(Key::B)), ("quantize", "Editing", "Quantize notes", ct(Key::Q)), ("stamp", "Editing", "Stamp chords under the notes", ct(Key::K)), ("delete", "Editing", "Delete what is selected", on(Key::Delete)),
    ("draw", "Editing", "Draw tool", on(Key::P)), ("select", "Editing", "Select tool", on(Key::E)), ("erase", "Editing", "Delete tool", on(Key::D)), ("paint", "Editing", "Paint tool", on(Key::B)), ("mute", "Editing", "Mute tool", on(Key::T)),
    ("octup", "Playing", "Octave up", Some((Key::ArrowUp, false, false, true))), ("octdown", "Playing", "Octave down", Some((Key::ArrowDown, false, false, true))), ("newtrack", "Editing", "New mixer track", None), ("solo", "Editing", "Only the chosen channel", None),
];
const GROUPS: [&str; 5] = ["Playing", "Windows", "Song", "Patterns", "Editing"];
/// Always the same keys: they belong to the computer, or leave something.
fn taken(k: Key, m: &Modifiers) -> bool { k == Key::Escape || m.command && matches!(k, Key::C | Key::X | Key::V) }

#[derive(Default)]
pub struct Keymap { find: String, group: usize, wait: Option<&'static str> }

fn write(c: Combo) -> String { format!("{}{}{}{}", if c.1 { "Ctrl+" } else { "" }, if c.2 { "Shift+" } else { "" }, if c.3 { "Alt+" } else { "" }, c.0.name()) }
fn read(s: &str) -> Option<Combo> {
    let (mut c, mut rest) = ((Key::Escape, false, false, false), s);
    loop { if let Some(r) = rest.strip_prefix("Ctrl+") { c.1 = true; rest = r; } else if let Some(r) = rest.strip_prefix("Shift+") { c.2 = true; rest = r; } else if let Some(r) = rest.strip_prefix("Alt+") { c.3 = true; rest = r; } else { break; } }
    c.0 = Key::from_name(rest)?;
    Some(c)
}
/// As people know them.
fn show(c: Combo) -> String { write(c).replace("Plus", "+").replace("Minus", "−").replace("Up", "↑").replace("Down", "↓") }

/// What a press comes to.
pub enum Press { Same, Nothing, As(Key, Modifiers), Do(&'static str) }

impl App {
    fn own_key(&self, id: &str) -> Option<Option<Combo>> { self.set.v.get("keys").and_then(|v| v.get(id)).and_then(Value::as_str).map(read) }
    /// The keys of a deed now.
    fn key_of(&self, d: &Deed) -> Option<Combo> { self.own_key(d.0).unwrap_or(d.3) }
    fn set_key(&mut self, id: &str, c: Option<Option<Combo>>) {
        let mut v = self.set.v.get("keys").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
        if let Some(o) = v.as_object_mut() { match c { Some(c) => { o.insert(id.into(), json!(c.map_or(String::new(), write))); } None => { o.remove(id); } } }
        self.set.set("keys", v);
    }
    /// Turns the user's own shortcut into the usual one, so that everything behind it stays as it is.
    pub fn remap(&self, k: Key, m: &Modifiers) -> Press {
        if self.set.v.get("keys").and_then(Value::as_object).is_none_or(|o| o.is_empty()) || taken(k, m) { return Press::Same; }
        let c = (k, m.command, m.shift, m.alt);
        for d in &DEEDS { if let Some(own) = self.own_key(d.0) && own == Some(c) { return match d.3 { Some(u) => Press::As(u.0, Modifiers { alt: u.3, ctrl: u.1, shift: u.2, mac_cmd: false, command: u.1 }), None => Press::Do(d.0) }; } }
        // the usual keys of something that has others now
        if DEEDS.iter().any(|d| d.3 == Some(c) && self.own_key(d.0).is_some()) { return Press::Nothing; }
        Press::Same
    }
    /// What has no usual keys.
    pub fn deed(&mut self, id: &str) {
        let ctx = self.ctx.clone();
        match id {
            "record" => self.record(), "metronome" => { self.metro ^= true; let m = self.metro; self.send(musico_core::engine::Cmd::Metronome(m)); } "repeat" => self.repeat ^= true, "panic" => self.send(musico_core::engine::Cmd::Panic),
            "sky" => self.wins.toggle(&ctx, Win::Sky), "chords" => self.wins.toggle(&ctx, Win::Chords), "beats" => self.wins.toggle(&ctx, Win::Beats), "recorder" => self.toggle(Win::Recorder), "arrange" => self.arrange = true,
            "clone" => self.clone_pattern(), "split" => { let id = self.doc.song().current_pattern.clone(); self.split_pattern(&id); }
            "newtrack" => self.edit(|d| { let n = d.mixer.len(); d.mixer.push(musico_core::model::Insert::new(n)); }), "solo" => { let id = self.ch.clone(); self.solo_channel(&id); }
            _ => {}
        }
    }
    /// True while a new shortcut is waited for: this press is it.
    pub fn catch_key(&mut self, k: Key, m: &Modifiers) -> bool {
        let Some(id) = self.keymap.wait else { return false };
        if !self.wins.is_open(&Win::Keys) { self.keymap.wait = None; return false; }
        // Ctrl, Shift and Alt alone: the key they go with is still to come
        if ["Control", "Shift", "Alt", "Super", "Meta", "CapsLock", "Fn"].iter().any(|n| k.name().starts_with(n)) { return true; }
        if k == Key::Escape { self.keymap.wait = None; return true; }
        if taken(k, m) { self.fail("Cut, copy, paste and Esc keep their keys. Choose other ones."); return true; }
        let c = (k, m.command, m.shift, m.alt);
        self.keymap.wait = None;
        if let Some(d) = DEEDS.iter().find(|d| d.0 != id && self.key_of(d) == Some(c)) { self.set_key(d.0, Some(None)); self.say(format!("“{}” had {} and has no shortcut now", d.2, show(c))); }
        let usual = DEEDS.iter().find(|d| d.0 == id).is_some_and(|d| d.3 == Some(c));
        self.set_key(id, if usual { None } else { Some(Some(c)) });
        true
    }

    /// The part of the shortcuts window where they are changed.
    pub fn keymap_ui(&mut self, ui: &mut Ui) {
        let t = th();
        let w = ui.available_width() - 10.0;
        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        ui.put(Rect::from_min_size(r.min, vec2(170.0, 28.0)), TextEdit::singleline(&mut self.keymap.find).hint_text("Search…").margin(vec2(8.0, 6.0)));
        let changed = self.set.v.get("keys").and_then(Value::as_object).is_some_and(|o| !o.is_empty());
        if changed && btn(ui, Rect::from_min_max(pos2(r.right() - 96.0, r.top()), r.max), "resetall", "Reset all", false).on_hover_text("Every shortcut back to its usual keys").clicked() { self.set.set("keys", json!({})); self.keymap.wait = None; }
        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let names: Vec<&str> = std::iter::once("All").chain(GROUPS).collect();
        if let Some(i) = tabs(ui, r, "keygroups", &names, self.keymap.group) { self.keymap.group = i; }
        ui.add_space(4.0);
        let words = self.keymap.find.to_lowercase();
        let only = self.keymap.group;
        for g in GROUPS.iter().enumerate().filter(|(i, _)| only == 0 || only == i + 1).map(|x| *x.1) {
            let list: Vec<&Deed> = DEEDS.iter().filter(|d| d.1 == g && (words.is_empty() || d.2.to_lowercase().contains(&words) || self.key_of(d).is_some_and(|c| show(c).to_lowercase().contains(&words)))).collect();
            if list.is_empty() { continue; }
            ui.label(RichText::new(g).font(bold(12.5)).color(t.muted));
            for d in list {
                let (r, x) = ui.allocate_exact_size(vec2(w, 27.0), Sense::hover());
                if x.contains_pointer() { ui.painter().rect_filled(r, 5, alpha(t.text, 0.05)); }
                put_in(ui.painter(), Rect::from_min_max(r.min + vec2(6.0, 0.0), pos2(r.right() - 190.0, r.bottom())), Align::Min, d.2, ui_font(12.5), t.text);
                let wait = self.keymap.wait == Some(d.0);
                let own = self.own_key(d.0).is_some();
                let b = Rect::from_min_max(pos2(r.right() - 182.0, r.top() + 2.0), pos2(r.right() - 32.0, r.bottom() - 2.0));
                let s = if wait { "Press the keys…".to_string() } else { self.key_of(d).map_or("–".into(), show) };
                let x = btn(ui, b, ("key", d.0), &s, wait).on_hover_text("Click, then press the new keys. Esc leaves it. Right-click takes the shortcut away");
                if own && !wait { ui.painter().rect_stroke(b, 6, Stroke::new(1.0, t.accent), StrokeKind::Inside); }
                if x.clicked() { self.keymap.wait = if wait { None } else { Some(d.0) }; }
                if x.secondary_clicked() { self.set_key(d.0, Some(None)); }
                if own && icon_btn(ui, Rect::from_min_max(pos2(r.right() - 27.0, r.top() + 2.0), pos2(r.right() - 2.0, r.bottom() - 2.0)), ("undo", d.0), "loop", false, "Back to its usual keys").clicked() { self.set_key(d.0, None); }
            }
            ui.add_space(6.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_are_unique_and_survive_the_settings() {
        for (i, a) in DEEDS.iter().enumerate() {
            assert!(GROUPS.contains(&a.1), "{}", a.0);
            if let Some(c) = a.3 { assert_eq!(read(&write(c)), Some(c), "{}", a.0); }
            for b in &DEEDS[i + 1..] { assert_ne!(a.0, b.0); assert!(a.3.is_none() || a.3 != b.3, "{} and {}", a.0, b.0); }
        }
        assert_eq!(read(""), None);
        assert_eq!(read("Ctrl+Shift+F9"), Some((Key::F9, true, true, false)));
    }
}
