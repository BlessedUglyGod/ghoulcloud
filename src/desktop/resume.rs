//! A restart nobody has to notice: the new version starts where this one stopped, in the same place
//! on the screen and without coming to the front. What it needs goes through a pipe, not to disk.
use super::{places, Deck, Resume, VERSION};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::{mpsc, Mutex},
    thread,
    time::Duration,
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::*,
};

fn handle(w: isize) -> HWND {
    HWND(w as *mut _)
}
pub(super) fn in_front(w: isize) -> bool {
    unsafe { GetForegroundWindow() == handle(w) }
}
/// Where the window is, whether it is minimized, and which window lies over it.
fn look(w: isize, r: &mut Resume) {
    unsafe {
        let mut p = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(handle(w), &mut p).is_ok() {
            let n = p.rcNormalPosition;
            r.show = p.showCmd;
            r.rect = [n.left, n.top, n.right, n.bottom];
        }
        // Always-on-top windows are skipped: below one of them ours would become one as well.
        let mut above = GetWindow(handle(w), GW_HWNDPREV);
        r.above = 0;
        while let Ok(a) = above {
            let top = GetWindowLongW(a, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            if IsWindowVisible(a).as_bool() && !top {
                r.above = a.0 as i64;
                break;
            }
            above = GetWindow(a, GW_HWNDPREV);
        }
    }
}
pub(super) const MINIMIZED: u32 = SW_SHOWMINIMIZED.0 as u32;
pub(super) const MAXIMIZED: u32 = SW_SHOWMAXIMIZED.0 as u32;
/// Puts the new window, still invisible, where the old one was.
pub(super) fn settle(w: isize, r: &Resume) {
    let [left, top, right, bottom] = r.rect;
    if right <= left || bottom <= top {
        return;
    }
    unsafe {
        let p = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: SW_HIDE.0 as u32,
            rcNormalPosition: RECT {
                left,
                top,
                right,
                bottom,
            },
            ..Default::default()
        };
        let _ = SetWindowPlacement(handle(w), &p);
        if r.front {
            return;
        }
        let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let small = r.show == MINIMIZED;
        let above = if small {
            HWND_BOTTOM
        } else {
            HWND(r.above as *mut _)
        };
        if (small || r.above != 0) && SetWindowPos(handle(w), above, 0, 0, 0, 0, keep).is_err() {
            let _ = SetWindowPos(handle(w), HWND_BOTTOM, 0, 0, 0, 0, keep);
        }
        if small {
            // The window library shows a new window after its first picture, whatever was asked.
            // Until then it waits below all others, and right after that it is folded away again.
            thread::spawn(move || {
                for _ in 0..4000 {
                    if IsWindowVisible(handle(w)).as_bool() {
                        let _ = ShowWindow(handle(w), SW_SHOWMINNOACTIVE);
                        return;
                    }
                    thread::sleep(Duration::from_millis(3));
                }
            });
        }
    }
}
/// Starts the new version and ends this one. Comes back only when that did not work.
pub(super) fn restart(w: isize, trace: &Mutex<Resume>, deck: Deck, front: bool) -> Option<()> {
    let mut r = trace.lock().ok()?.clone();
    look(w, &mut r);
    r.front = front;
    r.from = VERSION.into();
    r.at_ms = deck.position().as_millis() as u64;
    r.playing = deck.playing || deck.loading;
    r.track = deck.track;
    let [exe, ..] = places()?;
    let mut child = Command::new(exe)
        .arg("--resume")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let (mut to, from) = (child.stdin.take()?, child.stdout.take()?);
    let json = serde_json::to_vec(&r).ok()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let sent = to.write_all(&json).is_ok();
        drop(to);
        let mut line = String::new();
        let heard = BufReader::new(from).read_line(&mut line).is_ok() && line.trim() == "ready";
        let _ = tx.send(sent && heard);
    });
    if rx.recv_timeout(Duration::from_secs(15)) == Ok(true) {
        // It has everything and waits for this copy to be gone.
        std::process::exit(0);
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}
/// The other side: what the version before left.
pub(super) fn receive() -> Option<Resume> {
    let mut json = Vec::new();
    std::io::stdin()
        .take(64 << 20)
        .read_to_end(&mut json)
        .ok()?;
    let r = serde_json::from_slice(&json).ok()?;
    let mut out = std::io::stdout();
    writeln!(out, "ready").ok()?;
    out.flush().ok()?;
    Some(r)
}
