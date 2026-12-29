//! Music made on this computer by ACE-Step 1.5. The model is a program of its own (Python and PyTorch, several GB), so it is
//! no part of Musi-Co: it is installed only when asked for, runs as a separate process while music is made, and is spoken to
//! over HTTP on this computer. One that Musi-Co 0.7 installed is found and used where it is.
use crate::app::App;
use crate::look::*;
use crate::net;
use eframe::egui::*;
use musico_core::store::Dirs;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use ureq::Agent;

type R<T> = Result<T, String>;
const NAME: &str = "ACE-Step-1.5";
const CODE: &str = "https://codeload.github.com/ACE-Step/ACE-Step-1.5/zip/refs/heads/main";
const HUB: &str = "https://huggingface.co";
const REPO: &str = "ACE-Step/Ace-Step1.5";
/// uv sets up Python and PyTorch. Its Windows program comes out of its package on PyPI.
const UV: (&str, &str) = ("https://files.pythonhosted.org/packages/bf/58/06a44d31faa6c149eb8ff52b5f8788a1a7ab49a99600d648c49c96d0f53d/uv-0.14.0-py3-none-win_amd64.whl", "bf2aa77b0798ddc74520593c4a89f37deca603761eec08a792587a934f42ecb3");
/// What ACE-Step looks for before it decides to download its model again: these folders, each with one of these files.
const PARTS: [&str; 4] = ["acestep-v15-turbo", "vae", "Qwen3-Embedding-0.6B", "acestep-5Hz-lm-1.7B"];
const WEIGHTS: [&str; 8] = ["model.safetensors", "model.safetensors.index.json", "pytorch_model.bin", "pytorch_model.bin.index.json", "diffusion_pytorch_model.safetensors", "diffusion_pytorch_model.safetensors.index.json", "diffusion_pytorch_model.bin", "diffusion_pytorch_model.bin.index.json"];
/// Lies in the folder while an installation is not whole.
const UNDONE: &str = ".musico-unfinished";
const STALL: Duration = Duration::from_secs(420);
const GB: f64 = 1e9;
const GIB: u64 = 1 << 30;
const STOPPED: &str = "Stopped";

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|p| p.into_inner()) }
fn told(e: std::io::Error) -> String { if e.kind() == std::io::ErrorKind::StorageFull { "The disk is full. What arrived is kept.".into() } else { e.to_string() } }

/// A program with everything it starts: all of it ends when this is dropped, or when Musi-Co itself ends.
struct Tree { child: Child, #[cfg(windows)] job: usize }
impl Tree {
    fn start(c: &mut Command, log: &Path) -> R<Tree> {
        if let Some(d) = log.parent() { fs::create_dir_all(d).map_err(told)?; }
        let out = fs::File::create(log).map_err(told)?;
        for k in ["VIRTUAL_ENV", "PYTHONHOME", "PYTHONPATH"] { c.env_remove(k); }
        c.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8").env("PYTHONUNBUFFERED", "1").env("NO_COLOR", "1");
        c.stdin(Stdio::null()).stdout(out.try_clone().map_err(told)?).stderr(out);
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } // no console window
        #[cfg(unix)]
        { use std::os::unix::process::CommandExt; c.process_group(0); }
        let child = c.spawn().map_err(told)?;
        #[cfg(windows)]
        let job = {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::JobObjects::*;
            // SAFETY: plain calls with a live process handle and a zeroed structure of the size that is passed
            unsafe {
                let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(j, JobObjectExtendedLimitInformation, (&raw const i).cast(), size_of_val(&i) as u32);
                AssignProcessToJobObject(j, child.as_raw_handle().cast());
                j as usize
            }
        };
        Ok(Tree { child, #[cfg(windows)] job })
    }
    /// How it ended, if it did.
    fn ended(&mut self) -> Option<String> { self.child.try_wait().ok().flatten().map(|s| s.code().map_or("by force".into(), |c| format!("code {c}"))) }
}
impl Drop for Tree {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: the handle was made in `start` and is closed only here
        unsafe { use windows_sys::Win32::{Foundation::CloseHandle, System::JobObjects::TerminateJobObject}; TerminateJobObject(self.job as _, 1); CloseHandle(self.job as _); }
        #[cfg(unix)]
        // SAFETY: a signal to the group that `start` made
        unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL); }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What this computer has: free and whole memory, and the first NVIDIA card with its memory.
#[derive(Clone, Default)]
struct Pc { free: u64, ram: u64, gpu: Option<(String, u64)> }
impl Pc {
    fn look() -> Pc {
        let (free, ram) = memory();
        let mut c = Command::new("nvidia-smi");
        c.args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]).stdin(Stdio::null());
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
        let gpu = c.output().ok().and_then(|o| { let s = String::from_utf8_lossy(&o.stdout).into_owned(); let (n, m) = s.lines().next()?.rsplit_once(',')?; Some((n.trim().to_string(), m.trim().parse::<u64>().ok()? << 20)) });
        Pc { free, ram, gpu }
    }
    /// How the engine should use memory here: a small card gets one model at a time, and with little memory the sound is
    /// decoded in small pieces.
    fn plan(&self, mode: &str) -> Vec<(&'static str, &'static str)> {
        if mode == "normal" { return vec![]; }
        let small = mode == "low" || self.gpu.as_ref().is_some_and(|g| g.1 <= GIB * 17 / 2);
        let tight = mode == "low" || (self.free > 0 && self.free < 6 * GIB);
        let mut v = vec![];
        if small { v.extend([("ACESTEP_OFFLOAD_TO_CPU", "true"), ("ACESTEP_OFFLOAD_DIT_TO_CPU", "true")]); }
        if small || tight { v.push(("ACESTEP_VAE_DECODE_CHUNK_SIZE", if tight { "64" } else { "128" })); }
        v
    }
    fn warning(&self) -> Option<String> {
        if self.gpu.is_none() { return Some("No NVIDIA graphics card was found. ACE-Step would run on the processor, which is very slow.".into()); }
        (self.ram > 0 && self.free < 6 * GIB).then(|| format!("Only {:.1} GB of memory is free. Close the browser and other big programs first, or it can take very long.", self.free as f64 / GIB as f64))
    }
}
#[cfg(windows)]
fn memory() -> (u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: the structure is zeroed and says its own size
    unsafe { let mut m: MEMORYSTATUSEX = std::mem::zeroed(); m.dwLength = size_of::<MEMORYSTATUSEX>() as u32; GlobalMemoryStatusEx(&mut m); (m.ullAvailPhys, m.ullTotalPhys) }
}
#[cfg(not(windows))]
fn memory() -> (u64, u64) {
    let s = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let f = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) << 10;
    (f("MemAvailable:"), f("MemTotal:"))
}
/// Free bytes on the disk that holds `p`; none if that cannot be told.
#[cfg(windows)]
fn room(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0u64;
    // SAFETY: a zero-terminated path and a place for one number
    (unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut()) } != 0).then_some(n)
}
#[cfg(not(windows))]
fn room(_: &Path) -> Option<u64> { None }

/// For this computer only: never through a proxy.
fn near() -> &'static Agent {
    static A: OnceLock<Agent> = OnceLock::new();
    A.get_or_init(|| Agent::config_builder().proxy(None).http_status_as_error(false).timeout_connect(Some(Duration::from_secs(3))).timeout_recv_response(Some(Duration::from_secs(60))).build().new_agent())
}
fn read(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> R<Vec<u8>> {
    let mut r = r.map_err(|e| e.to_string())?;
    let b = r.body_mut().with_config().limit(1 << 30).read_to_vec().map_err(|e| e.to_string())?;
    if r.status().as_u16() < 400 { Ok(b) } else { Err(format!("ACE-Step answered with an error ({}). {}", r.status().as_u16(), String::from_utf8_lossy(&b).chars().take(200).collect::<String>())) }
}
fn post(url: &str, v: &Value) -> R<Value> { serde_json::from_slice(&read(near().post(url).header("Content-Type", "application/json").send(v.to_string()))?).map_err(|_| "ACE-Step's answer could not be read.".into()) }

/// What is asked of the model.
pub struct Wish<'a> { pub about: &'a str, pub lyrics: &'a str, pub secs: f64, pub bpm: f64, pub key: &'a str, pub lang: &'a str }
impl Wish<'_> {
    fn json(&self) -> Value {
        let mut v = json!({"prompt": self.about, "lyrics": if self.lyrics.trim().is_empty() { "[Instrumental]" } else { self.lyrics }, "audio_duration": self.secs.clamp(10.0, 600.0), "audio_format": "wav", "batch_size": 1, "thinking": false, "inference_steps": 8, "vocal_language": self.lang});
        if (30.0..=300.0).contains(&self.bpm) { v["bpm"] = json!(self.bpm.round() as i64); }
        if !self.key.trim().is_empty() { v["key_scale"] = json!(self.key.trim()); }
        v
    }
}
#[derive(Debug, PartialEq)]
enum Stage { Going(f64, String), Done(String), Failed(String) }
/// One answer to "how far is it?". The result is JSON inside a string.
fn stage(v: &Value) -> Stage {
    let d = if v["data"].is_array() { &v["data"][0] } else { &v["data"] };
    let r: Value = match &d["result"] { Value::String(s) => serde_json::from_str(s).unwrap_or_default(), x => x.clone() };
    let r = if r.is_array() { r[0].clone() } else { r };
    let word = |x: &Value| x.as_str().unwrap_or("").trim().to_string();
    let n = d["status"].as_i64().or_else(|| d["status"].as_str()?.parse().ok()).unwrap_or(0);
    match n {
        1 => Stage::Done(word(&r["file"])),
        2 => Stage::Failed([word(&r["error"]), word(&d["progress_text"])].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| "it gave no reason".into())),
        _ => Stage::Going(r["progress"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0), word(&r["stage"]).chars().take(60).collect()),
    }
}

struct On { tree: Tree, port: u16 }
struct Task { say: String, part: Option<f32>, since: Instant }
pub struct Engine { dir: Mutex<PathBuf>, own: PathBuf, hub_copy: PathBuf, on: Mutex<Option<On>>, task: Mutex<Option<Task>>, stop: AtomicBool, trouble: Mutex<String>, pc: Mutex<Option<Pc>>, seen: Mutex<Option<(Instant, bool, bool)>> }

fn python(dir: &Path) -> Option<PathBuf> { [".venv/Scripts/python.exe", ".venv/bin/python"].map(|p| dir.join(p)).into_iter().find(|p| p.exists()) }
fn part_there(at: &Path) -> bool { WEIGHTS.iter().any(|w| at.join(w).is_file()) }
/// A file name from the internet that stays inside its folder.
fn inside(p: &str) -> bool { !p.is_empty() && !p.contains(['\\', ':']) && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..") }
fn sha(f: &Path) -> std::io::Result<String> { let mut h = Sha256::new(); let (mut f, mut b) = (fs::File::open(f)?, vec![0u8; 1 << 20]); loop { let n = f.read(&mut b)?; if n == 0 { break; } h.update(&b[..n]); } Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect()) }
fn log_size(p: &Path) -> u64 { fs::metadata(p).map_or(0, |m| m.len()) }
fn log_end(p: &Path, n: usize) -> String {
    let b = fs::read(p).unwrap_or_default();
    let s = String::from_utf8_lossy(&b[b.len().saturating_sub(6000)..]).into_owned();
    let l: Vec<&str> = s.split(['\n', '\r']).map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    l[l.len().saturating_sub(n)..].join("\n")
}

impl Engine {
    /// The folder is the one the person chose, or the one of Musi-Co 0.7 if there is something in it, or a new one.
    pub fn find(dirs: &Dirs, chosen: &str) -> Engine {
        let at = |d: &Path| d.join("engines").join(NAME);
        let old = at(&dirs.old);
        let dir = if !chosen.is_empty() && Path::new(chosen).join("pyproject.toml").is_file() { chosen.into() } else if old.join("pyproject.toml").is_file() || old.join("checkpoints").is_dir() { old } else { at(&dirs.own) };
        Engine { dir: Mutex::new(dir), own: dirs.own.clone(), hub_copy: dirs.old.join("models").join(REPO.replace('/', "__")), on: Mutex::new(None), task: Mutex::new(None), stop: AtomicBool::new(false), trouble: Mutex::new(String::new()), pc: Mutex::new(None), seen: Mutex::new(None) }
    }
    pub fn dir(&self) -> PathBuf { hold(&self.dir).clone() }
    fn log(&self) -> PathBuf { self.own.join("logs").join("ace-step.log") }
    /// Whether the program is there, and whether its models are.
    fn there(&self) -> (bool, bool) {
        let d = self.dir();
        let whole = !d.join(UNDONE).exists();
        (whole && d.join("pyproject.toml").is_file() && python(&d).is_some(), PARTS.iter().all(|p| part_there(&d.join("checkpoints").join(p))))
    }
    /// The same, looked at no more than every two seconds.
    fn there_now(&self) -> (bool, bool) {
        let mut s = hold(&self.seen);
        if let Some((t, a, b)) = *s && t.elapsed() < Duration::from_secs(2) { return (a, b); }
        let (a, b) = self.there();
        *s = Some((Instant::now(), a, b));
        (a, b)
    }
    /// Ends the engine and gives its memory back.
    pub fn close(&self) { drop(hold(&self.on).take()); }
    pub fn quit(&self) { self.stop.store(true, Ordering::Relaxed); self.close(); }
    fn running(&self) -> bool { hold(&self.on).as_mut().is_some_and(|o| o.tree.ended().is_none()) }

    /// Starts the engine if it does not run, and waits until its models are loaded. Returns its address.
    fn ready(&self, mode: &str, stop: &AtomicBool, say: &dyn Fn(String) -> R<()>) -> R<String> {
        if hold(&self.task).is_some() { return Err("ACE-Step is still being installed.".into()); }
        let dir = self.dir();
        if self.there() != (true, true) { return Err("ACE-Step is not whole on this computer. Install it first.".into()); }
        say("Starting ACE-Step".into())?;
        let pc = Pc::look();
        *hold(&self.pc) = Some(pc.clone());
        let log = self.log();
        let port = {
            let mut on = hold(&self.on);
            // Stop also closes the engine, under this same lock: nothing starts after it
            if stop.load(Ordering::Relaxed) { return Err(STOPPED.into()); }
            match on.as_mut().and_then(|o| o.tree.ended().is_none().then_some(o.port)) {
                Some(p) => p,
                None => {
                    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).map_err(told)?.port();
                    let mut c = Command::new(python(&dir).ok_or("ACE-Step's Python is missing. Press Repair.")?);
                    c.args(["-m", "acestep.api_server", "--host", "127.0.0.1", "--port", &port.to_string()]).current_dir(&dir);
                    c.env("ACESTEP_PROJECT_ROOT", &dir).env("ACESTEP_TMPDIR", dir.join(".cache").join("acestep").join("tmp")).env_remove("ACESTEP_CHECKPOINTS_DIR").env_remove("ACESTEP_API_KEY");
                    // the models are loaded at once, and the language model, which Musi-Co does not use, stays out of memory
                    c.envs([("ACESTEP_NO_INIT", "false"), ("ACESTEP_INIT_LLM", "false"), ("ACESTEP_SAVE_MEMORY", "1"), ("TOKENIZERS_PARALLELISM", "false")]).envs(pc.plan(mode));
                    let tree = Tree::start(&mut c, &log).map_err(|e| format!("ACE-Step did not start: {e} Press Repair."))?;
                    *on = Some(On { tree, port });
                    port
                }
            }
        };
        let url = format!("http://127.0.0.1:{port}");
        let mut moved = (Instant::now(), 0);
        loop {
            if let Ok(b) = read(near().get(format!("{url}/health")).call()) {
                let v: Value = serde_json::from_slice(&b).unwrap_or_default();
                if v["data"]["models_initialized"] != false && v["models_initialized"] != false { return Ok(url); }
            }
            self.alive("while it loaded its models")?;
            let n = log_size(&log);
            if n != moved.1 { moved = (Instant::now(), n); } else if moved.0.elapsed() > STALL { self.close(); return Err(format!("ACE-Step did not get ready. The last lines of its log:\n{}", log_end(&log, 5))); }
            say("Loading ACE-Step into memory. The first time takes a few minutes".into())?;
            std::thread::sleep(Duration::from_millis(700));
        }
    }
    fn alive(&self, when: &str) -> R<()> {
        let mut on = hold(&self.on);
        let Some(o) = on.as_mut() else { return Err("ACE-Step was closed.".into()) };
        let Some(how) = o.tree.ended() else { return Ok(()) };
        *on = None;
        let end = log_end(&self.log(), 6);
        let low = end.to_lowercase();
        let why = if low.contains("out of memory") || low.contains("memoryerror") || low.contains("paging file") { "Memory ran out: close other big programs, or choose “Low memory” under Engine." } else if low.contains("modulenotfound") || low.contains("no python at") || low.contains("importerror") { "Its files are not whole: press Repair under Engine." } else { "Often this is memory running out." };
        Err(format!("ACE-Step closed {when} ({how}). {why} The last lines of its log:\n{end}"))
    }
    /// Makes the music and returns the sound file. `say` answers with an error once the person has pressed Stop.
    pub fn make(&self, w: &Wish, mode: &str, stop: &AtomicBool, say: &dyn Fn(String) -> R<()>) -> R<Vec<u8>> {
        let url = self.ready(mode, stop, say)?;
        say("Sending it to ACE-Step".into())?;
        let r = post(&format!("{url}/release_task"), &w.json())?;
        let id = r["data"]["task_id"].as_str().ok_or_else(|| format!("ACE-Step refused this: {}", r["error"].as_str().unwrap_or("it gave no reason")))?.to_string();
        let log = self.log();
        let (mut moved, mut last, mut missed) = (Instant::now(), (Stage::Going(0.0, String::new()), 0), 0);
        let file = loop {
            self.alive("while it made the music")?;
            match post(&format!("{url}/query_result"), &json!({"task_id_list": [id]})) {
                Err(e) => { missed += 1; if missed > 10 { self.close(); return Err(format!("ACE-Step stopped answering, so it was closed. {e}")); } }
                Ok(v) => {
                    missed = 0;
                    let s = stage(&v);
                    match &s {
                        Stage::Done(f) => break f.clone(),
                        Stage::Failed(e) => return Err(format!("ACE-Step could not make it: {e}")),
                        Stage::Going(p, t) => say(format!("{}{}", if t.is_empty() { "Making the music" } else { t }, if *p > 0.0 { format!(": {:.0}%", p * 100.0) } else { String::new() }))?,
                    }
                    let now = (s, log_size(&log));
                    if now != last { (last, moved) = (now, Instant::now()); }
                }
            }
            if moved.elapsed() > STALL { self.close(); return Err(format!("Nothing moved for 7 minutes, so ACE-Step was closed. The last lines of its log:\n{}", log_end(&log, 5))); }
            for _ in 0..10 { say_or_stop(stop)?; std::thread::sleep(Duration::from_millis(100)); }
        };
        // an address on the engine itself, whether or not its name stands in front
        let path = file.find("/v1/audio").map(|i| &file[i..]).ok_or("ACE-Step finished but gave no sound.")?;
        say("Taking the sound".into())?;
        read(near().get(format!("{url}{path}")).call())
    }

    // ---- installing ----
    fn tell(&self, say: impl Into<String>, part: Option<f32>) -> R<()> {
        if let Some(t) = hold(&self.task).as_mut() { (t.say, t.part) = (say.into(), part); }
        say_or_stop(&self.stop)
    }
    /// Does what is missing: the program, its Python and PyTorch, its models. What is there already stays.
    fn install(self: &Arc<Engine>, repair: bool, ctx: Context) {
        { let mut t = hold(&self.task); if t.is_some() { return; } *t = Some(Task { say: "Starting".into(), part: None, since: Instant::now() }); }
        self.stop.store(false, Ordering::Relaxed);
        hold(&self.trouble).clear();
        self.close();
        let me = self.clone();
        std::thread::spawn(move || {
            let r = me.get(repair);
            if let Err(e) = r && e != STOPPED { *hold(&me.trouble) = e; }
            *hold(&me.seen) = None;
            *hold(&me.task) = None;
            ctx.request_repaint();
        });
    }
    fn get(&self, repair: bool) -> R<()> {
        let dir = self.dir();
        fs::create_dir_all(&dir).map_err(told)?;
        if !dir.join("pyproject.toml").is_file() {
            fs::write(dir.join(UNDONE), "").map_err(told)?;
            let zip = self.own.join("downloads").join("ace-step.zip");
            self.tell("Downloading ACE-Step", None)?;
            net::file(CODE, &zip, |n, _| { let _ = self.tell(format!("Downloading ACE-Step: {:.1} MB", n as f64 / 1e6), None); })?;
            self.tell("Unpacking ACE-Step", None)?;
            unpack(&zip, &dir)?;
            let _ = fs::remove_file(&zip);
        }
        if repair || python(&dir).is_none() || dir.join(UNDONE).exists() {
            fs::write(dir.join(UNDONE), "").map_err(told)?;
            let mut c = Command::new(self.uv()?);
            c.arg("sync").arg("--no-progress").current_dir(&dir).env("UV_LOCK_TIMEOUT", "1800").env_remove("UV_PROJECT_ENVIRONMENT");
            if repair { c.args(["--reinstall-package", "torch", "--reinstall-package", "torchaudio", "--reinstall-package", "torchvision"]); }
            let log = self.own.join("logs").join("ace-install.log");
            let mut t = Tree::start(&mut c, &log)?;
            loop {
                match t.child.try_wait().map_err(told)? { Some(s) if s.success() => break, Some(_) => return Err(format!("Python and PyTorch could not be installed:\n{}", log_end(&log, 4))), None => {} }
                self.tell(format!("Installing Python and PyTorch, about 5 GB. {}", log_end(&log, 1).chars().take(90).collect::<String>()), None)?;
                std::thread::sleep(Duration::from_millis(300));
            }
            fs::remove_file(dir.join(UNDONE)).map_err(told)?;
        }
        self.models(HUB)
    }
    fn uv(&self) -> R<PathBuf> {
        if !cfg!(windows) { return Ok("uv".into()); }
        let exe = self.own.join("tools").join("uv-0.14.0.exe");
        if exe.is_file() { return Ok(exe); }
        self.tell("Downloading the installer of Python", None)?;
        let zip = self.own.join("downloads").join("uv.zip");
        net::file(UV.0, &zip, |_, _| {})?;
        let bad = |e: &dyn std::fmt::Display| format!("The installer of Python could not be unpacked ({e}).");
        let r = (|| {
            if sha(&zip).map_err(told)? != UV.1 { return Err("The installer of Python did not arrive whole. Try again.".to_string()); }
            let mut z = zip::ZipArchive::new(fs::File::open(&zip).map_err(told)?).map_err(|e| bad(&e))?;
            let mut b = vec![];
            z.by_name("uv-0.14.0.data/scripts/uv.exe").map_err(|e| bad(&e))?.read_to_end(&mut b).map_err(told)?;
            fs::create_dir_all(self.own.join("tools")).map_err(told)?;
            musico_core::store::write_safely(&exe, &b)
        })();
        let _ = fs::remove_file(&zip);
        r.map(|()| exe)
    }
    fn models(&self, hub: &str) -> R<()> {
        let to = self.dir().join("checkpoints");
        // Musi-Co 0.7 could also keep a copy among its other models: it moves to where ACE-Step looks
        for p in PARTS { let (a, b) = (self.hub_copy.join(p), to.join(p)); if part_there(&a) && !part_there(&b) && fs::create_dir_all(&to).is_ok() { let _ = fs::remove_dir_all(&b); let _ = fs::rename(a, b); } }
        if self.there().1 { return Ok(()); }
        fs::create_dir_all(&to).map_err(told)?;
        self.tell("Asking for the list of model files", None)?;
        let l = files(&fetch(&format!("{hub}/api/models/{REPO}/tree/main?recursive=true"))?)?;
        let total: u64 = l.iter().map(|f| f.size).sum();
        let part = |f: &File| to.join(format!("{}.part", f.path));
        let here = |f: &File| if fs::metadata(to.join(&f.path)).is_ok_and(|m| m.len() == f.size) { f.size } else { log_size(&part(f)).min(f.size) };
        let mut have: u64 = l.iter().map(here).sum();
        if let Some(free) = room(&to) && free < total - have + GIB { return Err(format!("The models need {:.1} GB more, and the disk of {} has {:.1} GB free.", (total - have) as f64 / GB, to.display(), free as f64 / GB)); }
        let (t0, had) = (Instant::now(), have);
        for f in &l {
            if fs::metadata(to.join(&f.path)).is_ok_and(|m| m.len() == f.size) { continue; }
            let p = part(f);
            if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(told)?; }
            let url = format!("{hub}/{REPO}/resolve/main/{}", f.path.split('/').map(net::quote).collect::<Vec<_>>().join("/"));
            let base = have - log_size(&p).min(f.size);
            for again in [true, false] {
                self.pull(&url, &p, f.size, |n| {
                    let all = base + n;
                    let speed = all.saturating_sub(had) as f64 / t0.elapsed().as_secs_f64().max(1.0);
                    let left = if speed > 1e5 { format!(" · {:.0} MB/s · about {:.0} min left", speed / 1e6, ((total - all.min(total)) as f64 / speed / 60.0).ceil()) } else { String::new() };
                    self.tell(format!("Downloading the models: {:.1} of {:.1} GB{left}", all as f64 / GB, total as f64 / GB), Some(all as f32 / total.max(1) as f32))
                })?;
                if f.sha.is_empty() || sha(&p).map_err(told)? == f.sha { break; }
                let _ = fs::remove_file(&p);
                if !again { return Err(format!("{} arrived damaged twice. Try again later.", f.path)); }
            }
            fs::rename(&p, to.join(&f.path)).map_err(told)?;
            have = base + f.size;
        }
        if self.there().1 { Ok(()) } else { Err("The models arrived, but some parts are missing on the site. Try again later.".into()) }
    }
    /// One file, in pieces, from where it stopped. A quiet connection is given up after a minute and asked again.
    fn pull(&self, url: &str, p: &Path, size: u64, mut on: impl FnMut(u64) -> R<()>) -> R<()> {
        let mut f = fs::OpenOptions::new().create(true).write(true).truncate(false).open(p).map_err(told)?;
        let mut n = f.seek(SeekFrom::End(0)).map_err(told)?;
        if n > size { f.set_len(0).map_err(told)?; n = f.seek(SeekFrom::Start(0)).map_err(told)?; }
        let (mut tries, mut buf) = (0, vec![0u8; 1 << 17]);
        while n < size {
            on(n)?;
            let from = n;
            let e = match fetch_from(url, n, (n + (64 << 20)).min(size) - 1) {
                Ok(r) => {
                    // a site that does not know pieces sends all of it
                    if r.status().as_u16() == 200 && n > 0 { f.set_len(0).map_err(told)?; n = f.seek(SeekFrom::Start(0)).map_err(told)?; }
                    let mut b = r.into_body().into_reader();
                    loop {
                        match b.read(&mut buf) {
                            Ok(0) => break String::new(),
                            Ok(k) => { f.write_all(&buf[..k]).map_err(told)?; n += k as u64; if n > size { let _ = f.set_len(0); return Err("The file on the site is not the one it lists. Try again later.".into()); } on(n)?; }
                            Err(e) => break e.to_string(),
                        }
                    }
                }
                Err(e) => e,
            };
            if n > from { tries = 0; continue; }
            tries += 1;
            if tries > 6 { return Err(format!("The download does not go on. Check your internet and press the button again: what arrived is kept. ({e})")); }
            for _ in 0..tries * 30 { say_or_stop(&self.stop)?; std::thread::sleep(Duration::from_millis(100)); }
        }
        f.sync_all().map_err(told)
    }
}
fn say_or_stop(s: &AtomicBool) -> R<()> { if s.load(Ordering::Relaxed) { Err(STOPPED.into()) } else { Ok(()) } }

struct File { path: String, size: u64, sha: String }
/// The files of a model, from Hugging Face's list.
fn files(b: &[u8]) -> R<Vec<File>> {
    let v: Value = serde_json::from_slice(b).map_err(|_| "The list of model files could not be read.")?;
    let l: Vec<File> = v.as_array().into_iter().flatten().filter(|f| f["type"] == "file").filter_map(|f| Some(File { path: f["path"].as_str().filter(|p| inside(p))?.into(), size: f["lfs"]["size"].as_u64().or(f["size"].as_u64())?, sha: f["lfs"]["oid"].as_str().unwrap_or("").into() })).collect();
    if l.is_empty() { Err("The list of model files is empty.".into()) } else { Ok(l) }
}
fn agent_for(url: &str) -> &'static Agent { if url.starts_with("http://127.0.0.1:") { near() } else { net::agent() } }
fn fetch_from(url: &str, a: u64, b: u64) -> R<ureq::http::Response<ureq::Body>> {
    let r = agent_for(url).get(url).header("Range", format!("bytes={a}-{b}")).config().http_status_as_error(false).timeout_recv_body(Some(Duration::from_secs(60))).build().call().map_err(|e| e.to_string())?;
    if r.status().as_u16() < 400 { Ok(r) } else { Err(format!("the site answered {}", r.status().as_u16())) }
}
fn fetch(url: &str) -> R<Vec<u8>> { let mut r = agent_for(url).get(url).call().map_err(|e| format!("The model's site could not be reached ({e})."))?; r.body_mut().with_config().limit(16 << 20).read_to_vec().map_err(|e| e.to_string()) }
/// Unpacks GitHub's archive without its outer folder. pyproject.toml comes last: with it, the program counts as there.
fn unpack(zip: &Path, dir: &Path) -> R<()> {
    let bad = |e: &dyn std::fmt::Display| format!("ACE-Step could not be unpacked ({e}).");
    let mut z = zip::ZipArchive::new(fs::File::open(zip).map_err(told)?).map_err(|e| bad(&e))?;
    let mut last = None;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| bad(&e))?;
        let name = f.name().map_err(|e| bad(&e))?.to_string();
        let Some((_, rest)) = name.split_once('/') else { continue };
        if f.is_dir() || f.is_symlink() || !inside(rest) { continue; }
        let mut b = vec![];
        f.read_to_end(&mut b).map_err(|e| bad(&e))?;
        if rest == "pyproject.toml" { last = Some(b); continue; }
        let to = dir.join(rest);
        if let Some(d) = to.parent() { fs::create_dir_all(d).map_err(told)?; }
        fs::write(to, b).map_err(told)?;
    }
    musico_core::store::write_safely(&dir.join("pyproject.toml"), &last.ok_or_else(|| bad(&"a part is missing"))?)
}

const MODES: [(&str, &str); 3] = [("", "Automatic"), ("low", "Low memory (slower, safest)"), ("normal", "Normal (fastest)")];
impl App {
    pub fn ace_mode(&self) -> String { self.set.get("ace_memory").into() }
    /// The part of the Generate page about this computer's own model. True: music can be made.
    pub fn ace_ui(&mut self, ui: &mut Ui) -> bool {
        let t = th();
        let e = self.ace.clone();
        let small = |s: &str, c: Color32| RichText::new(s).size(12.0).color(c);
        let wide = ui.available_width() - 14.0;
        if let Some(k) = hold(&e.task).as_ref() {
            ui.label(RichText::new(if e.stop.load(Ordering::Relaxed) { "Stopping…" } else { "Installing ACE-Step" }).font(bold(13.0)));
            match k.part { Some(p) => { ui.add(ProgressBar::new(p).desired_width(wide).show_percentage()); } None => { ui.horizontal(|ui| { ui.spinner(); ui.label(format!("{}:{:02}", k.since.elapsed().as_secs() / 60, k.since.elapsed().as_secs() % 60)); }); } }
            ui.label(small(&k.say, t.muted));
            ui.label(small("You can go on working. If it stops, it goes on later from where it was.", t.dim));
            if ui.button("Stop").clicked() { e.stop.store(true, Ordering::Relaxed); }
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            return false;
        }
        let trouble = hold(&e.trouble).clone();
        if !trouble.is_empty() { ui.label(RichText::new(trouble).color(t.amber)); }
        let (program, models) = e.there_now();
        if !program || !models {
            ui.label(RichText::new(match (program, models) { (false, true) => "The model is here, but the program that runs it is not", (true, false) => "ACE-Step is here, but its models are not whole", _ => "ACE-Step is not on this computer yet" }).font(bold(13.0)));
            ui.label(small(match (program, models) { (false, true) => "Python and PyTorch are downloaded once, about 5 GB. The model itself is not downloaded again.", (true, false) => "The missing part of about 10 GB is downloaded once.", _ => "It is downloaded once, about 15 GB with its models. It needs an NVIDIA graphics card to be quick." }, t.muted));
            ui.horizontal(|ui| {
                if ui.button(if program { "Download the models" } else { "Install ACE-Step" }).clicked() { e.install(false, self.ctx.clone()); }
                if ui.button("It is in another folder…").on_hover_text("Choose the folder ACE-Step-1.5, the one with pyproject.toml in it").clicked() && let Some(d) = rfd::FileDialog::new().pick_folder() {
                    if d.join("pyproject.toml").is_file() && d.join("acestep").is_dir() { self.set.set("ace_dir", d.to_string_lossy().into_owned()); *hold(&e.dir) = d; *hold(&e.seen) = None; } else { self.fail("ACE-Step is not in that folder. Choose the one with pyproject.toml in it."); }
                }
            });
            ui.label(small(&format!("Folder: {}", e.dir().display()), t.dim));
            return false;
        }
        // looked at once, beside the window: asking the graphics card takes a moment
        static LOOKED: AtomicBool = AtomicBool::new(false);
        if !LOOKED.swap(true, Ordering::Relaxed) { let (e, c) = (e.clone(), self.ctx.clone()); std::thread::spawn(move || { *hold(&e.pc) = Some(Pc::look()); c.request_repaint(); }); }
        let pc = hold(&e.pc).clone();
        let on = e.running();
        ui.label(small(&format!("ACE-Step 1.5 is installed{}{}", pc.as_ref().and_then(|p| p.gpu.as_ref()).map_or(String::new(), |g| format!(" · {} ({:.0} GB)", g.0, g.1 as f64 / GIB as f64)), if on { " · in memory" } else { "" }), t.pulse));
        if let Some(w) = pc.filter(|_| !on).and_then(|p| p.warning()) { ui.label(small(&w, t.amber)); }
        ui.collapsing("Engine", |ui| {
            let now = self.ace_mode();
            ui.horizontal(|ui| { ui.label("Memory"); ComboBox::from_id_salt("ace mem").selected_text(MODES.iter().find(|m| m.0 == now).unwrap_or(&MODES[0]).1).width(220.0).show_ui(ui, |ui| for m in MODES { if ui.selectable_label(m.0 == now, m.1).clicked() { self.set.set("ace_memory", m.0); } }); });
            if on { ui.label(small("A change here counts from the next time ACE-Step starts.", t.dim)); }
            let free = !self.making();
            ui.horizontal(|ui| {
                if ui.add_enabled(on && free, Button::new("Close it")).on_hover_text("Gives the memory back. It starts again by itself when you make music.").clicked() { e.close(); }
                if ui.add_enabled(free, Button::new("Repair")).on_hover_text("Installs PyTorch again, about 3 GB. The models stay.").clicked() { e.install(true, self.ctx.clone()); }
                if ui.button("Open its folder").clicked() { self.show_folder(&e.dir()); }
            });
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn engine(name: &str) -> (PathBuf, Arc<Engine>) {
        let own = std::env::temp_dir().join(format!("musico-ace-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&own);
        let dirs = Dirs { old: own.join("old"), own: own.clone() };
        fs::create_dir_all(dirs.old.join("engines").join(NAME).join("checkpoints")).unwrap();
        (own, Arc::new(Engine::find(&dirs, "")))
    }
    #[test]
    fn the_older_versions_copy_is_used_where_it_is() {
        let (own, e) = engine("old");
        let d = own.join("old/engines").join(NAME);
        assert_eq!((e.dir(), e.there()), (d.clone(), (false, false)));
        // the second place where 0.7 could keep the models: they move, and nothing is downloaded
        for p in PARTS { let q = own.join("old/models/ACE-Step__Ace-Step1.5").join(p); fs::create_dir_all(&q).unwrap(); fs::write(q.join(WEIGHTS[0]), "w").unwrap(); }
        e.models("http://127.0.0.1:9").unwrap();
        assert_eq!(e.there(), (false, true));
        fs::write(d.join("pyproject.toml"), "").unwrap();
        fs::create_dir_all(d.join(".venv/bin")).unwrap();
        fs::write(d.join(".venv/bin/python"), "").unwrap();
        assert_eq!(e.there(), (true, true));
        fs::write(d.join(UNDONE), "").unwrap();
        assert_eq!(e.there(), (false, true));
        fs::remove_dir_all(own).unwrap();
    }
    #[test]
    fn answers_and_plans() {
        let v = |s: i64, r: &str| json!({"data": [{"status": s, "result": r}]});
        assert_eq!(stage(&v(0, r#"[{"progress": 0.4, "stage": "Decoding"}]"#)), Stage::Going(0.4, "Decoding".into()));
        assert_eq!(stage(&v(1, r#"[{"file": "/v1/audio?path=a.wav"}]"#)), Stage::Done("/v1/audio?path=a.wav".into()));
        assert_eq!(stage(&v(2, "")), Stage::Failed("it gave no reason".into()));
        assert_eq!(stage(&json!({"data": []})), Stage::Going(0.0, String::new()));
        let pc = |v: u64, f: u64| Pc { free: f * GIB, ram: 32 * GIB, gpu: Some(("RTX".into(), v * GIB)) };
        assert!(pc(12, 16).plan("").is_empty() && pc(8, 4).plan("normal").is_empty() && pc(12, 16).warning().is_none());
        assert_eq!(pc(8, 16).plan("").last(), Some(&("ACESTEP_VAE_DECODE_CHUNK_SIZE", "128")));
        assert_eq!(pc(12, 4).plan(""), [("ACESTEP_VAE_DECODE_CHUNK_SIZE", "64")]);
        assert_eq!(pc(24, 32).plan("low").len(), 3);
        assert!(inside("a/b.bin") && !inside("../b") && !inside("/b") && !inside("a//b") && !inside("c:x"));
        let w = Wish { about: "Oud", lyrics: " ", secs: 900.0, bpm: 92.4, key: "", lang: "ar" }.json();
        assert_eq!((w["lyrics"].as_str(), w["audio_duration"].as_f64(), w["bpm"].as_i64(), w.get("key_scale")), (Some("[Instrumental]"), Some(600.0), Some(92), None));
    }
    /// A site that breaks off in the middle of a file: it goes on from there, and a file that is there is not asked for.
    #[test]
    fn a_broken_download_goes_on() {
        use std::io::{BufRead, BufReader};
        let (own, e) = engine("net");
        let data: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let hash = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let list = Value::Array(PARTS.iter().map(|p| json!({"type": "file", "path": format!("{p}/{}", WEIGHTS[0]), "size": 1, "lfs": {"oid": hash, "size": data.len()}})).collect()).to_string();
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(vec![]));
        let (s2, d2) = (seen.clone(), data.clone());
        std::thread::spawn(move || for s in l.incoming().flatten() {
            let (mut path, mut range) = (String::new(), None);
            for h in BufReader::new(&s).lines().map_while(Result::ok).take_while(|h| !h.is_empty()) {
                if let Some(p) = h.strip_prefix("GET ") { path = p.split(' ').next().unwrap().into(); }
                if let Some(r) = h.to_lowercase().strip_prefix("range: bytes=") { let (a, b) = r.split_once('-').unwrap(); range = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())); }
            }
            let mut o = &s;
            match range {
                None => { let _ = write!(o, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{list}", list.len()); }
                Some((a, b)) => {
                    hold(&s2).push((path, a));
                    let _ = write!(o, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b + 1 - a);
                    let _ = o.write_all(&d2[a..(a + 170_000).min(b + 1)]);
                }
            }
        });
        let at = |p: &str| e.dir().join("checkpoints").join(p).join(WEIGHTS[0]);
        fs::create_dir_all(at(PARTS[0]).parent().unwrap()).unwrap();
        fs::write(at(PARTS[0]), &data).unwrap();
        e.models(&format!("http://127.0.0.1:{port}")).unwrap();
        for p in PARTS { assert!(fs::read(at(p)).unwrap() == data); }
        let s = hold(&seen);
        assert!(s.len() == 6 && s.iter().all(|x| !x.0.contains(PARTS[0])) && s[0].1 == 0 && s[1].1 > 0, "{s:?}");
        drop(s);
        fs::remove_dir_all(own).unwrap();
    }
    /// With a real Python and a stand-in for ACE-Step: it starts, makes a sound, and leaves nothing running.
    #[test]
    fn it_starts_makes_music_and_ends() {
        let Some(py) = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success())) else { eprintln!("no Python here: not tried"); return };
        let (own, e) = engine("run");
        let d = e.dir();
        assert!(Command::new(py).args(["-m", "venv", "--without-pip"]).arg(d.join(".venv")).status().unwrap().success());
        for p in PARTS { fs::create_dir_all(d.join("checkpoints").join(p)).unwrap(); fs::write(d.join("checkpoints").join(p).join(WEIGHTS[0]), "w").unwrap(); }
        fs::write(d.join("pyproject.toml"), "").unwrap();
        fs::create_dir_all(d.join("acestep")).unwrap();
        fs::write(d.join("acestep/api_server.py"), include_str!("../tests/ace_stand_in.py")).unwrap();
        assert_eq!(e.there(), (true, true));
        let (stop, said) = (AtomicBool::new(false), Mutex::new(vec![]));
        let say = |s: String| { hold(&said).push(s); say_or_stop(&stop) };
        let wish = |about| Wish { about, lyrics: "", secs: 12.0, bpm: 90.0, key: "A minor", lang: "en" };
        let b = e.make(&wish("Oud"), "low", &stop, &say).unwrap();
        assert!(b.starts_with(b"RIFF") && hold(&said).iter().any(|s| s == "Decoding: 50%"), "{:?}", hold(&said));
        assert!(e.running());
        assert!(e.make(&wish("bad"), "low", &stop, &say).unwrap_err().contains("no such style"));
        let x = e.make(&wish("crash"), "low", &stop, &say).unwrap_err();
        assert!(x.contains("Memory ran out") && !e.running(), "{x}");
        // Stop, while it works: the process and its address are gone
        std::thread::scope(|s| {
            let h = s.spawn(|| e.make(&wish("long"), "", &stop, &say));
            let end = Instant::now() + Duration::from_secs(20);
            while !hold(&said).iter().any(|s| s == "Thinking: 10%") { assert!(Instant::now() < end); std::thread::sleep(Duration::from_millis(50)); }
            let port = hold(&e.on).as_ref().unwrap().port;
            stop.store(true, Ordering::Relaxed);
            e.close();
            assert!(h.join().unwrap().is_err() && !e.running());
            assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
        });
        assert_eq!(e.make(&wish("Oud"), "", &stop, &say), Err(STOPPED.into()));
        fs::remove_dir_all(own).unwrap();
    }
    /// Needs the internet: run with `--ignored`. What an installation would download is still there and still fits.
    #[test]
    #[ignore]
    fn ace_step_can_be_fetched() {
        let (own, e) = engine("web");
        let uv = e.uv().unwrap();
        if cfg!(windows) { assert!(Command::new(uv).arg("--version").output().unwrap().status.success()); }
        let l = files(&fetch(&format!("{HUB}/api/models/{REPO}/tree/main?recursive=true")).unwrap()).unwrap();
        for p in PARTS { assert!(l.iter().any(|f| WEIGHTS.iter().any(|w| f.path == format!("{p}/{w}"))), "{p}"); }
        let f = l.iter().filter(|f| !f.sha.is_empty()).min_by_key(|f| f.size).unwrap();
        println!("{} files, {:.1} GB; smallest: {} ({})", l.len(), l.iter().map(|f| f.size).sum::<u64>() as f64 / GB, f.path, f.size);
        if f.size < 400 << 20 { let to = own.join("x"); e.pull(&format!("{HUB}/{REPO}/resolve/main/{}", f.path), &to, f.size, |_| Ok(())).unwrap(); assert_eq!(sha(&to).unwrap(), f.sha); }
        let (zip, d) = (own.join("code.zip"), own.join("code"));
        net::file(CODE, &zip, |_, _| {}).unwrap();
        unpack(&zip, &d).unwrap();
        let all = |p: &Path| { let mut s = String::new(); let mut l = vec![p.to_path_buf()]; while let Some(d) = l.pop() { for f in fs::read_dir(d).unwrap().flatten() { if f.path().is_dir() { l.push(f.path()); } else if f.path().extension().is_some_and(|x| x == "py") { s += &fs::read_to_string(f.path()).unwrap_or_default(); } } } s };
        let s = all(&d.join("acestep"));
        for w in ["/release_task", "/query_result", "/v1/audio", "/health", "ACESTEP_NO_INIT", "ACESTEP_INIT_LLM", "ACESTEP_OFFLOAD_TO_CPU", "ACESTEP_VAE_DECODE_CHUNK_SIZE", "--port", "--host"] { assert!(s.contains(w), "{w}"); }
        assert!(d.join("pyproject.toml").is_file() && d.join("acestep/api_server.py").is_file());
        fs::remove_dir_all(own).unwrap();
    }
}
