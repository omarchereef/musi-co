//! Reads MIDI files: the notes of every part, in beats.
use crate::model::Note;
use std::collections::HashMap;

pub struct Part { pub name: String, pub drums: bool, pub notes: Vec<Note> }
pub struct Tune { pub bpm: Option<f64>, pub parts: Vec<Part> }

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { if n > self.0.len() { return None; } let (a, b) = self.0.split_at(n); self.0 = b; Some(a) }
    fn one(&mut self) -> Option<u8> { self.take(1).map(|b| b[0]) }
    fn big(&mut self, n: usize) -> Option<u32> { Some(self.take(n)?.iter().fold(0, |a, b| a << 8 | u32::from(*b))) }
    fn var(&mut self) -> Option<u32> { let mut v = 0u32; for _ in 0..4 { let b = self.one()?; v = v << 7 | u32::from(b & 0x7f); if b & 0x80 == 0 { return Some(v); } } None }
}

pub fn read(file: &[u8]) -> Result<Tune, String> {
    let bad = || "This is not a MIDI file that Musi-Co can read.".to_string();
    let mut b = Bytes(file);
    if b.take(4) != Some(b"MThd") { return Err(bad()); }
    let n = b.big(4).ok_or_else(bad)? as usize;
    let mut h = Bytes(b.take(n).ok_or_else(bad)?);
    let (_, _, div) = (h.big(2).ok_or_else(bad)?, h.big(2).ok_or_else(bad)?, h.big(2).ok_or_else(bad)?);
    // times in frames instead of beats: as if at 120 BPM
    let per = if div & 0x8000 == 0 { f64::from(div.max(1)) } else { f64::from(256 - (div >> 8 & 0xff)) * f64::from(div & 0xff).max(1.0) / 2.0 };
    let mut t = Tune { bpm: None, parts: vec![] };
    while b.0.len() >= 8 {
        let Some(kind) = b.take(4) else { break };
        let Some(n) = b.big(4) else { break };
        // a file that was cut short still gives what is there
        let part = b.take((n as usize).min(b.0.len())).unwrap_or(&[]);
        if kind == b"MTrk" { track(part, per, &mut t); }
    }
    if t.parts.is_empty() { return Err("There are no notes in this MIDI file.".into()); }
    Ok(t)
}
fn track(b: &[u8], per: f64, t: &mut Tune) {
    let mut b = Bytes(b);
    let (mut at, mut run, mut title) = (0u64, 0u8, String::new());
    let mut open: HashMap<(u8, u8), Vec<(u64, u8)>> = HashMap::new();
    let mut notes: Vec<(u8, Note)> = vec![];
    let mut end = |k: (u8, u8), (s, v): (u64, u8), e: u64| notes.push((k.0, Note { s: s as f64 / per, d: ((e - s) as f64 / per).max(0.03), p: i32::from(k.1), v: f32::from(v), ..Default::default() }));
    let mut go = || -> Option<()> { loop {
        if b.0.is_empty() { return Some(()); }
        at += u64::from(b.var()?);
        if *b.0.first()? & 0x80 != 0 { run = b.one()?; }
        match run {
            0xff => { let k = b.one()?; let n = b.var()? as usize; let d = b.take(n)?; match k { 0x03 if title.is_empty() => title = String::from_utf8_lossy(d).trim().to_string(), 0x51 if d.len() == 3 && t.bpm.is_none() => { let us = d.iter().fold(0u32, |a, b| a << 8 | u32::from(*b)); if us > 0 { t.bpm = Some((60e6 / f64::from(us) * 1000.0).round() / 1000.0); } } 0x2f => return Some(()), _ => {} } }
            0xf0 | 0xf7 => { let n = b.var()? as usize; b.take(n)?; }
            0x80..=0x9f => { let (p, v) = (b.one()? & 0x7f, b.one()? & 0x7f); let k = (run & 0x0f, p); if run >= 0x90 && v > 0 { open.entry(k).or_default().push((at, v)); } else if let Some(o) = open.get_mut(&k) && !o.is_empty() { end(k, o.remove(0), at); } }
            0xa0..=0xbf | 0xe0..=0xef => { b.take(2)?; }
            0xc0..=0xdf => { b.take(1)?; }
            _ => return None,
        }
    } };
    let _ = go();
    for (k, v) in open { for o in v { end(k, o, at); } }
    let mut chans: Vec<u8> = notes.iter().map(|n| n.0).collect();
    chans.sort_unstable(); chans.dedup();
    let many = chans.len() > 1;
    for c in chans {
        let mut v: Vec<Note> = notes.iter().filter(|n| n.0 == c).map(|n| n.1.clone()).collect();
        v.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.p.cmp(&b.p)));
        let name = match (title.is_empty(), many) { (true, _) if c == 9 => "Drums".into(), (true, _) => format!("Part {}", t.parts.len() + 1), (false, true) => format!("{title} {}", c + 1), (false, false) => title.clone() };
        t.parts.push(Part { name: name.chars().take(40).collect(), drums: c == 9, notes: v });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(tracks: &[&[u8]]) -> Vec<u8> { let mut v = b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec(); for t in tracks { v.extend(b"MTrk"); v.extend((t.len() as u32).to_be_bytes()); v.extend(*t); } v }
    #[test]
    fn notes_tempo_and_names_come_out() {
        // 100 BPM; a note of one beat, one by running status with speed 0 as its end, and one that never ends
        let a: &[u8] = b"\0\xff\x51\x03\x09\x27\xc0\0\xff\x03\x04Lead\0\x90\x3c\x64\x60\x3c\0\0\x40\x50\x30\x40\0\0\x43\x10\x60\xff\x2f\0";
        let d: &[u8] = b"\0\x99\x24\x7f\x30\x89\x24\0\0\xff\x2f\0";
        let t = read(&file(&[a, d])).unwrap();
        assert_eq!(t.bpm, Some(100.0));
        assert_eq!((t.parts.len(), t.parts[0].name.as_str(), t.parts[1].drums), (2, "Lead", true));
        assert_eq!(t.parts[0].notes.iter().map(|n| (n.s, n.d, n.p, n.v)).collect::<Vec<_>>(), [(0.0, 1.0, 60, 100.0), (1.0, 0.5, 64, 80.0), (1.5, 1.0, 67, 16.0)]);
    }
    #[test]
    fn broken_files_do_no_harm() {
        assert!(read(b"RIFF").is_err() && read(b"").is_err() && read(b"MThd\0\0\0\xffaa").is_err());
        let whole = file(&[b"\0\x90\x3c\x64\x60\x3c\0\0\xff\x2f\0"]);
        for n in 0..whole.len() { let _ = read(&whole[..n]); }
        for i in 14..whole.len() { for x in [0u8, 0x7f, 0x80, 0xff] { let mut v = whole.clone(); v[i] = x; let _ = read(&v); } }
    }
}
