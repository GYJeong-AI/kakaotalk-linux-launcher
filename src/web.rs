//! Outgoing WineBrowser requests only. Never use the incoming kakao URI handler
//! or a shell, and keep the browser chooser independent of the profile lock.
use crate::store::{self, Store};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::{CStr, CString, OsString, c_char, c_void},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    ptr::null_mut,
};

const DESKTOP: &[&str] = &[
    "HOME",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_DIRS",
    "XDG_CONFIG_DIRS",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    "WAYLAND_DISPLAY",
    "DISPLAY",
];
pub fn export(c: &mut Command) {
    for k in DESKTOP {
        if let Some(v) = env::var_os(k) {
            c.env(format!("KTN_HOST_{k}"), v);
        }
    }
}
pub fn command(exe: &Path) -> Result<String> {
    let path = exe.to_str().context("실행 경로 인코딩 오류")?;
    let s = format!("\"{path}\" --wine-web");
    ensure!(
        exe.is_absolute()
            && !path.contains([',', '"', '\\'])
            && !path.chars().any(char::is_control)
            && s.encode_utf16().count() < 255,
        "WineBrowser가 지원하지 않는 실행 경로입니다"
    );
    Ok(s)
}
fn forward(url: &str) -> Result<()> {
    ensure!(
        env::var_os("WINEPREFIX").is_some()
            && url.len() <= 8192
            && !url.chars().any(char::is_control),
        "잘못된 요청"
    );
    // Keep local attachments on the previous private xdg-open path.
    if url.starts_with("file:///") && !url.starts_with("file:////") {
        Command::new("/usr/bin/xdg-open").arg(url).spawn()?;
        return Ok(());
    }
    ensure!(scheme(url).is_some(), "웹 링크 형식 오류");
    let mut c = Command::new(env::current_exe()?);
    c.env_clear()
        .current_dir("/")
        .arg("--web-stdin")
        .env("PATH", "/usr/local/bin:/usr/bin:/bin:/snap/bin")
        .env("LANG", "ko_KR.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for k in [
        "USER",
        "LOGNAME",
        "XAUTHORITY",
        "XDG_RUNTIME_DIR",
        "XDG_SESSION_TYPE",
        "XDG_CURRENT_DESKTOP",
        "DBUS_SESSION_BUS_ADDRESS",
        "GDK_SCALE",
        "GDK_DPI_SCALE",
    ] {
        if let Some(v) = env::var_os(k) {
            c.env(k, v);
        }
    }
    for k in DESKTOP {
        if let Some(v) = env::var_os(format!("KTN_HOST_{k}")) {
            c.env(k, v);
        }
    }
    let mut child = c.spawn()?;
    child
        .stdin
        .take()
        .context("pipe")?
        .write_all(url.as_bytes())?;
    ensure!(child.wait()?.success(), "웹 링크 처리 오류");
    Ok(())
}
pub fn dispatch(args: &[OsString]) {
    let Some(mode) = args.first().and_then(|a| a.to_str()) else {
        return;
    };
    if !matches!(mode, "--wine-web" | "--web-stdin") {
        return;
    }
    if unsafe { libc::geteuid() } == 0 {
        std::process::exit(1);
    }
    unsafe {
        libc::umask(0o077);
    }
    let ok = match mode {
        "--wine-web" if args.len() == 2 => args[1].to_str().is_some_and(|s| forward(s).is_ok()),
        "--web-stdin" if args.len() == 1 => {
            let mut s = String::new();
            let ok = std::io::stdin().take(8193).read_to_string(&mut s).is_ok()
                && handle(Some(&s)).is_ok();
            if !ok {
                let _ = Command::new("/usr/bin/zenity")
                    .args([
                        "--error",
                        "--title=리눅스 카카오톡 런처",
                        "--text=링크를 열지 못했습니다. 웹 브라우저 설정을 확인하세요.",
                    ])
                    .status();
            }
            ok
        }
        _ => false,
    };
    std::process::exit(i32::from(!ok))
}
type Ptr = *mut c_void;
#[repr(C)]
struct List {
    data: Ptr,
    next: *mut List,
    prev: *mut List,
}
#[link(name = "libgio-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn g_app_info_get_default_for_uri_scheme(s: *const c_char) -> Ptr;
    fn g_app_info_get_all_for_type(s: *const c_char) -> *mut List;
    fn g_app_info_get_id(a: Ptr) -> *const c_char;
    fn g_app_info_get_display_name(a: Ptr) -> *const c_char;
    fn g_app_info_get_commandline(a: Ptr) -> *const c_char;
    fn g_app_info_supports_uris(a: Ptr) -> i32;
    fn g_app_info_launch_uris(a: Ptr, l: *mut List, ctx: Ptr, err: Ptr) -> i32;
    fn g_desktop_app_info_get_type() -> usize;
    fn g_desktop_app_info_get_categories(a: Ptr) -> *const c_char;
    fn g_desktop_app_info_get_is_hidden(a: Ptr) -> i32;
    fn g_desktop_app_info_get_nodisplay(a: Ptr) -> i32;
}
#[link(name = "libgobject-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn g_type_check_instance_is_a(a: Ptr, t: usize) -> i32;
    fn g_object_unref(a: Ptr);
}
#[link(name = "libglib-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn g_list_free(l: *mut List);
    fn g_uri_parse(s: *const c_char, flags: i32, err: Ptr) -> Ptr;
    fn g_uri_get_host(uri: Ptr) -> *const c_char;
    fn g_uri_get_userinfo(uri: Ptr) -> *const c_char;
    fn g_uri_unref(uri: Ptr);
    fn g_find_program_in_path(name: *const c_char) -> Ptr;
    fn g_free(p: Ptr);
    fn g_shell_parse_argv(
        s: *const c_char,
        argc: *mut i32,
        argv: *mut *mut *mut c_char,
        err: Ptr,
    ) -> i32;
    fn g_strfreev(argv: *mut *mut c_char);
}
fn scheme(s: &str) -> Option<&'static CStr> {
    if s.len() > 8192
        || s.contains(['\\', '"', '<', '>'])
        || s.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let (proto, rest) = s.split_once("://")?;
    let protocol = match proto.to_ascii_lowercase().as_str() {
        "http" => c"http",
        "https" => c"https",
        _ => return None,
    };
    if rest.split(['/', '?', '#']).next()?.contains(['%', '@']) {
        return None;
    }
    let url = CString::new(s).ok()?;
    // Parse strictly for validation only. Forward the original, never an unescaped copy.
    unsafe {
        let u = g_uri_parse(url.as_ptr(), 8, null_mut()); // G_URI_FLAGS_ENCODED
        if u.is_null() {
            return None;
        }
        let h = g_uri_get_host(u);
        let valid = !h.is_null() && *h != 0 && g_uri_get_userinfo(u).is_null();
        g_uri_unref(u);
        valid.then_some(protocol)
    }
}
struct App(Ptr);
impl Drop for App {
    fn drop(&mut self) {
        unsafe { g_object_unref(self.0) }
    }
}
struct Browser {
    app: App,
    id: String,
    label: String,
    hidden: bool,
}
unsafe fn string(s: *const c_char) -> Option<String> {
    (!s.is_null()).then(|| {
        unsafe { CStr::from_ptr(s) }
            .to_str()
            .ok()
            .map(str::to_owned)
    })?
}
impl App {
    fn browser(self) -> Option<Browser> {
        let a = self.0;
        // Desktop-specific accessors require a GDesktopAppInfo, not just GAppInfo.
        unsafe {
            if g_type_check_instance_is_a(a, g_desktop_app_info_get_type()) == 0
                || g_app_info_supports_uris(a) == 0
                || g_desktop_app_info_get_is_hidden(a) != 0
                || !string(g_desktop_app_info_get_categories(a))?
                    .split(';')
                    .any(|s| s == "WebBrowser")
            {
                return None;
            }
            let id = string(g_app_info_get_id(a))?;
            let label = string(g_app_info_get_display_name(a))?;
            if !id.ends_with(".desktop") || id.contains('/') || label.chars().any(char::is_control)
            {
                return None;
            }
            // get_executable() may retain quotes or truncate a path with spaces.
            // Parse the desktop Exec field only, never the incoming URL.
            let line = g_app_info_get_commandline(a);
            let mut args = null_mut();
            let mut n = 0;
            if line.is_null() || g_shell_parse_argv(line, &mut n, &mut args, null_mut()) == 0 {
                return None;
            }
            let resolved = if n > 0 {
                g_find_program_in_path(*args)
            } else {
                null_mut()
            };
            g_strfreev(args);
            if resolved.is_null() {
                return None;
            }
            g_free(resolved);
            Some(Browser {
                app: self,
                id,
                label,
                hidden: g_desktop_app_info_get_nodisplay(a) != 0,
            })
        }
    }
}
impl Browser {
    fn open(&self, url: &str) -> Result<()> {
        let uri = CString::new(url)?;
        let mut list = List {
            data: uri.as_ptr().cast_mut().cast(),
            next: null_mut(),
            prev: null_mut(),
        };
        ensure!(
            unsafe { g_app_info_launch_uris(self.app.0, &mut list, null_mut(), null_mut()) } != 0,
            "브라우저 실행 실패"
        );
        Ok(())
    }
}
fn discover(proto: &CStr) -> (Option<Browser>, Vec<Browser>) {
    let mut browsers = Vec::new();
    // GIO returns owned references for both the default and each list item.
    let default = unsafe {
        let d = g_app_info_get_default_for_uri_scheme(proto.as_ptr());
        (!d.is_null()).then(|| App(d)).and_then(App::browser)
    };
    for mime in [
        c"x-scheme-handler/http",
        c"x-scheme-handler/https",
        c"text/html",
    ] {
        unsafe {
            let list = g_app_info_get_all_for_type(mime.as_ptr());
            let mut it = list;
            while !it.is_null() {
                if let Some(b) = App((*it).data).browser()
                    && !b.hidden
                    && !browsers.iter().any(|a: &Browser| a.id == b.id)
                {
                    browsers.push(b);
                }
                it = (*it).next;
            }
            g_list_free(list);
        }
    }
    browsers.sort_by(|a, b| a.label.cmp(&b.label));
    (default, browsers)
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
enum Choice {
    System,
    Ask,
    Fixed(String),
}
fn choose(
    rows: &[(Choice, String)],
    selected: Option<&Choice>,
    once: bool,
) -> Result<Option<Choice>> {
    ensure!(!rows.is_empty(), "설치된 브라우저가 없습니다");
    ensure!(
        ["WAYLAND_DISPLAY", "DISPLAY"]
            .iter()
            .any(|k| env::var_os(k).is_some_and(|v| !v.is_empty())),
        "화면 연결이 없습니다"
    );
    let mut cmd = Command::new("/usr/bin/zenity");
    cmd.args([
        "--list",
        "--radiolist",
        "--title=리눅스 카카오톡 런처 웹 브라우저",
        "--width=460",
        "--height=365",
        "--hide-header",
        "--no-markup",
        "--column=선택",
        "--column=번호",
        "--column=브라우저",
        "--hide-column=2",
        "--print-column=2",
        "--cancel-label=취소",
        "--ok-label=확인",
    ]);
    cmd.arg(if once {
        "--text=이번 링크를 열 브라우저를 선택하세요."
    } else {
        "--text=카카오톡 웹 링크를 열 방법을 선택하세요. 독 메뉴에서 변경할 수 있습니다."
    });
    let current = rows
        .iter()
        .position(|(k, _)| Some(k) == selected)
        .unwrap_or(0);
    for (i, (_, label)) in rows.iter().enumerate() {
        cmd.arg(if i == current { "TRUE" } else { "FALSE" })
            .arg(i.to_string())
            .arg(format!("  {label}"));
    }
    let out = cmd.output()?;
    if out.status.code() == Some(1)
        && !String::from_utf8_lossy(&out.stderr).contains("Failed to open display")
    {
        return Ok(None);
    }
    ensure!(out.status.success(), "선택창을 표시할 수 없습니다");
    let index = std::str::from_utf8(&out.stdout)?.trim().parse::<usize>()?;
    Ok(Some(rows.get(index).context("잘못된 선택")?.0.clone()))
}
fn resolve<'a>(
    key: &Choice,
    default: Option<&'a Browser>,
    list: &'a [Browser],
) -> Option<&'a Browser> {
    match key {
        Choice::System => default,
        Choice::Ask => None,
        Choice::Fixed(id) => list.iter().find(|b| &b.id == id),
    }
}
pub fn handle(url: Option<&str>) -> Result<()> {
    let proto = match url {
        Some(s) => scheme(s).context("잘못된 URL")?,
        None => c"https",
    };
    let path = Store::open()?.config.join("browser.json");
    let saved = store::read_json::<Choice>(&path).ok();
    let (default, list) = discover(proto);
    let find = |key: &Choice| resolve(key, default.as_ref(), &list);
    let mut rows = Vec::new();
    if let Some(b) = &default {
        rows.push((
            Choice::System,
            format!("시스템 기본 브라우저 ({})", b.label),
        ))
    }
    rows.extend(
        list.iter()
            .map(|b| (Choice::Fixed(b.id.clone()), b.label.clone())),
    );
    ensure!(!rows.is_empty(), "사용 가능한 웹 브라우저가 없습니다");
    let mut choice = saved.clone();
    if url.is_none()
        || choice
            .as_ref()
            .is_none_or(|k| *k != Choice::Ask && find(k).is_none())
    {
        rows.push((Choice::Ask, "매번 선택".into()));
        let Some(next) = choose(&rows, saved.as_ref(), false)? else {
            return Ok(());
        };
        rows.pop();
        store::write_json(&path, &next)?;
        choice = Some(next);
    }
    if let Some(s) = url {
        let Some(k) = choice else { return Ok(()) };
        let actual = if k == Choice::Ask {
            let Some(k) = choose(&rows, None, true)? else {
                return Ok(());
            };
            k
        } else {
            k
        };
        find(&actual)
            .context("브라우저를 다시 선택하세요")?
            .open(s)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_urls() {
        for s in [
            "file:///tmp/x",
            "javascript:x",
            "https:///path",
            "http://",
            "https://u@a/",
            "https://hello:xyz",
            "http://a\\b",
            "http://a/\n",
            "--help",
            "https://a/%zz",
            "https://%2Fa",
        ] {
            assert!(scheme(s).is_none(), "{s}");
        }
        for s in [
            "https://example.invalid/?a=1&b=%26#x",
            "HTTP://127.0.0.1:9000/",
            "https://한글.example/한글",
            "https://[::1]/",
        ] {
            assert!(scheme(s).is_some(), "{s}");
        }
    }
    #[test]
    fn command_bounds() {
        assert_eq!(
            command(Path::new("/a b/c")).unwrap(),
            "\"/a b/c\" --wine-web"
        );
        for s in ["/a,b", "/a\"b", "a", &format!("/{}", "a".repeat(241))] {
            assert!(command(Path::new(s)).is_err())
        }
    }
}
