<p align="center"><img src="docs/icon.png" width="120" alt="Musi-Co logo"></p>
<h1 align="center">Musi-Co</h1>
<p align="center"><b>A free, open-source music studio for Windows, with an FL Studio-style workflow.</b><br>
Channel rack · playlist · piano roll · mixer · drum pad · Voice Live · looper · 14 built-in instruments · 22 effects · 12 sample packs · 31 beat templates · recording · VST3 · ASIO · mix assistant &amp; mastering · built-in MCP for AI agents.<br>
Written in Rust from top to bottom: its own audio engine and interface, with no browser inside.</p>

<p align="center">
  <a href="https://github.com/omarchereef/musi-co/releases/latest"><img src="https://img.shields.io/github/v/release/omarchereef/musi-co?label=download&color=FF5A3C" alt="Latest release"></a>
  <a href="https://github.com/omarchereef/musi-co/releases"><img src="https://img.shields.io/github/downloads/omarchereef/musi-co/total?color=E8B04B" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/written%20in-Rust-DEA584?logo=rust&logoColor=white" alt="Written in Rust">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-2FD3B5" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/license-GPL--3.0-green" alt="GPL-3.0 license">
  <img src="https://img.shields.io/badge/MCP-built--in-8C9BFF" alt="Built-in MCP server">
  <a href="https://ba9chich.com/en/omarcherifx33"><img src="https://img.shields.io/badge/support-Ba9chich-e8557a" alt="Support on Ba9chich"></a>
</p>

## ⬇️ Download

<table align="center">
  <tr><th>Version</th><th>Download</th><th>Requirements</th></tr>
  <tr>
    <td><b>⭐ Installer (recommended)</b><br><sub>No admin rights, Start menu and desktop icons, updates itself</sub></td>
    <td align="center"><a href="https://github.com/omarchereef/musi-co/releases/latest/download/Musi-Co-Setup-x64.exe"><img src="https://img.shields.io/badge/Download-Setup%20.exe-FF5A3C?style=for-the-badge&logo=windows&logoColor=white" alt="Download the installer"></a></td>
    <td>Windows 10 / 11 (64-bit)<br><sub>One small program, nothing else to download</sub></td>
  </tr>
  <tr>
    <td><b>Source code</b><br><sub>For developers only</sub></td>
    <td align="center"><a href="https://github.com/omarchereef/musi-co/archive/refs/heads/main.zip"><img src="https://img.shields.io/badge/Download-Source%20.zip-555E6B?style=flat-square&logo=github&logoColor=white" alt="Download the source code"></a></td>
    <td><a href="https://rustup.rs">Rust</a></td>
  </tr>
</table>

<p align="center"><sub>Not sure? Take the <b>orange button</b>, open the file and follow the steps.<br>
Windows may say <i>“Windows protected your PC”</i> the first time, because Musi-Co isn't signed with a paid certificate: click <b>More info → Run anyway</b>.<br>
Coming from Musi-Co 0.7? It takes the place of the old program, and your songs show in the project library.</sub></p>

<p align="center"><img src="docs/hero.webp" width="100%" alt="Musi-Co with the playlist, channel rack and mixer"></p>

<p align="center">Created by <b>Omar Chereef</b>, a designer and motion designer from Tunisia who builds tools with AI.</p>

---

## ✨ What's inside

### 🎛️ The workflow you know
**Channel rack (F6)**, **playlist (F5)**, **piano roll (F7)** and **mixer (F9)**, with PAT / SONG mode, patterns, the typing keyboard and the same shortcuts as FL Studio. Windows move from anywhere on their title bar, resize from **every edge and corner**, stick to each other, and **snap like Windows 11**: drop one on a side to fill half the screen, on a corner for a quarter, or on the top to maximize.

<p align="center"><img src="docs/piano.webp" width="100%" alt="Piano roll with chords"></p>

### 🎹 Chords, sound map and stems
- **Chords** (piano roll): stamp chords with **Ctrl + K**, or let the chord window write a progression in your key, with a rhythm and a mood. The name of the chord you play or draw shows at the top.
- **Sound map** (Tools): every preset and pack sound as a point, those that sound alike side by side. Click to hear, then add it or give it to the chosen channel.
- **Split into stems**: right-click an audio clip to take it apart into 4 parts (drums, bass, vocals, other) or 6 (guitar and piano too), each on its own playlist and mixer track. It runs on your computer; the model is downloaded once.
- **Split by channel** (Patterns): one pattern becomes a pattern for each instrument. **Import a MIDI file** (File) brings its tunes and drums in. **Note repeat** plays held notes on the grid.

### 🎚️ Playlist tracks
- **+ Track** under the last track adds one. Each track can have its own **colour and icon** (··· on the track, or right-click), and moves up or down when you drag its name.
- **Select tool (E)**: drag a box over the clips. **Shift+click** selects from the last clicked clip to this one, **Ctrl+click** adds one more.

### 📈 Effects as curves in the playlist
Right-click a pattern or a sound in the playlist, choose **Add an effect with a curve**, and the effect appears as a curve right under the clip. A reverb comes in where the line rises and leaves where it falls.
- **Click** to add a point, **drag** to move it, pull the small dot on a line to **bend** it, or draw the whole curve by hand with the **Paint** tool. Ready shapes: rise, fall, dip, a pump on every beat.
- Drop an effect from the browser on a clip, or right-click a knob of an effect and choose **Shape it in the playlist**. The knob then moves with the song. For VST3 effects, a curve turns their dry/wet amount.
- Exports follow the curves too. Drag the lower edge of a track's name to make it higher.

### 🗂️ Project library
Your songs as covers: each with its own picture, icon and colour, a search box, and a card for a new song. Drag a box over several songs with the mouse, as on the desktop, to delete them together. A new song opens with a kick, a snare, a hi-hat and a clap in the rack.

### 🎻 Real instruments (recorded, free)
**32 sampled instruments** recorded from real players: solo violin, violin/viola/cello sections, contrabass, harps, flute, clarinet, oboe, bassoon, **tenor and soprano saxophone**, harmonica, trumpet, horn, trombone, tuba, **clean, jazz and distorted electric guitar**, Steinway grand and upright piano, vibraphone, marimba, dan tranh, **darbuka, bendir (frame drum)**, congas and orchestral percussion. Each downloads once (a few MB) the first time you play it, then works offline. Open them from the F8 picker or **Tools › Sound library**.

The **Sound library** also searches **Freesound** (free API key) for thousands of CC0 recordings, such as mezwed, zokra, gasba and oud, and drops them into a sampler with one click.

<p align="center"><img src="docs/soundlib.webp" width="80%" alt="Sound library with real instruments"></p>

### 🥁 Drum pad (F3) and loop recording
A 4×4 grid of square pads that keep their shape at any window size. Each pad plays any channel or a sample you drop on it, with its own note, color, velocity and **keyboard key** (1–4, Q–R, A–F, Z–V by default). Load a whole kit from a pack in one click.

**Loop record** (drum pad and piano roll): arm it, and the first pad or note you hit starts a fresh pattern; recording stops by itself when the loop (1, 2, 4 or 8 bars) ends, and the take is saved as its own pattern. Pressing **Record** asks what you want to record, like FL Studio: audio, notes, drums, or notes into the current pattern.

### 🧩 31 beat templates
**Patterns › From a template** adds ready-made beats in many styles: Trap, Drill, Boom Bap, Lo-fi, House, Techno, Disco, UK Garage, Rock, Funk, Pop, Metal, Jazz, Reggaeton, Afrobeat, Dancehall, Drum & Bass, Dubstep, **Tunisian (Fazzani, Stambeli, Mezoued)** and **Arabic (Maqsum, Baladi, Saidi, Malfuf)**. Musi-Co picks the right sounds from the packs.

### 🎙️ Record your voice
The **Record audio** window walks you through it: choose the microphone, check the level, hear yourself (monitoring), pick the mixer track and press Record. The take lands in the playlist at the playhead, on a track of its own. A 3-second **mic check** records and plays you back.

### 🎤 Voice Live (beatbox and sing into instruments, live)
Press the **microphone button** in the toolbar (or **Shift + F3**). As you make a sound, Musi-Co plays it: there is no recording step and no waiting.

- **Mouth sounds**: a kick, snare, hat or open hat from your mouth plays a drum the moment you make it, louder when you are louder. Add more sounds (bass, clap, rim, tom, crash or your own) and choose what each plays. Press **Train** and make a sound 10 times, and it learns *your* sounds. Answers in 6, 12 or 20 ms, as you choose.
- **Singing**: hum, sing or whistle, and the chosen instrument follows you, note by note or in chords. Lock it to a **key and scale**, click notes on the ring to leave them out, or keep **only the notes you sang**. The ring shows how far from the note you are.
- **Mouth sounds and singing have a microphone sensitivity each**, and work at the same time.
- **AI note check**: a small pitch model ([SwiftF0](https://github.com/lars76/swift-f0)) listens along on your computer and keeps notes in the right octave.
- **Measure my delay**: clap on eight clicks, and what you record lines up with the beat on your own sound card.
- **Record into pattern** writes what you perform: on the 1/16 or 1/8 grid, or just as you played it.

<p align="center"><img src="docs/voice-live.webp" width="100%" alt="Voice Live with mouth sounds and the ring of notes"></p>

### 🔁 Looper (five-track loop station)
Press the **loop button next to Voice Live** (or **Shift + F2**). It works like a hardware loop station, on your computer:

- **Five synced tracks**: REC, overdub and PLAY on one pad per track, STOP, CLEAR, a fader each, and undo/redo (a cleared track comes back with UNDO). The first loop sets the tempo and the rest lock to it.
- **BOUNCE**: mix any tracks into one track, as you hear them, and empty the others to record more.
- **INPUT FX and TRACK FX**: four bank buttons of four effects, from about 60 effects (filters, wahs, slicer, beat roll, scatter, beat shift, delays, reverse delay, reverbs, octaves, pitch bend, hard tune, vocoder, granular, freeze, tape stop, vinyl and more), on a toggle or held. Every effect's settings can be changed (EDIT or right-click).
- **Rhythm** with 15 patterns, Arabic rhythms included, and a count-in. **Tap tempo**, **99 memories**, reverse, one shot, half or double speed, fades.
- Put every button on your own key or MIDI pad or pedal (**KEYS & MIDI**), and send your loops to the playlist when you're done.

<p align="center"><img src="docs/looper.webp" width="100%" alt="The looper"></p>

### 💾 Save the way you expect
Changes are kept in a working copy until you press **Ctrl + S**. Closing Musi-Co with unsaved changes asks **Save / Don't save / Cancel**, and after a crash Musi-Co offers to recover your work. Turn on **auto-save** (every 1, 2, 5 or 10 minutes) in Settings.

### 🖱️ Right-click everywhere
Channels, steps (fill every 2 / 4 / 8, shift, reverse, randomize), clips (make unique, split, duplicate), notes (chords, legato, transpose, velocity), tracks, mixer strips, effect slots, browser items, knobs and window titles. Right-drag erases clips and notes. Drag on empty space in the channel rack to **select several channels** and delete them at once.

### 🎻 14 built-in instruments, each with its own look
| Family | Instruments |
| --- | --- |
| Synths | Musi 3xOsc, Musi 808, Musi Supersaw |
| Keys | Musi Keys (FM electric piano, bells), Musi Organ |
| Plucked | Musi Pluck (guitar, oud, harp) |
| Orchestra | **Musi Winds** (flute, clarinet, oboe, sax, ney), **Musi Brass** (trumpet, trombone, horn, sections), **Musi Strings** (violin, viola, cello, ensembles, Arabic violin) |
| Percussion | **Musi Mallets** (marimba, vibraphone, kalimba, steel drum, bells), **Musi Percussion** (darbuka, Tunisian darbouka, bendir, riq, tabla, taiko, timpani) |
| 🇹🇳 Tunisian | **Musi Mezwed** (mezwed with drone and ornaments, zokra, gasba) |
| Layers | **Musi Citra**: up to four instruments in one channel |
| Samples | Sampler |

Every instrument has presets, a live visual and a playable keyboard.

<p align="center">
  <img src="docs/mezwed.webp" width="49%" alt="Musi Mezwed, the Tunisian reed instrument">
  <img src="docs/library.webp" width="49%" alt="The plugin library (F8)">
</p>

### 🧰 Plugin picker (F8)
Like FL Studio: a full-screen library of every generator and effect, grouped by category, with search. **Click to preview** the sound in a window with a keyboard and its presets; add it by dragging onto the channel rack or a mixer slot, or with right-click. Presets in the browser preview the same way.

### 🥁 12 sample packs
| Pack | What's in it |
| --- | --- |
| 🇹🇳 **Musi Tunisia** | darbouka doum / tek / sak, bendir, tar, tbal, chkachek, mezwed, zokra, gasba, Fazzani and Stambeli loops |
| Musi Trap · Drill | kicks, 808s (with slides), snares, hats, rolls |
| Musi Boom Bap · Lo-fi | dusty drums, vinyl crackle, tape hiss, lo-fi keys |
| Musi House | four-on-the-floor kit |
| Musi Rock · Metal | drums, toms, power chords, palm mutes, chugs, beat loops |
| Musi Orchestra | timpani, orchestra hit, string swells, pizzicato, harp, snare roll |
| Musi Jazz | brushes, ride, upright bass, Rhodes chords, vibes |
| Musi Arabic Perc · FX | darbuka, bendir, riq, risers, impacts |

Add your own sample folders in the browser. Every browser folder has its own **folder icon, color and symbol**, which you can change in the icon library.

### 🎚️ Mixer
Insert tracks with pan, volume, mute, solo, routing and recording, and **up to 25 FL-style effect slots** per track, each with its own mix knob. Drag an effect to another place or track (Ctrl copies it), or move it with Shift + wheel. An empty slot offers your favourite effects first. **22 built-in effects**: EQ, compressor, multiband, limiter, gate, de-esser, sidechain ducker, reverb, delay, chorus, phaser, flanger, tremolo, drive, lo-fi, filter, stereo width, autotune, pitch, and:

- **Musi Pressure**: a mastering compressor with eleven characters, threshold and gain that can set themselves, and a picture of what it does.
- **Musi Pitch Rider**: moves a voice, live, to the notes you play or to a key and scale, with harmonies, glide and vibrato.
- **Musi Sweetener**: one knob that makes a track fuller and louder, with a character to choose.

### 🔌 VST3 and audio
- **Your VST3 instruments and effects**, live and in exports. Each plugin runs in a process of its own, so one that crashes does not take your song with it.
- **Their windows open inside Musi-Co**, in the same window as its own instruments. Turn a knob and hear it at once; the computer keyboard keeps playing notes while you do.
- **Free plugins** from their official sites, listed in the sound library.
- **ASIO** with your interface's own driver, or Windows audio; a level meter for each input, monitoring with its own volume, and a mic check.
- **Send to Discord, a browser or any other app**, live, while you keep hearing it yourself: Settings › Audio, through a virtual cable such as [VB-CABLE](https://vb-audio.com/Cable/) (donationware by VB-Audio).

### 🤖 AI and MCP
- **Co-pilot (F11)**: a mix assistant that listens to every track and suggests fixes, and mastering to the loudness you choose or to match a reference song.
- **Online generators**: make music or a voice with [OpenRouter](https://openrouter.ai), [deAPI](https://deapi.ai), [ElevenLabs](https://elevenlabs.io), [Google Gemini](https://ai.google.dev) or [FLORA](https://flora.ai), with your own key. The result lands in the playlist. Keys stay on your computer and go only to that service.
- **Built-in MCP server**: Claude, Cursor and other AI agents can read your song, add channels, write beats and notes, arrange, mix and export. The **MCP** button shows what to paste.
- **Music made on your own computer**: [ACE-Step 1.5](https://github.com/ace-step/ACE-Step-1.5) (MIT), free, with no key and no limit. The Co-pilot installs it when you ask (about 15 GB, for an NVIDIA graphics card); one that Musi-Co 0.7 installed is used as it is. It is a separate program in Python, which runs only while you make music.

### 🎨 Themes
Musi-Co, Studio Slate, Midnight, **Tunis**, Neon, Sand (light) and Graphite, plus any accent color.

### 🔄 Always up to date
Musi-Co looks at this repository's releases when it starts, and the bell in the top bar tells you. Settings › Updates downloads a new version, checks it and puts it in place. Your songs and settings stay.

---

## ⌨️ Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Play / stop | Space |
| Pattern / song mode | L |
| Playlist · channel rack · piano roll · drum pad · mixer | F5 · F6 · F7 · F3 · F9 |
| Plugin picker · browser · patterns | F8 · Alt + F8 · Shift + F4 |
| Settings · AI co-pilot · shortcuts | F10 · F11 · F1 |
| New pattern · rename pattern | F4 · F2 |
| Typing keyboard on / off | Ctrl + T |
| Delete selected channels · select all channels | Del · Ctrl + A (in the channel rack) |
| Move the selected channel | Alt + ↑ / Alt + ↓ |
| Duplicate the selected clip | Ctrl + B |
| Undo · redo · save · export | Ctrl + Z · Ctrl + Y · Ctrl + S · Ctrl + R |
| Stamp a chord (piano roll) | Ctrl + K |
| Move a window without snapping | Alt + drag |

Press **F1** to see them all, and click one to put it on another key.

---

## 💜 Support Musi-Co
Musi-Co is free and open source, and I build it in my spare time. If it helps your music, you can support its development with a small tip on **[Ba9chich](https://ba9chich.com/en/omarcherifx33)**. Every bit helps me keep improving it and building more free tools.

You can also ⭐ **star this repository**, report bugs, suggest ideas in [Issues](https://github.com/omarchereef/musi-co/issues), follow on [Instagram](https://www.instagram.com/omar_chereef/) and [TikTok](https://www.tiktok.com/@omar_chereef), and share Musi-Co with a friend.

---

## 🛠️ Build from source
Musi-Co needs [Rust](https://rustup.rs), and on Windows [LLVM](https://releases.llvm.org/) for its ASIO part:

```bash
cargo run --release -p musico
```

For ASIO, set `CPAL_ASIO_DIR` to the ASIO SDK as [`build.yml`](.github/workflows/build.yml) does. The installer is made with [NSIS](https://nsis.sourceforge.io/) from [`installer/musico.nsi`](installer/musico.nsi).

**Releasing:** raise `version` in `Cargo.toml`, write the changes in `RELEASE_NOTES.md` and push to `main`. The GitHub Action builds and tests it on Windows, creates the tag and publishes the release. Every installed copy of Musi-Co then hears of it.

```
crates/core/    the song, the audio engine, instruments, effects, sample packs, Voice Live and the looper; no window
crates/app/     the interface, sound card, MIDI, VST3 hosting, MCP server, updater
installer/      the Windows installer
```

## Credits
Real instrument samples (CC0, public domain): [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) and [VCSL](https://github.com/sgossner/VCSL) by Versilian Studios, and [FreePats](https://freepats.zenvoid.org/) FSBS electric guitars. Freesound sounds keep their own licenses; Musi-Co writes the credits to `sounds/freesound/CREDITS.txt`.

Interface: [egui](https://github.com/emilk/egui). Sound card: [cpal](https://github.com/RustAudio/cpal). Pitch model: [SwiftF0](https://github.com/lars76/swift-f0) (MIT). Stems: [Demucs](https://github.com/facebookresearch/demucs) by Meta (MIT), [in ONNX form](https://huggingface.co/StemSplitio) by StemSplit, run by [ONNX Runtime](https://onnxruntime.ai) (MIT). Fonts: Inter, Space Grotesk, JetBrains Mono and IBM Plex Sans Arabic (OFL).

ASIO is a trademark and software of Steinberg Media Technologies GmbH.

FL Studio is a trademark of Image-Line. Musi-Co follows a similar workflow and shortcuts but is not affiliated with Image-Line.

## License
[GPL-3.0-or-later](LICENSE) © Omar Chereef. Third-party plugins and models keep their own licenses.
