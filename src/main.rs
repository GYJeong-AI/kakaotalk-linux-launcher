// Status text is optional. Closing a diagnostic pipe must never panic or
// interrupt an installation, a rollback, or the handoff to the Windows UI.
macro_rules! report {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout().lock(), $($arg)*);
    }};
}

mod app;
mod auth;
mod diagnostics;
mod first_run;
mod icon;
mod profile;
mod registry;
mod repair;
mod runtime;
mod store;
mod ui;
mod web;
mod wine;
use anyhow::{Context, Result, bail, ensure};
use profile::{Options, Profile};
use runtime::{Driver, Runtime};
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
};
use store::Store;

const HELP: &str = "리눅스 카카오톡 런처 · 비공식 Ubuntu 실행기
  kakaotalk-linux-launcher                         첫 설치 또는 실행
  kakaotalk-linux-launcher setup                 공식 설치기 자동 다운로드 및 첫 실행
  kakaotalk-linux-launcher browser                 웹 브라우저 설정
  kakaotalk-linux-launcher icon-sync               공식 아이콘 등록 및 복구
  kakaotalk-linux-launcher doctor | list
  kakaotalk-linux-launcher check-installer FILE
  kakaotalk-linux-launcher prepare [--runtime 12.0-rc2-ktn13|12.0-rc2-ktn14-test|12.0-rc2-ktn15-test|12.0-rc2-ktn16-test|12.0-rc2-ktn17-test|12.0-rc2-ktn17-classic|12.0-rc2|11.0] [--wine-deb FILE]
  kakaotalk-linux-launcher repair-runtime [--runtime 12.0-rc2-ktn13|12.0-rc2-ktn14-test|12.0-rc2-ktn15-test|12.0-rc2-ktn16-test|12.0-rc2-ktn17-test|12.0-rc2-ktn17-classic|12.0-rc2|11.0] [--wine-deb FILE]
  kakaotalk-linux-launcher repair-assets [--profile NAME] [--with-config]
  kakaotalk-linux-launcher install --installer FILE [--profile NAME] [--driver x11|wayland]
       [--runtime 12.0-rc2-ktn13|12.0-rc2-ktn14-test|12.0-rc2-ktn15-test|12.0-rc2|11.0] [--wine-deb FILE] [--all-fonts] [--no-emoji] [--sdl]
       [--qt-render compatible|opengl|native|software] [--no-resize] [--square-tray]
       [--no-dispatch] [--no-wm-resize] [--no-qt-timer] [--no-surface] [--no-pacing] [--no-elapsed]
       [--no-native-glyphs]
  kakaotalk-linux-launcher run | status | verify [--profile NAME]
  kakaotalk-linux-launcher run --popup-test [--profile NAME]
  kakaotalk-linux-launcher run --return-test [--profile NAME]
  kakaotalk-linux-launcher run --response-test [--profile NAME]
  kakaotalk-linux-launcher prefer-response | prefer-ktn17 | prefer-ktn13
  kakaotalk-linux-launcher run --menu-test [--profile NAME]
  kakaotalk-linux-launcher run --safe-graphics [--profile NAME]
  kakaotalk-linux-launcher run --without opengl|native-glyphs|animation|resize|dispatch|wm-resize|qt-timer|surface|pacing|round-tray|hangul-focus|hangul-order [--profile NAME]
  kakaotalk-linux-launcher open-uri URI [--profile NAME]
  kakaotalk-linux-launcher select --profile NAME
  kakaotalk-linux-launcher rollback [--profile NAME]
  kakaotalk-linux-launcher resume --profile NAME
  kakaotalk-linux-launcher retry --profile NAME --installer FILE [--wine-deb FILE]

Wine은 전용 경로만 사용합니다. 설치·재시도는 항상 새 프로필을 만듭니다.
--safe-graphics는 종료된 전용 프로필을 이번 한 번만 D3D11과 기본 창 조절, 사각 메뉴로 시작합니다.
기본값은 ktn13입니다. ktn14-test, ktn15-test, ktn16-test는 시험용입니다.
--response-test는 종료 상태에서 KTN17과 Qt basic 렌더링을 한 번 사용합니다.
--return-test는 KTN17 포커스·EGL 시험판을 한 번 사용합니다.
prefer-response는 현재 프로필의 다음 일반 실행부터 KTN17과 Qt basic을 함께 사용합니다.
prefer-ktn17은 Qt basic 선택을 해제하고 검증한 KTN17만 사용합니다.
prefer-ktn13은 선택을 취소합니다. 세 명령 모두 앱을 실행하거나 종료하지 않습니다.
--menu-test는 준비된 ktn16-test를 GNOME Wayland에서만 한 번 사용합니다.
--popup-test는 준비된 ktn15-test를 종료 상태의 ktn13 X11 OpenGL 프로필에 한 번만 사용합니다.
--without은 이번 한 번만 항목 하나를 끕니다. 창 조절 전체를 끄면 하위 기능도 꺼집니다.
repair-runtime은 지정한 빌드의 전용 Wine만 재검증·복구합니다. 손상된 이전 폴더는 보존합니다.
repair-assets는 전용 환경을 종료한 뒤 글꼴, 글꼴 설정 파일, 창 점검 도구와 전용 입력·렌더링 모듈만 복구합니다.
설정까지 손상되면 repair-assets --profile NAME --with-config로 검증된 설정도 함께 복구합니다.
rollback은 전용 환경 종료 후 검증된 설정만 복구합니다. 카카오 앱·로그인·대화 데이터는 되돌리지 않습니다.";
const HOME_PAGE: &str = "https://www.kakaocorp.com/page/service/all";
#[derive(Default)]
struct Args {
    cmd: String,
    profile: Option<String>,
    installer: Option<PathBuf>,
    deb: Option<PathBuf>,
    uri: Option<String>,
    options: Options,
    gui: bool,
    once: Option<wine::Once>,
    with_config: bool,
}
fn parse(v: Vec<String>) -> Result<Args> {
    let mut a = Args::default();
    let mut args = v.into_iter();
    a.cmd = args.next().unwrap_or_else(|| "desktop".into());
    let mut seen = std::collections::BTreeSet::new();
    let install = a.cmd == "install";
    let prepare = install || matches!(a.cmd.as_str(), "prepare" | "repair-runtime");
    let retry = a.cmd == "retry";
    match a.cmd.as_str() {
        "setup" => {
            ensure!(args.next().is_none(), "자동 설치는 인수를 받지 않습니다");
            a.gui = true;
            return Ok(a);
        }
        "desktop" | "open-uri" => {
            a.gui = a.cmd == "desktop";
            if let Some(link) = args.next() {
                app::uri(&link)?;
                a.uri = Some(link)
            } else {
                ensure!(a.gui, "링크가 필요합니다");
            }
            if a.gui {
                ensure!(args.next().is_none(), "잘못된 실행 요청입니다");
                return Ok(a);
            }
        }
        "check-installer" => {
            a.installer = Some(PathBuf::from(args.next().context("설치기를 선택하세요")?));
        }
        "install" | "prepare" | "repair-runtime" | "resume" | "retry" | "list" | "run"
        | "icon-sync" | "browser" | "status" | "doctor" | "select" | "verify" | "rollback"
        | "prefer-response" | "prefer-ktn17" | "prefer-ktn13" | "repair-assets" | "--help"
        | "-h" | "--version" => {}
        _ => bail!("지원하지 않는 명령입니다. --help를 확인하세요"),
    }
    while let Some(s) = args.next() {
        ensure!(seen.insert(s.clone()), "중복 옵션입니다");
        let mut next = || args.next().context("옵션 값이 없습니다");
        match s.as_str() {
            "--profile"
                if matches!(
                    a.cmd.as_str(),
                    "install"
                        | "run"
                        | "resume"
                        | "retry"
                        | "verify"
                        | "status"
                        | "select"
                        | "rollback"
                        | "repair-assets"
                        | "open-uri"
                ) =>
            {
                let id = next()?;
                store::valid_id(&id)?;
                a.profile = Some(id)
            }
            "--installer" if install || retry => a.installer = Some(next()?.into()),
            "--wine-deb" if prepare || retry => a.deb = Some(next()?.into()),
            "--with-config" if a.cmd == "repair-assets" => a.with_config = true,
            "--runtime" if prepare => a.options.runtime = Runtime::parse(&next()?)?,
            "--driver" if install => a.options.driver = Driver::parse(&next()?)?,
            "--qt-render" if install => a.options.rendering = profile::Rendering::parse(&next()?)?,
            "--no-resize" if install => a.options.resize = false,
            "--no-pacing" if install => a.options.resize_pacing = false,
            "--no-native-glyphs" if install => a.options.native_glyphs = false,
            "--no-surface" if install => a.options.surface_flush = false,
            "--no-dispatch" if install => a.options.dispatch = false,
            "--no-qt-timer" if install => a.options.timer_by_id = false,
            "--no-elapsed" if install => a.options.elapsed_animation = false,
            "--no-wm-resize" if install => a.options.wm_resize = false,
            "--square-tray" if install => a.options.round_tray = false,
            "--all-fonts" if install => a.options.compact_fonts = false,
            "--no-emoji" if install => a.options.emoji = false,
            "--sdl" if install => a.options.controller_polling = true,
            "--response-test" if a.cmd == "run" && a.once.is_none() => {
                a.once = Some(wine::Once::ResponseTest)
            }
            "--return-test" if a.cmd == "run" && a.once.is_none() => {
                a.once = Some(wine::Once::ReturnTest)
            }
            "--menu-test" if a.cmd == "run" && a.once.is_none() => {
                a.once = Some(wine::Once::MenuTest)
            }
            "--popup-test" if a.cmd == "run" && a.once.is_none() => {
                a.once = Some(wine::Once::PopupTest)
            }
            "--safe-graphics" if a.cmd == "run" && a.once.is_none() => {
                a.once = Some(wine::Once::SafeGraphics)
            }
            "--without" if a.cmd == "run" && a.once.is_none() => {
                a.once = Some(wine::Once::without(&next()?)?)
            }
            _ => bail!("허용되지 않는 옵션입니다. --help를 확인하세요"),
        }
    }
    ensure!(
        !a.with_config || a.profile.is_some(),
        "설정 복구 시 --profile NAME을 명시하세요"
    );
    if install && a.options.driver == Driver::Wayland && a.options.runtime.tuned() {
        ensure!(
            !seen.contains("--runtime"),
            "Qt X11 수정판은 X11에서만 사용하세요"
        );
        a.options.runtime = Runtime::Candidate;
    }
    if install {
        if !a.options.runtime.tuned() && !seen.contains("--qt-render") {
            a.options.rendering = profile::Rendering::Native;
        }
        if !a.options.runtime.tuned() {
            a.options.round_tray = false;
            a.options.hangul_focus = false;
            a.options.hangul_order = false;
        }
        if !matches!(
            a.options.rendering,
            profile::Rendering::Compatible | profile::Rendering::OpenGl
        ) || !a.options.runtime.tuned()
        {
            a.options.resize = false;
            a.options.elapsed_animation = false;
        }
        a.options.validate()?;
    }
    Ok(a)
}
fn dialog(kind: &str, text: &str) -> Result<bool> {
    let mut prompt = Command::new("/usr/bin/zenity");
    if kind == "--question" {
        prompt.args(["--ok-label=확인", "--cancel-label=취소"]);
    } else {
        prompt.arg("--ok-label=확인");
    }
    Ok(prompt
        .args([
            kind,
            "--title=리눅스 카카오톡 런처",
            "--no-markup",
            "--width=440",
            "--text",
            text,
        ])
        .stdin(Stdio::null())
        .status()?
        .success())
}
fn list(s: &Store) -> Result<()> {
    let active = s.active().ok().flatten();
    for entry in fs::read_dir(s.data.join("profiles"))?.flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        if store::valid_id(&id).is_err() || !entry.file_type()?.is_dir() {
            continue;
        }
        let p = s.profile(&id)?;
        let status = if p.join("verified.json").is_file() {
            match store::read_json::<profile::Manifest>(&p.join("verified.json")) {
                Ok(m) if m.matches_build(&id) => {
                    if store::read_json::<profile::Manifest>(&p.join("profile.json"))
                        .is_ok_and(|working| working == m)
                    {
                        format!(
                            "검증 이력 있음 · {} · {} · Qt {} · 크기 조절 패치 {}",
                            m.options.runtime.build().id,
                            m.options.driver.name(),
                            m.options.rendering.name(),
                            m.options.resize
                        )
                    } else {
                        format!("설정 불일치 · rollback --profile {id}로 검증본 확인")
                    }
                }
                _ => "다른 빌드 또는 손상 · 실행 보류".to_owned(),
            }
        } else {
            "미완료".to_owned()
        };
        report!(
            "{} {id}  {status}",
            if active.as_deref() == Some(&id) {
                "*"
            } else {
                " "
            }
        );
    }
    Ok(())
}
fn selected(s: &Store, id: Option<String>) -> Result<String> {
    match id {
        Some(v) => Ok(v),
        None => s
            .active()?
            .context("선택한 프로필이 없습니다. install 또는 select를 사용하세요"),
    }
}
fn verify(s: &Store, id: &str, repair: bool) -> Result<Profile> {
    let p = Profile::load(s, id, repair, true)?;
    if repair {
        wine::profile_idle(&p)?;
    }
    let app = p.app()?;
    auth::trusted(s, &app.ui, auth::UI)?;
    report!(
        "PASS {id} · {} · {} · 공식 UI {} x64 · Qt {} · 서명, 런타임, 폰트, 등록 정보, 파일 목록",
        p.config.options.runtime.build().id,
        p.config.options.driver.name(),
        auth::VERSION,
        auth::QT
    );
    report!(
        "Qt 렌더링 {} · 네이티브 글자 그리기 {} · 크기 조절 패치 {} · 컬러 이모지 {} · 트레이 메뉴 둥글게 {} · 한글 조합 유지 {} · 조합 알림 순서 조정 {}",
        p.config.options.rendering.name(),
        wine::native_glyphs(&p.config.options),
        p.config.options.resize,
        p.config.options.emoji,
        p.config.options.round_tray,
        p.config.options.hangul_focus,
        p.config.options.hangul_order
    );
    report!(
        "경과 시간 기준 애니메이션 {} · 창 조절 중 Qt 타이머 {} · GNOME 크기 조절 {} · 타이머 선택 {} · GL 크기 즉시 전송 {} · GL 제출 간격 제한 {}",
        p.config.options.elapsed_animation,
        p.config.options.resize && p.config.options.dispatch,
        wine::use_wm(&p.config.options),
        wine::timer_by_id(&p.config.options),
        wine::surface_flush(&p.config.options),
        wine::resize_pacing(&p.config.options)
    );
    Ok(p)
}
fn switch(s: &Store, id: &str, repair: bool) -> Result<()> {
    wine::single_profile(s, id)?;
    let _session = store::lock(&s.locks.join(format!("{id}.lock")))?;
    let p = verify(s, id, repair)?;
    if repair {
        repair::rollback_config(&p)?;
    }
    if let Ok(Some(old)) = s.active()
        && old != id
    {
        store::write_json(&s.config.join("previous"), &old)?;
    }
    s.select(id)?;
    report!("전용 실행기 안에서 {id} 선택 완료. 기존 설치와 사용자 데이터는 유지합니다.");
    Ok(())
}
// A crash can leave a valid receipt just before the active pointer is
// written, or a pending installation without any pointer. Starting another
// multi-GiB installation in either case is surprising. This is only a hint
// for the dialog. Both branches below still perform all normal checks.
#[derive(Debug, PartialEq)]
enum FirstLaunch {
    Install,
    Resume(String),
    Select(String),
}
fn first_launch(s: &Store) -> Result<FirstLaunch> {
    let mut only = None;
    for entry in fs::read_dir(s.data.join("profiles"))? {
        let entry = entry?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if store::valid_id(&id).is_err() {
            continue;
        }
        let dir = s.profile(&id)?;
        ensure!(
            only.is_none(),
            "선택되지 않은 프로필이 여러 개 있습니다. kakaotalk-linux-launcher list로 확인한 뒤 select 또는 resume으로 하나를 지정하세요"
        );
        only = Some((id, dir));
    }
    let Some((id, dir)) = only else {
        return Ok(FirstLaunch::Install);
    };
    let verified = dir.join("verified.json");
    let (receipt, action) = match fs::symlink_metadata(&verified) {
        Ok(_) => (verified, FirstLaunch::Select(id.clone())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            (dir.join("pending.json"), FirstLaunch::Resume(id.clone()))
        }
        Err(e) => return Err(e.into()),
    };
    ensure!(
        store::read_json::<profile::Manifest>(&receipt).is_ok_and(|m| m.matches_build(&id)),
        "{id}의 설치 정보가 없거나 현재 버전과 다릅니다. kakaotalk-linux-launcher list로 상태를 확인하세요. 별도 설치는 install --installer FILE을 사용하세요"
    );
    Ok(action)
}
fn execute(mut a: Args) -> Result<()> {
    let request_start = std::time::Instant::now();
    match a.cmd.as_str() {
        "--help" | "-h" => {
            report!("{HELP}");
            return Ok(());
        }
        "--version" => {
            report!("kakaotalk-linux-launcher {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    ensure!(
        unsafe { libc::geteuid() } != 0,
        "일반 사용자로 실행하세요. root 실행은 지원하지 않습니다"
    );
    unsafe {
        libc::umask(0o077);
    }
    let s = Store::open()?;
    if a.cmd == "browser" {
        return web::handle(None);
    }
    if a.cmd == "doctor" {
        report!(
            "Ubuntu amd64 · X11 환경={} · Wayland 환경={} · IBus 입력기 지정={} · 여유 공간={} MiB",
            env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()),
            env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()),
            env::var("XMODIFIERS").is_ok_and(|s| s == "@im=ibus"),
            store::free(&s.data)? / store::MIB
        );
        diagnostics::session();
        runtime::prerequisites()?;
        for b in [
            Runtime::Tuned.build(),
            Runtime::Popup.build(),
            Runtime::Present.build(),
            Runtime::Dropdown.build(),
            Runtime::Return.build(),
            Runtime::Classic.build(),
            Runtime::Candidate.build(),
            Runtime::Stable.build(),
        ] {
            report!(
                "{}  {}",
                b.id,
                if b.root(&s).is_dir() {
                    "준비됨 (verify로 검증)"
                } else {
                    "설치 전"
                }
            );
        }
        report!("전용 Wine 빌드 모듈 포함={}", cfg!(feature = "tuned"));
        report!("PASS 필수 도구·한국어 로케일·나눔고딕 확인");
        return list(&s);
    }
    if a.cmd == "list" {
        return list(&s);
    }
    let _lock = match s.lock() {
        Ok(lock) => lock,
        Err(e)
            if a.gui
                && a.uri.is_none()
                && e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::WouldBlock) =>
        {
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let mut download_setup = false;
    if a.gui {
        if s.active()?.is_none() {
            ensure!(
                !s.is_trial(),
                "시험판에 선택된 프로필이 없습니다. list와 select로 기존 검증본을 확인하세요"
            );
            ensure!(
                a.uri.is_none(),
                "먼저 공식 앱을 설치하세요. 링크는 보관하지 않았습니다"
            );
            match first_launch(&s)? {
                FirstLaunch::Install => {
                    let source = if a.cmd == "setup" {
                        first_run::Source::Download
                    } else if let Some(selected) = first_run::choose()? {
                        selected
                    } else {
                        return Ok(());
                    };
                    match source {
                        first_run::Source::Download => download_setup = true,
                        first_run::Source::Local(file) => a.installer = Some(file),
                    }
                    a.cmd = "install".into();
                }
                FirstLaunch::Resume(id) => {
                    if !dialog(
                        "--question",
                        &format!(
                            "완료되지 않은 설치가 있습니다 ({id}).\n\n현재 파일을 검증하고 카카오톡을 실행해 설치를 마칠까요? 취소하면 기존 파일을 그대로 둡니다."
                        ),
                    )? {
                        return Ok(());
                    }
                    a.profile = Some(id);
                    a.cmd = "resume".into();
                }
                FirstLaunch::Select(id) => {
                    if !dialog(
                        "--question",
                        &format!(
                            "검증 이력이 있는 프로필이 있습니다 ({id}).\n\n현재 파일을 다시 검증한 뒤 이 프로필을 선택하고 실행할까요?"
                        ),
                    )? {
                        return Ok(());
                    }
                    switch(&s, &id, false)?;
                    a.cmd = "run".into();
                }
            }
        } else {
            a.cmd = "run".to_string()
        }
    }
    match a.cmd.as_str() {
        "prefer-response" | "prefer-ktn17" | "prefer-ktn13" => {
            let id = selected(&s, None)?;
            let _session = store::lock(&s.locks.join(format!("{id}.lock")))?;
            if a.cmd != "prefer-ktn13" {
                let p = Profile::load(&s, &id, false, true)?;
                let mode = if a.cmd == "prefer-response" {
                    wine::ReturnMode::Basic
                } else {
                    wine::ReturnMode::Standard
                };
                p.prefer_return(&s, mode)?;
                report!(
                    "다음 일반 실행부터 {id}에 {} 사용. 기존 세션은 유지합니다.",
                    mode.label()
                );
            } else {
                wine::clear_return(&s, &id)?;
                report!("다음 일반 실행부터 {id}에 저장된 프로필 사용. 기존 세션은 유지합니다.");
            }
        }
        "repair-assets" => {
            runtime::supported()?;
            repair::assets(&s, &selected(&s, a.profile)?, a.with_config)?;
        }
        "repair-runtime" => {
            runtime::supported()?;
            a.options.runtime.build().repair(&s, a.deb.as_deref())?;
        }
        "prepare" => {
            runtime::supported()?;
            let b = a.options.runtime.build();
            b.prepare(&s, a.deb.as_deref())?;
            report!("PASS {}", b.id);
        }
        "check-installer" => {
            let scratch = store::Scratch::new(&s.cache)?;
            let file = scratch.0.join("setup.exe");
            store::copy_new(
                a.installer.as_deref().context("설치기가 필요합니다")?,
                &file,
                160 * store::MIB,
            )?;
            auth::trusted(&s, &file, auth::SETUP)?;
            app::expected(&file, 32, auth::VERSION)?;
            report!("PASS 공식 설치기 {} x86", auth::VERSION)
        }
        "resume" => {
            let id = a.profile.context("프로필 이름을 지정하세요")?;
            let _session = store::lock(&s.locks.join(format!("{id}.lock")))?;
            wine::single_profile(&s, &id)?;
            let p = Profile::resume(&s, &id)?;
            let app = p
                .app()
                .context("설치 등록 미완료 또는 손상. retry로 새 환경을 만드세요")?;
            auth::trusted(&s, &app.ui, auth::UI)?;
            s.mark_interactive()?;
            let obs = p.launch(&app, None)?;
            p.finish(&s)?;
            icon::on_ready(&s, &app.ui);
            obs.print();
            report!("PASS 미완료 설치 복구 및 검증 완료");
        }
        "install" | "retry" => {
            if a.cmd == "retry" {
                let from = a
                    .profile
                    .take()
                    .context("재시도할 미완료 프로필을 지정하세요")?;
                let r = s.profile(&from)?;
                ensure!(
                    !r.join("verified.json").try_exists()?,
                    "검증된 환경은 다시 설치하지 않습니다"
                );
                let old: profile::Manifest = store::read_json(&r.join("pending.json"))?;
                ensure!(old.matches_build(&from), "기존 설정이 올바르지 않습니다");
                old.options.validate()?;
                a.options = old.options;
                ensure!(
                    !wine::running(&a.options.runtime.build().root(&s), &r.join("prefix"), None)?
                        .server,
                    "이전 설치 절차가 아직 진행 중입니다"
                );
            }
            let id = a
                .profile
                .unwrap_or_else(|| format!("pc-{}", store::nonce()));
            let _session = store::lock(&s.locks.join(format!("{id}.lock")))?;
            let mut progress = ui::Progress::start(a.gui);
            wine::single_profile(&s, &id)?;
            // The scratch directory must live through signature verification and installation.
            let _staging = if download_setup {
                runtime::prerequisites()?;
                a.options.driver.display()?;
                store::space(&s.data, 5300)?;
                let folder = store::Scratch::new(&s.cache)?;
                let file = folder.0.join("KakaoTalk_Setup.exe");
                progress.report(2, "카카오 공식 설치 파일을 내려받습니다");
                auth::download(auth::OFFICIAL_SETUP, &file, 160 * store::MIB).context(
                    "카카오 설치기 다운로드 실패. 앱 메뉴에서 설치 파일을 직접 선택할 수 있습니다",
                )?;
                store::check(&file, auth::SETUP).context(
                    "검증한 공식 설치기와 다릅니다. 지원 버전을 확인하세요. 실행하지 않았습니다",
                )?;
                a.installer = Some(file);
                Some(folder)
            } else {
                None
            };
            s.mark_interactive()?;
            wine::install(
                &s,
                &id,
                a.options,
                a.installer
                    .as_deref()
                    .context("--installer FILE이 필요합니다")?,
                a.deb.as_deref(),
                &mut progress,
            )?
            .print();
            report!("PASS 설치 및 창 응답 확인 완료. 프로필 {id}");
        }
        "open-uri" | "run" | "status" => {
            let id = selected(&s, a.profile)?;
            let _session = store::lock(&s.locks.join(format!("{id}.lock")))?;
            let p = Profile::load(&s, &id, false, false)?;
            let popup_test = match a.once {
                Some(wine::Once::PopupTest) => Some(Runtime::Present),
                Some(wine::Once::ReturnTest | wine::Once::ResponseTest) => Some(Runtime::Return),
                Some(wine::Once::MenuTest) => Some(Runtime::Dropdown),
                _ => None,
            };
            let p = if a.once.is_none() {
                p.for_normal_launch(&s)?
            } else {
                p.select_session_runtime(&s, popup_test)?
            };
            report!("실행 환경 {}", p.config.options.runtime.build().id);
            if p.basic_loop {
                report!("일반 실행 설정 KTN17 + Qt basic");
            }
            let app = p.app()?;
            if a.cmd == "status" {
                let state = p.state(&app)?;
                if !state.ui {
                    report!("{id} UI 종료 · 전용 서버 실행={}", state.server);
                    if state.server {
                        report!(
                            "UI는 확인되지 않고 전용 서버가 남아 있습니다. 종료·업데이트 진행 여부를 확인하세요."
                        );
                    }
                } else if let Some(reason) = state.pending(p.config.options.driver) {
                    report!("{id} UI={} · {reason} · 창 미검사", state.instances)
                } else {
                    let w = p.window(&app, false)?;
                    report!(
                        "{id} UI={} 드라이버={} 표시={} 최소화={} 응답={} · {}",
                        state.instances,
                        state.graphics.map_or("확인 불가", |d| d.name()),
                        w.visible(),
                        w.minimized(),
                        w.responsive(),
                        w.description()
                    )
                }
            } else {
                wine::single_profile(&s, &id)?;
                s.mark_interactive()?;
                let observation = if let Some(runtime) = popup_test {
                    report!(
                        "이번 실행만 {} 사용. 저장된 런타임은 유지합니다.",
                        runtime.build().id
                    );
                    if a.once == Some(wine::Once::ResponseTest) {
                        report!(
                            "이번 실행만 Qt basic 렌더링 비교. 네트워크와 프로필 설정은 유지합니다."
                        );
                        p.launch_response(&app)?
                    } else {
                        p.launch(&app, None)?
                    }
                } else if let Some(mode) = a.once {
                    p.launch_once(&app, mode)?
                } else {
                    p.launch(&app, a.uri.as_deref())?
                };
                if popup_test.is_none() {
                    icon::on_ready(&s, &app.ui);
                }
                observation.print();
                report!(
                    "실행 요청부터 무결성 검사와 창 확인 완료까지 {}ms",
                    request_start.elapsed().as_millis()
                );
            }
        }
        "icon-sync" => {
            let id = selected(&s, None)?;
            let _session = store::lock(&s.locks.join(format!("{id}.lock")))?;
            let app = Profile::load(&s, &id, false, false)?.app()?;
            let updated = icon::sync(&s, &app.ui)?;
            report!("PASS 아이콘 검증 · desktop 변경={updated}");
        }
        "verify" => {
            verify(&s, &selected(&s, a.profile)?, false)?;
        }
        "select" => switch(
            &s,
            &a.profile.context("--profile NAME을 지정하세요")?,
            false,
        )?,
        "rollback" => {
            let id = match a.profile {
                Some(id) => id,
                None => {
                    let prev = s.config.join("previous");
                    if prev.try_exists()? {
                        store::read_json::<String>(&prev)?
                    } else {
                        selected(&s, None)?
                    }
                }
            };
            switch(&s, &id, true)?;
        }
        _ => bail!("지원하지 않는 요청입니다"),
    }
    Ok(())
}
fn main() {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    web::dispatch(&args);
    diagnostics::child(&args);
    let gui = args.first().is_none_or(|a| a == "desktop" || a == "setup");
    let result = args
        .into_iter()
        .map(|v| {
            v.into_string()
                .map_err(|_| anyhow::anyhow!("UTF-8 인수가 필요합니다"))
        })
        .collect::<Result<Vec<_>>>()
        .and_then(parse)
        .and_then(execute);
    if let Err(e) = result {
        let msg = format!("{e:#}");
        use std::io::Write;
        let _ = writeln!(std::io::stderr().lock(), "카카오톡 · {msg}");
        if gui {
            let _ = dialog("--error", &msg);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_rejects_external_arguments() {
        let args = parsed(&["setup"]).unwrap();
        assert!(args.gui && args.uri.is_none() && args.installer.is_none());
        for item in [
            "--installer",
            "--profile",
            "kakaotalk://a",
            "https://example.invalid/",
        ] {
            assert!(parsed(&["setup", item]).is_err());
        }
        assert!(parsed(&["desktop", "setup"]).is_err());
    }
    #[test]
    fn preferences_cannot_be_set_by_uri_or_combined_with_a_launch() {
        for cmd in ["prefer-ktn13", "prefer-ktn17", "prefer-response"] {
            assert!(parsed(&[cmd]).is_ok());
            assert!(parsed(&[cmd, "--return-test"]).is_err());
            assert!(parsed(&[cmd, "--profile", "foo"]).is_err());
            assert!(parsed(&["desktop", cmd]).is_err());
            assert!(parsed(&["open-uri", "kakaotalk://a", cmd]).is_err());
        }
    }
    #[test]
    fn response_mode_requires_a_single_direct_request() {
        assert_eq!(
            parsed(&["run", "--response-test"]).unwrap().once,
            Some(wine::Once::ResponseTest)
        );
        for args in [
            &["run", "--response-test", "--return-test"][..],
            &["run", "--response-test", "--without", "animation"],
            &["run", "--safe-graphics", "--response-test"],
            &["open-uri", "kakaotalk://a", "--response-test"],
            &["desktop", "--response-test"],
            &["status", "--response-test"],
        ] {
            assert!(parsed(args).is_err());
        }
    }
    #[test]
    fn return_trial_is_explicit() {
        assert_eq!(
            parsed(&["run", "--return-test"]).unwrap().once,
            Some(wine::Once::ReturnTest)
        );
        for args in [
            &["run", "--menu-test", "--return-test"][..],
            &["desktop", "kakaotalk://a", "--return-test"],
            &[
                "install",
                "--installer",
                "test",
                "--runtime",
                "12.0-rc2-ktn17-test",
            ],
        ] {
            assert!(parsed(args).is_err());
        }
    }
    #[test]
    fn dropdown_is_never_persistent_or_a_uri_handler() {
        assert_eq!(
            parsed(&["prepare", "--runtime", "12.0-rc2-ktn16-test"])
                .unwrap()
                .options
                .runtime,
            Runtime::Dropdown
        );
        assert_eq!(
            parsed(&["run", "--menu-test"]).unwrap().once,
            Some(wine::Once::MenuTest)
        );
        for bad in [
            &[
                "install",
                "--installer",
                "fake",
                "--runtime",
                "12.0-rc2-ktn16-test",
            ][..],
            &["status", "--menu-test"],
            &["run", "--menu-test", "--popup-test"],
            &["run", "--popup-test", "--menu-test"],
            &["run", "--safe-graphics", "--menu-test"],
            &["open-uri", "kakaotalk://a", "--menu-test"],
            &["desktop", "kakaoopen://a", "--menu-test"],
        ] {
            assert!(parsed(bad).is_err());
        }
    }
    #[test]
    fn explicit_popup_trial_only() {
        assert_eq!(
            parsed(&["run", "--popup-test"]).unwrap().once,
            Some(wine::Once::PopupTest)
        );
        assert_eq!(
            parsed(&["prepare", "--runtime", "12.0-rc2-ktn15-test"])
                .unwrap()
                .options
                .runtime,
            Runtime::Present
        );
        for bad in [
            &["status", "--popup-test"][..],
            &["run", "--safe-graphics", "--popup-test"],
            &["run", "--popup-test", "--without", "opengl"],
            &["open-uri", "kakaotalk://a", "--popup-test"],
            &["open-uri", "kakaoopen://a", "--popup-test"],
            &["run", "--popup-test", "--popup-test"],
        ] {
            assert!(parsed(bad).is_err());
        }
        assert_eq!(parsed(&["run"]).unwrap().once, None);
        for uri in ["kakaotalk://a", "kakaoopen://a"] {
            assert_eq!(
                parsed(&["open-uri", uri]).unwrap().uri.as_deref(),
                Some(uri)
            );
            assert!(parsed(&["desktop", uri, "--popup-test"]).is_err());
        }
    }
    fn parsed(v: &[&str]) -> Result<Args> {
        parse(v.iter().map(|s| s.to_string()).collect())
    }
    #[test]
    fn restore_config_requires_an_explicit_target_and_scope() {
        let explicit = parsed(&["repair-assets", "--profile", "test", "--with-config"]).unwrap();
        assert_eq!(explicit.profile.as_deref(), Some("test"));
        assert!(explicit.with_config);
        assert!(!parsed(&["repair-assets"]).unwrap().with_config);
        assert!(parsed(&["repair-assets", "--with-config"]).is_err());
        assert!(parsed(&["run", "--profile", "test", "--with-config"]).is_err());
        assert!(
            parsed(&[
                "repair-assets",
                "--profile",
                "test",
                "--with-config",
                "--with-config"
            ])
            .is_err()
        );
    }
    #[test]
    fn interrupted_desktop_install_offers_one_valid_receipt_and_does_not_select_it() {
        let (_scratch, s) = store::fixture();
        assert_eq!(first_launch(&s).unwrap(), FirstLaunch::Install);
        let path = s.data.join("profiles/one");
        store::create(&path).unwrap();
        assert!(first_launch(&s).is_err());
        let receipt = profile::Manifest::new("one", Options::default());
        store::write_json(&path.join("pending.json"), &receipt).unwrap();
        assert_eq!(first_launch(&s).unwrap(), FirstLaunch::Resume("one".into()));
        store::write_json(&path.join("verified.json"), &receipt).unwrap();
        assert_eq!(first_launch(&s).unwrap(), FirstLaunch::Select("one".into()));
        assert!(switch(&s, "one", false).is_err());
        store::create(&s.data.join("profiles/two")).unwrap();
        assert!(first_launch(&s).is_err());
        assert_eq!(s.active().unwrap(), None);
    }
    #[test]
    fn interrupted_desktop_install_refuses_stale_broken_and_symlinked_receipts() {
        use std::os::unix::fs::symlink;
        let (_scratch, s) = store::fixture();
        let path = s.data.join("profiles/one");
        store::create(&path).unwrap();
        let pending = path.join("pending.json");
        let verified = path.join("verified.json");
        let mut receipt = profile::Manifest::new("one", Options::default());
        receipt.schema -= 1;
        store::write_json(&pending, &receipt).unwrap();
        assert!(first_launch(&s).is_err());
        receipt.schema += 1;
        store::write_json(&pending, &receipt).unwrap();
        fs::write(&verified, b"{").unwrap();
        assert!(first_launch(&s).is_err());
        fs::remove_file(&verified).unwrap();
        symlink(&pending, &verified).unwrap();
        assert!(first_launch(&s).is_err());
        fs::remove_file(&pending).unwrap();
        assert!(first_launch(&s).is_err());
        assert_eq!(s.active().unwrap(), None);
    }
    #[test]
    fn once_is_explicit_and_only_available_with_run() {
        assert_eq!(parsed(&["run"]).unwrap().once, None);
        for uri in ["kakaotalk://a", "kakaoopen://a"] {
            assert_eq!(
                parsed(&["open-uri", uri]).unwrap().uri.as_deref(),
                Some(uri)
            );
            assert!(parsed(&["desktop", uri, "--popup-test"]).is_err());
        }
        for arg in [
            "opengl",
            "resize",
            "dispatch",
            "wm-resize",
            "qt-timer",
            "surface",
            "pacing",
            "animation",
            "round-tray",
            "hangul-focus",
            "hangul-order",
            "native-glyphs",
        ] {
            let a = parsed(&["run", "--profile", "demo", "--without", arg]).unwrap();
            assert_eq!(a.once, Some(wine::Once::without(arg).unwrap()));
            assert_eq!(a.profile.as_deref(), Some("demo"));
            assert!(a.uri.is_none());
            assert!(parsed(&["install", "--without", arg]).is_err());
        }
    }
    #[test]
    fn parse_refuses_mixed_launch_options() {
        for req in [
            &["run", "--wine-deb", "bad"][..],
            &["install", "--runtime", "system"],
            &["run", "--profile", "a", "--profile", "b"],
            &["repair-runtime", "--profile", "a"],
            &["repair-runtime", "--driver", "x11"],
            &["repair-runtime", "--runtime", "auto"],
            &["repair-runtime", "--installer", "file"],
            &["install", "--profile", "../../test"],
            &["install", "--qt-render", "unknown"],
            &[
                "install",
                "--driver",
                "wayland",
                "--runtime",
                "12.0-rc2-ktn13",
            ],
            &["open-uri"],
            &["desktop", "kakaotalk://a", "kakaoopen://b"],
            &["select", "--profile", "/tmp/prod"],
            &["desktop", "file:///etc/passwd"],
            &["open-uri", "kakaotalk://a", "--qt-render", "software"],
            &["run", "--driver", "x11"],
            &["run", "--no-wm-resize"],
            &["run", "--no-pacing"],
            &["run", "--no-native-glyphs"],
            &["run", "--no-surface"],
            &["run", "--no-qt-timer"],
            &["run", "--no-elapsed"],
            &["run", "--without"],
            &["run", "--without", "wine"],
            &["run", "--without", "dispatch", "--without", "opengl"],
            &["run", "--without", "round-tray", "--safe-graphics"],
            &["run", "--safe-graphics", "--without", "opengl"],
            &["check-installer", "file", "--without", "dispatch"],
            &["open-uri", "kakaotalk://a", "--without", "dispatch"],
            &["desktop", "--without", "opengl"],
            &["verify", "--no-dispatch"],
            &["repair-assets", "--installer", "x"],
            &["repair-assets", "--wine-deb", "x"],
            &["repair-assets", "--runtime", "11.0"],
            &["repair-assets", "--profile", "../../x"],
            &["repair-assets", "--safe-graphics"],
            &["desktop", "--safe-graphics"],
            &["open-uri", "kakaoopen://a", "--safe-graphics"],
            &["install", "--safe-graphics"],
            &["run", "--safe-graphics", "--safe-graphics"],
            &["status", "--profile"],
            &["retry", "--driver", "x11"],
        ] {
            assert!(parsed(req).is_err(), "{req:?}");
        }
    }
    #[test]
    fn defaults_are_scoped_and_comparisons_isolate_variables() {
        let a = parsed(&["install"]).unwrap();
        let fix = parsed(&["repair-runtime", "--wine-deb", "file"]).unwrap();
        assert_eq!(fix.options.runtime, Runtime::Tuned);
        assert_eq!(fix.deb.as_deref(), Some(std::path::Path::new("file")));
        assert_eq!(a.options, Options::default());
        assert_eq!(a.options.rendering, profile::Rendering::OpenGl);
        assert!(
            parsed(&["run", "--safe-graphics", "--profile", "demo"])
                .unwrap()
                .once
                == Some(wine::Once::SafeGraphics)
        );
        assert!(a.options.resize && a.options.compact_fonts && a.options.emoji);
        assert!(a.options.dispatch && a.options.wm_resize);
        let own = parsed(&["install", "--no-dispatch", "--no-wm-resize"]).unwrap();
        assert!(own.options.resize && !own.options.dispatch && !own.options.wm_resize);
        assert_eq!(a.options.runtime, Runtime::Tuned);
        assert!(!a.options.controller_polling);
        let wa = parsed(&["install", "--driver", "wayland"]).unwrap();
        assert_eq!(wa.options.runtime, Runtime::Candidate);
        assert!(!wa.options.elapsed_animation);
        assert_eq!(wa.options.rendering, profile::Rendering::Native);
        let stock = parsed(&["install", "--runtime", "11.0"]).unwrap();
        assert!(!stock.options.resize);
        assert!(!stock.options.elapsed_animation);
        assert_eq!(stock.options.rendering, profile::Rendering::Native);
        let gl = parsed(&["install", "--qt-render", "opengl"]).unwrap();
        assert!(gl.options.resize);
        assert!(gl.options.surface_flush);
        assert!(gl.options.resize_pacing);
        assert!(wine::native_glyphs(&gl.options));
        assert!(!wine::native_glyphs(&stock.options));
        assert!(!wine::native_glyphs(
            &parsed(&["install", "--no-native-glyphs"]).unwrap().options
        ));
        assert!(
            !parsed(&["install", "--no-pacing"])
                .unwrap()
                .options
                .resize_pacing
        );
        assert!(
            !parsed(&["install", "--no-surface"])
                .unwrap()
                .options
                .surface_flush
        );
        assert!(gl.options.elapsed_animation);
        assert!(
            !parsed(&["install", "--no-elapsed"])
                .unwrap()
                .options
                .elapsed_animation
        );
        assert_eq!(gl.options.rendering, profile::Rendering::OpenGl);
        let no = parsed(&["install", "--no-resize"]).unwrap();
        assert_eq!(
            no.options,
            Options {
                resize: false,
                ..Options::default()
            }
        );
        for v in ["software", "native"] {
            let d = parsed(&["install", "--qt-render", v]).unwrap();
            assert_eq!(d.options.rendering.name(), v);
            assert!(!d.options.resize);
            assert!(!d.options.elapsed_animation);
        }
    }
    #[test]
    fn never_forward_external_options_or_malformed_links() {
        let args = parsed(&[
            "open-uri",
            "kakaotalk://foo?q=%ED%95%9C&b=c",
            "--profile",
            "one",
        ])
        .unwrap();
        assert_eq!(args.profile.as_deref(), Some("one"));
        assert_eq!(args.uri.as_deref(), Some("kakaotalk://foo?q=%ED%95%9C&b=c"));
        let invalid = "kakaoopen://value?secret=private%00";
        let error = parsed(&["open-uri", invalid]).err().unwrap();
        assert!(!format!("{error:#}").contains("private"));
        assert!(parsed(&[]).unwrap().gui);
    }
}
