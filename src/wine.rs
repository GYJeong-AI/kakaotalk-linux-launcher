//! Explicit Wine environment. No global wineserver, no shell commands, no background daemon.
use crate::{
    app::{self, App},
    auth,
    profile::{Options, Profile, Rendering},
    runtime::{self, Driver},
    store::{self, MIB, Scratch, Store},
    ui::Progress,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
fn gnome_wayland(session: &str, desktop: &str) -> bool {
    session == "wayland" && desktop.split(':').any(|v| v.eq_ignore_ascii_case("GNOME"))
}
/// Process-local comparison only. No change to a receipt, registry or installed fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Once {
    PopupTest,
    MenuTest,
    ReturnTest,
    ResponseTest,
    SafeGraphics,
    WithoutGl,
    WithoutNativeGlyphs,
    WithoutElapsed,
    WithoutResize,
    WithoutDispatcher,
    WithoutTimer,
    WithoutSurface,
    WithoutPacing,
    WithoutWm,
    SquareTray,
    WithoutHangul,
    WithoutHangulOrder,
}
impl Once {
    pub fn without(name: &str) -> Result<Self> {
        match name {
            "opengl" => Ok(Self::WithoutGl),
            "native-glyphs" => Ok(Self::WithoutNativeGlyphs),
            "animation" => Ok(Self::WithoutElapsed),
            "resize" => Ok(Self::WithoutResize),
            "dispatch" => Ok(Self::WithoutDispatcher),
            "pacing" => Ok(Self::WithoutPacing),
            "surface" => Ok(Self::WithoutSurface),
            "qt-timer" => Ok(Self::WithoutTimer),
            "wm-resize" => Ok(Self::WithoutWm),
            "round-tray" => Ok(Self::SquareTray),
            "hangul-focus" => Ok(Self::WithoutHangul),
            "hangul-order" => Ok(Self::WithoutHangulOrder),
            _ => bail!("일시 해제할 항목이 잘못되었습니다. --help를 확인하세요"),
        }
    }
    fn apply(self, options: &mut Options) -> Result<&'static str> {
        let description = match self {
            Self::SafeGraphics => {
                options.rendering = Rendering::Compatible;
                options.elapsed_animation = false;
                options.resize = false;
                options.dispatch = false;
                options.wm_resize = false;
                options.timer_by_id = false;
                options.round_tray = false;
                "그래픽 호환 모드"
            }
            Self::WithoutGl if options.rendering == Rendering::OpenGl => {
                options.rendering = Rendering::Compatible;
                "OpenGL 해제 (D3D11)"
            }
            Self::WithoutNativeGlyphs if native_glyphs(options) => {
                options.native_glyphs = false;
                "Qt 기본 글자 그리기 사용"
            }
            Self::WithoutElapsed if options.elapsed_animation => {
                options.elapsed_animation = false;
                "Qt 기본 애니메이션 시간 계산 사용"
            }
            Self::WithoutResize if options.resize => {
                options.resize = false;
                "전용 창 조절과 하위 기능 해제"
            }
            Self::WithoutDispatcher if options.dispatch && options.resize => {
                options.dispatch = false;
                "창 조절 중 Qt 타이머 우선 처리 해제"
            }
            Self::WithoutWm if use_wm(options) => {
                options.wm_resize = false;
                "GNOME 크기 조절 위임 해제"
            }
            Self::WithoutPacing if resize_pacing(options) => {
                options.resize_pacing = false;
                "크기 조절 시 연속 화면 제출 간격 제한 해제"
            }
            Self::WithoutSurface if surface_flush(options) => {
                options.surface_flush = false;
                "크기 변경 요청의 즉시 전송 해제"
            }
            Self::WithoutTimer if timer_by_id(options) => {
                options.timer_by_id = false;
                "Qt 게시 이벤트와 지연된 타이머 선택 해제"
            }
            Self::SquareTray if options.round_tray => {
                options.round_tray = false;
                "트레이 메뉴 둥근 모서리 해제"
            }
            Self::WithoutHangul if options.hangul_focus => {
                options.hangul_focus = false;
                options.hangul_order = false;
                "창 전환 시 한글 조합 유지와 알림 순서 조정 해제"
            }
            Self::WithoutHangulOrder if options.hangul_focus && options.hangul_order => {
                options.hangul_order = false;
                "창 전환 시 한글 조합 알림 순서 조정만 해제"
            }
            _ => bail!("이 프로필과 세션에서 이미 꺼져 있는 항목입니다"),
        };
        options.validate()?;
        Ok(description)
    }
}
pub fn native_glyphs(options: &Options) -> bool {
    options.native_glyphs
        && options.rendering == Rendering::OpenGl
        && options.runtime.tuned()
        && options.driver == Driver::X11
}
pub fn resize_pacing(options: &Options) -> bool {
    options.resize_pacing && options.rendering == Rendering::OpenGl && use_wm(options)
}
pub fn surface_flush(options: &Options) -> bool {
    options.surface_flush && options.rendering == Rendering::OpenGl && use_wm(options)
}
pub fn timer_by_id(options: &Options) -> bool {
    options.timer_by_id && options.dispatch && use_wm(options)
}
pub fn use_wm(options: &Options) -> bool {
    options.resize
        && options.wm_resize
        && options.driver == Driver::X11
        && options.runtime.tuned()
        && gnome_wayland(
            &env::var("XDG_SESSION_TYPE").unwrap_or_default(),
            &env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        )
}
fn wait(mut child: Child, seconds: u64, what: &str) -> Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait()? {
            return Ok(exit);
        }
        if start.elapsed() > Duration::from_secs(seconds) {
            // Don't kill the associated user process. Only a local waiting helper can be stopped.
            if what == "wineserver -w" || what == "window" {
                let _ = child.kill();
                let _ = child.wait();
            }
            bail!("{what} 응답 시간 초과. 진행 중인 작업은 강제 종료하지 않았습니다")
        }
        thread::sleep(Duration::from_millis(100));
    }
}
#[derive(Debug, Default)]
pub struct Running {
    pub ui: bool,
    pub server: bool,
    pub graphics: Option<Driver>,
    pub instances: usize,
    qt_platform: bool,
}
impl Running {
    fn server_only(&self) -> bool {
        self.server && !self.ui && self.instances == 0
    }
    /// A newly started UI can map Wine's graphics driver long before Qt loads
    /// the platform integration that creates its windows. Avoid starting a
    /// second Wine process on each poll in that interval.
    pub fn pending(&self, expected: Driver) -> Option<&'static str> {
        if !self.ui || self.instances == 0 {
            Some("설치된 UI 프로세스 미확인")
        } else if self.instances != 1 {
            Some("UI 프로세스 여러 개")
        } else if !self.server {
            Some("전용 서버 미확인")
        } else if self.graphics.is_none() {
            Some("그래픽 드라이버 준비 중 또는 미확인")
        } else if self.graphics != Some(expected) {
            Some("그래픽 드라이버 불일치")
        } else if !self.qt_platform {
            Some("Qt 창 모듈 준비 중 또는 미확인")
        } else {
            None
        }
    }
    fn incomplete(&self, expected: Driver, window: Window) -> &'static str {
        if let Some(phase) = self.pending(expected) {
            return phase;
        }
        if window.0 & (1 | 8) == 0 {
            return "Qt 창 모듈 로드 후 일반 창 미확인";
        }
        if window.ready() {
            return "창 표시 후 응답 재확인 실패";
        }
        window.description()
    }
}
// A closing GUI and a starting updater can both look like an idle server.
// Never kill either one. Re-sample only within this locked launch request.
fn settle_launch(
    mut current: Running,
    mut observe: impl FnMut() -> Result<Running>,
    mut can_wait: impl FnMut() -> bool,
) -> Result<Running> {
    while current.server_only() {
        ensure!(
            can_wait(),
            "카카오톡 창 없이 전용 Wine 서버가 남아 있습니다. 종료 또는 업데이트가 끝난 뒤 status로 확인하세요. 새 실행은 보류했습니다"
        );
        current = observe()?;
    }
    Ok(current)
}
// A Qt process may outlive its last top-level window during shutdown.
// Poll process metadata first. Repeated Wine helpers can keep a server alive.
// The caller holds both launcher locks throughout this bounded handoff.
fn await_handoff(
    driver: Driver,
    mut sample: impl FnMut() -> Result<Running>,
    mut inspect: impl FnMut() -> Result<Window>,
    mut wait_tick: impl FnMut() -> bool,
) -> Result<Running> {
    let mut quiet = 0;
    let mut ticks = 0;
    while wait_tick() {
        let state = sample()?;
        ticks += 1;
        ensure!(
            state.instances <= 1,
            "여러 UI 프로세스가 확인되어 재실행을 보류했습니다"
        );
        if !state.server && !state.ui && state.instances == 0 {
            quiet += 1;
            if quiet == 3 {
                return Ok(state);
            }
            continue;
        }
        quiet = 0;
        if state.pending(driver).is_none() && matches!(ticks, 2 | 6 | 14 | 30 | 60 | 120 | 200) {
            let w = inspect()?;
            if w.responsive() && (w.visible() || w.minimized() || w.0 & 8 != 0) {
                return Ok(state);
            }
        }
    }
    bail!(
        "카카오톡 종료 또는 창 복구가 지연되고 있습니다. 트레이에서 상태를 확인하세요. 강제 종료와 중복 실행은 하지 않았습니다"
    )
}

fn birth(pid: &Path) -> Option<u64> {
    // comm can contain spaces and parentheses. starttime is proc(5) field 22.
    fs::read_to_string(pid.join("stat"))
        .ok()?
        .rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}
// Restrict all process inspection to the three loader paths and server
// shipped in this private runtime. A loader may outlive the server briefly.
fn is_server_binary(name: &[u8]) -> Option<bool> {
    match name {
        b"bin/wineserver" => Some(true),
        b"bin/wine" | b"lib/wine/x86_64-unix/wine" | b"lib/wine/x86_64-unix/wine-preloader" => {
            Some(false)
        }
        _ => None,
    }
}

fn process_sample(
    pid: &Path,
    runtime: &Path,
    key: &[u8],
    app: Option<&App>,
    mut start_time: impl FnMut(&Path) -> Option<u64>,
) -> Option<Running> {
    let exe = fs::read_link(pid.join("exe")).ok()?;
    let name = exe.strip_prefix(runtime).ok()?.as_os_str().as_bytes();
    let server = is_server_binary(name)?;
    let born = start_time(pid)?;
    let params = fs::read(pid.join("environ")).ok()?;
    if !params.split(|v| *v == 0).any(|a| a == key) {
        return None;
    }
    let mut row = Running {
        server,
        ..Running::default()
    };
    if !server {
        let app = app?;
        let maps = fs::read(pid.join("maps")).ok()?;
        let is_loaded = |file: &Path| {
            let target = file.as_os_str().as_bytes();
            maps.split(|v| *v == b'\n').any(|l| {
                l.iter()
                    .position(|c| *c == b'/')
                    .is_some_and(|i| &l[i..] == target)
            })
        };
        if !is_loaded(&app.ui) {
            return None;
        }
        row.ui = true;
        row.instances = 1;
        row.qt_platform = is_loaded(&app.work.join(app::QWINDOWS));
        for (name, backend) in [
            ("winex11.so", Driver::X11),
            ("winewayland.so", Driver::Wayland),
        ] {
            if is_loaded(&runtime.join("lib/wine/x86_64-unix").join(name)) {
                if row.graphics.is_some() {
                    row.graphics = None;
                    break;
                }
                row.graphics = Some(backend);
            }
        }
    }
    // Commit all fields together only after checking PID reuse and exec().
    (start_time(pid)? == born && fs::read_link(pid.join("exe")).ok()? == exe).then_some(row)
}
pub fn running(runtime: &Path, prefix: &Path, app: Option<&App>) -> Result<Running> {
    let mut result = Running::default();
    let key = [b"WINEPREFIX=".as_slice(), prefix.as_os_str().as_bytes()].concat();
    for item in fs::read_dir("/proc")? {
        let item = item?;
        if !item.file_name().as_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Some(row) = process_sample(&item.path(), runtime, &key, app, birth) {
            result.server |= row.server;
            result.ui |= row.ui;
            result.instances += row.instances;
            if row.ui {
                result.graphics = row.graphics;
                result.qt_platform = row.qt_platform;
            }
        }
    }
    Ok(result)
}

// Profile selection must not accidentally open two PC sessions. Only inspect
// the Wine loader or server from this data directory. Ignore the user's other installations.
// Check the prefix in the process launch environment, even if its receipt is
// currently damaged or belongs to a previous version of this launcher.
fn session_identity(pid: &Path, data: &Path) -> Option<(String, PathBuf)> {
    use std::ffi::OsStr;
    let exe = fs::read_link(pid.join("exe")).ok()?;
    let mut rel = exe.strip_prefix(data.join("runtimes")).ok()?.components();
    let build = rel.next()?.as_os_str().to_str()?;
    if !build.starts_with("wine-")
        || is_server_binary(rel.as_path().as_os_str().as_bytes()).is_none()
    {
        return None;
    }
    let before = birth(pid)?;
    let environment = fs::read(pid.join("environ")).ok()?;
    let prefix = environment
        .split(|v| *v == 0)
        .find_map(|v| v.strip_prefix(b"WINEPREFIX="))?;
    let mut path = Path::new(OsStr::from_bytes(prefix))
        .strip_prefix(data.join("profiles"))
        .ok()?
        .components();
    let id = path.next()?.as_os_str().to_str()?;
    if store::valid_id(id).is_err() || path.as_path() != Path::new("prefix") {
        return None;
    }
    (birth(pid)? == before && fs::read_link(pid.join("exe")).ok()? == exe)
        .then(|| (id.to_string(), data.join("runtimes").join(build)))
}

fn other_profile(pid: &Path, data: &Path, wanted: &str) -> Option<String> {
    let (id, _) = session_identity(pid, data)?;
    (id != wanted).then_some(id)
}

// Different revisions of a trial have distinct immutable runtime directories.
// Never let a new launcher enter a prefix served by another build.
fn incompatible_session(pid: &Path, data: &Path, wanted: &str, runtime: &Path) -> bool {
    session_identity(pid, data).is_some_and(|(id, path)| id == wanted && path != runtime)
}

fn preference_path(s: &Store, id: &str) -> Result<PathBuf> {
    store::valid_id(id)?;
    Ok(s.config.join(format!("runtime-{id}.pref")))
}
pub fn clear_return(s: &Store, id: &str) -> Result<()> {
    store::atomic(&preference_path(s, id)?, b"profile")
}
fn return_supported(options: &Options) -> bool {
    popup_trial_eligible(options)
        && gnome_wayland(
            &env::var("XDG_SESSION_TYPE").unwrap_or_default(),
            &env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        )
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnMode {
    Standard,
    Basic,
}
impl ReturnMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "KTN17",
            Self::Basic => "KTN17 + Qt basic",
        }
    }
    fn value(self) -> String {
        let id = runtime::Runtime::Return.build().id;
        match self {
            Self::Standard => id.to_owned(),
            Self::Basic => format!("{id}+basic"),
        }
    }
    fn supported(self, options: &Options) -> bool {
        return_supported(options)
            && (self == Self::Standard || (native_glyphs(options) && options.elapsed_animation))
    }
}
fn return_preference(s: &Store, id: &str) -> Option<ReturnMode> {
    let value = store::bytes(&preference_path(s, id).ok()?, 128).ok()?;
    [ReturnMode::Standard, ReturnMode::Basic]
        .into_iter()
        .find(|m| value == m.value().as_bytes())
}

fn popup_trial_eligible(options: &Options) -> bool {
    options.runtime == runtime::Runtime::Tuned
        && options.driver == Driver::X11
        && options.rendering == Rendering::OpenGl
}

pub(crate) fn profile_idle(p: &Profile) -> Result<()> {
    runtime::stopped(&p.runtime)?;
    let data = p
        .root
        .parent()
        .and_then(Path::parent)
        .context("프로필 위치 오류")?;
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().as_bytes().iter().all(u8::is_ascii_digit)
            && session_identity(&entry.path(), data).is_some_and(|(id, _)| id == p.config.id)
        {
            bail!("시험판을 포함한 전용 프로필이 사용 중입니다. 정상 종료 후 복구하세요")
        }
    }
    Ok(())
}

pub fn single_profile(s: &Store, id: &str) -> Result<()> {
    store::valid_id(id)?;
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().as_bytes().iter().all(u8::is_ascii_digit)
            && let Some(active) = other_profile(&entry.path(), &s.data, id)
        {
            bail!(
                "전용 프로필 {active} 사용 중입니다. 해당 앱을 정상 종료하고 잠시 후 다시 시도하세요. 다른 프로필을 열거나 종료하지 않았습니다"
            )
        }
    }
    Ok(())
}
#[derive(Clone, Copy, Debug)]
pub struct Window(u8);
impl Window {
    pub fn visible(self) -> bool {
        self.0 & 1 != 0
    }
    pub fn responsive(self) -> bool {
        self.0 & 2 != 0
    }
    pub fn foreground(self) -> bool {
        self.0 & 4 != 0
    }
    pub fn minimized(self) -> bool {
        self.0 & 16 != 0
    }
    pub fn multiple(self) -> bool {
        self.0 & 32 != 0
    }
    pub fn description(self) -> &'static str {
        if self.0 & (1 | 8) == 0 {
            "대상 창 미확인"
        } else if !self.responsive() {
            "창 응답 미확인"
        } else if self.multiple() {
            "창 여러 개"
        } else if self.minimized() {
            "최소화"
        } else if !self.visible() {
            "숨김"
        } else if self.foreground() {
            "표시 및 활성"
        } else {
            "표시"
        }
    }
    fn requested_tray(self) -> bool {
        self.0 & 64 != 0
    }
    fn ready(self) -> bool {
        self.visible() && self.responsive() && !self.minimized()
    }
}
pub struct Observed {
    pub window: Window,
    pub elapsed: Duration,
    pub running: Running,
}
impl Observed {
    pub fn print(&self) {
        report!(
            "창 표시={} 응답={} Windows 포커스={} 최소화={} UI 수={} 그래픽={} 확인까지={}ms",
            self.window.visible(),
            self.window.responsive(),
            self.window.foreground(),
            self.window.minimized(),
            self.running.instances,
            self.running.graphics.map_or("확인 불가", |d| d.name()),
            self.elapsed.as_millis()
        );
    }
}

impl Profile {
    fn command(&self, server: bool) -> Command {
        let loader = self.runtime.join("bin/wine");
        let wserver = self.runtime.join("bin/wineserver");
        let home = self.root.join("home");
        let mut c = Command::new(if server { &wserver } else { &loader });
        c.env_clear()
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for key in [
            "USER",
            "LOGNAME",
            "XAUTHORITY",
            "XDG_RUNTIME_DIR",
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
            "DBUS_SESSION_BUS_ADDRESS",
            "XMODIFIERS",
            "IBUS_ADDRESS",
            "GTK_IM_MODULE",
            "PULSE_SERVER",
            "PIPEWIRE_REMOTE",
            "WAYLAND_SOCKET",
            "GDK_SCALE",
            "GDK_DPI_SCALE",
            "LIBGL_ALWAYS_SOFTWARE",
            "DRI_PRIME",
            "__NV_PRIME_RENDER_OFFLOAD",
        ] {
            if let Some(v) = env::var_os(key) {
                c.env(key, v);
            }
        }
        crate::web::export(&mut c);
        // Explorer can start in the session helper before the Qt process.
        if !server
            && self.config.options.runtime == runtime::Runtime::Classic
            && let Some(root) = self.root.parent().and_then(Path::parent)
            && let Some((_, rgba)) = crate::icon::classic(&root.join("icons"))
        {
            c.env("KTN_CLASSIC_RGBA", rgba);
        }
        let display = match self.config.options.driver {
            Driver::X11 => "DISPLAY",
            Driver::Wayland => "WAYLAND_DISPLAY",
        };
        if let Some(v) = env::var_os(display) {
            c.env(display, v);
        }
        if env::var_os("XAUTHORITY").is_none()
            && let Some(auth) = env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".Xauthority"))
            && auth.is_file()
        {
            c.env("XAUTHORITY", auth);
        }
        c.env("PATH", "/usr/bin:/bin")
            .env("WINEPREFIX", &self.prefix)
            .env("WINELOADER", loader)
            .env("WINESERVER", wserver)
            .env("WINEARCH", "win64")
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "winemenubuilder.exe=d;mscoree,mshtml=")
            .env("LANG", "ko_KR.UTF-8")
            .env("LC_ALL", "ko_KR.UTF-8")
            .env("LANGUAGE", "ko_KR:ko")
            .env("HOME", &home)
            .env("TMPDIR", self.root.join("tmp"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"));
        // Wine drops host QT_* variables and imports WINEQT_* as QT_*.
        // The DXGI service otherwise waits for a vblank Wine does not implement.
        match self.config.options.rendering {
            Rendering::Native => {}
            Rendering::Compatible | Rendering::OpenGl => {
                c.env("WINEQT_D3D_NO_VBLANK_THREAD", "1");
                if self.config.options.rendering == Rendering::OpenGl {
                    c.env("QSG_RHI_BACKEND", "opengl");
                }
            }
            Rendering::Software => {
                c.env("WINEQT_QUICK_BACKEND", "software");
            }
        }
        if self.config.options.compact_fonts {
            c.env("FONTCONFIG_FILE", self.root.join("fonts.conf"));
        }
        c
    }
    fn checked(&self, params: &[&str], limit: u64) -> Result<()> {
        let mut cmd = self.command(false);
        cmd.args(params);
        let ok = wait(cmd.spawn()?, limit, params[0])?;
        ensure!(ok.success(), "Wine 단계 {} 오류 ({ok})", params[0]);
        Ok(())
    }
    fn session_settings(&self) -> Result<()> {
        let tmp = Scratch::new(&self.prefix.join("drive_c"))?;
        let exe = tmp.0.join("session.exe");
        store::atomic(
            &exe,
            include_bytes!(concat!(env!("OUT_DIR"), "/session.exe")),
        )?;
        let file = format!(
            r"C:\{}\session.exe",
            tmp.0.file_name().unwrap().to_string_lossy()
        );
        let mut cmd = self.command(false);
        cmd.env(
            "KTN_WEB_COMMAND",
            crate::web::command(&env::current_exe()?)?,
        )
        .arg(file);
        let status = wait(cmd.spawn()?, 90, "session")?;
        if status.code() == Some(4) {
            report!("기존 WineBrowser 설정을 유지합니다. 전용 브라우저 선택을 건너뜁니다");
        } else {
            ensure!(status.success(), "전용 세션 설정 실패 ({status})");
        }
        Ok(())
    }
    fn settle(&self) -> Result<()> {
        ensure!(
            wait(self.command(true).arg("-w").spawn()?, 45, "wineserver -w")?.success(),
            "전용 서버 작업 대기 실패"
        );
        Ok(())
    }
    pub fn state(&self, app: &App) -> Result<Running> {
        running(&self.runtime, &self.prefix, Some(app))
    }
    pub fn window(&self, app: &App, focus: bool) -> Result<Window> {
        let child = self
            .command(false)
            .arg(r"C:\KTNWindow.exe")
            .arg(if focus { "focus" } else { "inspect" })
            .arg(&app.win_path)
            .spawn()?;
        let code = wait(child, 20, "window")?
            .code()
            .context("창 검사기가 종료되었습니다")?;
        ensure!(
            (0..128).contains(&code),
            "창 상태 검사에 실패했습니다 ({code})"
        );
        Ok(Window(code as u8))
    }
    fn app_command(&self, app: &App, link: Option<&str>) -> Result<Command> {
        self.build_app_command(app, link, self.basic_loop)
    }
    fn build_app_command(&self, app: &App, link: Option<&str>, basic: bool) -> Result<Command> {
        let mut cmd = self.command(false);
        if basic {
            let opt = &self.config.options;
            ensure!(
                matches!(
                    opt.runtime,
                    runtime::Runtime::Return | runtime::Runtime::Classic
                ) && native_glyphs(opt)
                    && opt.elapsed_animation,
                "검증된 KTN17 X11 OpenGL 네이티브 글자 설정에서만 지원합니다"
            );
            cmd.env("QSG_RENDER_LOOP", "basic");
        }
        cmd.current_dir(&app.work).arg(&app.win_path);
        let opt = &self.config.options;
        if matches!(
            opt.runtime,
            runtime::Runtime::Popup
                | runtime::Runtime::Present
                | runtime::Runtime::Dropdown
                | runtime::Runtime::Return
                | runtime::Runtime::Classic
        ) && opt.driver == Driver::X11
            && opt.rendering == Rendering::OpenGl
        {
            if matches!(
                opt.runtime,
                runtime::Runtime::Return | runtime::Runtime::Classic
            ) {
                cmd.env("KTN_QT_RETURN_FOCUS", "1");
            }
            cmd.env("KTN_QT_IMAGE", &app.win_path)
                .env("KTN_QT_POPUP_ALPHA", "1");
            if matches!(
                opt.runtime,
                runtime::Runtime::Present
                    | runtime::Runtime::Dropdown
                    | runtime::Runtime::Return
                    | runtime::Runtime::Classic
            ) {
                cmd.env("KTN_QT_POPUP_DIRECT", "1")
                    .env("KTN_QT_POPUP_FAST", "1");
            }
        }
        // Only the application's own launch. Do not modify the installer,
        // window helpers, global Qt settings, vsync or the request delay.
        if opt.elapsed_animation
            && opt.runtime.tuned()
            && opt.driver == Driver::X11
            && matches!(opt.rendering, Rendering::OpenGl | Rendering::Compatible)
        {
            cmd.env("QSG_USE_SIMPLE_ANIMATION_DRIVER", "1");
        }
        // Qt 6.10.3 private switch. Keep it local to the pinned client.
        // Check both cold Hangul glyph timing and transformed text on upgrades.
        if native_glyphs(opt) {
            cmd.env("QML_DISABLE_DISTANCEFIELD", "1");
        }
        if opt.hangul_focus && opt.runtime.tuned() && opt.driver == Driver::X11 {
            cmd.env("KTN_HANGUL_IMAGE", &app.win_path);
            if opt.hangul_order {
                cmd.env("KTN_XIM_ORDER", "1");
            }
        }
        if opt.resize && opt.runtime.tuned() && opt.driver == Driver::X11 {
            cmd.env("KTN_QT_RESIZE", "1")
                .env("KTN_QT_IMAGE", &app.win_path);
            if opt.dispatch {
                cmd.env("KTN_QT_DISPATCH", "1");
            }
            if use_wm(opt) {
                cmd.env("KTN_QT_WM_RESIZE", "1");
                if resize_pacing(opt) {
                    cmd.env("KTN_QT_PACING", "1");
                }
                if surface_flush(opt) {
                    cmd.env("KTN_QT_SURFACE_FLUSH", "1");
                }
                if timer_by_id(opt) {
                    cmd.env("KTN_QT_TIMER", "1");
                }
            }
        }
        if self.config.options.round_tray && self.config.options.runtime.tuned() {
            cmd.env("KTN_TRAY_IMAGE", &app.win_path);
        }
        if let Some(uri) = link {
            app::uri(uri)?;
            cmd.arg(uri);
        }
        Ok(cmd)
    }
    fn response_command(&self, app: &App) -> Result<Command> {
        self.build_app_command(app, None, true)
    }
    fn start(&self, app: &App, link: Option<&str>, response: bool) -> Result<Child> {
        let mut cmd = if response {
            ensure!(link.is_none(), "링크로 비교 모드를 시작할 수 없습니다");
            self.response_command(app)?
        } else {
            self.app_command(app, link)?
        };
        store::check(&app.ui, auth::UI)?;
        Ok(cmd.spawn()?)
    }
    // The opt-in pins this exact build. Never migrate the receipt or switch
    // a live session. A running KTN13 or selected KTN17 always wins.
    pub fn prefer_return(&self, s: &Store, mode: ReturnMode) -> Result<()> {
        ensure!(
            mode.supported(&self.config.options),
            "KTN13 X11 OpenGL과 GNOME Wayland가 필요합니다. basic은 네이티브 글자와 시간 기반 애니메이션을 사용해야 합니다"
        );
        let candidate = runtime::Runtime::Return.build();
        candidate.verify(s, true)?;
        store::atomic(
            &preference_path(s, &self.config.id)?,
            mode.value().as_bytes(),
        )
    }
    pub fn for_normal_launch(mut self, s: &Store) -> Result<Self> {
        use runtime::Runtime;
        if !popup_trial_eligible(&self.config.options) {
            return self.select_session_runtime(s, None);
        }
        let target = Runtime::Return.build().root(s);
        let classic = Runtime::Classic.build().root(s);
        let mut current = None;
        for entry in fs::read_dir("/proc")? {
            let entry = entry?;
            if entry.file_name().as_bytes().iter().all(u8::is_ascii_digit)
                && let Some((id, path)) = session_identity(&entry.path(), &s.data)
                && id == self.config.id
            {
                ensure!(
                    (path == self.runtime || path == target || path == classic)
                        && current.as_ref().is_none_or(|p| p == &path),
                    "다른 시험판이 실행 중입니다. 기존 세션을 유지했습니다"
                );
                current = Some(path);
            }
        }
        let wanted =
            return_preference(s, &self.config.id).filter(|m| m.supported(&self.config.options));
        if current
            .as_ref()
            .map_or(wanted.is_some(), |p| p == &target || p == &classic)
        {
            // A live Wine tree always wins. A cold start can prefer the icon-only
            // variant. Missing or damaged optional files must not prevent launch.
            let cold_classic = current.is_none()
                && classic.is_dir()
                && crate::icon::classic(&s.data.join("icons")).is_some();
            let mut selected = if current.as_ref() == Some(&classic) || cold_classic {
                Runtime::Classic
            } else {
                Runtime::Return
            };
            let mut verified = selected.build().verify(s, false);
            if cold_classic && verified.is_err() {
                runtime::stopped(&classic)?;
                report!("기본 아이콘용 모듈 검증 실패. 기존 KTN17을 사용합니다.");
                selected = Runtime::Return;
                verified = selected.build().verify(s, false);
            }
            match verified {
                Ok(path) => {
                    self.runtime = path;
                    self.config.options.runtime = selected;
                    self.basic_loop = wanted == Some(ReturnMode::Basic);
                }
                Err(e) if current.is_none() => {
                    runtime::stopped(&target)?;
                    report!("KTN17 검증 실패. 저장된 KTN13 사용. {e}");
                }
                Err(e) => return Err(e),
            }
        }
        self.select_session_runtime(s, None)
    }
    // Keep the existing receipt immutable. Both runtimes share a Wine base,
    // PE modules and prefix format. The X11 driver is a separate Unix module.
    // Never mix loaders within a running prefix, including on a second launch.
    pub fn select_session_runtime(
        mut self,
        s: &Store,
        trial: Option<runtime::Runtime>,
    ) -> Result<Self> {
        use runtime::Runtime;
        let options = &self.config.options;
        if let Some(rt) = trial {
            ensure!(
                matches!(rt, Runtime::Present | Runtime::Dropdown | Runtime::Return),
                "알 수 없는 팝업 시험 요청입니다"
            );
            if matches!(rt, Runtime::Dropdown | Runtime::Return) {
                ensure!(
                    gnome_wayland(
                        &env::var("XDG_SESSION_TYPE").unwrap_or_default(),
                        &env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
                    ),
                    "이 시험판은 GNOME Wayland의 XWayland에서만 지원합니다"
                );
            }
        }
        let expected = if let Some(rt) = trial {
            rt.build().root(s)
        } else {
            self.runtime.clone()
        };
        for entry in fs::read_dir("/proc")? {
            let entry = entry?;
            if entry.file_name().as_bytes().iter().all(u8::is_ascii_digit)
                && incompatible_session(&entry.path(), &s.data, &self.config.id, &expected)
            {
                bail!(
                    "같은 프로필의 다른 Wine 버전이 실행 중입니다. 현재 창은 그대로 유지했습니다. 다른 버전은 기존 앱 정상 종료 후 사용할 수 있습니다"
                );
            }
        }
        let Some(rt) = trial else {
            return Ok(self);
        };
        let candidate = rt.build();
        ensure!(
            popup_trial_eligible(options),
            "일회성 팝업 시험은 KTN13의 X11 OpenGL 프로필에서만 지원합니다"
        );
        runtime::stopped(&self.runtime)?;
        let path = candidate.verify(s, true)?;
        runtime::stopped(&path)?;
        self.runtime = path;
        self.config.options.runtime = rt;
        Ok(self)
    }
    pub fn launch_once(&self, app: &App, mode: Once) -> Result<Observed> {
        // The caller holds the transaction and profile locks. Keep the
        // verified settings immutable and never mix graphics in a live prefix.
        let state = self.state(app)?;
        let (profile, description) = self.temporary_profile(&state, mode)?;
        report!("이번 실행만 {description} 적용. 저장된 프로필은 유지합니다.");
        profile.launch(app, None)
    }
    fn temporary_profile(&self, state: &Running, mode: Once) -> Result<(Self, &'static str)> {
        ensure!(
            self.config.options.runtime.tuned() && self.config.options.driver == Driver::X11,
            "일시 변경은 전용 X11 런타임에서만 지원합니다"
        );
        ensure!(
            !state.server && !state.ui && state.instances == 0,
            "전용 환경이 사용 중입니다. 해당 카카오톡을 정상 종료한 뒤 잠시 후 다시 시도하세요"
        );
        let mut config = self.config.clone();
        let description = mode.apply(&mut config.options)?;
        Ok((
            Self {
                root: self.root.clone(),
                prefix: self.prefix.clone(),
                runtime: self.runtime.clone(),
                basic_loop: false,
                config,
            },
            description,
        ))
    }
    pub fn launch(&self, app: &App, link: Option<&str>) -> Result<Observed> {
        self.launch_mode(app, link, false)
    }
    pub fn launch_response(&self, app: &App) -> Result<Observed> {
        self.response_command(app)?;
        self.launch_mode(app, None, true)
    }
    fn launch_mode(&self, app: &App, link: Option<&str>, response: bool) -> Result<Observed> {
        self.config.options.driver.display()?;
        let begin = Instant::now();
        let first = self.state(app)?;
        ensure!(
            !response || (!first.ui && !first.server && first.instances == 0),
            "비교 모드는 전용 앱과 서버가 종료된 뒤에만 사용할 수 있습니다"
        );
        let normal = link.is_none() && !response;
        let driver = self.config.options.driver;
        // The first focus attempt doubles as the probe on the healthy path.
        let initial = if normal && first.pending(driver).is_none() {
            Some(self.window(app, true)?)
        } else {
            None
        };
        let mut waiting = first.server_only();
        let mut existing = if normal
            && (waiting
                || (first.ui
                    && first.instances == 1
                    && initial.is_none_or(|w| w.0 == 0 || (!w.responsive() && !w.multiple()))))
        {
            waiting = true;
            report!("기존 카카오톡 종료 또는 창 복구를 최대 60초 기다립니다.");
            let since = Instant::now();
            await_handoff(
                self.config.options.driver,
                || self.state(app),
                || self.window(app, false),
                || {
                    thread::sleep(Duration::from_millis(250));
                    since.elapsed() < Duration::from_secs(60)
                },
            )?
        } else {
            settle_launch(
                first,
                || {
                    thread::sleep(Duration::from_millis(250));
                    self.state(app)
                },
                || begin.elapsed() < Duration::from_secs(7),
            )?
        };
        if waiting {
            // Revalidate after an updater or delayed shutdown. Never treat a
            // disappearing UI alone as proof that a new client can start.
            self.verify_files()?;
            let fresh = self.app()?;
            ensure!(
                fresh.ui == app.ui && fresh.work == app.work && fresh.win_path == app.win_path,
                "대기 중 실행 대상이 변경됐습니다. verify로 다시 확인하세요"
            );
            let was_idle = !existing.ui;
            existing = self.state(app)?;
            ensure!(
                was_idle != existing.ui,
                "대기 중 실행 상태가 변경됐습니다. 잠시 후 다시 시도하세요"
            );
            if was_idle {
                profile_idle(self)?;
            }
            ensure!(
                !existing.server_only(),
                "전용 서버 상태가 변경되어 재실행을 보류했습니다"
            );
        }
        if existing.ui {
            if let Some(reason) = existing.pending(self.config.options.driver) {
                bail!("기존 UI 상태 · {reason}. 두 번째 실행을 중단했습니다")
            }
            if link.is_none() {
                // Never re-execute a hidden client. A second startup can silently
                // do nothing. Recheck the window after asynchronous activation.
                let mut w = match initial {
                    Some(w) if !waiting => w,
                    _ => self.window(app, true)?,
                };
                if w.ready() && (w.foreground() || w.multiple()) {
                    return self.observe(app, w, begin);
                }
                if w.requested_tray() || w.minimized() && !w.multiple() || w.ready() {
                    for _ in 0..8 {
                        thread::sleep(Duration::from_millis(90));
                        w = self.window(app, false)?;
                        if w.ready() && w.foreground() {
                            break;
                        }
                        if w.0 != 0 && !w.responsive() {
                            break;
                        }
                    }
                }
                if w.ready() {
                    return self.observe(app, w, begin);
                }
                if w.0 == 0 {
                    bail!(
                        "기존 UI는 실행 중이지만 대상 창을 확인하지 못했습니다. 두 번째 실행을 중단했습니다"
                    )
                }
                ensure!(
                    w.responsive(),
                    "기존 창이 응답하지 않습니다. 강제 종료하지 않았습니다"
                );
                if w.multiple() {
                    bail!("기존 창이 여러 개입니다. 원하시는 카카오톡 창을 직접 선택하세요")
                }
                bail!(
                    "앱이 숨겨져 있거나 최소화되어 있습니다. 트레이에서 카카오톡 열기를 선택하세요"
                )
            }
        }
        if !existing.ui && self.config.options.runtime.tuned() {
            self.session_settings()?;
        }
        if waiting && !existing.ui {
            let latest = self.state(app)?;
            ensure!(
                !latest.ui && latest.instances == 0,
                "대기 중 기존 앱이 복귀하여 추가 실행을 중단했습니다"
            );
        }
        let mut child = self.start(app, link, response)?;
        let launched = Instant::now();
        let mut last = Window(0);
        let mut exit = None;
        let mut attempts = 0;
        while launched.elapsed() < Duration::from_secs(75) {
            thread::sleep(Duration::from_millis(if attempts < 4 { 450 } else { 950 }));
            attempts += 1;
            if exit.is_none() {
                exit = child.try_wait()?
            }
            let r = self.state(app)?;
            if !r.ui {
                if let Some(status) = exit
                    && attempts >= 4
                {
                    bail!("UI 프로세스가 창이 표시되기 전에 종료되었습니다 ({status})")
                }
                continue;
            }
            if r.pending(self.config.options.driver).is_some() {
                continue;
            }
            last = self.window(app, false)?;
            if last.ready() {
                thread::sleep(Duration::from_millis(350));
                last = self.window(app, false)?;
                if last.ready() {
                    return self.observe(app, last, begin);
                }
            }
            if last.visible() && !last.responsive() && attempts >= 12 {
                break;
            }
            if existing.ui && attempts >= 7 && !last.visible() {
                break;
            }
        }
        let current = self.state(app)?;
        let reason = current.incomplete(self.config.options.driver, last);
        bail!(
            "시작 확인 중단 ({}초) · {reason}. 트레이나 설치 알림을 확인하세요. 강제 종료하거나 다시 실행하지 않았습니다",
            begin.elapsed().as_secs()
        )
    }
    fn observe(&self, app: &App, window: Window, begin: Instant) -> Result<Observed> {
        let r = self.state(app)?;
        ensure!(
            r.pending(self.config.options.driver).is_none(),
            "전용 서버·UI·드라이버·Qt 재확인 실패 (서버={} UI={} 드라이버={} Qt={})",
            r.server,
            r.instances,
            r.graphics.map_or("확인 불가", |d| d.name()),
            r.qt_platform
        );
        Ok(Observed {
            running: r,
            window,
            elapsed: begin.elapsed(),
        })
    }
    fn initialize(&self) -> Result<()> {
        self.checked(&["wineboot", "-u"], 180)?;
        self.install_assets()?;
        self.checked(&["reg", "import", r"C:\KTNSettings.reg"], 45)?;
        self.settle()?;
        fs::remove_file(self.prefix.join("drive_c/KTNSettings.reg"))?;
        self.verify_files()
    }
    fn installer(&self, s: &Store, sealed: &Path) -> Result<()> {
        let setup = self.prefix.join("drive_c/KakaoTalk_Setup.exe");
        store::copy_new(sealed, &setup, 160 * MIB)?;
        auth::trusted(s, &setup, auth::SETUP)?;
        app::expected(&setup, 32, auth::VERSION)?;
        report!("공식 설치를 시작합니다. 현재 사용자 설치 안내가 보이면 내용을 확인해 주세요.");
        // This switch was verified on the exact pinned installer, not inferred
        // from the file extension, the old project or an arbitrary newer build.
        store::check(&setup, auth::SETUP)?;
        let result = self.checked(&[r"C:\KakaoTalk_Setup.exe", "/S"], 900);
        if result.is_ok() {
            fs::remove_file(&setup)?;
        }
        result?;
        self.checked(
            &[
                "reg",
                "delete",
                &format!("HKCU\\{}", app::AUTO),
                "/v",
                "Talk",
                "/f",
            ],
            45,
        )?;
        self.settle()?;
        Ok(())
    }
}
pub fn install(
    s: &Store,
    id: &str,
    options: Options,
    installer: &Path,
    deb: Option<&Path>,
    progress: &mut Progress,
) -> Result<Observed> {
    options.validate()?;
    progress.report(4, "필수 도구와 디스크 공간을 확인합니다");
    runtime::prerequisites()?;
    options.driver.display()?;
    store::valid_id(id)?;
    ensure!(
        !s.data.join("profiles").join(id).try_exists()?,
        "같은 이름의 프로필이 이미 있습니다. 기존 프로필은 보존합니다"
    );
    store::space(
        &s.data,
        if options.runtime.build().root(s).exists() {
            3000
        } else {
            5300
        },
    )?;
    let tmp = Scratch::new(&s.data)?;
    progress.report(10, "카카오 설치 파일의 서명과 무결성을 확인합니다");
    let sealed = tmp.0.join("KakaoTalk_Setup.exe");
    store::copy_new(installer, &sealed, 160 * MIB)?;
    auth::trusted(s, &sealed, auth::SETUP)?;
    app::expected(&sealed, 32, auth::VERSION)?;
    report!(
        "공식 설치기 {} (x86) 서명·시각·무결성 확인 완료",
        auth::VERSION
    );
    progress.report(
        20,
        "전용 Wine을 준비합니다. 처음에는 다운로드에 시간이 걸립니다",
    );
    let runtime = options.runtime.build().prepare(s, deb)?;
    progress.report(49, "새 환경과 별도 Windows 글꼴을 설정합니다");
    let p = Profile::begin(s, id, options, runtime)?;
    report!("새 전용 환경 {id} 준비 중");
    p.initialize().context("새 환경 초기화 실패")?;
    progress.report(68, "공식 설치기에서 사용자 설치 안내가 뜨면 확인해 주세요");
    p.installer(s, &sealed)
        .context("공식 설치에 실패했습니다. 다른 프로필은 변경하지 않았습니다")?;
    progress.report(86, "설치된 앱과 Qt 파일, 등록 정보를 대조합니다");
    drop(tmp);
    p.verify_files()?;
    let app = p.app()?;
    auth::trusted(s, &app.ui, auth::UI)?;
    report!(
        "시작 대상 및 작업 폴더 검증 완료. KakaoTalkUI x64, Qt {}",
        auth::QT
    );
    progress.report(94, "로그인 창의 표시와 응답을 확인합니다");
    let obs = p.launch(&app, None)?;
    p.finish(s)?;
    crate::icon::on_ready(s, &app.ui);
    progress.close();
    Ok(obs)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_profile(options: Options) -> Profile {
        let root = env::temp_dir().join("ktn-command-test");
        Profile {
            prefix: root.join("prefix"),
            runtime: root.join("runtime"),
            basic_loop: false,
            root,
            config: crate::profile::Manifest::new("test", options),
        }
    }
    #[test]
    fn trial_only_supports_the_verified_default_graphics_path() {
        use runtime::Runtime;
        for runtime in [
            Runtime::Tuned,
            Runtime::Popup,
            Runtime::Present,
            Runtime::Dropdown,
            Runtime::Stable,
            Runtime::Candidate,
        ] {
            for driver in [Driver::X11, Driver::Wayland] {
                for rendering in [
                    Rendering::OpenGl,
                    Rendering::Compatible,
                    Rendering::Native,
                    Rendering::Software,
                ] {
                    let opts = Options {
                        runtime,
                        driver,
                        rendering: rendering.clone(),
                        ..Options::default()
                    };
                    assert_eq!(
                        popup_trial_eligible(&opts),
                        matches!(
                            (runtime, driver, rendering),
                            (Runtime::Tuned, Driver::X11, Rendering::OpenGl)
                        )
                    );
                }
            }
        }
    }

    #[test]
    fn different_trial_paths_and_orphan_loaders_do_not_mix() {
        use std::os::unix::fs::symlink;
        let (_guard, s) = store::fixture();
        let pid = &s.cache;
        let current = runtime::Runtime::Present.build().root(&s);
        let previous = s.data.join("runtimes/wine-12.0-rc2-ktn15-test-14397c90");
        let stat = format!("20 (wine) S {}326 0", "0 ".repeat(18));
        fs::write(pid.join("stat"), &stat).unwrap();
        let env = format!("WINEPREFIX={}/profiles/test/prefix\0", s.data.display());
        fs::write(pid.join("environ"), &env).unwrap();
        for bin in [
            "bin/wine",
            "bin/wineserver",
            "lib/wine/x86_64-unix/wine",
            "lib/wine/x86_64-unix/wine-preloader",
        ] {
            symlink(previous.join(bin), pid.join("exe")).unwrap();
            assert!(incompatible_session(pid, &s.data, "test", &current));
            assert!(!incompatible_session(pid, &s.data, "test", &previous));
            assert!(!incompatible_session(pid, &s.data, "other", &current));
            assert_eq!(
                other_profile(pid, &s.data, "other").as_deref(),
                Some("test")
            );
            fs::remove_file(pid.join("exe")).unwrap();
        }
        for file in [
            "bin/wine-old",
            "bin/helper",
            "usr/bin/wine",
            "lib/wine/x86_64-unix/not-wine",
        ] {
            symlink(previous.join(file), pid.join("exe")).unwrap();
            assert_eq!(session_identity(pid, &s.data), None);
            fs::remove_file(pid.join("exe")).unwrap();
        }
        symlink(current.join("bin/wine"), pid.join("exe")).unwrap();
        fs::write(pid.join("stat"), "").unwrap();
        assert_eq!(session_identity(pid, &s.data), None);
        fs::write(pid.join("stat"), stat).unwrap();
        fs::remove_file(pid.join("environ")).unwrap();
        assert_eq!(session_identity(pid, &s.data), None);
    }

    #[test]
    fn preference_pins_only_the_reviewed_build_and_falls_back_if_missing() {
        let (_guard, s) = store::fixture();
        let path = preference_path(&s, "test").unwrap();
        assert!(preference_path(&s, "../other").is_err());
        assert_eq!(return_preference(&s, "test"), None);
        store::atomic(&path, b"wine-12.0-rc2-ktn17-test-old").unwrap();
        assert_eq!(return_preference(&s, "test"), None);
        store::atomic(&path, runtime::Runtime::Return.build().id.as_bytes()).unwrap();
        assert_eq!(return_preference(&s, "test"), Some(ReturnMode::Standard));
        store::atomic(&path, b"wine-12.0-rc2-ktn17-test-old+basic").unwrap();
        assert_eq!(return_preference(&s, "test"), None);
        store::atomic(&path, ReturnMode::Basic.value().as_bytes()).unwrap();
        assert_eq!(return_preference(&s, "test"), Some(ReturnMode::Basic));
        assert_eq!(return_preference(&s, "other"), None);
        let p = test_profile(Options::default())
            .for_normal_launch(&s)
            .unwrap();
        assert_eq!(p.config.options.runtime, runtime::Runtime::Tuned);
        clear_return(&s, "test").unwrap();
        assert_eq!(return_preference(&s, "test"), None);
        assert!(!p.basic_loop);
        assert!(p.prefer_return(&s, ReturnMode::Standard).is_err());
        assert!(p.prefer_return(&s, ReturnMode::Basic).is_err());
        assert_eq!(return_preference(&s, "test"), None);
    }
    #[test]
    fn popup_trial_is_explicit_and_fails_closed_before_startup() {
        let (_guard, s) = store::fixture();
        let opts = Options::default();
        let normal = test_profile(opts.clone())
            .select_session_runtime(&s, None)
            .unwrap();
        assert_eq!(normal.config.options.runtime, runtime::Runtime::Tuned);
        for (rt, driver, render) in [
            (runtime::Runtime::Tuned, Driver::X11, Rendering::OpenGl),
            (runtime::Runtime::Tuned, Driver::Wayland, Rendering::OpenGl),
            (runtime::Runtime::Tuned, Driver::X11, Rendering::Compatible),
            (runtime::Runtime::Popup, Driver::X11, Rendering::OpenGl),
        ] {
            let profile = test_profile(Options {
                runtime: rt,
                driver,
                rendering: render,
                ..opts.clone()
            });
            assert!(
                profile
                    .select_session_runtime(&s, Some(runtime::Runtime::Present))
                    .is_err()
            );
        }
        for rt in [
            runtime::Runtime::Dropdown,
            runtime::Runtime::Tuned,
            runtime::Runtime::Popup,
            runtime::Runtime::Stable,
            runtime::Runtime::Candidate,
        ] {
            assert!(
                test_profile(Options::default())
                    .select_session_runtime(&s, Some(rt))
                    .is_err()
            );
            assert!(!rt.build().root(&s).exists());
        }
        assert!(!runtime::Runtime::Present.build().root(&s).exists());
    }

    #[test]
    fn detect_other_profile_only_inside_this_runtime_store() {
        use std::os::unix::fs::symlink;
        let (_guard, s) = store::fixture();
        let pid = &s.cache;
        let server = s.data.join("runtimes/wine-12-test/bin/wineserver");
        symlink(&server, pid.join("exe")).unwrap();
        let stat = format!("20 (wineserver) S {}325 0", "0 ".repeat(18));
        fs::write(pid.join("stat"), stat).unwrap();
        let key = |part: &str| {
            fs::write(
                pid.join("environ"),
                format!("LANG=C\0WINEPREFIX={}/{}\0", s.data.display(), part),
            )
            .unwrap();
            other_profile(pid, &s.data, "one")
        };
        assert_eq!(key("profiles/two/prefix").as_deref(), Some("two"));
        let other = s.data.join("runtimes/wine-new");
        assert!(incompatible_session(pid, &s.data, "two", &other));
        assert!(!incompatible_session(pid, &s.data, "one", &other));
        assert!(!incompatible_session(
            pid,
            &s.data,
            "two",
            &s.data.join("runtimes/wine-12-test")
        ));
        for x in [
            "profiles/one/prefix",
            "profiles/two/prefix-copy",
            "profiles/../prefix",
            "profiles/two/unused/prefix",
            "different/two/prefix",
        ] {
            assert_eq!(key(x), None)
        }
        fs::remove_file(pid.join("exe")).unwrap();
        symlink("/usr/bin/wineserver", pid.join("exe")).unwrap();
        assert_eq!(key("profiles/two/prefix"), None);
    }
    #[test]
    fn pid_reuse_or_exec_cannot_publish_partial_results() {
        use std::os::unix::fs::symlink;
        let (_guard, fixture) = store::fixture();
        let pid = fixture.cache;
        let runtime = Path::new("/dedicated Wine");
        let exe = runtime.join("lib/wine/x86_64-unix/wine-preloader");
        let server = runtime.join("bin/wineserver");
        let dest = pid.join("exe");
        symlink(&exe, &dest).unwrap();
        let key = b"WINEPREFIX=/dedicated/prefix";
        let app = App {
            ui: "/dedicated/prefix/Program Files/KakaoTalkUI.exe".into(),
            work: pid.clone(),
            win_path: String::new(),
        };
        let stat = format!("1 (test (32) name) S {}123456 0", "0 ".repeat(18));
        fs::write(pid.join("stat"), stat).unwrap();
        assert_eq!(birth(&pid), Some(123456));
        let maps = format!(
            "0-1 r-xp 000 0:1 1 {}\n2-3 r-xp 000 0:2 2 {}/lib/wine/x86_64-unix/winex11.so\n",
            app.ui.display(),
            runtime.display()
        );
        fs::write(pid.join("maps"), &maps).unwrap();
        fs::write(pid.join("environ"), b"WINEPREFIX=/dedicated/prefix-other\0").unwrap();
        let read = || process_sample(&pid, runtime, key, Some(&app), birth);
        assert!(read().is_none());
        fs::write(pid.join("environ"), key).unwrap();
        let r = read().unwrap();
        assert!(r.ui && !r.server && r.instances == 1 && r.graphics == Some(Driver::X11));
        assert!(!r.qt_platform);
        for (module, loaded) in [
            (app.work.join(app::QWINDOWS), true),
            (app.work.join("bin/qwindows.dll"), false),
            (
                app.work.join("Qt6/plugins/platforms/qwindows.dll.old"),
                false,
            ),
            (app.work.join("other").join(app::QWINDOWS), false),
        ] {
            let candidate = format!("{maps}4-5 r-xp 000 0:3 3 {}\n", module.display());
            fs::write(pid.join("maps"), candidate).unwrap();
            assert_eq!(read().unwrap().qt_platform, loaded);
        }
        fs::write(pid.join("maps"), &maps).unwrap();
        let mut times = [123456, 123457].into_iter();
        assert!(process_sample(&pid, runtime, key, Some(&app), |_| times.next()).is_none());
        fs::write(
            pid.join("maps"),
            maps.replace("/dedicated/prefix", "/other /dedicated/prefix"),
        )
        .unwrap();
        assert!(read().is_none());
        fs::write(pid.join("maps"), maps).unwrap();
        let mut i = 0;
        let sample = process_sample(&pid, runtime, key, Some(&app), |_| {
            i += 1;
            if i == 2 {
                fs::remove_file(&dest).unwrap();
                symlink(&server, &dest).unwrap();
            }
            Some(123456)
        });
        assert!(sample.is_none());
        let r = read().unwrap();
        assert!(r.server && !r.ui && r.instances == 0);
    }
    fn running_ui() -> Running {
        Running {
            server: true,
            ui: true,
            instances: 1,
            graphics: Some(Driver::X11),
            qt_platform: true,
        }
    }

    #[test]
    fn handoff_waits_for_ui_server_and_three_consecutive_idle_samples() {
        let mut tick = 0;
        let mut probes = 0;
        let end = await_handoff(
            Driver::X11,
            || {
                tick += 1;
                Ok(match tick {
                    1..=187 => running_ui(),
                    188 | 189 | 192 => Running {
                        server: true,
                        ..Running::default()
                    },
                    _ => Running::default(),
                })
            },
            || {
                probes += 1;
                Ok(Window(0))
            },
            || true,
        )
        .unwrap();
        assert!(!end.ui && !end.server);
        assert_eq!((tick, probes), (195, 6));
    }

    #[test]
    fn handoff_reuses_a_returning_window_instead_of_starting_another_client() {
        for value in [3, 10, 19] {
            let mut tick = 0;
            let mut windows = [Window(0), Window(1), Window(value)].into_iter();
            let end = await_handoff(
                Driver::X11,
                || {
                    tick += 1;
                    Ok(running_ui())
                },
                || Ok(windows.next().unwrap()),
                || true,
            )
            .unwrap();
            assert!(end.ui && end.server && tick == 14);
        }
    }

    #[test]
    fn handoff_fails_closed_on_timeout_probe_error_or_multiple_instances() {
        for mode in 0..5 {
            let mut ticks = 0;
            let outcome = await_handoff(
                Driver::X11,
                || match mode {
                    0 => Ok(running_ui()),
                    1 => Ok(Running {
                        server: true,
                        ..Running::default()
                    }),
                    2 => Ok(Running {
                        instances: 2,
                        ..running_ui()
                    }),
                    3 => bail!("sample"),
                    _ => Ok(running_ui()),
                },
                || {
                    if mode == 4 {
                        bail!("window")
                    } else {
                        Ok(Window(0))
                    }
                },
                || {
                    ticks += 1;
                    ticks <= 240
                },
            );
            assert!(outcome.is_err());
            assert_eq!(ticks, [241, 241, 1, 1, 2][mode]);
        }
    }
    #[test]
    fn a_lingering_server_never_starts_a_second_client() {
        let orphan = || Running {
            server: true,
            ..Running::default()
        };
        let visible = || Running {
            server: true,
            ui: true,
            instances: 1,
            graphics: Some(Driver::X11),
            qt_platform: true,
        };
        let idle = settle_launch(Running::default(), || unreachable!(), || unreachable!()).unwrap();
        assert!(!idle.ui && !idle.server);
        let ready = settle_launch(visible(), || unreachable!(), || unreachable!()).unwrap();
        assert!(ready.ui);
        let mut states = [orphan(), Running::default()].into_iter();
        let done = settle_launch(orphan(), || Ok(states.next().unwrap()), || true).unwrap();
        assert!(!done.ui && !done.server && states.next().is_none());
        let started = settle_launch(orphan(), || Ok(visible()), || true).unwrap();
        assert!(started.ui && started.instances == 1);
        let mut checks = 0;
        let pending = settle_launch(
            orphan(),
            || Ok(orphan()),
            || {
                checks += 1;
                checks <= 3
            },
        );
        assert!(pending.unwrap_err().to_string().contains("보류"));
        assert_eq!(checks, 4);
        assert!(settle_launch(orphan(), || bail!("probe failed"), || true).is_err());
    }
    #[test]
    fn inspect_only_one_ready_qt_platform_in_the_expected_backend() {
        for driver in [Driver::X11, Driver::Wayland] {
            for ui in [false, true] {
                for server in [false, true] {
                    for qt_platform in [false, true] {
                        for graphics in [None, Some(Driver::X11), Some(Driver::Wayland)] {
                            for instances in 0..=2 {
                                let r = Running {
                                    ui,
                                    server,
                                    qt_platform,
                                    graphics,
                                    instances,
                                };
                                let ready = ui
                                    && server
                                    && qt_platform
                                    && instances == 1
                                    && graphics == Some(driver);
                                assert_eq!(r.pending(driver).is_none(), ready, "{r:?}");
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn starting_and_window_timeout_diagnostics_do_not_claim_success() {
        let x = Driver::X11;
        let mut r = Running::default();
        let none = Window(0);
        assert_eq!(r.incomplete(x, none), "설치된 UI 프로세스 미확인");
        r.ui = true;
        r.instances = 1;
        assert_eq!(r.incomplete(x, none), "전용 서버 미확인");
        r.server = true;
        assert!(r.incomplete(x, none).contains("드라이버"));
        r.graphics = Some(x);
        assert_eq!(r.incomplete(x, none), "Qt 창 모듈 준비 중 또는 미확인");
        r.qt_platform = true;
        assert_eq!(r.incomplete(x, none), "Qt 창 모듈 로드 후 일반 창 미확인");
        assert_eq!(r.incomplete(x, Window(1)), "창 응답 미확인");
        assert_eq!(r.incomplete(x, Window(1 | 2 | 16)), "최소화");
        assert_eq!(r.incomplete(x, Window(8 | 2)), "숨김");
        assert_eq!(
            r.incomplete(x, Window(1 | 2)),
            "창 표시 후 응답 재확인 실패"
        );
    }
    #[test]
    fn visible_alone_is_not_ready() {
        for bits in 0..128 {
            let w = Window(bits);
            assert_eq!(w.ready(), bits & 3 == 3 && bits & 16 == 0);
            assert_eq!(w.foreground(), bits & 4 != 0);
            assert_eq!(w.multiple(), bits & 32 != 0);
            assert_eq!(w.requested_tray(), bits & 64 != 0);
        }
    }
    #[test]
    fn diagnostics_separate_hiding_from_delayed_or_missing_window() {
        for (bits, state) in [
            (0, "대상 창 미확인"),
            (64, "대상 창 미확인"),
            (1, "창 응답 미확인"),
            (8, "창 응답 미확인"),
            (8 | 2, "숨김"),
            (1 | 2 | 16, "최소화"),
            (1 | 2, "표시"),
            (1 | 2 | 4, "표시 및 활성"),
            (1 | 2 | 32, "창 여러 개"),
        ] {
            assert_eq!(Window(bits).description(), state);
        }
    }
    #[test]
    fn delegation_requires_the_tested_compositor() {
        for desktop in ["GNOME", "ubuntu:GNOME", "gnome:GNOME"] {
            assert!(gnome_wayland("wayland", desktop));
            assert!(!gnome_wayland("x11", desktop));
        }
        for desktop in ["", "KDE", "FakeGNOME", "GNOME-Classic"] {
            assert!(!gnome_wayland("wayland", desktop));
        }
    }
    #[test]
    fn disabling_one_setting_keeps_all_other_choices_and_files() {
        let base = Options::default();
        let p = test_profile(base.clone());
        let baseline = p.config.clone();
        for (label, option) in [
            (
                "native-glyphs",
                Options {
                    native_glyphs: false,
                    ..base.clone()
                },
            ),
            (
                "animation",
                Options {
                    elapsed_animation: false,
                    ..base.clone()
                },
            ),
            (
                "opengl",
                Options {
                    rendering: Rendering::Compatible,
                    ..base.clone()
                },
            ),
            (
                "resize",
                Options {
                    resize: false,
                    ..base.clone()
                },
            ),
            (
                "dispatch",
                Options {
                    dispatch: false,
                    ..base.clone()
                },
            ),
            (
                "pacing",
                Options {
                    resize_pacing: false,
                    ..base.clone()
                },
            ),
            (
                "surface",
                Options {
                    surface_flush: false,
                    ..base.clone()
                },
            ),
            (
                "qt-timer",
                Options {
                    timer_by_id: false,
                    ..base.clone()
                },
            ),
            (
                "wm-resize",
                Options {
                    wm_resize: false,
                    ..base.clone()
                },
            ),
            (
                "round-tray",
                Options {
                    round_tray: false,
                    ..base.clone()
                },
            ),
            (
                "hangul-focus",
                Options {
                    hangul_focus: false,
                    hangul_order: false,
                    ..base.clone()
                },
            ),
            (
                "hangul-order",
                Options {
                    hangul_order: false,
                    ..base.clone()
                },
            ),
        ] {
            let choice = Once::without(label).unwrap();
            for live in [
                Running {
                    ui: true,
                    ..Running::default()
                },
                Running {
                    server: true,
                    ..Running::default()
                },
            ] {
                assert!(p.temporary_profile(&live, choice).is_err());
            }
            let candidate = p.temporary_profile(&Running::default(), choice);
            if matches!(
                choice,
                Once::WithoutWm | Once::WithoutTimer | Once::WithoutSurface | Once::WithoutPacing
            ) && !use_wm(&base)
            {
                assert!(candidate.is_err());
                continue;
            }
            let (tmp, _) = candidate.unwrap();
            let mut expected = baseline.clone();
            expected.options = option;
            assert_eq!(tmp.config, expected);
            assert_eq!(tmp.runtime, p.runtime);
            assert_eq!(tmp.prefix, p.prefix);
            assert_eq!(tmp.root, p.root);
            assert!(tmp.temporary_profile(&Running::default(), choice).is_err());
            assert_eq!(p.config, baseline);
        }
        let mut no_resize = base;
        no_resize.resize = false;
        assert!(Once::WithoutDispatcher.apply(&mut no_resize).is_err());
        assert!(Once::WithoutWm.apply(&mut no_resize).is_err());
    }
    #[test]
    fn safe_graphics_does_not_replace_the_verified_profile() {
        let p = test_profile(Options::default());
        let original = p.config.clone();
        for s in [
            Running {
                ui: true,
                ..Running::default()
            },
            Running {
                server: true,
                ..Running::default()
            },
            Running {
                instances: 1,
                ..Running::default()
            },
        ] {
            assert!(p.temporary_profile(&s, Once::SafeGraphics).is_err());
        }
        let (safe, _) = p
            .temporary_profile(&Running::default(), Once::SafeGraphics)
            .unwrap();
        assert_eq!(p.config, original);
        assert_eq!(p.prefix, safe.prefix);
        assert_eq!(p.runtime, safe.runtime);
        assert_eq!(p.config.fonts, safe.config.fonts);
        assert_eq!(safe.config.options.rendering, Rendering::Compatible);
        assert!(!safe.config.options.elapsed_animation);
        assert!(
            !safe.config.options.resize
                && !safe.config.options.dispatch
                && !safe.config.options.wm_resize
        );
        let app = App {
            ui: p.root.join("test.exe"),
            work: p.root.clone(),
            win_path: r"C:\Test\test.exe".into(),
        };
        let cmd = safe.app_command(&app, None).unwrap();
        for name in [
            "QML_DISABLE_DISTANCEFIELD",
            "QSG_USE_SIMPLE_ANIMATION_DRIVER",
            "KTN_QT_DISPATCH",
            "KTN_QT_TIMER",
            "KTN_QT_SURFACE_FLUSH",
            "KTN_QT_PACING",
            "KTN_QT_RESIZE",
            "KTN_QT_IMAGE",
            "KTN_QT_WM_RESIZE",
            "QSG_RHI_BACKEND",
            "KTN_TRAY_IMAGE",
        ] {
            assert!(!cmd.get_envs().any(|(k, _)| k == name));
        }
    }
    #[test]
    fn native_text_is_limited_to_the_tested_client_and_graphics_mode() {
        let base = Options::default();
        assert!(native_glyphs(&base));
        for mut option in [
            Options {
                native_glyphs: false,
                ..base.clone()
            },
            Options {
                rendering: Rendering::Compatible,
                ..base.clone()
            },
            Options {
                rendering: Rendering::Software,
                ..base.clone()
            },
            Options {
                rendering: Rendering::Native,
                ..base.clone()
            },
            Options {
                runtime: runtime::Runtime::Candidate,
                ..base.clone()
            },
            Options {
                driver: Driver::Wayland,
                ..base.clone()
            },
        ] {
            assert!(!native_glyphs(&option));
            assert!(Once::WithoutNativeGlyphs.apply(&mut option).is_err());
        }
        let mut fallback = base;
        Once::WithoutGl.apply(&mut fallback).unwrap();
        assert!(!native_glyphs(&fallback));
    }

    #[test]
    fn pacing_is_exclusive_to_scoped_opengl_resize() {
        let base = Options::default();
        assert!(base.resize_pacing);
        assert_eq!(resize_pacing(&base), use_wm(&base));
        for mut opt in [
            Options {
                resize_pacing: false,
                ..base.clone()
            },
            Options {
                rendering: Rendering::Compatible,
                ..base.clone()
            },
            Options {
                resize: false,
                ..base.clone()
            },
            Options {
                wm_resize: false,
                ..base.clone()
            },
            Options {
                driver: Driver::Wayland,
                ..base.clone()
            },
            Options {
                runtime: runtime::Runtime::Candidate,
                ..base.clone()
            },
        ] {
            assert!(!resize_pacing(&opt));
            assert!(Once::WithoutPacing.apply(&mut opt).is_err());
        }
        let mut fallback = base;
        Once::SafeGraphics.apply(&mut fallback).unwrap();
        assert!(!resize_pacing(&fallback));
    }
    #[test]
    fn surface_mode_is_exclusive_to_scoped_opengl_resize() {
        let base = Options::default();
        assert!(base.surface_flush);
        assert_eq!(surface_flush(&base), use_wm(&base));
        for mut option in [
            Options {
                surface_flush: false,
                ..base.clone()
            },
            Options {
                rendering: Rendering::Compatible,
                ..base.clone()
            },
            Options {
                resize: false,
                ..base.clone()
            },
            Options {
                wm_resize: false,
                ..base.clone()
            },
            Options {
                driver: Driver::Wayland,
                ..base.clone()
            },
            Options {
                runtime: runtime::Runtime::Candidate,
                ..base.clone()
            },
        ] {
            assert!(!surface_flush(&option));
            assert!(Once::WithoutSurface.apply(&mut option).is_err());
        }
        let mut fallback = base;
        Once::SafeGraphics.apply(&mut fallback).unwrap();
        assert!(!surface_flush(&fallback));
    }
    #[test]
    fn only_the_pinned_loader_and_settings_reach_wine() {
        let p = test_profile(Options::default());
        let c = p.command(false);
        assert_eq!(c.get_program(), p.runtime.join("bin/wine"));
        assert_eq!(
            p.command(true).get_program(),
            p.runtime.join("bin/wineserver")
        );
        let checks = |c: &Command, key: &str| {
            c.get_envs()
                .find(|v| v.0 == key)
                .and_then(|v| v.1)
                .map(|s| s.to_string_lossy().to_string())
        };
        assert_eq!(
            checks(&c, "WINEPREFIX").unwrap(),
            p.prefix.to_str().unwrap()
        );
        assert_eq!(
            checks(&c, "WINEQT_D3D_NO_VBLANK_THREAD").as_deref(),
            Some("1")
        );
        assert_eq!(checks(&c, "KTN_QT_RESIZE"), None);
        assert_eq!(checks(&c, "QSG_RHI_BACKEND").as_deref(), Some("opengl"));
        let gl = test_profile(Options {
            rendering: Rendering::OpenGl,
            ..Options::default()
        })
        .command(false);
        assert_eq!(checks(&gl, "QSG_RHI_BACKEND").as_deref(), Some("opengl"));
        assert_eq!(checks(&gl, "KTN_QT_RESIZE"), None);
        assert_eq!(checks(&c, "KTN_TRAY_IMAGE"), None);
        let app = App {
            ui: p.root.join("test.exe"),
            work: p.root.clone(),
            win_path: r"C:\Test\test.exe".to_string(),
        };
        let use_menu = p.app_command(&app, None).unwrap();
        assert_eq!(checks(&use_menu, "KTN_QT_POPUP_ALPHA"), None);
        let mut candidate = test_profile(Options {
            runtime: runtime::Runtime::Popup,
            ..Options::default()
        });
        assert_eq!(
            checks(
                &candidate.app_command(&app, None).unwrap(),
                "KTN_QT_POPUP_ALPHA"
            )
            .as_deref(),
            Some("1")
        );
        assert_eq!(
            checks(&candidate.command(false), "KTN_QT_POPUP_ALPHA"),
            None
        );
        candidate.config.options.rendering = Rendering::Compatible;
        assert_eq!(
            checks(
                &candidate.app_command(&app, None).unwrap(),
                "KTN_QT_POPUP_ALPHA"
            ),
            None
        );
        let trial = test_profile(Options {
            runtime: runtime::Runtime::Present,
            ..Options::default()
        });
        let direct = "KTN_QT_POPUP_DIRECT";
        assert_eq!(checks(&use_menu, direct), None);
        assert_eq!(checks(&trial.command(false), direct), None);
        assert_eq!(checks(&trial.command(true), direct), None);
        let fast = "KTN_QT_POPUP_FAST";
        assert_eq!(checks(&use_menu, fast), None);
        assert_eq!(checks(&trial.command(false), fast), None);
        assert_eq!(checks(&trial.command(true), fast), None);
        let menu_trial = test_profile(Options {
            runtime: runtime::Runtime::Dropdown,
            ..Options::default()
        });
        for flag in [direct, fast, "KTN_QT_POPUP_ALPHA"] {
            assert_eq!(checks(&menu_trial.command(true), flag), None);
            assert_eq!(checks(&menu_trial.command(false), flag), None);
            assert_eq!(
                checks(&menu_trial.app_command(&app, None).unwrap(), flag).as_deref(),
                Some("1")
            );
        }
        let ret = test_profile(Options {
            runtime: runtime::Runtime::Return,
            ..Options::default()
        });
        assert!(trial.response_command(&app).is_err());
        assert!(p.response_command(&app).is_err());
        let probe = ret.response_command(&app).unwrap();
        assert_eq!(checks(&probe, "QSG_RENDER_LOOP").as_deref(), Some("basic"));
        for cmd in [
            ret.command(true),
            ret.command(false),
            ret.app_command(&app, None).unwrap(),
        ] {
            assert_eq!(checks(&cmd, "QSG_RENDER_LOOP"), None);
        }
        let normal = ret.app_command(&app, None).unwrap();
        let envs = |cmd: &Command| {
            cmd.get_envs()
                .filter(|(k, _)| *k != "QSG_RENDER_LOOP")
                .map(|(k, v)| (k.to_os_string(), v.map(|x| x.to_os_string())))
                .collect::<Vec<_>>()
        };
        let mut saved = test_profile(ret.config.options.clone());
        saved.basic_loop = true;
        let dock = saved.app_command(&app, None).unwrap();
        let mut classic = test_profile(Options {
            runtime: runtime::Runtime::Classic,
            ..Options::default()
        });
        classic.basic_loop = true;
        let cmd = classic.app_command(&app, None).unwrap();
        assert!(cmd.get_envs().eq(dock.get_envs()));
        assert!(cmd.get_args().eq(dock.get_args()));
        assert!(classic.config.options.validate().is_err());
        assert!(dock.get_envs().eq(probe.get_envs()));
        assert!(dock.get_args().eq(probe.get_args()));
        let link = saved.app_command(&app, Some("kakaotalk://a")).unwrap();
        assert_eq!(checks(&link, "QSG_RENDER_LOOP").as_deref(), Some("basic"));
        assert_eq!(link.get_args().last().unwrap(), "kakaotalk://a");
        assert_eq!(checks(&saved.command(false), "QSG_RENDER_LOOP"), None);
        saved.config.options.elapsed_animation = false;
        assert!(saved.app_command(&app, None).is_err());
        assert_eq!(envs(&probe), envs(&normal));
        assert!(probe.get_args().eq(normal.get_args()));
        assert_eq!(checks(&ret.command(false), "KTN_QT_RETURN_FOCUS"), None);
        assert_eq!(
            checks(
                &trial.app_command(&app, None).unwrap(),
                "KTN_QT_RETURN_FOCUS"
            ),
            None
        );
        for key in [direct, fast, "KTN_QT_POPUP_ALPHA", "KTN_QT_RETURN_FOCUS"] {
            assert_eq!(
                checks(&ret.app_command(&app, None).unwrap(), key).as_deref(),
                Some("1")
            );
        }
        let app_test = trial.app_command(&app, None).unwrap();
        assert_eq!(checks(&app_test, fast).as_deref(), Some("1"));
        assert_eq!(checks(&app_test, direct).as_deref(), Some("1"));
        assert_eq!(
            checks(&app_test, "KTN_QT_POPUP_ALPHA").as_deref(),
            Some("1")
        );
        let safe = trial
            .temporary_profile(&Running::default(), Once::SafeGraphics)
            .unwrap()
            .0;
        assert_eq!(checks(&safe.app_command(&app, None).unwrap(), fast), None);
        let text_key = "QML_DISABLE_DISTANCEFIELD";
        assert_eq!(checks(&c, text_key), None);
        assert_eq!(checks(&p.command(true), text_key), None);
        assert_eq!(checks(&use_menu, text_key).as_deref(), Some("1"));
        for choice in [
            Once::WithoutNativeGlyphs,
            Once::WithoutGl,
            Once::SafeGraphics,
        ] {
            let reduced = p.temporary_profile(&Running::default(), choice).unwrap().0;
            assert_eq!(
                checks(&reduced.app_command(&app, None).unwrap(), text_key),
                None
            );
        }
        let animation_key = "QSG_USE_SIMPLE_ANIMATION_DRIVER";
        let surface_key = "KTN_QT_SURFACE_FLUSH";
        let pace_key = "KTN_QT_PACING";
        assert_eq!(checks(&c, pace_key), None);
        assert_eq!(checks(&p.command(true), pace_key), None);
        assert_eq!(
            checks(&use_menu, pace_key).is_some(),
            use_wm(&p.config.options)
        );
        if use_wm(&p.config.options) {
            let tmp = p
                .temporary_profile(&Running::default(), Once::WithoutPacing)
                .unwrap()
                .0;
            let app_cmd = tmp.app_command(&app, None).unwrap();
            assert_eq!(checks(&app_cmd, pace_key), None);
            assert_eq!(checks(&app_cmd, surface_key).as_deref(), Some("1"));
            assert_eq!(checks(&app_cmd, "KTN_QT_TIMER").as_deref(), Some("1"));
        }
        assert_eq!(checks(&c, surface_key), None);
        assert_eq!(checks(&p.command(true), surface_key), None);
        assert_eq!(
            checks(&use_menu, surface_key).is_some(),
            use_wm(&p.config.options)
        );
        if use_wm(&p.config.options) {
            let tmp = p
                .temporary_profile(&Running::default(), Once::WithoutSurface)
                .unwrap()
                .0;
            let app_cmd = tmp.app_command(&app, None).unwrap();
            assert_eq!(checks(&app_cmd, surface_key), None);
            assert_eq!(checks(&app_cmd, pace_key).as_deref(), Some("1"));
            assert_eq!(checks(&app_cmd, "KTN_QT_TIMER").as_deref(), Some("1"));
        }
        assert_eq!(checks(&c, animation_key), None);
        assert_eq!(checks(&p.command(true), animation_key), None);
        assert_eq!(checks(&use_menu, animation_key).as_deref(), Some("1"));
        assert_eq!(checks(&use_menu, "QT_QPA_UPDATE_IDLE_TIME"), None);
        assert_eq!(checks(&use_menu, "QSG_NO_VSYNC"), None);
        for (choice, expected) in [
            (Once::WithoutElapsed, None),
            (Once::WithoutResize, Some("1")),
            (Once::WithoutGl, Some("1")),
        ] {
            let tmp = p.temporary_profile(&Running::default(), choice).unwrap().0;
            let app_cmd = tmp.app_command(&app, None).unwrap();
            assert_eq!(checks(&app_cmd, animation_key).as_deref(), expected);
            if choice != Once::WithoutElapsed {
                assert_eq!(checks(&app_cmd, pace_key), None);
                assert_eq!(checks(&app_cmd, surface_key), None);
            }
        }
        assert_eq!(checks(&c, "KTN_HANGUL_IMAGE"), None);
        assert_eq!(checks(&c, "KTN_XIM_ORDER"), None);
        assert_eq!(checks(&use_menu, "KTN_XIM_ORDER").as_deref(), Some("1"));
        let prior = p
            .temporary_profile(&Running::default(), Once::WithoutHangulOrder)
            .unwrap()
            .0
            .app_command(&app, None)
            .unwrap();
        assert_eq!(checks(&prior, "KTN_XIM_ORDER"), None);
        assert_eq!(
            checks(&prior, "KTN_HANGUL_IMAGE").as_deref(),
            Some(app.win_path.as_str())
        );
        assert_eq!(
            checks(&use_menu, "KTN_HANGUL_IMAGE").as_deref(),
            Some(app.win_path.as_str())
        );
        let off = test_profile(Options {
            hangul_focus: false,
            hangul_order: false,
            ..Options::default()
        })
        .app_command(&app, None)
        .unwrap();
        assert_eq!(checks(&off, "KTN_HANGUL_IMAGE"), None);
        assert_eq!(checks(&off, "KTN_XIM_ORDER"), None);
        assert_eq!(
            checks(&off, "KTN_QT_IMAGE").as_deref(),
            Some(app.win_path.as_str())
        );
        assert_eq!(checks(&use_menu, "KTN_QT_RESIZE").as_deref(), Some("1"));
        assert_eq!(
            checks(&use_menu, "KTN_QT_IMAGE").as_deref(),
            Some(app.win_path.as_str())
        );
        assert_eq!(checks(&use_menu, "KTN_QT_DISPATCH").as_deref(), Some("1"));
        assert_eq!(
            checks(&use_menu, "KTN_QT_TIMER").is_some(),
            use_wm(&p.config.options)
        );
        for opt in [
            Options {
                timer_by_id: false,
                ..Options::default()
            },
            Options {
                dispatch: false,
                ..Options::default()
            },
            Options {
                wm_resize: false,
                ..Options::default()
            },
        ] {
            assert!(!timer_by_id(&opt));
            let app_cmd = test_profile(opt).app_command(&app, None).unwrap();
            assert_eq!(checks(&app_cmd, "KTN_QT_TIMER"), None);
        }
        assert_eq!(
            checks(&use_menu, "KTN_QT_WM_RESIZE").is_some(),
            use_wm(&p.config.options)
        );
        let no = test_profile(Options {
            resize: false,
            ..Options::default()
        })
        .app_command(&app, None)
        .unwrap();
        for key in [
            "KTN_QT_IMAGE",
            "KTN_QT_TIMER",
            "KTN_QT_SURFACE_FLUSH",
            "KTN_QT_PACING",
            "KTN_QT_RESIZE",
            "KTN_QT_WM_RESIZE",
            "KTN_QT_DISPATCH",
        ] {
            assert_eq!(checks(&no, key), None);
            assert_eq!(checks(&c, key), None);
        }
        let local = test_profile(Options {
            dispatch: false,
            wm_resize: false,
            ..Options::default()
        })
        .app_command(&app, None)
        .unwrap();
        assert_eq!(checks(&local, "KTN_QT_RESIZE").as_deref(), Some("1"));
        assert_eq!(checks(&local, "KTN_QT_WM_RESIZE"), None);
        assert_eq!(checks(&local, "KTN_QT_DISPATCH"), None);
        assert_eq!(
            checks(&use_menu, "KTN_TRAY_IMAGE").as_deref(),
            Some(app.win_path.as_str())
        );
        let square = test_profile(Options {
            round_tray: false,
            ..Options::default()
        });
        assert_eq!(
            checks(&square.app_command(&app, None).unwrap(), "KTN_TRAY_IMAGE"),
            None
        );
        for name in [
            "QT_D3D_NO_VBLANK_THREAD",
            "WINEQT_QUICK_BACKEND",
            "LD_PRELOAD",
            "WAYLAND_DISPLAY",
            "QSG_NO_VSYNC",
            "WINEPATH",
        ] {
            assert_eq!(checks(&c, name), None);
        }
        let opt = Options {
            resize: false,
            rendering: Rendering::Software,
            ..Options::default()
        };
        let sw = test_profile(opt).command(false);
        assert_eq!(
            checks(&sw, "WINEQT_QUICK_BACKEND").as_deref(),
            Some("software")
        );
        assert_eq!(checks(&sw, "KTN_QT_RESIZE"), None);
        assert_eq!(checks(&sw, "WINEQT_D3D_NO_VBLANK_THREAD"), None);
    }
}
