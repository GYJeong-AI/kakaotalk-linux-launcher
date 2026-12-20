//! Sealed configuration for one dedicated prefix. An incomplete installation
//! cannot become active. Recovery never replaces an application or database.
use crate::{
    app, auth, registry,
    runtime::{self, Driver, Runtime},
    store::{self, MIB, Store},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub const HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/window.exe"));
pub const EMOJI: &[u8] = include_bytes!("../assets/MilkPuddingCompat.ttf");
pub(crate) const SYMBOLS: &[u8] = include_bytes!("../assets/PuddingSymbols.ttf");
pub(crate) const FONTCONFIG: &str = include_str!("../assets/fonts.conf");
const FALLBACK: &[&str] = &[
    "NotoSans-Regular",
    "NotoSansSymbols-Regular",
    "NotoSansSymbols2-Regular",
    "NotoSansArabic-Regular",
    "NotoSansHebrew-Regular",
    "NotoSansThai-Regular",
    "NotoSansDevanagari-Regular",
    "NotoSansBengali-Regular",
    "NotoSansKhmer-Regular",
    "NotoSansTamil-Regular",
    "NotoSansMyanmar-Regular",
    "NotoSansEthiopic-Regular",
    "NotoSansGeorgian-Regular",
    "NotoSansLao-Regular",
    "NotoSansMath-Regular",
    "NotoSansArmenian-Regular",
    "NotoSansTibetan-Regular",
    "NotoSansJavanese-Regular",
    "NotoSansSinhala-Regular",
    "NotoSansTelugu-Regular",
    "NotoSansSyriac-Regular",
    "NotoSansMalayalam-Regular",
    "NotoSansKannada-Regular",
    "NotoSansGujarati-Regular",
    "NotoSansGurmukhi-Regular",
    "NotoSansOriya-Regular",
    "NotoSansMongolian-Regular",
];
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Rendering {
    #[serde(rename = "native")]
    Native,
    #[serde(rename = "compatible")]
    Compatible,
    #[serde(rename = "opengl")]
    OpenGl,
    #[serde(rename = "software")]
    Software,
}
impl Rendering {
    pub fn parse(v: &str) -> Result<Self> {
        match v {
            "native" => Ok(Self::Native),
            "compatible" => Ok(Self::Compatible),
            "opengl" => Ok(Self::OpenGl),
            "software" => Ok(Self::Software),
            _ => anyhow::bail!("native, compatible, opengl 또는 software 중에서 선택하세요"),
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Compatible => "compatible",
            Self::OpenGl => "opengl",
            Self::Software => "software",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub rendering: Rendering,
    pub native_glyphs: bool,
    pub elapsed_animation: bool,
    pub resize: bool,
    pub dispatch: bool,
    pub timer_by_id: bool,
    pub wm_resize: bool,
    pub surface_flush: bool,
    pub resize_pacing: bool,
    pub round_tray: bool,
    pub hangul_focus: bool,
    pub hangul_order: bool,
    pub runtime: Runtime,
    pub driver: Driver,
    pub compact_fonts: bool,
    pub emoji: bool,
    pub controller_polling: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            rendering: Rendering::OpenGl,
            native_glyphs: true,
            elapsed_animation: true,
            resize: true,
            dispatch: true,
            timer_by_id: true,
            wm_resize: true,
            surface_flush: true,
            resize_pacing: true,
            round_tray: true,
            hangul_focus: true,
            hangul_order: true,
            runtime: Runtime::Tuned,
            driver: Driver::X11,
            compact_fonts: true,
            emoji: true,
            controller_polling: false,
        }
    }
}
impl Options {
    pub fn validate(&self) -> Result<()> {
        // This transient recipe is selected after loading a complete KTN13
        // receipt. Never let it enter a saved, pending or restored profile.
        ensure!(
            !matches!(
                self.runtime,
                Runtime::Dropdown | Runtime::Return | Runtime::Classic
            ),
            "KTN16·17은 기존 KTN13 프로필의 실행 단계에서만 사용할 수 있습니다"
        );
        ensure!(
            !self.hangul_order || self.hangul_focus,
            "조합 알림 순서 조정에는 한글 조합 유지 기능이 필요합니다"
        );
        ensure!(
            !self.hangul_focus || (self.runtime.tuned() && self.driver == Driver::X11),
            "한글 조합 유지 기능은 전용 X11 런타임에서만 사용할 수 있습니다"
        );
        ensure!(
            !self.round_tray || self.runtime.tuned(),
            "트레이 메뉴 설정에는 전용 Wine이 필요합니다"
        );
        ensure!(
            self.driver == Driver::X11 || !self.runtime.tuned(),
            "전용 X11 패치와 Wayland를 함께 사용할 수 없습니다"
        );
        ensure!(
            !(self.resize || self.elapsed_animation)
                || (matches!(self.rendering, Rendering::Compatible | Rendering::OpenGl)
                    && self.runtime.tuned()),
            "선택한 렌더링 모드에 맞지 않는 창 설정입니다"
        );
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub id: String,
    pub options: Options,
    pub wine_package: String,
    pub wine_tree: String,
    pub patch_set: Vec<String>,
    pub winearch: String,
    pub ime: String,
    pub installer: String,
    pub installer_sha256: String,
    pub ui_sha256: String,
    pub qt: String,
    pub app_tree: String,
    pub fonts: Vec<(String, String)>,
    pub helper_sha256: String,
    pub fontconfig_sha256: String,
}
impl Manifest {
    /// Compare the full recorded policy with this build. This checks only the
    /// receipt, never substitutes for verification of the installed files.
    pub fn matches_build(&self, id: &str) -> bool {
        self.id == id
            && self.options.validate().is_ok()
            && *self == Self::new(id, self.options.clone())
    }
    pub fn new(id: &str, options: Options) -> Self {
        let build = options.runtime.build();
        let mut fonts: Vec<_> = runtime::nanum()
            .iter()
            .map(|(n, h)| (n.to_string(), h.to_string()))
            .collect();
        if options.emoji {
            fonts.push(("MilkPudding.ttf".to_owned(), store::sha(EMOJI)));
            fonts.push(("PuddingSymbols.ttf".to_owned(), store::sha(SYMBOLS)));
        }
        let runtime = options.runtime;
        let focus = options.hangul_focus;
        let order = options.hangul_order;
        Self {
            schema: 13,
            id: id.into(),
            options,
            wine_package: build.package_hash.into(),
            wine_tree: build.tree_hash.into(),
            patch_set: runtime.patches(),
            winearch: "win64".into(),
            ime: if focus && order {
                "xim-qt6-inline-focus-order"
            } else if focus {
                "xim-qt6-inline-focus"
            } else if runtime.tuned() {
                "xim-qt6-inline"
            } else {
                "session-default"
            }
            .into(),
            installer: auth::VERSION.into(),
            installer_sha256: auth::SETUP.into(),
            ui_sha256: auth::UI.into(),
            qt: auth::QT.into(),
            app_tree: auth::APP_TREE.into(),
            fonts,
            helper_sha256: store::sha(HELPER),
            fontconfig_sha256: store::sha(FONTCONFIG.as_bytes()),
        }
    }
}
pub struct Profile {
    // Ephemeral selection only. Never change the signed-off profile or its backups.
    pub(crate) basic_loop: bool,
    pub root: PathBuf,
    pub prefix: PathBuf,
    pub runtime: PathBuf,
    pub config: Manifest,
}
impl Profile {
    pub fn begin(s: &Store, id: &str, options: Options, runtime: PathBuf) -> Result<Self> {
        store::valid_id(id)?;
        options.validate()?;
        let root = s.data.join("profiles").join(id);
        store::create(&root)
            .context("이미 존재하는 환경은 덮어쓸 수 없습니다. 다른 프로필 이름을 선택하세요")?;
        let config = Manifest::new(id, options);
        let p = Self {
            prefix: root.join("prefix"),
            root,
            runtime,
            basic_loop: false,
            config,
        };
        store::write_json(&p.root.join("pending.json"), &p.config)?;
        for name in [
            "prefix",
            "home",
            "home/config",
            "home/cache",
            "home/data",
            "home/state",
            "fonts",
            "tmp",
        ] {
            store::create(&p.root.join(name))?;
        }
        store::atomic(&p.root.join("fonts.conf"), FONTCONFIG.as_bytes())?;
        if p.config.options.compact_fonts {
            for n in FALLBACK {
                let file = format!("{n}.ttf");
                let src = Path::new("/usr/share/fonts/truetype/noto").join(&file);
                if src.is_file() {
                    std::os::unix::fs::symlink(&src, p.root.join("fonts").join(file))?;
                }
            }
        }
        Ok(p)
    }
    pub fn resume(s: &Store, id: &str) -> Result<Self> {
        let root = s.profile(id)?;
        ensure!(
            !root.join("verified.json").try_exists()?,
            "이미 검증된 프로필입니다"
        );
        let config: Manifest = store::read_json(&root.join("pending.json"))?;
        config.options.validate()?;
        ensure!(
            config.matches_build(id),
            "미완료 설정이 현재 버전과 다릅니다"
        );
        let runtime = config.options.runtime.build().verify(s, true)?;
        let p = Self {
            prefix: root.join("prefix"),
            root,
            runtime,
            basic_loop: false,
            config,
        };
        p.verify_files()
            .context("설치가 중단되었습니다. retry로 새 환경을 만드세요")?;
        Ok(p)
    }
    pub fn load(s: &Store, id: &str, backup: bool, full: bool) -> Result<Self> {
        let p = Self::from_receipt(s, id, backup, full)?;
        p.verify_files()?;
        Ok(p)
    }
    // Repair may inspect a verified profile with damaged managed assets.
    // It must never start a Wine process using that unverified state.
    pub(crate) fn from_receipt(s: &Store, id: &str, backup: bool, full: bool) -> Result<Self> {
        let root = s.profile(id)?;
        let backup_path = root.join("verified.json");
        let config: Manifest =
            store::read_json(&backup_path).context("검증이 끝난 프로필이 아닙니다")?;
        config.options.validate()?;
        ensure!(
            config.matches_build(id),
            "현재 실행기와 프로필 구성의 판본이 일치하지 않습니다"
        );
        if !backup {
            let current: Manifest = store::read_json(&root.join("profile.json"))
                .context("프로필 손상. rollback으로 검증본을 확인하세요")?;
            ensure!(
                config == current,
                "선택한 설정과 검증본이 다릅니다. rollback을 확인하세요"
            );
        }
        let runtime = config.options.runtime.build().verify(s, full)?;
        let prefix = root.join("prefix");
        Ok(Self {
            root,
            prefix,
            runtime,
            basic_loop: false,
            config,
        })
    }
    pub fn finish(&self, s: &Store) -> Result<()> {
        self.verify_files()?;
        // Write the working copy first. If interrupted here, pending.json
        // still permits resume. verified.json is the commit point.
        self.restore_config()?;
        store::write_json(&self.root.join("verified.json"), &self.config)?;
        if s.active()?.is_none() {
            s.select(&self.config.id)?;
        }
        fs::remove_file(self.root.join("pending.json"))?;
        Ok(())
    }
    pub fn restore_config(&self) -> Result<()> {
        store::write_json(&self.root.join("profile.json"), &self.config)
    }
    pub fn verify_files(&self) -> Result<()> {
        self.verify_structure()?;
        // Wine copies these PE modules to the new prefix during wineboot.
        // Check both copies, including on a runtime cache hit.
        if self.config.options.runtime.tuned() {
            for (name, _, hash) in runtime::PREFIX_MODULES {
                let rel = Path::new("drive_c/windows/system32").join(name);
                store::check(&store::under(&self.prefix, &rel)?, hash)
                    .with_context(|| format!("프로필의 {name} 파일이 전용 Wine과 다릅니다. 종료 후 repair-assets로 복구하세요"))?;
            }
        }
        store::check(
            &self.root.join("fonts.conf"),
            &self.config.fontconfig_sha256,
        )
        .context("글꼴 설정을 확인하세요. 종료 후 repair-assets로 복구할 수 있습니다")?;
        for (font, hash) in &self.config.fonts {
            store::check(
                &store::under(&self.prefix, &Path::new("drive_c/windows/Fonts").join(font))?,
                hash,
            )
            .context("글꼴 무결성 검사 실패. 종료 후 repair-assets로 복구하세요")?;
        }
        store::check(
            &store::under(&self.prefix, Path::new("drive_c/KTNWindow.exe"))?,
            &self.config.helper_sha256,
        )
        .context("창 점검 파일을 확인하세요. 종료 후 repair-assets로 복구할 수 있습니다")?;
        Ok(())
    }
    pub(crate) fn verify_structure(&self) -> Result<()> {
        for name in [
            "prefix",
            "home",
            "home/config",
            "home/cache",
            "home/data",
            "home/state",
            "fonts",
            "tmp",
        ] {
            let path = store::under(&self.root, Path::new(name))?;
            ensure!(path.is_dir(), "프로필 하위 폴더가 없습니다");
        }
        let dos = store::under(&self.prefix, Path::new("dosdevices"))?;
        ensure!(
            fs::read_link(dos.join("c:"))? == Path::new("../drive_c"),
            "전용 C 드라이브 연결 오류"
        );
        for entry in fs::read_dir(self.root.join("fonts"))? {
            let entry = entry?;
            let name = entry.file_name();
            ensure!(
                FALLBACK.iter().any(|s| format!("{s}.ttf").as_str() == name)
                    && fs::read_link(entry.path())?
                        == Path::new("/usr/share/fonts/truetype/noto").join(name),
                "대체 글꼴 경로가 검증 목록과 다릅니다"
            );
        }
        for name in ["user.reg", "system.reg", "userdef.reg"] {
            let file = store::input(&self.prefix.join(name), 128 * MIB)?;
            let mut head = [0; 256];
            let mut file = file;
            use std::io::Read;
            let n = file.read(&mut head)?;
            ensure!(
                String::from_utf8_lossy(&head[..n])
                    .lines()
                    .any(|l| l == "#arch=win64"),
                "호환되지 않는 prefix입니다"
            );
        }
        let settings = self.settings();
        for (hive, name, max_size) in [
            ("HKEY_CURRENT_USER\\", "user.reg", 32 * MIB),
            ("HKEY_LOCAL_MACHINE\\", "system.reg", 128 * MIB),
        ] {
            let rules: Vec<_> = settings
                .iter()
                .filter_map(|(section, key, val)| {
                    section.strip_prefix(hive).map(|rest| {
                        (
                            rest.replace("CurrentControlSet", "ControlSet001"),
                            *key,
                            val.as_bytes(),
                        )
                    })
                })
                .collect();
            let names: Vec<_> = rules
                .iter()
                .map(|(section, name, _)| (section.as_str(), *name))
                .collect();
            let entries = registry::selected(&self.prefix.join(name), max_size, &names)?;
            for ((_, key, expected), existing) in rules.iter().zip(entries) {
                ensure!(
                    existing.as_deref() == Some(*expected),
                    "전용 설정 불일치 ({key})"
                );
            }
        }
        Ok(())
    }
    pub fn app(&self) -> Result<app::App> {
        app::inspect(&self.prefix)
    }
    pub fn install_assets(&self) -> Result<()> {
        let c = store::under(&self.prefix, Path::new("drive_c"))?;
        let fonts = store::under(&c, Path::new("windows/Fonts"))?;
        for (font, digest) in runtime::nanum() {
            let path = fonts.join(font);
            store::copy_new(&runtime::system_font(font), &path, 16 * MIB)?;
            store::check(&path, digest)?;
        }
        if self.config.options.emoji {
            store::atomic(&fonts.join("MilkPudding.ttf"), EMOJI)?;
            store::atomic(&fonts.join("PuddingSymbols.ttf"), SYMBOLS)?;
        }
        store::atomic(&c.join("KTNWindow.exe"), HELPER)?;
        let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
        for (section, name, value) in self.settings() {
            text.push_str(&format!("\r\n[{section}]\r\n\"{name}\"={value}\r\n"));
        }
        store::atomic(&c.join("KTNSettings.reg"), text.as_bytes())
    }
    fn settings(&self) -> Vec<(&'static str, &'static str, String)> {
        let fonts = r"HKEY_LOCAL_MACHINE\Software\Microsoft\Windows NT\CurrentVersion\Fonts";
        let mut settings = vec![
            (
                r"HKEY_CURRENT_USER\Software\Wine\Drivers",
                "Graphics",
                format!("\"{}\"", self.config.options.driver.name()),
            ),
            (
                fonts,
                "NanumGothic (TrueType)",
                "\"NanumGothic.ttf\"".into(),
            ),
            (
                fonts,
                "NanumGothic Bold (TrueType)",
                "\"NanumGothicBold.ttf\"".into(),
            ),
        ];
        if self.config.options.emoji {
            settings.push((
                fonts,
                "Pudding Symbols (TrueType)",
                "\"PuddingSymbols.ttf\"".into(),
            ));
            settings.push((
                fonts,
                "Milk Pudding (TrueType)",
                "\"MilkPudding.ttf\"".into(),
            ));
        }
        for s in [
            r"HKEY_CURRENT_USER\Software\Wine\Fonts\Replacements",
            r"HKEY_LOCAL_MACHINE\Software\Microsoft\Windows NT\CurrentVersion\FontSubstitutes",
        ] {
            for field in ["Malgun Gothic", "Gulim"] {
                settings.push((s, field, "\"NanumGothic\"".into()));
            }
            if self.config.options.emoji {
                // Qt's Korean common-script list needs a text fallback before
                // Segoe UI Emoji for the plain and VS15 variants of U+2764.
                settings.push((s, "Arial Unicode MS", "\"Pudding Symbols\"".into()));
                settings.push((s, "Segoe UI Emoji", "\"Milk Pudding\"".into()));
            }
        }
        if !self.config.options.controller_polling {
            settings.push((
                r"HKEY_LOCAL_MACHINE\System\CurrentControlSet\Services\winebus",
                "Enable SDL",
                "dword:00000000".into(),
            ));
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_requires_the_same_build_and_profile() {
        let mut m = Manifest::new("case", Options::default());
        assert!(m.matches_build("case"));
        assert!(!m.matches_build("other"));
        m.helper_sha256.clear();
        assert!(!m.matches_build("case"));
    }

    #[test]
    fn pending_and_broken_profiles_are_not_published() {
        let (_tmp, s) = store::fixture();
        let p = Profile::begin(&s, "case", Options::default(), s.data.join("missing")).unwrap();
        assert!(p.root.join("pending.json").is_file());
        assert!(s.active().unwrap().is_none());
        assert!(p.finish(&s).is_err());
        assert!(Profile::load(&s, "case", false, false).is_err());
        assert!(Profile::begin(&s, "case", Options::default(), s.data.clone()).is_err());
        let mut altered = p.config.clone();
        altered.wine_tree = "changed".into();
        store::write_json(&p.root.join("pending.json"), &altered).unwrap();
        assert!(
            Profile::resume(&s, "case")
                .err()
                .unwrap()
                .to_string()
                .contains("미완료")
        );
        store::write_json(&p.root.join("verified.json"), &altered).unwrap();
        assert!(
            Profile::load(&s, "case", true, true)
                .err()
                .unwrap()
                .to_string()
                .contains("판본")
        );
        store::write_json(&p.root.join("verified.json"), &p.config).unwrap();
        store::atomic(&p.root.join("profile.json"), b"{").unwrap();
        assert!(
            Profile::load(&s, "case", false, false)
                .err()
                .unwrap()
                .to_string()
                .contains("손상")
        );
        assert!(Profile::resume(&s, "case").is_err());
        assert!(s.active().unwrap().is_none());
        let marker = p.prefix.join("preserve");
        store::atomic(&marker, b"unchanged").unwrap();
        p.restore_config().unwrap();
        assert_eq!(
            store::read_json::<Manifest>(&p.root.join("profile.json")).unwrap(),
            p.config
        );
        assert_eq!(store::bytes(&marker, 16).unwrap(), b"unchanged");
    }

    #[test]
    fn options_and_hashes_are_bound_to_the_build() {
        let primary = Manifest::new("demo", Options::default());
        assert_eq!(primary.patch_set.len(), 18);
        assert_eq!(primary.schema, 13);
        assert_eq!(primary.ime, "xim-qt6-inline-focus-order");
        let previous = Options {
            hangul_order: false,
            ..Options::default()
        };
        assert!(previous.validate().is_ok());
        assert_eq!(Manifest::new("demo", previous).ime, "xim-qt6-inline-focus");
        assert!(
            Options {
                hangul_focus: false,
                ..Options::default()
            }
            .validate()
            .is_err()
        );
        assert!(primary.patch_set[6].starts_with("0007-qt-hangul-focus@"));
        assert!(primary.patch_set[7].starts_with("0008-dwrite-colr@"));
        assert!(primary.patch_set[8].starts_with("0009-qt-timer@"));
        assert!(primary.patch_set[9].starts_with("0010-qt-coarse@"));
        assert!(primary.patch_set[10].starts_with("0011-qt-surface@"));
        assert!(primary.patch_set[11].starts_with("0012-qt-pacing@"));
        assert!(primary.patch_set[12].starts_with("0013-qt-ime-order@"));
        assert_eq!(primary.patch_set[15], format!("imm32@{}", runtime::IMM32));
        assert_eq!(primary.patch_set[16], format!("dwrite@{}", runtime::DWRITE));
        assert_eq!(
            primary.patch_set[17],
            format!("wineserver@{}", runtime::SERVER)
        );
        assert!(primary.patch_set[5].starts_with("0006-qt-press-anchor@"));
        assert_eq!(primary.fonts.len(), 4);
        assert_eq!(primary.winearch, "win64");
        assert!(primary.options.validate().is_ok());
        for variant in [Runtime::Stable, Runtime::Candidate] {
            let bad = Options {
                runtime: variant,
                ..Options::default()
            };
            assert!(bad.validate().is_err());
            let alt = Manifest::new(
                "demo",
                Options {
                    resize: false,
                    elapsed_animation: false,
                    round_tray: false,
                    hangul_focus: false,
                    hangul_order: false,
                    emoji: false,
                    rendering: Rendering::Native,
                    ..bad
                },
            );
            assert!(alt.options.validate().is_ok());
            assert!(alt.patch_set.is_empty());
            assert_eq!(alt.fonts.len(), 2);
            assert_ne!(primary.wine_tree, alt.wine_tree);
        }
        assert!(
            Options {
                driver: Driver::Wayland,
                ..Options::default()
            }
            .validate()
            .is_err()
        );
        let mut value = serde_json::to_value(&primary).unwrap();
        value["executable"] = "another-app".into();
        assert!(serde_json::from_value::<Manifest>(value).is_err());
    }

    #[test]
    fn dropdown_cannot_be_a_verified_or_pending_profile() {
        let options = Options {
            runtime: Runtime::Dropdown,
            ..Options::default()
        };
        assert!(options.validate().is_err());
        assert!(!Manifest::new("test", options).matches_build("test"));
    }

    #[test]
    fn default_profile_pins_both_emoji_faces() {
        let m = Manifest::new("fonts", Options::default());
        for (file, digest) in [
            (
                "MilkPudding.ttf",
                "c841911e8e9b322d5ef6d9ebc8753f1db46ae7117ca6decf901e81d44eabf9b3",
            ),
            (
                "PuddingSymbols.ttf",
                "cc2c2f5037b9c7eb208196161ffa52f0de1022a42b79f602cd3c63d456acb3de",
            ),
        ] {
            assert!(m.fonts.contains(&(file.to_owned(), digest.to_owned())));
        }
    }

    #[test]
    fn driver_and_font_policy_remain_local() {
        let (_tmp, s) = store::fixture();
        let p = Profile::begin(&s, "fonts", Options::default(), s.data.clone()).unwrap();
        let settings = p.settings();
        assert!(
            settings
                .iter()
                .any(|a| a.1 == "Graphics" && a.2 == "\"x11\"")
        );
        assert_eq!(
            settings
                .iter()
                .filter(|a| a.1 == "Segoe UI Emoji" && a.2 == r#""Milk Pudding""#)
                .count(),
            2
        );
        assert_eq!(
            settings
                .iter()
                .filter(|a| a.1 == "Arial Unicode MS" && a.2 == r#""Pudding Symbols""#)
                .count(),
            2
        );
        assert_eq!(
            settings.iter().filter(|a| a.1 == "Malgun Gothic").count(),
            2
        );
        assert!(
            !settings
                .iter()
                .any(|a| a.1 == "Segoe UI" || a.1 == "InputStyle")
        );
        let stock = Options {
            controller_polling: true,
            compact_fonts: false,
            emoji: false,
            ..Options::default()
        };
        let q = Profile::begin(&s, "stock", stock, s.data.clone()).unwrap();
        assert!(
            !q.settings()
                .iter()
                .any(|a| a.1 == "Enable SDL" || a.2.contains("Milk Pudding"))
        );
        assert_eq!(fs::read_dir(q.root.join("fonts")).unwrap().count(), 0);
    }
}
