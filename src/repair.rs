//! Explicit replacement of a small allowlist of managed assets.
//! Checking the installed app signature may refresh certificate revocation data.
//! No registry edits, app file changes, prefix remapping or Wine processes.
use crate::{
    auth,
    profile::{self, Profile},
    runtime,
    store::{self, MIB, Store},
    wine,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(PartialEq, Eq, Debug)]
struct Existing {
    device: u64,
    inode: u64,
    change: (i64, i64),
    hash: String,
}
fn existing(path: &Path) -> Result<Option<Existing>> {
    let m = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        r => r?,
    };
    ensure!(
        m.is_file()
            && m.nlink() == 1
            && m.uid() == unsafe { libc::geteuid() }
            && m.len() <= 16 * MIB,
        "복구 대상이 일반 단일 파일이 아닙니다. 경로와 권한을 확인하세요"
    );
    Ok(Some(Existing {
        device: m.dev(),
        inode: m.ino(),
        change: (m.ctime(), m.ctime_nsec()),
        hash: store::hash(path)?,
    }))
}
struct Asset {
    name: &'static str,
    target: PathBuf,
    before: Option<Existing>,
    replacement: Vec<u8>,
    hash: String,
}
impl Asset {
    fn plan(
        root: &Path,
        subdir: &str,
        name: &'static str,
        hash: &str,
        items: &mut Vec<Self>,
        source: impl FnOnce() -> Result<Vec<u8>>,
    ) -> Result<()> {
        let parent = if subdir.is_empty() {
            root.to_owned()
        } else {
            store::under(root, Path::new(subdir))?
        };
        ensure!(
            parent.is_dir() && fs::metadata(root)?.dev() == fs::metadata(&parent)?.dev(),
            "복구 경로는 프로필과 같은 파일시스템이어야 합니다"
        );
        let target = parent.join(name);
        let before = existing(&target)?;
        if before.as_ref().is_some_and(|s| s.hash == hash) {
            return Ok(());
        }
        let bytes = source()?;
        ensure!(
            store::sha(&bytes) == hash,
            "복구 원본을 검증할 수 없습니다 ({name})"
        );
        items.push(Self {
            name,
            target,
            before,
            replacement: bytes,
            hash: hash.to_owned(),
        });
        Ok(())
    }
    fn check(&self, root: &Path) -> Result<()> {
        let parent = self.target.parent().context("상위 폴더가 없습니다")?;
        if parent != root {
            store::under(root, parent.strip_prefix(root)?)?;
        }
        ensure!(
            existing(&self.target)? == self.before,
            "검증 중 파일이 바뀌어 중단했습니다"
        );
        Ok(())
    }
}
fn plan(p: &Profile) -> Result<Vec<Asset>> {
    let mut items = Vec::new();
    let root = &p.root;
    let fonts = "prefix/drive_c/windows/Fonts";
    for (name, hash) in runtime::nanum() {
        Asset::plan(root, fonts, name, hash, &mut items, || {
            store::bytes(&runtime::system_font(name), 16 * MIB)
        })?;
    }
    if p.config.options.emoji {
        for (name, raw) in [
            ("MilkPudding.ttf", profile::EMOJI),
            ("PuddingSymbols.ttf", profile::SYMBOLS),
        ] {
            Asset::plan(root, fonts, name, &store::sha(raw), &mut items, || {
                Ok(raw.to_vec())
            })?;
        }
    }
    Asset::plan(
        root,
        "",
        "fonts.conf",
        &p.config.fontconfig_sha256,
        &mut items,
        || Ok(profile::FONTCONFIG.as_bytes().to_vec()),
    )?;
    Asset::plan(
        root,
        "prefix/drive_c",
        "KTNWindow.exe",
        &p.config.helper_sha256,
        &mut items,
        || Ok(profile::HELPER.to_vec()),
    )?;
    if p.config.options.runtime.tuned() {
        for (name, location, hash) in runtime::PREFIX_MODULES {
            Asset::plan(
                root,
                "prefix/drive_c/windows/system32",
                name,
                hash,
                &mut items,
                || store::bytes(&store::under(&p.runtime, Path::new(location))?, 16 * MIB),
            )?;
        }
    }
    Ok(items)
}
fn commit(root: &Path, items: &[Asset], idle: impl Fn() -> Result<()>) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    store::space(
        root,
        items
            .iter()
            .map(|i| i.replacement.len() as u64)
            .sum::<u64>()
            .div_ceil(MIB)
            + 1,
    )?;
    let fresh = store::Scratch::new(root)?;
    for a in items {
        let path = fresh.0.join(a.name);
        store::atomic(&path, &a.replacement)?;
        store::check(&path, &a.hash)?;
    }
    idle()?;
    for a in items {
        a.check(root)?;
    }
    // The replacement operations below never move the user's previous files
    // into Scratch. An interruption preserves each old file in .saved-assets.
    let name = format!(".saved-assets-{}", store::nonce());
    let backup = root.join(&name);
    store::install_dir(&fresh.0, &backup)?;
    if items.iter().any(|a| a.before.is_some()) {
        report!("복구 파일 보관 폴더 · {name}");
    }
    for a in items {
        idle()?;
        a.check(root)?;
        let path = backup.join(a.name);
        store::check(&path, &a.hash)?;
        store::restore_file(&path, &a.target, a.before.is_some())?;
        store::check(&a.target, &a.hash)?;
        report!("복구 확인 · {}", a.name);
    }
    if items.iter().all(|a| a.before.is_none()) {
        fs::remove_dir(&backup)?;
    }
    Ok(())
}
fn plan_config(p: &Profile, items: &mut Vec<Asset>) -> Result<()> {
    let config = serde_json::to_vec_pretty(&p.config)?;
    Asset::plan(
        &p.root,
        "",
        "profile.json",
        &store::sha(&config),
        items,
        || Ok(config),
    )
}

fn check_receipt(p: &Profile) -> Result<()> {
    ensure!(
        store::read_json::<profile::Manifest>(&p.root.join("verified.json"))? == p.config,
        "복구 준비 중에 검증본이 바뀌었습니다"
    );
    Ok(())
}

// The caller has verified the application, the runtime and all assets
// against the receipt. Never repair other files implicitly on rollback.
pub fn rollback_config(p: &Profile) -> Result<()> {
    let idle = || wine::profile_idle(p);
    idle()?;
    let mut items = vec![];
    plan_config(p, &mut items)?;
    check_receipt(p)?;
    commit(&p.root, &items, || {
        idle()?;
        check_receipt(p)
    })?;
    check_receipt(p)?;
    ensure!(
        store::read_json::<profile::Manifest>(&p.root.join("profile.json"))? == p.config,
        "복구한 설정이 검증본과 일치하지 않습니다"
    );
    Ok(())
}

pub fn assets(s: &Store, id: &str, with_config: bool) -> Result<()> {
    let _lock = store::lock(&s.locks.join(format!("{id}.lock")))?;
    wine::single_profile(s, id)?;
    let p = Profile::from_receipt(s, id, with_config, true)?;
    let idle = || wine::profile_idle(&p);
    idle()?;
    p.verify_structure()?;
    let app = p.app()?;
    auth::trusted(s, &app.ui, auth::UI)?;
    let mut items = plan(&p)?;
    if with_config {
        // Never use the working copy to decide which files to restore.
        // Publish it last, so a partial repair cannot mask outstanding damage.
        plan_config(&p, &mut items)?;
    }
    check_receipt(&p)?;
    commit(&p.root, &items, || {
        idle()?;
        check_receipt(&p)
    })?;
    for name in ["profile.json", "verified.json"] {
        ensure!(
            store::read_json::<profile::Manifest>(&p.root.join(name))? == p.config,
            "복구 뒤 프로필 검증 실패"
        );
    }
    p.verify_files()?;
    p.app()?;
    report!(
        "PASS {id} · 전용 구성 파일 {}개 복구 · 앱과 데이터 유지",
        items.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn plan_one(dir: &Path, name: &'static str, items: &mut Vec<Asset>) -> Result<()> {
        Asset::plan(dir, "", name, &store::sha(b"verified"), items, || {
            Ok(b"verified".to_vec())
        })
    }
    fn backups(root: &Path) -> Vec<PathBuf> {
        fs::read_dir(root)
            .unwrap()
            .flatten()
            .filter(|x| {
                x.file_name()
                    .to_string_lossy()
                    .starts_with(".saved-assets-")
            })
            .map(|x| x.path())
            .collect()
    }
    #[test]
    fn rollback_preserves_bad_config_and_skips_healthy_files() -> Result<()> {
        let (_scope, s) = store::fixture();
        let p = Profile::begin(&s, "checked", profile::Options::default(), s.cache.clone())?;
        let working = p.root.join("profile.json");
        let receipt = p.root.join("verified.json");
        store::write_json(&receipt, &p.config)?;
        store::atomic(&working, b"truncated")?;
        rollback_config(&p)?;
        let saved = backups(&p.root);
        assert_eq!(saved.len(), 1);
        assert_eq!(fs::read(saved[0].join("profile.json"))?, b"truncated");
        assert_eq!(fs::read(&working)?, fs::read(&receipt)?);
        let before = existing(&working)?;
        rollback_config(&p)?;
        assert_eq!(before, existing(&working)?);
        fs::remove_file(&working)?;
        rollback_config(&p)?;
        assert_eq!(fs::read(&working)?, fs::read(receipt)?);
        assert_eq!(backups(&p.root), saved);
        Ok(())
    }
    #[test]
    fn rollback_refuses_live_runtime_stale_receipt_and_links() -> Result<()> {
        let (_scope, s) = store::fixture();
        let active = std::env::current_exe()?.parent().unwrap().to_owned();
        let mut p = Profile::begin(&s, "busy", profile::Options::default(), active)?;
        let working = p.root.join("profile.json");
        let receipt = p.root.join("verified.json");
        store::write_json(&receipt, &p.config)?;
        store::atomic(&working, b"truncated")?;
        assert!(
            rollback_config(&p)
                .unwrap_err()
                .to_string()
                .contains("사용 중")
        );
        p.runtime = s.cache.clone();
        let mut stale = p.config.clone();
        stale.schema -= 1;
        store::write_json(&receipt, &stale)?;
        assert!(rollback_config(&p).is_err());
        assert_eq!(fs::read(&working)?, b"truncated");
        store::write_json(&receipt, &p.config)?;
        fs::remove_file(&working)?;
        symlink(&receipt, &working)?;
        assert!(rollback_config(&p).is_err());
        assert_eq!(fs::read_link(&working)?, receipt);
        assert!(backups(&p.root).is_empty());
        Ok(())
    }
    #[test]
    fn restores_bytes_and_preserves_originals() -> Result<()> {
        let (_scope, s) = store::fixture();
        let root = s.data.as_path();
        let damaged = root.join("damaged");
        let good = root.join("good");
        store::atomic(&damaged, b"old")?;
        store::atomic(&good, b"verified")?;
        let prior = existing(&good)?;
        let mut items = vec![];
        for name in ["damaged", "missing", "good"] {
            plan_one(root, name, &mut items)?;
        }
        assert_eq!(items.len(), 2);
        commit(root, &items, || Ok(()))?;
        let b = backups(root);
        assert_eq!(b.len(), 1);
        assert_eq!(fs::read(b[0].join("damaged"))?, b"old");
        assert_eq!(fs::read(damaged)?, b"verified");
        assert_eq!(fs::read(root.join("missing"))?, b"verified");
        assert_eq!(existing(&good)?, prior);
        let mut next = vec![];
        for name in ["damaged", "missing", "good"] {
            plan_one(root, name, &mut next)?;
        }
        commit(root, &next, || Ok(()))?;
        assert_eq!(backups(root), b);
        Ok(())
    }
    #[test]
    fn indirect_or_changed_destination_is_untouched() -> Result<()> {
        let (_scope, s) = store::fixture();
        let root = s.data.as_path();
        let original = root.join("original");
        let mut updates = vec![];
        store::atomic(&original, b"outside")?;
        symlink(&original, root.join("soft"))?;
        fs::hard_link(&original, root.join("hard"))?;
        symlink(&s.cache, root.join("linked"))?;
        assert!(plan_one(root, "soft", &mut updates).is_err());
        assert!(plan_one(root, "hard", &mut updates).is_err());
        assert!(Asset::plan(root, "linked", "dst", "", &mut updates, || unreachable!()).is_err());
        assert!(Asset::plan(root, "", "dst", "bad", &mut updates, || Ok(b"new".to_vec())).is_err());
        assert!(updates.is_empty());
        plan_one(root, "first", &mut updates)?;
        plan_one(root, "second", &mut updates)?;
        store::atomic(&root.join("second"), b"unexpected")?;
        assert!(commit(root, &updates, || Ok(())).is_err());
        assert!(!root.join("first").try_exists()?);
        assert_eq!(fs::read(root.join("second"))?, b"unexpected");
        assert_eq!(fs::read(original)?, b"outside");
        assert!(backups(root).is_empty());
        Ok(())
    }
    #[test]
    fn an_interrupted_batch_is_safe_to_resume() -> Result<()> {
        let (_scope, s) = store::fixture();
        let root = s.data.as_path();
        let mut items = vec![];
        for name in ["a", "b"] {
            store::atomic(&root.join(name), b"prior")?;
            plan_one(root, name, &mut items)?;
        }
        assert!(commit(root, &items, || anyhow::bail!("busy")).is_err());
        assert!(backups(root).is_empty());
        let step = std::cell::Cell::new(0);
        assert!(
            commit(root, &items, || {
                step.set(step.get() + 1);
                ensure!(step.get() < 3, "interrupted");
                Ok(())
            })
            .is_err()
        );
        assert_eq!(fs::read(root.join("a"))?, b"verified");
        assert_eq!(fs::read(root.join("b"))?, b"prior");
        assert_eq!(fs::read(backups(root)[0].join("a"))?, b"prior");
        let mut retry = vec![];
        for name in ["a", "b"] {
            plan_one(root, name, &mut retry)?;
        }
        assert_eq!(retry.len(), 1);
        commit(root, &retry, || Ok(()))?;
        assert_eq!(fs::read(root.join("b"))?, b"verified");
        Ok(())
    }
}
