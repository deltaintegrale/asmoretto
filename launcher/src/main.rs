// SPDX-License-Identifier: GPL-3.0-only
//! Asmoretto.exe: a graphical front end for port_to_apk.py.
//! The release zip is appended to this program. It is unpacked to a temporary folder, runs port_to_apk.py with the
//! Python inside it, and is deleted afterwards. The APK and signing.key are written next to Asmoretto.exe.
#![windows_subsystem = "windows"]
mod unpack;
mod work;

use std::cell::RefCell;
use std::path::PathBuf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use work::News;

/// Window message: news from the worker thread.
pub const NEWS: u32 = WM_APP + 1;
const FOLDER: i32 = 101; const BROWSE: i32 = 102; const START: i32 = 1; const SHOW: i32 = 104;

#[derive(Default)]
struct Ui { win: HWND, title: HWND, intro: HWND, ask: HWND, folder: HWND, browse: HWND, start: HWND, show: HWND, bar: HWND, status: HWND, log: HWND, note: HWND, fonts: Vec<HFONT>, job: Option<work::Job>, done: Option<PathBuf>, closing: bool }
thread_local! { static UI: RefCell<Ui> = RefCell::new(Ui::default()); }
/// Short access to the window state. Do not call Windows functions inside `f`: they can re-enter the window procedure.
fn ui<T>(f: impl FnOnce(&mut Ui) -> T) -> T { UI.with(|u| f(&mut u.borrow_mut())) }

fn say(h: HWND, s: &str) { unsafe { let _ = SetWindowTextW(h, &HSTRING::from(s)); } }
fn read(h: HWND) -> String { unsafe { let mut b = vec![0u16; GetWindowTextLengthW(h) as usize + 1]; let n = GetWindowTextW(h, &mut b) as usize; String::from_utf16_lossy(&b[..n]) } }
fn log(s: &str) { let h = ui(|u| u.log); unsafe { let n = GetWindowTextLengthW(h) as usize; SendMessageW(h, EM_SETSEL, WPARAM(n), LPARAM(n as isize)); let t = HSTRING::from(format!("{}\r\n", s.replace('\n', "\r\n"))); SendMessageW(h, EM_REPLACESEL, WPARAM(0), LPARAM(t.as_ptr() as isize)); } }
fn tell(text: &str, icon: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT { let w = ui(|u| u.win); unsafe { MessageBoxW(w, &HSTRING::from(text), w!("Asmoretto"), icon) } }

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES });
        let me: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let icon = LoadIconW(me, PCWSTR(1 as _)).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: me, hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as _), lpszClassName: w!("AsmorettoWindow"), ..Default::default() };
        RegisterClassW(&class);
        let Ok(win) = CreateWindowExW(WS_EX_ACCEPTFILES, class.lpszClassName, w!("Asmoretto"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, me, None) else { return };
        let make = |class: PCWSTR, text: PCWSTR, style: u32, ex: WINDOW_EX_STYLE, id: i32| CreateWindowExW(ex, class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), 0, 0, 0, 0, win, HMENU(id as isize as _), me, None).unwrap_or_default();
        let none = WINDOW_EX_STYLE(0); let tab = WS_TABSTOP.0;
        let made = Ui {
            win,
            title: make(w!("STATIC"), w!("Asmoretto"), 0, none, 0),
            intro: make(w!("STATIC"), w!("Makes an Android app from the folder of the game you own. The folder is never changed."), 0, none, 0),
            ask: make(w!("STATIC"), w!("&Folder the game is installed in:"), 0, none, 0),
            folder: make(w!("EDIT"), w!(""), tab | ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE, FOLDER),
            browse: make(w!("BUTTON"), w!("&Browse..."), tab, none, BROWSE),
            start: make(w!("BUTTON"), w!("&Make the app"), tab | BS_DEFPUSHBUTTON as u32, none, START),
            show: make(w!("BUTTON"), w!("&Show the app"), tab, none, SHOW),
            bar: make(w!("msctls_progress32"), w!(""), 0, none, 0),
            status: make(w!("STATIC"), w!("Choose the folder, then press \"Make the app\"."), 0x4000 /* long paths end in dots */, none, 0),
            log: make(w!("EDIT"), w!(""), tab | WS_VSCROLL.0 | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32, WS_EX_CLIENTEDGE, 0),
            note: make(w!("STATIC"), w!("You must own the game. Do not share the finished app: it holds the game's files.\nThe app and signing.key are saved next to this program. Keep signing.key: with it, a later app updates the installed one."), 0, none, 0),
            ..Default::default()
        };
        ui(|u| *u = made);
        let _ = EnableWindow(ui(|u| u.show), false);
        SendMessageW(ui(|u| u.bar), PBM_SETRANGE32, WPARAM(0), LPARAM(100));
        arrange(None);
        // folder dropped onto the .exe
        if let Some(a) = std::env::args_os().nth(1) { say(ui(|u| u.folder), &a.to_string_lossy()) }
        let _ = ShowWindow(win, SW_SHOW); let _ = SetFocus(ui(|u| u.folder));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { if !IsDialogMessageW(win, &m).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } }
    }
}

/// Lays out the controls for the current DPI.
fn arrange(place: Option<RECT>) {
    unsafe {
        let win = ui(|u| u.win); let dpi = GetDpiForWindow(win) as i32; let k = |v: i32| v * dpi / 96;
        let font = |px: i32, bold: i32| CreateFontW(-k(px), 0, 0, 0, bold, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, CLEARTYPE_QUALITY.0 as u32, 0, w!("Segoe UI"));
        let (body, head) = (font(14, 400), font(26, 600));
        let old = ui(|u| std::mem::replace(&mut u.fonts, vec![body, head]));
        let at = ui(|u| [(u.title, 20, 14, 560, 36), (u.intro, 20, 54, 560, 22), (u.ask, 20, 88, 560, 20), (u.folder, 20, 110, 456, 26), (u.browse, 484, 109, 96, 28), (u.start, 20, 150, 150, 34), (u.show, 178, 150, 150, 34),
            (u.bar, 20, 198, 560, 18), (u.status, 20, 222, 560, 22), (u.log, 20, 250, 560, 150), (u.note, 20, 412, 560, 62)]);
        for (i, (h, x, y, w, t)) in at.into_iter().enumerate() {
            let _ = MoveWindow(h, k(x), k(y), k(w), k(t), true);
            SendMessageW(h, WM_SETFONT, WPARAM(if i == 0 { head.0 } else { body.0 } as usize), LPARAM(1));
        }
        for f in old { let _ = DeleteObject(f); }
        let mut r = RECT { right: k(600), bottom: k(486), ..Default::default() };
        let _ = AdjustWindowRect(&mut r, WINDOW_STYLE(GetWindowLongW(win, GWL_STYLE) as u32), false);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let _ = match place { Some(p) => SetWindowPos(win, None, p.left, p.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE), None => SetWindowPos(win, None, 0, 0, w, h, SWP_NOZORDER | SWP_NOMOVE) };
    }
}

/// Opens the system's folder picker.
fn pick() -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM); let _ = d.SetTitle(w!("Choose the folder the game is installed in"));
        d.Show(ui(|u| u.win)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s
    }
}

fn busy(on: bool) {
    let (a, b, c, s) = ui(|u| (u.folder, u.browse, u.start, u.show)); let done = ui(|u| u.done.is_some());
    unsafe { for h in [a, b] { let _ = EnableWindow(h, !on); } let _ = EnableWindow(s, !on && done); }
    say(c, if on { "&Cancel" } else { "&Make the app" });
}

fn start() {
    if ui(|u| u.job.is_some()) {
        if tell("Stop making the app?", MB_YESNO | MB_ICONQUESTION) == IDYES { if let Some(j) = ui(|u| u.job.take()) { j.cancel(); ui(|u| u.job = Some(j)); say(ui(|u| u.status), "Stopping...") } }
        return;
    }
    let folder = read(ui(|u| u.folder)).trim().trim_matches('"').to_string();
    if folder.is_empty() { tell("First choose the folder the game is installed in.", MB_ICONINFORMATION); return }
    say(ui(|u| u.log), ""); say(ui(|u| u.status), "Getting ready...");
    unsafe { SendMessageW(ui(|u| u.bar), PBM_SETSTATE, WPARAM(PBST_NORMAL as usize), LPARAM(0)); SendMessageW(ui(|u| u.bar), PBM_SETPOS, WPARAM(0), LPARAM(0)); }
    let win = ui(|u| { u.done = None; u.win });
    let job = work::start(win, folder); ui(|u| u.job = Some(job)); busy(true);
}

fn news(n: News) {
    match n {
        News::Far(p) => unsafe { SendMessageW(ui(|u| u.bar), PBM_SETPOS, WPARAM(p), LPARAM(0)); },
        News::Step(s) => { say(ui(|u| u.status), &s); log(&s) }
        News::Line(s) => log(&s),
        News::End(r) => {
            ui(|u| u.job = None);
            if ui(|u| u.closing) { unsafe { let _ = DestroyWindow(ui(|u| u.win)); } return }
            match r {
                Ok(p) => { say(ui(|u| u.status), "Done. Copy Asmoretto.apk to your phone and open it there."); ui(|u| u.done = Some(p)); unsafe { SendMessageW(ui(|u| u.bar), PBM_SETPOS, WPARAM(100), LPARAM(0)); } busy(false) }
                Err(e) => { say(ui(|u| u.status), "Stopped."); unsafe { SendMessageW(ui(|u| u.bar), PBM_SETSTATE, WPARAM(PBST_ERROR as usize), LPARAM(0)); } busy(false); if !e.is_empty() { log(&e); tell(&e, MB_ICONWARNING); } }
            }
        }
    }
}

extern "system" fn answer(win: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COMMAND => match (a.0 & 0xFFFF) as i32 {
                START => start(),
                BROWSE => if let Some(p) = pick() { say(ui(|u| u.folder), &p) },
                SHOW => if let Some(p) = ui(|u| u.done.clone()) { use std::os::windows::process::CommandExt; let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn(); },
                _ => {}
            },
            WM_DROPFILES => { let d = HDROP(a.0 as _); let mut p = [0u16; 1024]; let n = DragQueryFileW(d, 0, Some(&mut p)) as usize; DragFinish(d); if ui(|u| u.job.is_none()) { say(ui(|u| u.folder), &String::from_utf16_lossy(&p[..n])) } }
            NEWS => news(*Box::from_raw(b.0 as *mut News)),
            WM_CTLCOLORSTATIC => { let dc = HDC(a.0 as _); if HWND(b.0 as _) == ui(|u| u.log) { return DefWindowProcW(win, m, a, b) } SetBkMode(dc, TRANSPARENT); return LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize) }
            WM_DPICHANGED => arrange(Some(*(b.0 as *const RECT))),
            WM_CLOSE => {
                if ui(|u| u.job.is_some()) {
                    if ui(|u| u.closing) || tell("The app is not finished yet. Stop and close?", MB_YESNO | MB_ICONQUESTION) != IDYES { return LRESULT(0) }
                    // the job may have finished while the question was open; if not, the window closes after the clean-up
                    let j = ui(|u| u.job.take()); if let Some(j) = j { j.cancel(); say(ui(|u| u.status), "Stopping..."); ui(|u| { u.job = Some(j); u.closing = true }); return LRESULT(0) }
                }
                let _ = DestroyWindow(win);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(win, m, a, b),
        }
    }
    LRESULT(0)
}
