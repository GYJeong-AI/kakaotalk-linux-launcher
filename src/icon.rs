//! User-local desktop icon for the already verified Windows application.
//! The PNG streams are copied verbatim. No executable or shell is invoked.
use crate::{
    auth,
    store::{self, MIB, Store},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    os::unix::fs::{FileExt, MetadataExt},
    path::{Path, PathBuf},
};

const TEMPLATE: &str = include_str!("../packaging/kakaotalk-linux-launcher.desktop");
const SYS: &str = "/usr/bin/kakaotalk-linux-launcher";
const FALLBACK: &str = "/usr/share/icons/hicolor/scalable/apps/kakaotalk-linux-launcher.svg";
const HI: usize = 1 << 31;
fn part(data: &[u8], i: usize, len: usize) -> Result<&[u8]> {
    data.get(i..i.saturating_add(len))
        .context("잘못된 PE 리소스 범위")
}
fn u16at(d: &[u8], i: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(part(d, i, 2)?.try_into()?) as usize)
}
fn word(d: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(part(d, i, 4)?.try_into()?) as usize)
}
struct Resources {
    data: Vec<u8>,
    rva: usize,
}
impl Resources {
    fn open(ui: &Path) -> Result<Self> {
        let f = store::input(ui, 1024 * MIB)?;
        let mut dos = [0; 64];
        f.read_exact_at(&mut dos, 0)?;
        ensure!(&dos[..2] == b"MZ", "DOS 헤더");
        let start = word(&dos, 60)? as u64;
        let mut nt = [0; 24];
        f.read_exact_at(&mut nt, start)?;
        let n = u16at(&nt, 6)?;
        let size = u16at(&nt, 20)?;
        ensure!(
            &nt[..4] == b"PE\0\0" && (1..=96).contains(&n) && (136..=4096).contains(&size),
            "PE 헤더"
        );
        let mut table = vec![0; size + 40 * n];
        f.read_exact_at(&mut table, start + 24)?;
        ensure!(
            u16at(&table, 0)? == 0x20b && word(&table, 108)? >= 3,
            "PE32+ 데이터 디렉터리"
        );
        let rva = word(&table, 128)?;
        let len = word(&table, 132)?;
        ensure!(
            rva != 0 && (16..=4 * 1024 * 1024).contains(&len),
            "리소스 크기"
        );
        for s in table[size..].chunks_exact(40) {
            if let Some(offset) = rva.checked_sub(word(s, 12)?)
                && offset + len <= word(s, 16)?
            {
                let mut data = vec![0; len];
                f.read_exact_at(&mut data, (word(s, 20)? + offset) as u64)?;
                return Ok(Self { data, rva });
            }
        }
        anyhow::bail!("리소스 섹션 없음")
    }
    fn entries(&self, pos: usize) -> Result<impl Iterator<Item = (usize, usize)> + '_> {
        let d = &self.data;
        let n = u16at(d, pos + 12)? + u16at(d, pos + 14)?;
        ensure!(n <= 4096, "리소스 항목 수");
        Ok(part(d, pos + 16, n * 8)?.chunks_exact(8).map(|s| {
            let w = |p| u32::from_le_bytes([s[p], s[p + 1], s[p + 2], s[p + 3]]) as usize;
            (w(0), w(4))
        }))
    }
    fn dir(&self, parent: usize, id: usize) -> Result<usize> {
        self.entries(parent)?
            .find(|&(k, v)| k == id && v & HI != 0)
            .map(|(_, v)| v - HI)
            .context("리소스 폴더 없음")
    }
    fn blob(&self, dir: usize, lang: usize) -> Result<&[u8]> {
        let (_, row) = self
            .entries(dir)?
            .find(|&(k, v)| k == lang && v < HI)
            .context("아이콘 언어 없음")?;
        let offset = word(&self.data, row)?
            .checked_sub(self.rva)
            .context("리소스 주소")?;
        part(&self.data, offset, word(&self.data, row + 4)?)
    }
    fn images(&self) -> Result<Vec<(usize, &[u8])>> {
        let groups = self.dir(0, 14)?;
        let icons = self.dir(0, 3)?;
        let group = self
            .entries(groups)?
            .find(|&(key, child)| {
                key >= HI
                    && child >= HI
                    && part(&self.data, key - HI, 16).ok() == Some(b"\x07\0I\0D\0I\0_\0A\0P\0P\0")
            })
            .context("IDI_APP 없음")?
            .1
            - HI;
        let (lang, _) = self.entries(group)?.next().context("아이콘 언어")?;
        let g = self.blob(group, lang)?;
        let n = u16at(g, 4)?;
        ensure!(
            word(g, 0)? == 65536 && (1..=32).contains(&n) && g.len() == 6 + n * 14,
            "아이콘 그룹"
        );
        let mut out = Vec::new();
        for row in g[6..].chunks_exact(14) {
            let size = if row[0] == 0 { 256 } else { row[0] as usize };
            let png = self.blob(self.dir(icons, u16at(row, 12)?)?, lang)?;
            ensure!(
                row[0] == row[1]
                    && u16at(row, 6)? == 32
                    && png.len() == word(row, 8)?
                    && png.len() <= 512 * 1024
                    && png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
                    && part(png, 16, 8)? == (size as u32).to_be_bytes().repeat(2)
                    && part(png, 24, 2)? == [8, 6]
                    && png.ends_with(b"IEND\xae\x42\x60\x82"),
                "RGBA PNG 형식"
            );
            out.push((size, png));
        }
        out.sort_unstable_by_key(|p| p.0);
        ensure!(out.windows(2).all(|w| w[0].0 != w[1].0), "아이콘 크기 중복");
        Ok(out)
    }
}
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Receipt {
    ui: String,
    images: Vec<(usize, String)>,
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn valid_png(dir: &Path, hash: &str) -> bool {
    valid_hash(hash)
        && store::bytes(&dir.join(format!("{hash}.png")), 512 * 1024)
            .is_ok_and(|b| store::sha(&b) == hash)
}
// The user-local pair is optional. Do not distribute Kakao artwork in our packages.
const CLASSIC_PNG: &str = "834be90f6e6205176cab23db6d3a9ae1a906a5b370f104f3429b1e789ff195b5";
const CLASSIC_RGBA: &str = "89043a200f335eaf68edf527bb6406cc24763c6c64a837dbb8bbfcad61897337";

pub fn classic(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let rgba = dir.join(format!("{CLASSIC_RGBA}.rgba"));
    if !valid_png(dir, CLASSIC_PNG)
        || !store::bytes(&rgba, 80 * 80 * 4)
            .is_ok_and(|b| b.len() == 80 * 80 * 4 && store::sha(&b) == CLASSIC_RGBA)
    {
        return None;
    }
    Some((dir.join(format!("{CLASSIC_PNG}.png")), rgba))
}

fn cache(dir: &Path, ui: &Path) -> Result<PathBuf> {
    if let Some((png, _)) = classic(dir) {
        return Ok(png);
    }
    let receipt = dir.join("v1.json");
    // Bind the cached list (including every size) to the pinned desktop image.
    // A new, independently approved build can rebuild the index from PE resources.
    if let Ok(bytes) = store::bytes(&receipt, 8192)
        && (auth::UI != "9e227efbed7827215564d8a82f59222d7d8eecd9c53ba82ae82d520cafc672bc"
            || store::sha(&bytes)
                == "5346da91f3206d61bbe2572018b95badcd2f1a3e8a00ca6cda6700db5c9c0b61")
        && let Ok(r) = serde_json::from_slice::<Receipt>(&bytes)
        && r.ui == auth::UI
        && (1..=32).contains(&r.images.len())
        && r.images.windows(2).all(|w| w[0].0 < w[1].0)
        && r.images.iter().all(|(_, h)| valid_png(dir, h))
        && let Some((_, hash)) = r.images.last()
    {
        return Ok(dir.join(format!("{hash}.png")));
    }
    let res = Resources::open(ui)?;
    let mut images = Vec::new();
    for (size, bytes) in res.images()? {
        let hash = store::sha(bytes);
        if !valid_png(dir, &hash) {
            store::atomic(&dir.join(format!("{hash}.png")), bytes)?;
        }
        images.push((size, hash));
    }
    let path = dir.join(format!(
        "{}.png",
        images.last().context("빈 이미지 그룹")?.1
    ));
    store::write_json(
        &receipt,
        &Receipt {
            ui: auth::UI.to_owned(),
            images,
        },
    )?;
    Ok(path)
}
fn replace(text: &str, root: &Path, dir: &Path, icon: &Path) -> Result<String> {
    let section = text
        .strip_prefix("[Desktop Entry]\n")
        .context("desktop 헤더")?
        .split("\n[")
        .next()
        .unwrap_or("");
    let mut icons = section.lines().filter_map(|s| s.strip_prefix("Icon="));
    let old = icons.next().context("desktop 아이콘 없음")?;
    let p = Path::new(old);
    ensure!(
        icons.next().is_none()
            && section
                .lines()
                .any(|s| s == "StartupWMClass=kakaotalkui.exe")
            && (old == FALLBACK
                || old == "kakaotalk-linux-launcher"
                || p == root.join("icons/hicolor/scalable/apps/kakaotalk-linux-launcher.svg")
                || (p.parent() == Some(dir)
                    && p.extension().is_some_and(|v| v == "png")
                    && p.file_stem()
                        .and_then(|v| v.to_str())
                        .is_some_and(valid_hash))),
        "사용자 지정 아이콘 또는 등록 정보 보존"
    );
    let v = icon.to_str().context("아이콘 경로")?;
    ensure!(!v.contains(['\n', '\r', '\\', '\t']), "desktop 경로");
    Ok(text.replacen(&format!("\nIcon={old}"), &format!("\nIcon={v}"), 1))
}
fn owned(path: &Path, dir: bool) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    ensure!(
        m.uid() == unsafe { libc::geteuid() }
            && m.mode() & 0o022 == 0
            && if dir {
                m.is_dir()
            } else {
                m.is_file() && m.nlink() == 1
            },
        "desktop 소유권 또는 권한"
    );
    Ok(())
}
pub fn sync(s: &Store, ui: &Path) -> Result<bool> {
    ensure!(!s.is_trial(), "독립 시험판");
    let root = s.data.parent().context("데이터 위치")?;
    let exe = env::current_exe()?;
    let apps = root.join("applications");
    let file = apps.join("kakaotalk-linux-launcher.desktop");
    let exists = file.try_exists()?;
    let text = if exists {
        owned(&file, false)?;
        String::from_utf8(store::bytes(&file, 64 * 1024)?)?
    } else {
        ensure!(fs::symlink_metadata(&file).is_err(), "손상된 desktop 링크");
        if exe == Path::new(SYS) {
            TEMPLATE.to_owned()
        } else {
            let local = env::home_dir()
                .context("홈 경로")?
                .join(".local/bin/kakaotalk-linux-launcher");
            let v = local.to_str().context("로컬 경로")?;
            ensure!(
                local.canonicalize()? == exe
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/-._".contains(&b)),
                "등록되지 않은 실행기"
            );
            TEMPLATE.replace(SYS, v)
        }
    };
    let bin = text
        .lines()
        .find_map(|v| v.strip_prefix("TryExec="))
        .context("desktop 실행기")?;
    ensure!(
        Path::new(bin).is_absolute()
            && fs::canonicalize(bin)? == exe
            && text.lines().any(|v| v == format!("Exec={bin} desktop %u")),
        "다른 실행기의 등록 정보 보존"
    );
    if !apps.try_exists()? {
        fs::create_dir(&apps)?;
    }
    owned(&apps, true)?;
    let dir = s.data.join("icons");
    store::directory(&dir)?;
    let icon = cache(&dir, ui)?;
    let next = replace(&text, root, &dir, &icon)?;
    if exists && next == text {
        return Ok(false);
    }
    if exists {
        ensure!(
            store::bytes(&file, 64 * 1024)? == text.as_bytes(),
            "등록 정보 변경 감지"
        );
    } else {
        ensure!(!file.try_exists()?, "등록 중복");
    }
    store::atomic(&file, next.as_bytes())?;
    Ok(true)
}
pub fn on_ready(s: &Store, ui: &Path) {
    if !s.is_trial() && sync(s, ui).is_err() {
        report!("앱 아이콘 자동 등록 보류. 기존 등록을 유지합니다. icon-sync로 확인하세요.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_desktop() {
        let dir = Path::new("/tmp/icons");
        let target = dir.join(format!("{}.png", "f".repeat(64)));
        let change = |s: &str| replace(s, Path::new("/tmp"), dir, &target);
        let a = change(TEMPLATE).unwrap();
        assert_eq!(a, TEMPLATE.replace(FALLBACK, target.to_str().unwrap()));
        assert_eq!(change(&a).unwrap(), a);
        assert!(change(&TEMPLATE.replace(FALLBACK, "/tmp/user.png")).is_err());
        assert!(change(&TEMPLATE.replace("Icon=", "Icon=custom\nIcon=")).is_err());
        assert!(change(&TEMPLATE.replace("kakaotalkui.exe", "other")).is_err());
    }
    #[test]
    fn reject_bogus_cached_image() {
        let (_tmp, store) = store::fixture();
        let dir = store.data.join("icons");
        store::create(&dir).unwrap();
        store::atomic(&dir.join(format!("{CLASSIC_PNG}.png")), b"invalid").unwrap();
        store::atomic(&dir.join(format!("{CLASSIC_RGBA}.rgba")), &[0; 64]).unwrap();
        assert!(classic(&dir).is_none());
        let bad = b"truncated";
        let digest = store::sha(bad);
        store::write_json(
            &dir.join("v1.json"),
            &Receipt {
                ui: auth::UI.into(),
                images: vec![(1, digest.clone())],
            },
        )
        .unwrap();
        let path = dir.join(format!("{digest}.png"));
        store::atomic(&path, bad).unwrap();
        assert!(cache(&dir, &path).is_err());
        assert_eq!(store::bytes(&path, 16).unwrap(), bad);
    }

    #[test]
    fn malformed_resources() {
        for n in 0..512 {
            for val in [0, 1, 128, 255] {
                let r = Resources {
                    data: vec![val; n],
                    rva: 0x1000,
                };
                assert!(r.images().is_err());
            }
        }
        assert!(!valid_hash(&"../bad".repeat(10)));
    }
}
