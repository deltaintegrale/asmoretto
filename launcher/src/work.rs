// SPDX-License-Identifier: GPL-3.0-only
//! Worker thread: unpacks the zip, runs the script, reads its output and cleans up.
use crate::{unpack, NEWS};
use std::io::{BufRead, BufReader};
use std::os::windows::{io::AsRawHandle, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum News { Far(usize), Step(String), Line(String), End(Result<PathBuf, String>) }
/// The running job. Closing the script's stdin makes it stop and clean up.
pub struct Job { stop: Arc<AtomicBool>, input: Arc<Mutex<Option<ChildStdin>>> }
impl Job { pub fn cancel(&self) { self.stop.store(true, Ordering::SeqCst); if let Ok(mut i) = self.input.lock() { i.take(); } } }

pub fn start(win: HWND, folder: String) -> Job {
    let job = Job { stop: Default::default(), input: Default::default() };
    let (stop, input, win) = (job.stop.clone(), job.input.clone(), win.0 as isize);
    std::thread::spawn(move || {
        let tell = move |n: News| { let p = Box::into_raw(Box::new(n)); unsafe { if PostMessageW(HWND(win as _), NEWS, WPARAM(0), LPARAM(p as isize)).is_err() { drop(Box::from_raw(p)) } } };
        let tmp = std::env::temp_dir().join(format!("Asmoretto-{}", std::process::id()));
        let r = run(&tmp, &folder, &stop, &input, &tell);
        // retry: files can still be locked for a moment, for example by a virus scanner
        for _ in 0..20 { if !tmp.exists() || std::fs::remove_dir_all(&tmp).is_ok() { break } std::thread::sleep(Duration::from_millis(250)) }
        tell(News::End(r));
    });
    job
}

/// Puts the script in a job object, so that it is killed when this program ends.
fn tie(c: &Child) {
    unsafe {
        let Ok(j) = CreateJobObjectW(None, None) else { return };
        let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default(); i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(j, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32);
        let _ = AssignProcessToJobObject(j, HANDLE(c.as_raw_handle()));
        // the handle is deliberately not closed: Windows closes it when this program ends
    }
}

fn run(tmp: &Path, folder: &str, stop: &AtomicBool, input: &Mutex<Option<ChildStdin>>, tell: &impl Fn(News)) -> Result<PathBuf, String> {
    let go = || !stop.load(Ordering::SeqCst);
    let home = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).ok_or("The folder of this program was not found.")?;
    let out = home.join("Asmoretto.apk");
    // check for write access before starting
    let probe = home.join(format!("asmoretto-{}.tmp", std::process::id()));
    if std::fs::write(&probe, b"x").is_err() { return Err(format!("Nothing can be saved in {}. Move Asmoretto.exe to a folder of your own, for example in Documents, and start it there.", home.display())) }
    let _ = std::fs::remove_file(&probe);
    let _ = std::fs::remove_dir_all(tmp);
    unpack::all(tmp, |f| { tell(News::Far((f * 8.0) as usize)); go() })?;
    let top = std::fs::read_dir(tmp).ok().and_then(|mut d| d.next()).and_then(|e| e.ok()).ok_or("Unpacking failed.")?.path();
    let mut c = Command::new(top.join("runtime\\python\\python.exe")).args(["-X", "utf8", "-I"]).arg(top.join("port_to_apk.py")).arg("--window").arg("--home").arg(&home).arg("-o").arg(&out).arg(folder)
        .current_dir(&top).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0).spawn().map_err(|e| format!("The script could not be started: {e}"))?;
    tie(&c);
    if let Ok(mut i) = input.lock() { *i = c.stdin.take(); if !go() { i.take(); } }
    // stderr is shown only if the script fails
    let err = c.stderr.take().map(|e| std::thread::spawn(move || BufReader::new(e).split(b'\n').map_while(Result::ok).map(|l| String::from_utf8_lossy(&l).trim_end().to_string()).collect::<Vec<_>>()));
    let mut why = String::new();
    if let Some(o) = c.stdout.take() {
        for l in BufReader::new(o).split(b'\n').map_while(Result::ok) {
            let l = String::from_utf8_lossy(&l).trim_end().to_string();
            // everything after "STOPPED: " belongs to the message, which can have several lines
            if !why.is_empty() { if !l.trim().is_empty() { why.push('\n'); why += l.trim() } }
            else if let Some(p) = l.strip_prefix("@ ") { if let Ok(p) = p.trim().parse::<usize>() { tell(News::Far(8 + p * 92 / 100)) } }
            else if let Some(e) = l.strip_prefix("STOPPED: ") { why = e.to_string() }
            else if l.len() > 5 && l.as_bytes()[1] == b'/' && l.as_bytes()[0].is_ascii_digit() { tell(News::Step(l[3..].trim().to_string())) }
            else if !l.trim().is_empty() { tell(News::Line(l.trim().to_string())) }
        }
    }
    let t = Instant::now();
    let code = loop { match c.try_wait() { Ok(Some(s)) => break s.code().unwrap_or(1), Ok(None) if t.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(50)), _ => { let _ = c.kill(); let _ = c.wait(); break 1 } } };
    if let Ok(mut i) = input.lock() { i.take(); }
    let err = err.and_then(|e| e.join().ok()).unwrap_or_default();
    if !go() { return Err(String::new()) }
    if code == 0 { return Ok(out) }
    if why.is_empty() { for l in &err { tell(News::Line(l.clone())) } why = format!("Something went wrong: {}", err.last().cloned().unwrap_or_else(|| format!("the script ended with {code}"))) }
    let mut a = why.chars(); Err(a.next().map(|x| x.to_uppercase().collect::<String>() + a.as_str()).unwrap_or_default())
}
