//! A finished song taken apart: the slices that the model hears, how they are joined, and where the parts go in the song.
use crate::model::{Clip, NewChannel, Song, uid};

/// What the models were taught on: 7.8 seconds at 44.1 kHz, in stereo.
pub const RATE: u32 = 44100;
pub const SLICE: usize = 343_980;
const STEP: usize = SLICE * 3 / 4;
/// In the order the models give them. The first four are the parts of the smaller one.
pub const PARTS: [&str; 6] = ["Drums", "Bass", "Other", "Vocals", "Guitar", "Piano"];
const COLOURS: [&str; 6] = ["#FF5A3C", "#E8B04B", "#8C9BFF", "#F27BB0", "#9BD36A", "#5BC0F8"];
const OTHER: usize = 2;

/// The same sound at another rate, with nothing left above what the new rate can hold.
pub fn resample(x: &[f32], from: f64, to: f64) -> Vec<f32> {
    if (from - to).abs() < 0.5 { return x.to_vec(); }
    const HALF: f64 = 24.0;
    let cut = (to / from).min(1.0) * 0.97;
    let wide = HALF / cut;
    // the filter, looked up in a table
    const FINE: usize = 512;
    let table: Vec<f32> = (0..=(HALF as usize * FINE) + 1).map(|i| {
        let u = i as f64 / FINE as f64;
        let p = std::f64::consts::PI * u;
        let s = if i == 0 { 1.0 } else { p.sin() / p };
        (s * (0.42 + 0.5 * (p / HALF).cos() + 0.08 * (2.0 * p / HALF).cos()).max(0.0) * cut) as f32
    }).collect();
    (0..(x.len() as f64 * to / from).ceil() as usize).map(|i| {
        let at = i as f64 * from / to;
        let (a, b) = ((at - wide).ceil().max(0.0) as usize, ((at + wide).floor() as usize).min(x.len().saturating_sub(1)));
        (a..=b).map(|k| {
            let u = ((at - k as f64).abs() * cut * FINE as f64) as f32;
            let j = u as usize;
            if j + 1 >= table.len() { 0.0 } else { x[k] * (table[j] + (table[j + 1] - table[j]) * u.fract()) }
        }).sum()
    }).collect()
}

/// Runs `model` over a stereo sound at [`RATE`], slice by slice, each a quarter over the one before. The model gets left
/// then right of one slice, and gives left then right of each part. What no part holds goes to "Other", so all of them together are the sound itself.
pub fn separate(l: &[f32], r: &[f32], parts: usize, mut model: impl FnMut(&[f32]) -> Result<Vec<f32>, String>, mut on: impl FnMut(f32)) -> Result<Vec<[Vec<f32>; 2]>, String> {
    let n = l.len();
    let mean = l.iter().zip(r).map(|(a, b)| f64::from(a + b) * 0.5).sum::<f64>() / n.max(1) as f64;
    let dev = (l.iter().zip(r).map(|(a, b)| (f64::from(a + b) * 0.5 - mean).powi(2)).sum::<f64>() / n.max(1) as f64).sqrt();
    // a sound with nothing in the middle still has a loudness
    let loud = (l.iter().chain(r).map(|x| f64::from(x * x)).sum::<f64>() / (2 * n.max(1)) as f64).sqrt();
    let scale = dev.max(loud * 0.25) as f32;
    let mut out: Vec<[Vec<f32>; 2]> = (0..parts).map(|_| [vec![0.0; n], vec![0.0; n]]).collect();
    if scale < 1e-6 { on(1.0); return Ok(out); }
    let weight = |i: usize| (i.min(SLICE - 1 - i) + 1) as f32 / (SLICE / 2) as f32;
    let mut sum = vec![0f32; n];
    let count = if n <= SLICE { 1 } else { (n - SLICE).div_ceil(STEP) + 1 };
    let mut buf = vec![0f32; 2 * SLICE];
    for k in 0..count {
        let a = k * STEP;
        let len = (n - a).min(SLICE);
        buf.fill(0.0);
        for (side, x) in [l, r].into_iter().enumerate() { for (o, v) in buf[side * SLICE..].iter_mut().zip(&x[a..a + len]) { *o = v / scale; } }
        let got = model(&buf)?;
        if got.len() != parts * 2 * SLICE { return Err("The model answered in a shape that Musi-Co does not know.".into()); }
        for i in 0..len {
            let w = weight(i);
            sum[a + i] += w;
            for (p, o) in out.iter_mut().enumerate() { for (side, o) in o.iter_mut().enumerate() { o[a + i] += got[(p * 2 + side) * SLICE + i] * w * scale; } }
        }
        on((k + 1) as f32 / count as f32);
    }
    for (side, x) in [l, r].into_iter().enumerate() {
        for i in 0..n {
            let mut rest = x[i];
            for o in &mut out { o[side][i] /= sum[i]; rest -= o[side][i]; }
            if !rest.is_finite() { return Err("The model gave something that is not sound.".into()); }
            if parts > OTHER { out[OTHER][side][i] += rest; }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub mute: bool, pub tracks: bool }
impl Song {
    /// Puts the parts of an audio clip under it, one playlist track each. `files` are (which part, its file, its seconds).
    /// Returns how many were placed; none when the clip is gone.
    pub fn place_stems(&mut self, clip: &str, files: &[(usize, String, f64)], how: Place) -> usize {
        let Some(c) = self.playlist.clips.iter().find(|c| c.id == clip && c.kind == "audio").cloned() else { return 0 };
        let Some(from) = self.channel(&c.target).cloned() else { return 0 };
        while self.playlist.tracks.len() <= c.track { self.add_track(); }
        for (k, (part, file, secs)) in files.iter().enumerate() {
            let mixer = self.mixer.clone();
            let id = self.add_channel(&format!("{} · {}", PARTS[*part], from.name), NewChannel::Audio(file));
            if !how.tracks { self.mixer = mixer; }
            // the parts pass through the track of the whole, so its effects and its volume are still heard
            else if let Some(i) = self.channel(&id).and_then(|c| c.insert) { (self.mixer[i].name, self.mixer[i].route) = (PARTS[*part].into(), Some(from.insert.unwrap_or(0))); }
            let ch = self.channel_mut(&id).unwrap();
            ch.color = COLOURS[*part].into();
            (ch.vol, ch.pan) = (from.vol, from.pan);
            if !how.tracks { ch.insert = from.insert; }
            let at = self.add_track();
            let mut t = self.playlist.tracks.remove(at);
            t.name = PARTS[*part].into();
            let to = c.track + 1 + k;
            self.playlist.tracks.insert(to, t);
            for x in &mut self.playlist.clips { if x.track >= to { x.track += 1; } }
            self.playlist.clips.push(Clip { id: uid(), track: to, target: id, mute: false, dur_sec: Some(*secs), ..c.clone() });
        }
        if how.mute && let Some(x) = self.playlist.clips.iter_mut().find(|x| x.id == clip) { x.mute = true; }
        files.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn noise(n: usize, mut x: u32) -> Vec<f32> { (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as f32 / u32::MAX as f32 - 0.5 }).collect() }
    #[test]
    fn slices_join_without_a_seam() {
        for n in [1000, SLICE, SLICE + 1, SLICE * 2 + 777] {
            let (l, r) = (noise(n, 5), noise(n, 9));
            let mut last = 0.0;
            // a model that knows its parts exactly: a half, a quarter, an eighth...
            let v = separate(&l, &r, 6, |x| Ok((0..6).flat_map(|p| x.iter().map(move |s| s * 0.5f32.powi(p + 1))).collect()), |x| last = x).unwrap();
            assert_eq!(last, 1.0);
            for (p, o) in v.iter().enumerate() { for i in (0..n).step_by(97) {
                let want = if p == OTHER { 0.125 + 1.0 / 64.0 } else { 0.5f32.powi(p as i32 + 1) };
                assert!((o[0][i] - l[i] * want).abs() < 1e-4 && (o[1][i] - r[i] * want).abs() < 1e-4, "{n} {p} {i}");
            } }
            for i in (0..n).step_by(131) { assert!((v.iter().map(|o| o[0][i]).sum::<f32>() - l[i]).abs() < 1e-4); }
        }
        assert!(separate(&[0.0; 50], &[0.0; 50], 4, |_| Err("not asked".into()), |_| {}).is_ok());
        assert!(separate(&noise(50, 3), &noise(50, 3), 4, |_| Ok(vec![0.0; 3]), |_| {}).is_err());
        assert!(separate(&noise(50, 3), &noise(50, 3), 4, |_| Ok(vec![f32::NAN; 8 * SLICE]), |_| {}).is_err());
    }
    #[test]
    fn another_rate_keeps_the_tone_and_drops_what_cannot_be_heard() {
        let tone = |hz: f64, sr: f64| (0..sr as usize / 2).map(|i| (std::f64::consts::TAU * hz * i as f64 / sr).sin() as f32).collect::<Vec<f32>>();
        for (a, b) in [(48000.0, 44100.0), (96000.0, 44100.0), (22050.0, 44100.0)] {
            let y = resample(&tone(1000.0, a), a, b);
            assert_eq!(y.len(), b as usize / 2);
            let want = tone(1000.0, b);
            for i in 200..y.len() - 200 { assert!((y[i] - want[i]).abs() < 2e-3, "{a} {i} {} {}", y[i], want[i]); }
        }
        let y = resample(&tone(30000.0, 96000.0), 96000.0, 44100.0);
        assert!(y[200..y.len() - 200].iter().all(|x| x.abs() < 2e-3));
    }
    #[test]
    fn parts_go_under_the_clip() {
        for tracks in [true, false] {
            let mut d = Song::new("t", 120.0);
            let ch = d.add_audio("media:a.wav", "Song", 4.0, 10.0, None, Some(1));
            d.add_audio("media:b.wav", "Below", 0.0, 10.0, None, Some(2));
            let c = d.playlist.clips[0].id.clone();
            d.playlist.clips[0].off = 1.5;
            let (n, m, ins) = (d.playlist.tracks.len(), d.mixer.len(), d.channel(&ch).unwrap().insert);
            let files: Vec<_> = (0..4).map(|i| (i, format!("media:{i}.wav"), 10.0)).collect();
            assert_eq!(d.place_stems(&c, &files, Place { mute: true, tracks }), 4);
            assert!(d.playlist.clips[0].mute && !d.playlist.clips[1].mute);
            assert_eq!((d.playlist.tracks.len(), d.playlist.clips[1].track), (n + 4, 6));
            for (k, x) in d.playlist.clips[2..].iter().enumerate() {
                assert_eq!((x.track, x.start, x.off, x.mute, d.playlist.tracks[x.track].name.as_str()), (2 + k, 4.0, 1.5, false, PARTS[k]));
                let i = d.channel(&x.target).unwrap().insert;
                assert_eq!(i == ins, !tracks);
                if tracks { assert_eq!((d.mixer[i.unwrap()].route, d.mixer[i.unwrap()].name.as_str()), (ins, PARTS[k])); }
            }
            if !tracks { assert_eq!(d.mixer.len(), m); }
            assert_eq!(d.place_stems("gone", &files, Place { mute: true, tracks }), 0);
        }
    }
}
