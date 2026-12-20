//! Read-only checks for the default GNOME XWayland / IBus path.
//! Never asked at startup. No desktop properties, user keystrokes or clipboard.
use std::{
    env,
    ffi::{c_char, c_int, c_ulong, c_void},
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{profile::Options, wine};

const CHECK: &str = "--probe-x11-ibus";

#[derive(PartialEq, Debug)]
enum Display {
    Absent,
    Skip,
    NoConnection,
    NoServer,
    Server,
    NoReply,
}

// Allow local XWayland/Xorg syntaxes only. Never try a remote DISPLAY in doctor.
fn local(s: &str) -> bool {
    let Some(s) = s.strip_prefix(':').or_else(|| s.strip_prefix("unix/:")) else {
        return false;
    };
    let number = |s: &str| {
        !s.is_empty()
            && s.len() <= 5
            && s.bytes().all(|c| c.is_ascii_digit())
            && s.parse::<u16>().is_ok()
    };
    match s.split_once('.') {
        Some((display, screen)) => number(display) && number(screen),
        None => number(s),
    }
}

// Match the installed Ubuntu Xlib SONAME. This also works without development
// symlinks, and libx11-6 is already required by the Wine driver.
#[link(name = "libX11.so.6", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn XOpenDisplay(display: *const c_char) -> *mut c_void;
    fn XInternAtom(display: *mut c_void, name: *const c_char, only_if_exists: c_int) -> c_ulong;
    fn XGetSelectionOwner(display: *mut c_void, atom: c_ulong) -> c_ulong;
    fn XCloseDisplay(display: *mut c_void) -> c_int;
}

pub fn child(args: &[std::ffi::OsString]) {
    if args.len() != 1 || args[0] != CHECK {
        return;
    }
    // Xlib can exit on a lost display. The caller handles unexpected exit,
    // missing authentication, and a stuck server separately. No XIM activation.
    let display = env::var("DISPLAY").unwrap_or_default();
    let code = if !local(&display) || unsafe { libc::geteuid() } == 0 {
        1
    } else {
        // SAFETY: the caller supplies a validated, local DISPLAY to a
        // single-threaded process. The only Xlib handle is checked for null,
        // used before it is closed, and never exposed to the caller.
        unsafe {
            let d = XOpenDisplay(std::ptr::null());
            if d.is_null() {
                10
            } else {
                let atom = XInternAtom(d, c"@server=ibus".as_ptr(), 1);
                let owner = atom != 0 && XGetSelectionOwner(d, atom) != 0;
                XCloseDisplay(d);
                if owner { 12 } else { 11 }
            }
        }
    };
    std::process::exit(code);
}

fn check(display: &str) -> Display {
    if display.is_empty() {
        return Display::Absent;
    }
    if !local(display) {
        return Display::Skip;
    }
    let Ok(exe) = env::current_exe() else {
        return Display::NoReply;
    };
    let mut command = Command::new(exe);
    // Force a Unix-domain connection even if Xlib would try another transport.
    command
        .arg(CHECK)
        .env_clear()
        .env(
            "DISPLAY",
            format!("unix/{}", display.strip_prefix("unix/").unwrap_or(display)),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for k in ["HOME", "XAUTHORITY"] {
        if let Some(v) = env::var_os(k) {
            command.env(k, v);
        }
    }
    let Ok(mut child) = command.spawn() else {
        return Display::NoReply;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(exit)) => {
                return match exit.code() {
                    Some(10) => Display::NoConnection,
                    Some(11) => Display::NoServer,
                    Some(12) => Display::Server,
                    _ => Display::NoReply,
                };
            }
            Ok(None) if started.elapsed() < Duration::from_millis(1500) => {
                thread::sleep(Duration::from_millis(10));
            }
            _ => {
                // Only this probe can be stopped, never Wine or an input service.
                let _ = child.kill();
                let _ = child.wait();
                return Display::NoReply;
            }
        }
    }
}

fn available(path: &str) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub fn session() {
    let display = check(&env::var("DISPLAY").unwrap_or_default());
    let hangul = available("/usr/libexec/ibus-engine-hangul")
        && Path::new("/usr/share/ibus/component/hangul.xml").is_file();
    let msg = match display {
        Display::Absent => "NOT_RUN X11 주소가 없습니다. 데스크톱 세션에서 실행하세요.",
        Display::Skip => "NOT_RUN 로컬 X11 주소만 진단합니다.",
        Display::NoConnection => {
            "FAIL X11 연결 실패. 현재 세션의 XWayland와 화면 접근 권한을 확인하세요."
        }
        Display::NoServer => {
            "PASS X11 연결 · IBus XIM 서버 미확인. 로그인 세션의 입력기 상태를 확인하세요."
        }
        Display::Server => "PASS X11 연결 · IBus XIM 서버 등록 확인",
        Display::NoReply => "NOT_RUN X11 확인 중 응답 지연 또는 오류가 발생했습니다.",
    };
    report!("{msg}");
    report!(
        "IBus 한글 구성 파일={} · 기본 프로필의 GNOME 창 조절 조건={}",
        hangul,
        wine::use_wm(&Options::default())
    );
    if !hangul || env::var("XMODIFIERS").as_deref() != Ok("@im=ibus") {
        report!(
            "권장 환경은 ibus-hangul과 XMODIFIERS=@im=ibus입니다. 한글 입력 소스를 확인하세요."
        );
    }
    report!("한글 실제 입력 동작 NOT_RUN · 진단 중 입력하거나 입력기를 바꾸지 않습니다.");
    if !available("/usr/bin/zenity") || !available("/usr/bin/xdg-open") {
        report!("첫 설치 안내에는 zenity와 xdg-utils가 필요합니다.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_displays() {
        for v in [":0", ":2.0", "unix/:13", ":300.10", ":65535"] {
            assert!(local(v), "{v}");
        }
        assert_eq!(check(""), Display::Absent);
        for v in [
            "localhost:0",
            "tcp/host:1",
            "1",
            ":",
            ":.1",
            ":4.",
            ":1..2",
            ":1.2.3",
            ":-1",
            ":+0",
            "unix/:1x",
            ":1\n",
            ":65536",
            ":한글",
        ] {
            assert_eq!(check(v), Display::Skip);
        }
    }
}
