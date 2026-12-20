//! UI only. Both paths hand an untrusted local file to the normal verifier.
use crate::{HOME_PAGE, auth, dialog};
use anyhow::{Context, Result, bail, ensure};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LOCAL: &str = "설치 파일 선택";
const PAGE: &str = "공식 페이지 열기";

#[derive(Debug, Eq, PartialEq)]
enum Choice {
    Download,
    Page,
    Select,
    Cancel,
}

fn choice(code: Option<i32>, stdout: &[u8]) -> Result<Choice> {
    let label = stdout.strip_suffix(b"\n").unwrap_or(stdout);
    match (code, label) {
        (Some(1), b"") => Ok(Choice::Cancel),
        (Some(0), b"") => Ok(Choice::Download),
        (Some(0 | 1), text) if text == LOCAL.as_bytes() => Ok(Choice::Select),
        (Some(0 | 1), text) if text == PAGE.as_bytes() => Ok(Choice::Page),
        _ => bail!("설치 안내 창의 응답을 확인할 수 없습니다"),
    }
}

fn selected_file(code: Option<i32>, stdout: &[u8]) -> Result<Option<PathBuf>> {
    if code == Some(1) && stdout.is_empty() {
        return Ok(None);
    }
    ensure!(code == Some(0), "파일 선택 창을 확인할 수 없습니다");
    // Remove only Zenity's one record separator. Never silently redirect a
    // selection whose file name itself ends in a newline to another file.
    let raw = stdout.strip_suffix(b"\n").unwrap_or(stdout);
    let text = std::str::from_utf8(raw).context("UTF-8 파일 경로를 선택하세요")?;
    ensure!(
        !text.chars().any(char::is_control),
        "지원하지 않는 파일 경로입니다"
    );
    let path = PathBuf::from(text);
    ensure!(path.is_absolute(), "설치 파일의 경로가 잘못되었습니다");
    Ok(Some(path))
}

fn requested_page() -> bool {
    // xdg-open may wait until the browser exits. Detect fast failures and
    // reap the child independently, without holding up the file picker.
    let Ok(mut child) = Command::new("/usr/bin/xdg-open")
        .arg(HOME_PAGE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if start.elapsed() < Duration::from_millis(400) => {
                thread::sleep(Duration::from_millis(25));
            }
            outcome => {
                let _ = thread::Builder::new().spawn(move || {
                    let _ = child.wait();
                });
                return outcome.is_ok();
            }
        }
    }
}

pub enum Source {
    Download,
    Local(PathBuf),
}

pub fn choose() -> Result<Option<Source>> {
    let info = format!(
        "공식 Windows판 카카오톡을 위한 비공식 실행기입니다.\n\n지원 버전  {}\n필요한 여유 공간  약 5.3 GiB\n\n자동 설치를 누르면 카카오에서 공식 Windows 설치기를, WineHQ에서 전용 Wine을 내려받습니다. 설치기의 서명과 버전을 확인한 후 설치합니다.\n\n기존 설치와 기본 연결은 유지됩니다. 새 PC 인증은 기존 기기나 로그인 세션에 영향을 줄 수 있습니다.",
        auth::VERSION
    );
    let answer = Command::new("/usr/bin/zenity")
        .args([
            "--question",
            "--title=리눅스 카카오톡 런처",
            "--no-markup",
            "--width=480",
            "--ok-label=자동 설치",
            "--cancel-label=취소",
        ])
        .arg(format!("--extra-button={LOCAL}"))
        .arg(format!("--extra-button={PAGE}"))
        .args(["--text", &info])
        .stdin(Stdio::null())
        .output()?;
    match choice(answer.status.code(), &answer.stdout)? {
        Choice::Download => return Ok(Some(Source::Download)),
        Choice::Cancel => return Ok(None),
        Choice::Select => {}
        Choice::Page => {
            if !requested_page() {
                let fallback = format!(
                    "브라우저를 열 수 없습니다. 아래 공식 페이지에서 Windows 설치기를 내려받은 뒤 선택하세요.\n\n{HOME_PAGE}"
                );
                if !dialog("--question", &fallback)? {
                    return Ok(None);
                }
            }
        }
    }
    let out = Command::new("/usr/bin/zenity")
        .args([
            "--file-selection",
            "--title=공식 Windows 설치 파일 선택",
            "--file-filter=Windows 설치 파일 | *.exe *.EXE",
        ])
        .stdin(Stdio::null())
        .output()?;
    Ok(selected_file(out.status.code(), &out.stdout)?.map(Source::Local))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_install_paths_and_cancel() {
        assert_eq!(choice(Some(1), b"").unwrap(), Choice::Cancel);
        assert_eq!(choice(Some(0), b"").unwrap(), Choice::Download);
        let page = format!("{PAGE}\n");
        for code in [0, 1] {
            assert_eq!(
                choice(Some(code), LOCAL.as_bytes()).unwrap(),
                Choice::Select
            );
            assert_eq!(choice(Some(code), page.as_bytes()).unwrap(), Choice::Page);
            assert!(choice(Some(code), b"https://invalid.invalid/").is_err());
            assert!(choice(Some(code), format!("{page}\n").as_bytes()).is_err());
        }
        assert!(choice(None, b"").is_err());
        assert!(choice(Some(5), page.as_bytes()).is_err());
    }

    #[test]
    fn reject_ambiguous_selection() {
        assert_eq!(selected_file(Some(1), b"").unwrap(), None);
        assert_eq!(
            selected_file(Some(0), "/입력 경로/공식 파일.exe\n".as_bytes()).unwrap(),
            Some(PathBuf::from("/입력 경로/공식 파일.exe"))
        );
        for value in [
            "",
            "test.exe",
            "/foo.exe\n\n",
            "/foo.exe\n/bar.exe\n",
            "/foo.exe\r\n",
            "/a\0b",
        ] {
            assert!(selected_file(Some(0), value.as_bytes()).is_err());
        }
        assert!(selected_file(Some(0), b"/\xff.exe").is_err());
        assert!(selected_file(Some(1), b"/test.exe").is_err());
        assert!(selected_file(None, b"").is_err());
    }
}
