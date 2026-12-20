use crate::{
    auth,
    store::{self, MIB, Scratch, Store},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Runtime {
    #[serde(rename = "12.0-rc2-ktn13")]
    Tuned,
    #[serde(rename = "12.0-rc2-ktn14-test")]
    Popup,
    #[serde(rename = "12.0-rc2-ktn15-test")]
    Present,
    #[serde(rename = "12.0-rc2-ktn16-test")]
    Dropdown,
    #[serde(rename = "12.0-rc2-ktn17-test")]
    Return,
    #[serde(rename = "12.0-rc2-ktn17-classic")]
    Classic,
    #[serde(rename = "12.0-rc2")]
    Candidate,
    #[serde(rename = "11.0")]
    Stable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Driver {
    X11,
    Wayland,
}
impl Driver {
    pub fn parse(v: &str) -> Result<Self> {
        match v {
            "x11" => Ok(Self::X11),
            "wayland" => Ok(Self::Wayland),
            _ => bail!("x11 또는 wayland를 지정하세요"),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::X11 => "x11",
            Self::Wayland => "wayland",
        }
    }
    pub fn display(self) -> Result<()> {
        let name = match self {
            Self::X11 => "DISPLAY",
            Self::Wayland => "WAYLAND_DISPLAY",
        };
        ensure!(
            std::env::var_os(name).is_some_and(|v| !v.is_empty()),
            "선택한 그래픽 세션이 없습니다 ({name})"
        );
        Ok(())
    }
}

pub struct Build {
    pub id: &'static str,
    pub name: &'static str,
    pub upstream_tree: Option<&'static str>,
    pub archive: &'static str,
    pub package_hash: &'static str,
    pub tree_hash: &'static str,
    pub length: u64,
    pub core: [&'static str; 4],
}
const HOT: [&str; 4] = [
    "bin/wine",
    "bin/wineserver",
    "lib/wine/x86_64-unix/ntdll.so",
    "lib/wine/x86_64-unix/win32u.so",
];
const WIN32U: &str = "95b29072d6448476b0e64b249612bbe5e7798b3782af93d6c739c0dec4ae6a49";
pub(crate) const SERVER: &str = "f1d32ad1eaf7981055f5e97e0419eee0abe303c3f94121af549e6ebea29e913f";
const WINEX11: &str = "8c8ebc839a9e212252fd6af1826d65629a493c9f118e45cf5babc88bd2b2886c";
const ALPHA_X11: &str = "d1074e9eecad9ee9cc85525af55686795c25ce7dfa0e3a39c15a5b73ebc2bf06";
const PRESENT_X11: &str = "ecd0769b496e92207e156b4e5e5ceeb89469e88449ff7b0444445dabea601daa";
const CLASSIC_X11: &str = "a65c156327f22086ab57aee8f20d70ecd67ec6bde3f02e5d96aee88cd564d56c";
const CLASSIC_PATCH: &[u8] = include_bytes!("../wine-patches/0018-classic-tray.patch");
const RETURN_X11: &str = "d3e388959c11b6cc323115b6748fafa29b8557c7bf504f5ce5780b82b32204a4";
const RETURN_PATCH: &[u8] = include_bytes!("../wine-patches/0017-qt-return.patch");
const DROPDOWN_X11: &str = "79a9a2ba0420219c76d53c3ea8cb25833e8106e3aa52806781b3900d5b43d211";
const DROPDOWN_PATCH: &[u8] = include_bytes!("../wine-patches/0016-qt-dropdown.patch");
const PRESENT_PATCH: &[u8] = include_bytes!("../wine-patches/0015-qt-popup-present.patch");
const ALPHA_PATCH: &[u8] = include_bytes!("../wine-patches/0014-qt-popup-alpha.patch");
const X11: &str = "lib/wine/x86_64-unix/winex11.so";
pub const IMM32: &str = "41b7f2c9a71981aeb8f4a60b40217a507c4e85bc4210fb46f8fff54cbd4c9c5f";
pub(crate) const IMM: &str = "lib/wine/x86_64-windows/imm32.dll";
pub const DWRITE: &str = "8040132a3071e3fff1f0d9793cbfc676d6f891a7a3716125db637fe43d43845b";
const DWRITE_PATH: &str = "lib/wine/x86_64-windows/dwrite.dll";
pub(crate) const PREFIX_MODULES: [(&str, &str, &str); 2] = [
    ("imm32.dll", IMM, IMM32),
    ("dwrite.dll", DWRITE_PATH, DWRITE),
];
const COLR_PATCH: &[u8] = include_bytes!("../wine-patches/0008-dwrite-colr.patch");
const IME_ORDER_PATCH: &[u8] = include_bytes!("../wine-patches/0013-qt-ime-order.patch");
const PACING_PATCH: &[u8] = include_bytes!("../wine-patches/0012-qt-pacing.patch");
const SURFACE_PATCH: &[u8] = include_bytes!("../wine-patches/0011-qt-surface.patch");
const COARSE_PATCH: &[u8] = include_bytes!("../wine-patches/0010-qt-coarse.patch");
const TIMER_PATCH: &[u8] = include_bytes!("../wine-patches/0009-qt-timer.patch");
const FOCUS_PATCH: &[u8] = include_bytes!("../wine-patches/0007-qt-hangul-focus.patch");
const RESIZE_PATCH: &[u8] = include_bytes!("../wine-patches/0003-qt-interactive-resize.patch");
const POPUP_PATCH: &[u8] = include_bytes!("../wine-patches/0004-tray-popup.patch");
const DISPATCH_PATCH: &[u8] = include_bytes!("../wine-patches/0005-qt-dispatch.patch");
const ANCHOR_PATCH: &[u8] = include_bytes!("../wine-patches/0006-qt-press-anchor.patch");
const TRAY_PATCH: &[u8] = include_bytes!("../wine-patches/0002-standalone-tray.patch");
pub const PATCH_NAME: &str = "0001-qt-hangul-x11";
pub const PATCH: &[u8] = include_bytes!("../wine-patches/0001-qt-hangul-x11.patch");
#[cfg(feature = "tuned")]
fn patch_modules(root: &Path, x11: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let modules: [(&str, &str, &[u8]); 5] = [
        (HOT[1], SERVER, include_bytes!("../build/wine/wineserver")),
        (HOT[3], WIN32U, include_bytes!("../build/wine/win32u.so")),
        if x11 == CLASSIC_X11 {
            (
                X11,
                CLASSIC_X11,
                include_bytes!("../build/wine/winex11-classic.so"),
            )
        } else if x11 == RETURN_X11 {
            (
                X11,
                RETURN_X11,
                include_bytes!("../build/wine/winex11-return.so"),
            )
        } else if x11 == DROPDOWN_X11 {
            (
                X11,
                DROPDOWN_X11,
                include_bytes!("../build/wine/winex11-dropdown.so"),
            )
        } else if x11 == PRESENT_X11 {
            (
                X11,
                PRESENT_X11,
                include_bytes!("../build/wine/winex11-present.so"),
            )
        } else if x11 == ALPHA_X11 {
            (
                X11,
                ALPHA_X11,
                include_bytes!("../build/wine/winex11-popup.so"),
            )
        } else {
            (X11, WINEX11, include_bytes!("../build/wine/winex11.so"))
        },
        (IMM, IMM32, include_bytes!("../build/wine/imm32.dll")),
        (
            DWRITE_PATH,
            DWRITE,
            include_bytes!("../build/wine/dwrite.dll"),
        ),
    ];
    for (name, pin, bytes) in modules {
        ensure!(
            store::sha(bytes) == pin,
            "Wine 모듈의 빌드 지문이 일치하지 않습니다"
        );
        let path = store::under(root, Path::new(name))?;
        store::atomic(&path, bytes)?;
        store::check(&path, pin)?;
        if name == HOT[1] {
            let server = store::input(&path, 4 * MIB)?;
            server.set_permissions(fs::Permissions::from_mode(0o700))?;
            server.sync_all()?;
            check_program(&path)?;
        }
    }
    Ok(())
}
#[cfg(not(feature = "tuned"))]
fn patch_modules(_: &Path, _: &str) -> Result<()> {
    bail!("전용 Wine 모듈이 없는 개발 빌드입니다. tuned 기능으로 다시 빌드하세요")
}
impl Runtime {
    pub fn tuned(self) -> bool {
        matches!(
            self,
            Self::Tuned
                | Self::Popup
                | Self::Present
                | Self::Dropdown
                | Self::Return
                | Self::Classic
        )
    }

    pub fn patches(self) -> Vec<String> {
        if self.tuned() {
            let mut list = vec![
                format!("{PATCH_NAME}@{}", store::sha(PATCH)),
                format!("0002-standalone-tray@{}", store::sha(TRAY_PATCH)),
                format!("0003-qt-interactive-resize@{}", store::sha(RESIZE_PATCH)),
                format!("0004-tray-popup@{}", store::sha(POPUP_PATCH)),
                format!("0005-qt-dispatch@{}", store::sha(DISPATCH_PATCH)),
                format!("0006-qt-press-anchor@{}", store::sha(ANCHOR_PATCH)),
                format!("0007-qt-hangul-focus@{}", store::sha(FOCUS_PATCH)),
                format!("0008-dwrite-colr@{}", store::sha(COLR_PATCH)),
                format!("0009-qt-timer@{}", store::sha(TIMER_PATCH)),
                format!("0010-qt-coarse@{}", store::sha(COARSE_PATCH)),
                format!("0011-qt-surface@{}", store::sha(SURFACE_PATCH)),
                format!("0012-qt-pacing@{}", store::sha(PACING_PATCH)),
                format!("0013-qt-ime-order@{}", store::sha(IME_ORDER_PATCH)),
                format!("win32u@{WIN32U}"),
                format!("winex11@{}", self.build().x11()),
                format!("imm32@{IMM32}"),
                format!("dwrite@{DWRITE}"),
                format!("wineserver@{SERVER}"),
            ];
            if matches!(
                self,
                Self::Popup | Self::Present | Self::Dropdown | Self::Return | Self::Classic
            ) {
                list.push(format!("0014-qt-popup-alpha@{}", store::sha(ALPHA_PATCH)));
            }
            if matches!(
                self,
                Self::Present | Self::Dropdown | Self::Return | Self::Classic
            ) {
                list.push(format!(
                    "0015-qt-popup-present@{}",
                    store::sha(PRESENT_PATCH)
                ));
            }
            if matches!(self, Self::Return | Self::Classic) {
                list.push(format!("0017-qt-return@{}", store::sha(RETURN_PATCH)));
            }
            if self == Self::Classic {
                list.push(format!("0018-classic-tray@{}", store::sha(CLASSIC_PATCH)));
            }
            if self == Self::Dropdown {
                list.push(format!("0016-qt-dropdown@{}", store::sha(DROPDOWN_PATCH)));
            }
            list
        } else {
            vec![]
        }
    }
    pub fn parse(v: &str) -> Result<Self> {
        match v {
            "12.0-rc2-ktn17-classic" => Ok(Self::Classic),
            "12.0-rc2-ktn17-test" => Ok(Self::Return),
            "12.0-rc2-ktn16-test" => Ok(Self::Dropdown),
            "12.0-rc2-ktn15-test" => Ok(Self::Present),
            "12.0-rc2-ktn14-test" => Ok(Self::Popup),
            "12.0-rc2-ktn13" => Ok(Self::Tuned),
            "12.0-rc2" => Ok(Self::Candidate),
            "11.0" => Ok(Self::Stable),
            _ => bail!("목록에 없는 Wine 빌드입니다"),
        }
    }
    pub fn build(self) -> Build {
        self.build_for(host() == Some(Host::Noble))
    }
    fn build_for(self, noble: bool) -> Build {
        let mut b = self.base();
        if noble && self.tuned() {
            let (id, hash) = match self {
                Self::Tuned => (
                    "wine-12.0-rc2-noble-ktn13-1529fc6e",
                    "1529fc6ebc16f70d88fb6698b196537c8cd054f4edec79c930fa23fd11d9eced",
                ),
                Self::Popup => (
                    "wine-12.0-rc2-noble-ktn14-test-657c0706",
                    "657c07060ac96a8f9f29222cc27acb3f34be7dbfac591e9b5000db76d50062bf",
                ),
                Self::Present => (
                    "wine-12.0-rc2-noble-ktn15-test-40f404ef",
                    "40f404ef841f77134cf9488f97e21778660a9045c1bcb6d68b4f1e6936bc7940",
                ),
                Self::Dropdown => (
                    "wine-12.0-rc2-noble-ktn16-test-2f0c922e",
                    "2f0c922e1bbe597794256917a4719015a3dbd93d41d2a06d39d55fff2501e6d8",
                ),
                Self::Return => (
                    "wine-12.0-rc2-noble-ktn17-test-fff5b462",
                    "fff5b462af935a1374a0e16b4c335a74ac68c5339a577d3de186a704f44dc495",
                ),
                Self::Classic => (
                    "wine-12.0-rc2-noble-ktn17-classic-c547690e",
                    "c547690e96873e77ff063f344bc2aef6e21f1b03388bff66ce872312e1bd298d",
                ),
                _ => unreachable!(),
            };
            b.id = id;
            b.tree_hash = hash;
        }
        b
    }
    fn base(self) -> Build {
        match self {
            Self::Classic => {
                let mut build = Self::Return.base();
                build.id = "wine-12.0-rc2-ktn17-classic-aa33a34a";
                build.tree_hash =
                    "aa33a34adeb008d4ae3e1bc67c68310120f3f0bc1659c1748d6e7020715790be";
                build
            }
            Self::Return => {
                let mut build = Self::Tuned.base();
                build.id = "wine-12.0-rc2-ktn17-test-34598af8";
                build.tree_hash =
                    "34598af876db5052a22cf9b7ed6292ef59d4404eb979ff4e33bf53036d0dc443";
                build
            }
            Self::Dropdown => {
                let mut build = Self::Tuned.base();
                build.id = "wine-12.0-rc2-ktn16-test-51d2e681";
                build.tree_hash =
                    "51d2e681340db6db816c6253ab08a76bf704b3d3c4c125be4614d3391427a099";
                build
            }
            Self::Present => {
                let mut build = Self::Tuned.base();
                build.id = "wine-12.0-rc2-ktn15-test-82f05939";
                build.tree_hash =
                    "82f05939317b4cf81c1cef3cbef2740a84995c06dda7e7593d8eb5767904acc0";
                build
            }
            Self::Popup => {
                let mut build = Self::Tuned.base();
                build.id = "wine-12.0-rc2-ktn14-test-42d69c02";
                build.tree_hash =
                    "42d69c02871c9ecc8793afe84321c5506055a6f148ffc8456681fc2093d0f6dd";
                build
            }
            Self::Tuned => {
                let mut build = Self::Candidate.base();
                build.id = "wine-12.0-rc2-ktn13-cb273dff";
                build.upstream_tree = Some(build.tree_hash);
                build.tree_hash =
                    "cb273dfff977967de06f9c1820414972754405545ba05117658748912f6b2638";
                build.core[1] = SERVER;
                build.core[3] = WIN32U;
                build
            }
            Self::Candidate => Build {
                upstream_tree: None,
                id: "wine-12.0-rc2-597a56c7",
                name: "wine-devel",
                archive: "wine-devel_12.0~rc2~resolute-1_amd64.deb",
                package_hash: "597a56c7dad7d83808efbf7f03ef2a4233efdf83d8439f0bddb0d33041fd1cd6",
                tree_hash: "2ca8c164062100a23322addc584db85f1ef5c04ef122b8528ac4ea95c65844de",
                length: 299_775_440,
                core: [
                    "7d82572990f3ceca00e92ccdee916c265ee0be4a91cfad35941491969e51009b",
                    "45d8c6ff42f6e582b89e4061ceadd6dde1533b28272ebf44b89932d6148fd2f1",
                    "087b083e1dc479d98e85547fc0a04697d5c6fc01331f34cc0161e521e4dda678",
                    "6c84e70e43f1b675a83907a7a81c9d87df80027e53c8a87aaa73b7418fc4459d",
                ],
            },
            Self::Stable => Build {
                upstream_tree: None,
                id: "wine-11.0-3ea24635",
                name: "wine-stable",
                archive: "wine-stable_11.0.0.0~resolute-1_amd64.deb",
                package_hash: "3ea2463584eb0891f3e1230c3d1d71d09c9f3a03f696d46d98d79bce17808194",
                tree_hash: "a74413037112b568c5272a8232b307cf6e82139139e9940e15d46dd2d0339679",
                length: 237_892_976,
                core: [
                    "0f3a7085de3c80201caa35015d70304f88872727e709002b2f73b5537b796c7b",
                    "5cd165352a18c7992b10bcf66aa5a0df8d6f00dbe03271f03d4f56dbd84d5673",
                    "2a975a7126d62b17b52f7be91549f24653e3358a0e070eac730d0fcd8f4272e1",
                    "c1138d892bb58479bdea2c3547180a19179b89d143657d663ba02d78569319cd",
                ],
            },
        }
    }
}
fn stat_stamp(dir: &Path) -> Result<String> {
    // Invalidate fast path on any entry change. A miss always needs the pinned tree hash.
    fn visit(dir: &Path, depth: u8, h: &mut Sha256) -> Result<()> {
        ensure!(depth < 24, "런타임 디렉터리 깊이 오류");
        let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_unstable_by_key(|d| d.file_name());
        for item in entries {
            let meta = fs::symlink_metadata(item.path())?;
            h.update(item.file_name().as_encoded_bytes());
            h.update([0]);
            for n in [
                meta.dev(),
                meta.ino(),
                meta.mode() as u64,
                meta.size(),
                meta.ctime() as u64,
                meta.ctime_nsec() as u64,
            ] {
                h.update(n.to_le_bytes());
            }
            if meta.is_dir() {
                visit(&item.path(), depth + 1, h)?
            }
        }
        Ok(())
    }
    let mut h = Sha256::new();
    visit(dir, 0, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}

impl Build {
    fn x11(&self) -> &'static str {
        if self.id == Runtime::Classic.build().id {
            CLASSIC_X11
        } else if self.id == Runtime::Return.build().id {
            RETURN_X11
        } else if self.id == Runtime::Dropdown.build().id {
            DROPDOWN_X11
        } else if self.id == Runtime::Present.build().id {
            PRESENT_X11
        } else if self.id == Runtime::Popup.build().id {
            ALPHA_X11
        } else {
            WINEX11
        }
    }

    pub fn root(&self, s: &Store) -> PathBuf {
        s.data.join("runtimes").join(self.id)
    }
    pub fn verify(&self, s: &Store, full: bool) -> Result<PathBuf> {
        let root = self.root(s);
        ensure!(
            fs::symlink_metadata(&root)
                .context("전용 Wine이 준비되지 않았습니다")?
                .is_dir(),
            "런타임 경로가 잘못되었습니다"
        );
        for (index, (file, digest)) in HOT.iter().zip(self.core).enumerate() {
            let path = store::under(&root, Path::new(file))?;
            store::check(&path, digest).context("Wine 핵심 구성 파일이 바뀌었습니다")?;
            if index < 2 {
                check_program(&path)?;
            }
        }
        if self.upstream_tree.is_some() {
            for name in ["wine", "wine-preloader"] {
                check_program(&store::under(
                    &root,
                    &Path::new("lib/wine/x86_64-unix").join(name),
                )?)?;
            }
            store::check(&store::under(&root, Path::new(X11))?, self.x11())
                .context("전용 X11 모듈 검증 실패")?;
            for (file, location, expected) in PREFIX_MODULES {
                store::check(&store::under(&root, Path::new(location))?, expected)
                    .with_context(|| format!("전용 Wine 모듈 {file} 검증 실패"))?;
            }
        }
        let stamp = stat_stamp(&root)?;
        let cache = s.state.join(format!("{}.stamp", self.id));
        if full || store::bytes(&cache, 100).ok().as_deref() != Some(stamp.as_bytes()) {
            ensure!(
                store::tree(&root, true)? == self.tree_hash && stat_stamp(&root)? == stamp,
                "Wine 런타임 검증 실패"
            );
            store::atomic(&cache, stamp.as_bytes())?;
        }
        Ok(root)
    }
    pub fn prepare(&self, s: &Store, deb: Option<&Path>) -> Result<PathBuf> {
        let root = self.root(s);
        match fs::symlink_metadata(&root) {
            Ok(_) => return self.verify(s, true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let (_stage, path) = self.stage(s, deb)?;
        store::install_dir(&path, &root)?;
        store::atomic(
            &s.state.join(format!("{}.stamp", self.id)),
            stat_stamp(&root)?.as_bytes(),
        )?;
        self.verify(s, false)
    }
    // Never extract over a running or damaged tree. The old directory stays
    // outside Scratch so it cannot be removed by an error or by Drop.
    pub fn repair(&self, s: &Store, deb: Option<&Path>) -> Result<()> {
        let root = self.root(s);
        stopped(&root)?;
        match fs::symlink_metadata(&root) {
            Ok(m) => ensure!(
                m.is_dir(),
                "런타임이 일반 디렉터리가 아닙니다. 복구를 중단합니다"
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.prepare(s, deb)?;
                report!("PASS 누락된 런타임 복구 완료 · {}", self.id);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
        if self.verify(s, true).is_ok() {
            report!("PASS 정상 런타임 유지 · {}", self.id);
            return Ok(());
        }
        let (_stage, path) = self.stage(s, deb)?;
        stopped(&root)?;
        let name = format!(".saved-{}-{}", self.id, store::nonce());
        let saved = root.with_file_name(&name);
        store::install_dir(&path, &saved)?;
        store::exchange_dirs(&root, &saved).context(
            "파일시스템에서 런타임을 원자적으로 교환하지 못했습니다. 두 폴더를 보존했습니다",
        )?;
        self.verify(s, true)
            .context("교체 후 재검증 실패. 이전 런타임도 보존했습니다")?;
        report!(
            "PASS 전용 Wine 복구 완료 · {} · 이전 폴더 runtimes/{name}",
            self.id
        );
        Ok(())
    }
    fn stage(&self, s: &Store, deb: Option<&Path>) -> Result<(Scratch, PathBuf)> {
        ensure!(
            self.upstream_tree.is_none() || cfg!(feature = "tuned"),
            "전용 Wine을 포함한 빌드를 사용하세요"
        );
        let noble = host() == Some(Host::Noble);
        ensure!(
            !noble || self.upstream_tree.is_some(),
            "Ubuntu 24.04는 전용 X11 런타임만 지원합니다"
        );
        store::space(&s.data, if noble { 3800 } else { 2400 })?;
        let stage = Scratch::new(&s.data.join("runtimes"))?;
        let pkg = stage.0.join("verified.deb");
        if let Some(path) = deb {
            store::copy_new(path, &pkg, self.length)?;
        } else {
            auth::download(
                &format!(
                    "https://dl.winehq.org/wine-builds/ubuntu/pool/main/w/wine/{}",
                    self.archive
                ),
                &pkg,
                self.length,
            )?;
        }
        ensure!(
            pkg.metadata()?.len() == self.length,
            "Wine 다운로드가 불완전합니다"
        );
        store::check(&pkg, self.package_hash).context("WineHQ 패키지 해시 불일치")?;
        let extracted = stage.0.join("unpack");
        let ok = Command::new("/usr/bin/dpkg-deb")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("TMPDIR", &stage.0)
            .arg("-x")
            .arg(&pkg)
            .arg(&extracted)
            .stdin(Stdio::null())
            .status()?;
        ensure!(ok.success(), "Wine 파일을 추출하지 못했습니다");
        let path = store::under(&extracted, &Path::new("opt").join(self.name))?;
        ensure!(
            store::tree(&path, true)? == self.upstream_tree.unwrap_or(self.tree_hash),
            "추출한 Wine과 승인된 빌드가 일치하지 않습니다"
        );
        if self.upstream_tree.is_some() {
            patch_modules(&path, self.x11())?;
            if noble {
                noble_adapters(&stage.0, &path, deb)?;
            }
            ensure!(
                store::tree(&path, true)? == self.tree_hash,
                "수정한 Wine 모듈과 전용 빌드 지문이 다릅니다"
            );
        }
        Ok((stage, path))
    }
}
// Tree digests intentionally describe file names and contents. A chmod
// leaves both unchanged, yet the launcher cannot start a non-executable
// loader or wineserver. Do not silently fix an unknown local mode.
fn check_program(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        metadata.is_file()
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o7522 == 0o0500,
        "전용 Wine 실행 권한이 잘못되었습니다. repair-runtime으로 복구하세요"
    );
    Ok(())
}

pub(crate) fn stopped(root: &Path) -> Result<()> {
    for entry in fs::read_dir("/proc")? {
        let item = entry?;
        if item
            .file_name()
            .as_encoded_bytes()
            .iter()
            .all(u8::is_ascii_digit)
            && fs::read_link(item.path().join("exe")).is_ok_and(|p| p.starts_with(root))
        {
            bail!(
                "전용 런타임 사용 중입니다. 해당 카카오톡을 정상 종료하고 잠시 후 다시 시도하세요"
            )
        }
    }
    Ok(())
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Host {
    Noble,
    Resolute,
}
fn release(info: &str) -> Option<Host> {
    let value = |key: &str| {
        let mut it = info.lines().filter_map(|line| line.strip_prefix(key));
        let v = it.next()?;
        it.next().is_none().then_some(
            v.strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v),
        )
    };
    match (
        value("ID=")?,
        value("VERSION_ID=")?,
        value("VERSION_CODENAME=")?,
    ) {
        ("ubuntu", "24.04", "noble") => Some(Host::Noble),
        ("ubuntu", "26.04", "resolute") => Some(Host::Resolute),
        _ => None,
    }
}
fn host() -> Option<Host> {
    static OS: std::sync::OnceLock<Option<Host>> = std::sync::OnceLock::new();
    *OS.get_or_init(|| {
        fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| release(&s))
    })
}
pub fn supported() -> Result<()> {
    ensure!(
        cfg!(target_os = "linux") && cfg!(target_arch = "x86_64"),
        "Ubuntu amd64 전용입니다"
    );
    ensure!(
        host().is_some(),
        "Ubuntu 26.04 또는 24.04(시험 지원) amd64 환경을 확인하세요"
    );
    Ok(())
}

// Keep the 32-bit Windows installer support in WineHQ's WoW64 build.
// Only the two FFmpeg and Wayland host adapters use the Noble ABI.
// Verify both archives, both adapters, and the complete final tree.
const NOBLE_DEB: &str = "wine-devel-amd64_12.0~rc2~noble-1_amd64.deb";
const NOBLE_SHA: &str = "c6a96addb258c907026fe8fcc26720e61b79b82939618df7948749d4fab83db0";
const NOBLE_MODULES: [(&str, &str); 2] = [
    (
        "lib/wine/x86_64-unix/winedmo.so",
        "0c9718785e3bc26ed487cb297cf53119b5355938e6cfa934dd186a36de9297ee",
    ),
    (
        "lib/wine/x86_64-unix/winewayland.so",
        "7fa55d525ce0ecec84f7e138c3de7c0c9fe37b076a207fc3d47a4764568e550b",
    ),
];
fn noble_adapters(tmp: &Path, target: &Path, local: Option<&Path>) -> Result<()> {
    let pkg = tmp.join("noble.deb");
    let max = 147_540_122;
    if let Some(path) = local {
        store::copy_new(&path.with_file_name(NOBLE_DEB), &pkg, max)
            .context("Ubuntu 24.04용 wine-devel-amd64 패키지도 같은 폴더에 준비하세요")?;
    } else {
        auth::download(
            &format!("https://dl.winehq.org/wine-builds/ubuntu/pool/main/w/wine/{NOBLE_DEB}"),
            &pkg,
            max,
        )?;
    }
    store::check(&pkg, NOBLE_SHA)?;
    let dest = tmp.join("noble");
    let ok = Command::new("/usr/bin/dpkg-deb")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", tmp)
        .arg("-x")
        .arg(&pkg)
        .arg(&dest)
        .stdin(Stdio::null())
        .status()?;
    ensure!(ok.success(), "Ubuntu 24.04 모듈 추출 실패");
    for (rel, pin) in NOBLE_MODULES {
        let path = store::under(&dest, &Path::new("opt/wine-devel").join(rel))?;
        let bytes = store::bytes(&path, 2 * MIB)?;
        ensure!(store::sha(&bytes) == pin, "Ubuntu 24.04 모듈 지문 불일치");
        store::atomic(&store::under(target, Path::new(rel))?, &bytes)?;
    }
    Ok(())
}
pub fn nanum() -> [(&'static str, &'static str); 2] {
    [
        (
            "NanumGothic.ttf",
            "48a28e97b34fc8e5b157657633670cd1b7de126cfc414da65ce9c3d5bc8be733",
        ),
        (
            "NanumGothicBold.ttf",
            "454eb3f503f377782a99eb84fc4bb7dde22a0f075d41b47427737f2985053bc9",
        ),
    ]
}
pub fn system_font(name: &str) -> PathBuf {
    Path::new("/usr/share/fonts/truetype/nanum").join(name)
}
pub fn prerequisites() -> Result<()> {
    supported()?;
    auth::tool()?;
    for (name, digest) in nanum() {
        store::check(&system_font(name), digest)
            .context("Ubuntu fonts-nanum 원본 글꼴을 확인하세요")?;
    }
    let output = Command::new("/usr/bin/locale")
        .env_clear()
        .arg("-a")
        .output()?;
    ensure!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .any(|s| s.eq_ignore_ascii_case("ko_KR.utf8")),
        "한국어 로케일 ko_KR.UTF-8이 필요합니다"
    );
    ensure!(
        store::input(Path::new("/etc/ssl/certs/ca-certificates.crt"), 10 * MIB)?
            .metadata()?
            .len()
            > 0,
        "신뢰 루트 인증서 파일이 필요합니다"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_allowlist_is_exact_and_runtime_roots_are_distinct() {
        let noble = "ID=ubuntu\nVERSION_ID=\"24.04\"\nVERSION_CODENAME=noble";
        assert_eq!(release(noble), Some(Host::Noble));
        assert_eq!(
            release("ID=ubuntu\nVERSION_ID=26.04\nVERSION_CODENAME=resolute"),
            Some(Host::Resolute)
        );
        for bad in [
            noble.replace("noble", "jammy"),
            noble.replace("24.04", "26.04"),
            noble.replace("ubuntu", "debian"),
            format!("{noble}\nID=ubuntu"),
        ] {
            assert_eq!(release(&bad), None);
        }
        for rt in [
            Runtime::Tuned,
            Runtime::Popup,
            Runtime::Present,
            Runtime::Dropdown,
            Runtime::Return,
            Runtime::Classic,
        ] {
            let a = rt.build_for(false);
            let b = rt.build_for(true);
            assert_ne!(a.id, b.id);
            assert_ne!(a.tree_hash, b.tree_hash);
            assert_eq!(a.core, b.core);
            assert!(b.id.ends_with(&b.tree_hash[..8]));
        }
    }
    #[test]
    fn repair_refuses_live_or_indirect_target_and_preserves_damaged_tree() {
        let (_tmp, s) = store::fixture();
        let build = Runtime::Tuned.build();
        let root = build.root(&s);
        let file = s.cache.join("truncated");
        store::atomic(&file, b"fake").unwrap();
        assert!(stopped(std::env::current_exe().unwrap().parent().unwrap()).is_err());
        std::os::unix::fs::symlink(&s.cache, &root).unwrap();
        assert!(build.repair(&s, Some(&file)).is_err());
        assert_eq!(fs::read_link(&root).unwrap(), s.cache);
        fs::remove_file(&root).unwrap();
        store::create(&root).unwrap();
        store::atomic(&root.join("original"), b"untouched").unwrap();
        assert!(build.repair(&s, Some(&file)).is_err());
        assert_eq!(
            store::bytes(&root.join("original"), 20).unwrap(),
            b"untouched"
        );
        assert_eq!(fs::read_dir(root.parent().unwrap()).unwrap().count(), 1);
    }
    #[test]
    fn runtime_changed_without_changing_its_size_invalidates_verification() {
        let (_tmp, s) = store::fixture();
        let root = s.data.join("runtimes").join("sample");
        store::create(&root).unwrap();
        let file = root.join("content");
        store::atomic(&file, b"original").unwrap();
        let stamp = stat_stamp(&root).unwrap();
        let seal = store::tree(&root, true).unwrap();
        store::atomic(&file, b"changed!").unwrap();
        assert_ne!(stamp, stat_stamp(&root).unwrap());
        assert_ne!(seal, store::tree(&root, true).unwrap());
    }

    #[test]
    fn reject_truncated_package_before_extraction() {
        let (_tmp, s) = store::fixture();
        let file = s.cache.join("short.deb");
        store::atomic(&file, b"!<arch>\n").unwrap();
        let build = Runtime::Tuned.build();
        let err = build.prepare(&s, Some(&file)).unwrap_err().to_string();
        if store::free(&s.data).unwrap() / MIB >= 2400 {
            assert!(err.contains("불완전"), "{err}");
        } else {
            assert!(err.contains("여유 공간"))
        }
        assert!(!build.root(&s).exists());
        assert_eq!(fs::read_dir(s.data.join("runtimes")).unwrap().count(), 0);
    }

    #[test]
    fn loader_and_server_permissions_must_allow_private_execution() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, s) = store::fixture();
        let path = s.data.join("wineserver");
        store::atomic(&path, b"fixture").unwrap();
        let digest = store::hash(&path).unwrap();
        for (mode, valid) in [
            (0o100, false),
            (0o600, false),
            (0o700, true),
            (0o755, true),
            (0o775, false),
            (0o707, false),
            (0o4700, false),
        ] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            // A non-root reader may hash the same bytes through all modes
            // here except the intentionally execute-only 0100 fixture.
            if mode & 0o400 != 0 {
                store::check(&path, &digest).unwrap();
            }
            assert_eq!(check_program(&path).is_ok(), valid);
        }
    }

    #[test]
    #[cfg(feature = "tuned")]
    fn pinned_server_only_gets_execute_bit_after_replacement() {
        let (_tmp, s) = store::fixture();
        let root = &s.data;
        for rel in [HOT[1], HOT[3], X11, IMM, DWRITE_PATH] {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            store::atomic(&path, b"test").unwrap();
        }
        patch_modules(root, WINEX11).unwrap();
        assert_eq!(Runtime::Tuned.build().core[1], SERVER);
        assert_ne!(Runtime::Candidate.build().core[1], SERVER);
        for (path, hash) in [
            (HOT[1], SERVER),
            (HOT[3], WIN32U),
            (X11, WINEX11),
            (IMM, IMM32),
            (DWRITE_PATH, DWRITE),
        ] {
            let mode = fs::metadata(root.join(path)).unwrap().mode() & 0o7777;
            assert_eq!(mode, if path == HOT[1] { 0o700 } else { 0o600 });
            store::check(&root.join(path), hash).unwrap();
        }
    }

    #[test]
    fn distinct_popup_recipes_share_only_the_pinned_base() {
        let stable = Runtime::Tuned;
        assert_eq!(crate::profile::Options::default().runtime, stable);
        let alpha = Runtime::Popup;
        let present = Runtime::Present;
        for (candidate, count) in [
            (stable, 13),
            (alpha, 14),
            (present, 15),
            (Runtime::Dropdown, 16),
            (Runtime::Return, 16),
            (Runtime::Classic, 17),
        ] {
            let tags = candidate.patches();
            assert_eq!(tags.len(), count + 5);
            for line in tags {
                let (_, sha) = line.split_once('@').unwrap();
                assert_eq!(sha.len(), 64);
                assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
            }
            assert!(
                candidate
                    .build()
                    .id
                    .ends_with(&candidate.build().tree_hash[..8])
            );
            assert_eq!(candidate.build().core, stable.build().core);
            assert_eq!(candidate.build().package_hash, stable.build().package_hash);
        }
        for other in [stable, alpha, present, Runtime::Return] {
            assert_ne!(Runtime::Dropdown.build().x11(), other.build().x11());
            assert_ne!(Runtime::Dropdown.build().tree_hash, other.build().tree_hash);
        }
        for other in [stable, alpha] {
            assert_ne!(present.build().x11(), other.build().x11());
            assert_ne!(present.build().tree_hash, other.build().tree_hash);
        }
    }

    #[test]
    fn no_alternate_runtime_or_unapproved_modules() {
        let (_tmp, s) = store::fixture();
        for runtime in [
            Runtime::Tuned,
            Runtime::Popup,
            Runtime::Present,
            Runtime::Dropdown,
            Runtime::Candidate,
            Runtime::Stable,
        ] {
            let b = runtime.build();
            assert!(b.verify(&s, true).is_err());
            assert_eq!(b.tree_hash.len(), 64);
            assert_eq!(b.package_hash.len(), 64);
            assert!(b.root(&s).starts_with(s.data.join("runtimes")));
            store::create(&b.root(&s)).unwrap();
            assert!(b.prepare(&s, None).is_err());
            assert!(b.root(&s).is_dir());
        }
        #[cfg(feature = "tuned")]
        {
            assert_eq!(
                store::sha(include_bytes!("../build/wine/win32u.so")),
                WIN32U
            );
            assert_eq!(
                store::sha(include_bytes!("../build/wine/winex11.so")),
                WINEX11
            );
            assert_eq!(
                store::sha(include_bytes!("../build/wine/winex11-popup.so")),
                ALPHA_X11
            );
            assert_eq!(
                store::sha(include_bytes!("../build/wine/winex11-present.so")),
                PRESENT_X11
            );
            assert_eq!(
                store::sha(include_bytes!("../build/wine/winex11-dropdown.so")),
                DROPDOWN_X11
            );
            assert_eq!(store::sha(include_bytes!("../build/wine/imm32.dll")), IMM32);
            assert_eq!(
                store::sha(include_bytes!("../build/wine/dwrite.dll")),
                DWRITE
            );
        }
    }
}
