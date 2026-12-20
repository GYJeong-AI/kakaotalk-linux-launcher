//! Match the Windows registration, Shell Link, version resource and signed binary.
//! No search for a process or window by title, no reads of chat data.
use crate::{
    auth, registry,
    store::{self, MIB},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Talk";
pub const AUTO: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const SCHEMES: [&str; 2] = ["kakaotalk", "kakaoopen"];
pub const UI_NAME: &str = "KakaoTalkUI.exe";
pub const QWINDOWS: &str = "Qt6/plugins/platforms/qwindows.dll";
pub struct App {
    pub ui: PathBuf,
    pub work: PathBuf,
    pub win_path: String,
}
#[derive(PartialEq, Debug)]
pub struct Pe {
    pub bits: u8,
    pub version: String,
}
fn at(data: &[u8], offset: usize, n: usize) -> Result<&[u8]> {
    data.get(offset..offset.checked_add(n).context("오프셋 오류")?)
        .context("잘린 파일입니다")
}
fn word(data: &[u8], o: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(at(data, o, 2)?.try_into()?))
}
fn dword(data: &[u8], o: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(at(data, o, 4)?.try_into()?) as usize)
}
fn rsrc_entry(data: &[u8], offset: usize, kind: Option<usize>, branch: bool) -> Result<usize> {
    let n = word(data, offset + 12)? as usize + word(data, offset + 14)? as usize;
    ensure!((1..=8192).contains(&n), "잘못된 리소스 항목 수");
    for i in 0..n {
        let item = offset + 16 + i * 8;
        if kind.is_none_or(|k| dword(data, item).ok() == Some(k)) {
            let link = dword(data, item + 4)?;
            ensure!((link >> 31 == 1) == branch, "버전 리소스의 구조가 다릅니다");
            return Ok(link & 0x7fff_ffff);
        }
    }
    bail!("버전 리소스를 찾지 못했습니다")
}
pub fn pe(path: &Path) -> Result<Pe> {
    let mut f = store::input(path, 500 * MIB)?;
    let mut header = vec![0; f.metadata()?.len().min(65536) as usize];
    f.read_exact(&mut header)?;
    ensure!(at(&header, 0, 2)? == b"MZ", "PE 형식이 아닙니다");
    let o = dword(&header, 60)?;
    ensure!(at(&header, o, 4)? == b"PE\0\0", "PE 서명 오류");
    let (bits, dd) = match (word(&header, o + 4)?, word(&header, o + 24)?) {
        (0x14c, 0x10b) => (32, 96),
        (0x8664, 0x20b) => (64, 112),
        _ => bail!("지원하지 않는 PE 플랫폼입니다"),
    };
    let rva = dword(&header, o + 24 + dd + 16)?;
    let size = dword(&header, o + 24 + dd + 20)?;
    ensure!(
        rva > 0 && (64..=64 * 1024 * 1024).contains(&size),
        "PE 버전 테이블 크기 오류"
    );
    let table = o + 24 + word(&header, o + 20)? as usize;
    for i in 0..word(&header, o + 6)? as usize {
        let section = table + i * 40;
        let start = dword(&header, section + 12)?;
        let len = dword(&header, section + 16)?;
        if rva < start || rva + size > start + len {
            continue;
        }
        let offset = dword(&header, section + 20)? + rva - start;
        ensure!(
            offset + size <= f.metadata()?.len() as usize,
            "PE 파일 끝을 넘는 리소스입니다"
        );
        f.seek(SeekFrom::Start(offset as u64))?;
        let mut res = vec![0; size];
        f.read_exact(&mut res)?;
        let dir = rsrc_entry(&res, 0, Some(16), true)?; // RT_VERSION
        let lang = rsrc_entry(&res, dir, None, true)?;
        let data = rsrc_entry(&res, lang, None, false)?;
        let info = dword(&res, data)?
            .checked_sub(rva)
            .context("리소스 경로 오류")?;
        let value = at(&res, info, dword(&res, data + 4)?)?;
        let key: Vec<u8> = "VS_VERSION_INFO\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        ensure!(
            at(value, 6, key.len())? == key && dword(value, 40)? == 0xfeef04bd,
            "버전 리소스 서명이 다릅니다"
        );
        let v1 = dword(value, 48)?;
        let v2 = dword(value, 52)?;
        return Ok(Pe {
            bits,
            version: format!("{}.{}.{}.{}", v1 >> 16, v1 & 0xffff, v2 >> 16, v2 & 0xffff),
        });
    }
    bail!("PE 리소스 섹션이 없습니다")
}
pub fn expected(path: &Path, bits: u8, version: &str) -> Result<()> {
    let p = pe(path)?;
    ensure!(
        p.bits == bits && p.version == version,
        "앱 또는 Qt가 변경되었습니다 ({}비트 {}). 승인된 빌드가 필요합니다",
        p.bits,
        p.version
    );
    Ok(())
}

fn utf16(data: &[u8]) -> Result<String> {
    ensure!(data.len().is_multiple_of(2), "잘못된 UTF-16 길이");
    let text = String::from_utf16(
        &data
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect::<Vec<_>>(),
    )?;
    let text = text.strip_suffix('\0').unwrap_or(&text);
    ensure!(!text.contains('\0'), "내부 NUL 문자");
    Ok(text.to_owned())
}
pub fn link(data: &[u8]) -> Result<(String, String)> {
    ensure!(
        dword(data, 0)? == 0x4c
            && at(data, 4, 16)? == [1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70],
        "Shell Link 헤더 불일치"
    );
    let flags = dword(data, 20)?;
    // Local LinkInfo and a Unicode working directory are mandatory for this layout.
    ensure!(
        flags & 0x92 == 0x92 && flags & !0xf7 == 0,
        "기대한 바로가기 속성이 아닙니다"
    );
    let mut o = 76;
    if flags & 1 != 0 {
        o += word(data, o)? as usize + 2
    }
    let info = at(data, o, dword(data, o)?)?;
    ensure!(
        dword(info, 4)? == 28 && dword(info, 8)? == 1,
        "지원하지 않는 바로가기 대상"
    );
    let local = dword(info, 16)?;
    ensure!(
        local >= 28 && at(info, dword(info, 24)?, 1)? == [0],
        "명시된 절대 경로가 필요합니다"
    );
    let target = info
        .get(local..)
        .and_then(|s| s.split_once_byte(0))
        .context("잘못된 대상 경로")?;
    let target = std::str::from_utf8(target)?.to_owned();
    o += info.len();
    let mut work = String::new();
    for flag in [4, 8, 16, 32, 64] {
        if flags & flag != 0 {
            let len = word(data, o)? as usize * 2;
            o += 2;
            let s = utf16(at(data, o, len)?)?;
            o += len;
            match flag {
                16 => work = s,
                32 => ensure!(s.is_empty(), "검증하지 않은 시작 인수가 있습니다"),
                _ => {}
            }
        }
    }
    ensure!(
        data.len() == o + 4 && dword(data, o)? == 0,
        "확인되지 않은 바로가기 추가 데이터"
    );
    Ok((target, work))
}
trait SplitNull {
    fn split_once_byte(&self, b: u8) -> Option<&[u8]>;
}
impl SplitNull for [u8] {
    fn split_once_byte(&self, b: u8) -> Option<&[u8]> {
        Some(&self[..self.iter().position(|x| *x == b)?])
    }
}
fn relative(s: &str) -> Result<PathBuf> {
    let mut result = PathBuf::new();
    for c in s
        .strip_prefix("C:\\")
        .context("전용 C 드라이브만 허용됩니다")?
        .split('\\')
    {
        ensure!(
            !c.is_empty()
                && !c.ends_with(['.', ' '])
                && !c.contains(['/', ':', '"', '?', '*', '|', '<', '>'])
                && !c.chars().any(char::is_control),
            "허용되지 않는 Windows 경로입니다"
        );
        result.push(c);
    }
    Ok(result)
}
fn unquote(s: &str) -> Result<String> {
    let mut cs = s
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .context("문자열 등록값 오류")?
        .chars();
    let mut result = String::new();
    while let Some(c) = cs.next() {
        if c == '\\' {
            let next = cs.next().context("등록값 이스케이프 오류")?;
            if next == 'x' {
                let hex: String = cs.by_ref().take(4).collect();
                ensure!(
                    hex.len() == 4 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
                    "잘못된 UTF-16 등록값"
                );
                let ch =
                    char::from_u32(u32::from_str_radix(&hex, 16)?).context("잘못된 코드 포인트")?;
                ensure!(
                    !ch.is_control() && ch != '\\' && ch != '"',
                    "등록값에 제어 문자 또는 경로 구분자"
                );
                result.push(ch);
                continue;
            }
            ensure!(
                next == '\\' || next == '"',
                "지원하지 않는 등록값 문자입니다"
            );
            result.push(next)
        } else {
            ensure!(c != '"' && !c.is_control(), "등록값의 제어 문자");
            result.push(c)
        }
    }
    Ok(result)
}
fn protocol(scheme: &str) -> String {
    format!("Software\\Classes\\{scheme}\\shell\\open\\command")
}
fn registration(prefix: &Path) -> Result<BTreeMap<(String, String), String>> {
    let talk = protocol(SCHEMES[0]);
    let open = protocol(SCHEMES[1]);
    let keys = [
        (UNINSTALL, "DisplayName"),
        (UNINSTALL, "DisplayVersion"),
        (UNINSTALL, "DisplayIcon"),
        (UNINSTALL, "Publisher"),
        (AUTO, "Talk"),
        (&talk, "@"),
        (&open, "@"),
    ];
    let entries = registry::selected(&prefix.join("user.reg"), 32 * MIB, &keys)?;
    let mut map = BTreeMap::new();
    for ((section, name), entry) in keys.into_iter().zip(entries) {
        if let Some(bytes) = entry {
            let value = unquote(std::str::from_utf8(&bytes).context("등록값 인코딩 오류")?)?;
            map.insert((section.to_string(), name.to_string()), value);
        }
    }
    Ok(map)
}
pub fn inspect(prefix: &Path) -> Result<App> {
    let c = store::under(prefix, Path::new("drive_c"))?;
    let reg = registration(prefix)?;
    let get = |key: &str, name: &str| {
        reg.get(&(key.to_owned(), name.to_owned()))
            .map(String::as_str)
    };
    ensure!(
        matches!(
            get(UNINSTALL, "DisplayName"),
            Some("KakaoTalk" | "카카오톡")
        ) && get(UNINSTALL, "Publisher") == Some("Kakao Corp."),
        "앱의 등록 정보가 다릅니다"
    );
    ensure!(
        get(UNINSTALL, "DisplayVersion") == Some(auth::VERSION),
        "미검증 앱 버전입니다. 기존 데이터는 보존했습니다"
    );
    ensure!(
        get(AUTO, "Talk").is_none(),
        "전용 환경에서 자동 시작 항목이 감지되었습니다. 다시 실행하기 전에 확인하세요"
    );
    let exe = get(UNINSTALL, "DisplayIcon").context("설치 실행 파일 경로가 없습니다")?;
    let path = relative(exe)?;
    let user = path
        .strip_prefix("users")?
        .components()
        .next()
        .context("사용자 경로가 없습니다")?
        .as_os_str();
    let home = Path::new("users").join(user);
    ensure!(
        path.starts_with(home.join("AppData/Local/Programs"))
            && path.ends_with(Path::new("bin").join(UI_NAME)),
        "검증하지 않은 앱 설치 구조입니다"
    );
    for scheme in SCHEMES {
        ensure!(
            get(&protocol(scheme), "@") == Some(&format!("\"{exe}\" \"%1\"")),
            "프로토콜 등록이 실행 대상과 다릅니다"
        );
    }
    let programs = store::under(
        &c,
        &home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs"),
    )?;
    let mut matches = Vec::new();
    for item in fs::read_dir(programs)? {
        let item = item?;
        if item.file_type()?.is_file()
            && item
                .path()
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("lnk"))
            && let Ok((target, work)) = link(&store::bytes(&item.path(), MIB)?)
            && target == exe
        {
            matches.push(work)
        }
    }
    ensure!(
        matches.len() == 1,
        "설치 바로가기와 등록된 시작 대상을 대조할 수 없습니다"
    );
    let work = store::under(&c, &relative(&matches[0])?)?;
    let ui = store::under(&c, &path)?;
    ensure!(
        work.is_dir() && work.join("bin").join(UI_NAME) == ui,
        "실행 작업 폴더가 일치하지 않습니다"
    );
    expected(&ui, 64, auth::VERSION)?;
    // The window class, event dispatcher and animation assumptions depend
    // on the Windows plugin and Quick modules as well as QtCore and QtGui.
    // File presence alone makes no claim about the active rendering backend.
    for dll in [
        "bin/Qt6Core.dll",
        "bin/Qt6Gui.dll",
        "bin/Qt6Qml.dll",
        "bin/Qt6Quick.dll",
        "bin/Qt6Widgets.dll",
        QWINDOWS,
    ] {
        expected(&store::under(&work, Path::new(dll))?, 64, auth::QT)
            .with_context(|| format!("{dll} 버전 또는 아키텍처 불일치"))?;
    }
    ensure!(
        store::tree(&work, false)? == auth::APP_TREE,
        "공식 앱 파일이 바뀌었습니다. 미검증 업데이트 또는 손상으로 실행을 보류합니다. 대화 데이터는 건드리지 않습니다"
    );
    Ok(App {
        ui,
        work,
        win_path: exe.to_owned(),
    })
}
pub fn uri(input: &str) -> Result<()> {
    let err = "허용되지 않는 카카오 링크입니다";
    ensure!(input.len() <= 2048 && input.is_ascii(), err);
    let (scheme, body) = input.split_once("://").context(err)?;
    ensure!(
        SCHEMES.contains(&scheme)
            && body
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric),
        err
    );
    // Check every decoding layer without passing decoded strings to Wine.
    // Nested OAuth return URLs may legitimately contain escaped percent signs.
    ensure!(
        body.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&c)),
        err
    );
    let mut data = body.as_bytes().to_vec();
    for depth in 0..=5 {
        let text = std::str::from_utf8(&data).map_err(|_| anyhow::anyhow!(err))?;
        ensure!(
            !text
                .chars()
                .any(|c| c.is_control() || matches!(c, '"' | '\\' | '\u{2028}' | '\u{2029}')),
            err
        );
        let mut out = Vec::with_capacity(data.len());
        let mut i = 0;
        while i < data.len() {
            if data[i] == b'%' {
                let digit = |j: usize| data.get(j).and_then(|b| (*b as char).to_digit(16));
                if let (Some(hi), Some(lo)) = (digit(i + 1), digit(i + 2)) {
                    out.push((hi * 16 + lo) as u8);
                    i += 3;
                    continue;
                }
                ensure!(depth != 0, err);
            }
            out.push(data[i]);
            i += 1;
        }
        if out == data {
            return Ok(());
        }
        data = out;
    }
    bail!(err)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_links() {
        for s in [
            "kakaotalk://open?q=%ED%95%9C",
            "kakaoopen://example?a=b&c=d",
        ] {
            uri(s).unwrap()
        }
        for s in [
            "http://example",
            "kakaotalk://",
            "kakaoopen://-flag",
            "KAKAOOPEN://a",
            "kakaotalk://a b",
            "kakaotalk://a%00",
            "kakaoopen://x%0d",
            "kakaotalk://x%22",
            "kakaotalk://x%",
            "kakaoopen://x\\y",
            "kakaoopen://a\0",
            "kakaoopen://a\"b",
        ] {
            assert!(uri(s).is_err())
        }
        for s in [
            "kakaotalk://p%250A",
            "kakaotalk://p%255C",
            "kakaoopen://p%ff",
            "kakaoopen://p%252522",
            "kakaotalk://p%E2%80%A9",
            "kakaotalk://p%C2%80",
        ] {
            assert!(uri(s).is_err());
        }
        for s in [
            "kakaoopen://test?arg=100%25",
            "kakaotalk://map?url=https%3A%2F%2Fexample.org%2F%25ED%2595%259C",
        ] {
            uri(s).unwrap();
        }
        assert!(uri(&format!("kakaoopen://{}", "a".repeat(2048))).is_err())
    }
    #[test]
    fn localized() {
        assert_eq!(
            unquote(r#""\xce74\xce74\xc624\xd1a1""#).unwrap(),
            "카카오톡"
        );
        for x in [
            r#""\x00""#,
            r#""\x0000""#,
            r#""\x005c""#,
            r#""\x0022""#,
            r#""\xd800""#,
        ] {
            assert!(unquote(x).is_err())
        }
    }
    #[test]
    fn drive_only() {
        for s in [
            r"Z:\a",
            r"\\server\name",
            r"C:\a\..\b",
            r"C:\a\.",
            r"C:\a:b",
            r"C:\a/b",
            r"C:\a\\b",
            r"C:\a.",
        ] {
            assert!(relative(s).is_err())
        }
        assert_eq!(relative(r"C:\a\b c").unwrap(), Path::new("a/b c"));
    }
    #[test]
    fn malformed() {
        for i in 0..300 {
            let mut b = vec![0xff; i];
            if i >= 4 {
                b[..4].copy_from_slice(&76u32.to_le_bytes())
            }
            assert!(link(&b).is_err())
        }
        assert!(unquote(r#""x\q""#).is_err())
    }
}

#[cfg(test)]
mod installation_tests {
    use super::*;
    #[test]
    fn simulated_unverified_update_and_startup_registration_are_rejected() {
        let (_tmp, s) = store::fixture();
        let prefix = s.data.join("test-prefix");
        store::create(&prefix).unwrap();
        store::create(&prefix.join("drive_c")).unwrap();
        let section = |s: &str| format!("[{}] 1234\n", s.replace('\\', "\\\\"));
        let start =
            section(UNINSTALL) + "\"DisplayName\"=\"KakaoTalk\"\n\"Publisher\"=\"Kakao Corp.\"\n";
        let original = format!("{}\"DisplayVersion\"=\"{}\"\n", start, auth::VERSION);
        let changed = format!("{start}\"DisplayVersion\"=\"99.0.0.0\"\n");
        let startup = format!("{original}{}\"Talk\"=\"unexpected\"\n", section(AUTO));
        let duplicate = format!("{original}\"DisplayVersion\"=\"0.0.0.0\"\n");
        let different = format!("{original}\"DisplayIcon\"=\"Z:\\\\Other.exe\"\n");
        for (doc, msg) in [
            (changed, "미검증 앱"),
            (startup.replace("Talk\"=", "talk\"="), "자동 시작"),
            (startup, "자동 시작"),
            (
                duplicate.replace("\"DisplayVersion\"=\"0.", "\"displayversion\"=\"0."),
                "중복",
            ),
            (duplicate, "중복"),
            (different, "C 드라이브"),
        ] {
            store::atomic(&prefix.join("user.reg"), doc.as_bytes()).unwrap();
            let before = store::tree(&prefix, false).unwrap();
            let e = inspect(&prefix).err().unwrap().to_string();
            assert!(e.contains(msg), "{e}");
            assert_eq!(store::tree(&prefix, false).unwrap(), before);
        }
    }
    #[test]
    fn unsupported_platform_and_truncated_pe_are_rejected() {
        let (_tmp, s) = store::fixture();
        let path = s.cache.join("fixture.bin");
        for bytes in [&b""[..], &b"MZ"[..], &[0xff; 64][..], &[0; 192][..]] {
            store::atomic(&path, bytes).unwrap();
            assert!(pe(&path).is_err());
        }
        let mut fake = vec![0; 1024];
        fake[0..2].copy_from_slice(b"MZ");
        fake[60..64].copy_from_slice(&128u32.to_le_bytes());
        fake[128..132].copy_from_slice(b"PE\0\0");
        for (machine, magic) in [
            (0xaa64u16, 0x20bu16),
            (0x8664, 0x10b),
            (0x14c, 0x20b),
            (0x14c, 0x10b),
            (0x8664, 0x20b),
        ] {
            fake[132..134].copy_from_slice(&machine.to_le_bytes());
            fake[152..154].copy_from_slice(&magic.to_le_bytes());
            store::atomic(&path, &fake).unwrap();
            assert!(pe(&path).is_err());
        }
    }
}
