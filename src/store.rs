//! Private XDG paths and durable, bounded operations. No paths from a manifest are executed.
use anyhow::{Context, Result, bail, ensure};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    env,
    ffi::CString,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MIB: u64 = 1024 * 1024;
#[derive(Debug)]
pub struct Store {
    pub data: PathBuf,
    pub cache: PathBuf,
    pub state: PathBuf,
    pub config: PathBuf,
    pub locks: PathBuf,
    trial_root: Option<PathBuf>,
}
fn xdg(name: &str, fallback: &str) -> Result<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").context("HOME이 없습니다")?);
    let path = env::var_os(name)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(fallback));
    ensure!(
        path.is_absolute() && !path.components().any(|s| matches!(s, Component::ParentDir)),
        "XDG 절대 경로가 필요합니다"
    );
    Ok(path.join("kakaotalk-linux-launcher"))
}
pub fn valid_id(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && s.len() <= 48
            && s.starts_with(|c: char| c.is_ascii_alphanumeric())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
        "허용되지 않는 프로필 이름입니다"
    );
    Ok(())
}
pub fn nonce() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{:x}-{:x}-{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    )
}
fn private(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    ensure!(
        m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "개인 전용 디렉터리가 아닙니다. 소유자·심볼릭 링크·권한(0700)을 확인하세요"
    );
    Ok(())
}
pub fn create(path: &Path) -> Result<()> {
    DirBuilder::new().mode(0o700).create(path)?;
    private(path)
}
pub fn directory(path: &Path) -> Result<()> {
    if let Err(e) = DirBuilder::new().mode(0o700).create(path)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e.into());
    }
    private(path)
}
fn root(path: PathBuf) -> Result<PathBuf> {
    let parent = path.parent().context("XDG 상위 경로가 없습니다")?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    let path = parent.canonicalize()?.join("kakaotalk-linux-launcher");
    directory(&path)?;
    Ok(path)
}
impl Store {
    pub fn open() -> Result<Self> {
        // The private local evaluation executable lives beside its prebuilt
        // profile. Do not redirect XDG_RUNTIME_DIR: IBus, Wayland and desktop
        // portals still belong to the session that launched the application.
        let exe = env::current_exe()?;
        if exe
            .file_name()
            .is_some_and(|n| n == "kakaotalk-linux-launcher-trial")
        {
            let parent = exe.parent().context("시험판 실행 경로 오류")?;
            ensure!(
                parent.ends_with("bin"),
                "시험판은 원래 설치 위치에서 실행하세요"
            );
            private(parent)?;
            return Self::trial(parent.parent().context("시험판 경로 오류")?);
        }
        let data = root(xdg("XDG_DATA_HOME", ".local/share")?)?;
        let cache = root(xdg("XDG_CACHE_HOME", ".cache")?)?;
        let config = root(xdg("XDG_CONFIG_HOME", ".config")?)?;
        let state = root(xdg("XDG_STATE_HOME", ".local/state")?)?;
        let locks = if env::var_os("XDG_RUNTIME_DIR").is_some_and(|p| !p.is_empty()) {
            root(xdg("XDG_RUNTIME_DIR", "")?)?
        } else {
            state.join("locks")
        };
        for dir in [&locks, &data.join("runtimes"), &data.join("profiles")] {
            directory(dir)?
        }
        Ok(Self {
            data,
            cache,
            state,
            config,
            locks,
            trial_root: None,
        })
    }
    fn trial(base: &Path) -> Result<Self> {
        private(base)?;
        ensure!(
            bytes(&base.join(".ktn-local"), 64)?.as_slice() == b"ktn-private-trial-v1\n",
            "개인 시험판 설치 기록을 확인하세요"
        );
        let path = |name: &str| -> Result<PathBuf> {
            let p = base.join(name);
            private(&p)?;
            let p = p.join("kakaotalk-linux-launcher");
            private(&p)?;
            Ok(p)
        };
        let s = Self {
            data: path("data")?,
            cache: path("cache")?,
            config: path("config")?,
            state: path("state")?,
            locks: path("run")?,
            trial_root: Some(base.to_owned()),
        };
        for dir in ["profiles", "runtimes"] {
            private(&s.data.join(dir))?;
        }
        Ok(s)
    }
    pub fn is_trial(&self) -> bool {
        // Never infer the mode from a user-selected URI, profile or manifest.
        self.trial_root.is_some()
    }
    pub fn mark_interactive(&self) -> Result<()> {
        if let Some(base) = &self.trial_root {
            let file = base.join("interactive");
            if !file.try_exists()? {
                atomic(&file, b"interactive\n")?;
            }
        }
        Ok(())
    }
    pub fn lock(&self) -> Result<(File, File)> {
        // Preserve the legacy launcher lock and serialize two sessions which
        // use different state/runtime paths but share the same profile store.
        let state = lock(&self.state.join("transaction.lock"))?;
        let profiles = lock(&self.data.join(".profiles.lock"))?;
        Ok((state, profiles))
    }
    pub fn profile(&self, id: &str) -> Result<PathBuf> {
        valid_id(id)?;
        let p = self.data.join("profiles").join(id);
        private(&p).context("프로필이 없거나 권한이 잘못되었습니다")?;
        Ok(p)
    }
    pub fn active(&self) -> Result<Option<String>> {
        let file = self.config.join("active");
        if let Err(e) = fs::symlink_metadata(&file)
            && e.kind() == io::ErrorKind::NotFound
        {
            return Ok(None);
        }
        let id: String = read_json(&file)?;
        valid_id(&id)?;
        Ok(Some(id))
    }
    pub fn select(&self, id: &str) -> Result<()> {
        self.profile(id)?;
        write_json(&self.config.join("active"), &id)
    }
}
pub fn lock(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.nlink() == 1 && m.uid() == unsafe { libc::geteuid() },
        "잘못된 잠금 파일입니다"
    );
    match file.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            return Err(io::Error::from(io::ErrorKind::WouldBlock))
                .context("다른 설치 또는 실행 요청을 처리 중입니다");
        }
        Err(fs::TryLockError::Error(e)) => return Err(e).context("실행 잠금 오류"),
    }
    Ok(file)
}
pub fn free(path: &Path) -> Result<u64> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut st = std::mem::MaybeUninit::uninit();
    if unsafe { libc::statvfs(path.as_ptr(), st.as_mut_ptr()) } != 0 {
        bail!("남은 디스크 공간을 확인할 수 없습니다")
    }
    let st = unsafe { st.assume_init() };
    Ok(st.f_bavail.saturating_mul(st.f_frsize))
}
pub fn space(path: &Path, needed_mib: u64) -> Result<()> {
    ensure!(
        free(path)? / MIB >= needed_mib,
        "디스크 여유 공간이 부족합니다. 최소 {needed_mib} MiB가 필요합니다"
    );
    Ok(())
}
pub fn under(base: &Path, relative: &Path) -> Result<PathBuf> {
    ensure!(
        !relative.as_os_str().is_empty()
            && relative
                .components()
                .all(|x| matches!(x, Component::Normal(_))),
        "비정상 하위 경로입니다"
    );
    let mut path = base.to_path_buf();
    for s in relative.components() {
        path.push(s);
        ensure!(
            !fs::symlink_metadata(&path)?.is_symlink(),
            "심볼릭 링크를 통한 경로 이탈을 차단했습니다"
        );
    }
    Ok(path)
}
pub fn input(path: &Path, limit: u64) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.len() <= limit,
        "지원하지 않는 파일 종류 또는 크기입니다"
    );
    Ok(file)
}
pub fn bytes(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    input(path, limit)?.take(limit + 1).read_to_end(&mut out)?;
    ensure!(out.len() as u64 <= limit, "읽는 도중 파일이 바뀌었습니다");
    Ok(out)
}
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&bytes(path, MIB)?)?)
}
pub fn write_json<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    atomic(path, &serde_json::to_vec_pretty(v)?)
}
// Both names must already be on the same filesystem. Do not emulate
// RENAME_EXCHANGE with separate renames: a crash would leave a missing runtime.
fn rename_entry(src: &Path, dest: &Path, flags: libc::c_uint) -> Result<()> {
    let src = CString::new(src.as_os_str().as_bytes())?;
    let dest = CString::new(dest.as_os_str().as_bytes())?;
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            src.as_ptr(),
            libc::AT_FDCWD,
            dest.as_ptr(),
            flags,
        )
    } != 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
pub fn install_dir(src: &Path, dest: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(src)?.is_dir(),
        "새 런타임 폴더를 확인하세요"
    );
    rename_entry(src, dest, libc::RENAME_NOREPLACE)?;
    File::open(dest.parent().context("상위 경로가 없습니다")?)?.sync_all()?;
    Ok(())
}
pub fn exchange_dirs(a: &Path, b: &Path) -> Result<()> {
    let parent = a.parent().context("상위 경로가 없습니다")?;
    ensure!(
        a != b
            && b.parent() == Some(parent)
            && fs::symlink_metadata(a)?.is_dir()
            && fs::symlink_metadata(b)?.is_dir(),
        "전용 런타임의 실제 폴더끼리만 복구할 수 있습니다"
    );
    rename_entry(a, b, libc::RENAME_EXCHANGE)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}
// After an exchange the staging name holds the old file. Never treat it
// as scratch, not even if one of the sync operations fails.
pub(crate) fn restore_file(staged: &Path, dest: &Path, present: bool) -> Result<()> {
    ensure!(
        fs::symlink_metadata(staged)?.is_file(),
        "복구할 파일이 없습니다"
    );
    let flags = if present {
        ensure!(
            fs::symlink_metadata(dest)?.is_file(),
            "교환할 파일을 확인하세요"
        );
        libc::RENAME_EXCHANGE
    } else {
        libc::RENAME_NOREPLACE
    };
    rename_entry(staged, dest, flags)?;
    for path in [staged, dest] {
        File::open(path.parent().context("상위 경로가 없습니다")?)?.sync_all()?;
    }
    Ok(())
}
fn new_file(path: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create_new(true)
        .open(path)?)
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("상위 경로가 없습니다")?;
    let tmp = parent.join(format!(".tmp-{}", nonce()));
    let mut f = new_file(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
pub fn copy_new(source: &Path, target: &Path, limit: u64) -> Result<()> {
    let reader = input(source, limit)?;
    let mut f = new_file(target)?;
    let n = io::copy(&mut reader.take(limit + 1), &mut f)?;
    ensure!(n > 0 && n <= limit, "파일이 비었거나 크기가 다릅니다");
    f.sync_all()?;
    Ok(())
}
pub fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn hash(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    io::copy(&mut input(path, 1024 * MIB)?, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
pub fn check(path: &Path, expected: &str) -> Result<()> {
    ensure!(
        hash(path)? == expected,
        "SHA-256 불일치. 파일을 실행하지 않습니다"
    );
    Ok(())
}
/// Collect entries deterministically. Compute file digests in bounded workers,
/// then combine them in the original order. File names are not logged.
struct TreeItem {
    path: PathBuf,
    size: u64,
    link: Option<PathBuf>,
    digest: Option<[u8; 32]>,
}
fn tree_entries(dir: &Path, links: bool, depth: u8, out: &mut Vec<TreeItem>) -> Result<()> {
    ensure!(depth < 24, "폴더 단계가 너무 깊습니다");
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_unstable_by_key(|c| c.file_name());
    for e in entries {
        let path = e.path();
        let ty = e.file_type()?;
        if ty.is_dir() {
            tree_entries(&path, links, depth + 1, out)?;
            continue;
        }
        ensure!(out.len() < 32768, "검사 대상이 허용 개수를 넘었습니다");
        let (size, link) = if ty.is_symlink() && links {
            (0, Some(fs::read_link(&path)?))
        } else {
            ensure!(ty.is_file(), "검증하지 않은 파일 형식 또는 링크입니다");
            (e.metadata()?.len(), None)
        };
        out.push(TreeItem {
            path,
            size,
            link,
            digest: None,
        });
    }
    Ok(())
}
fn digest_items(items: Vec<&mut TreeItem>) -> Result<()> {
    for item in items {
        let mut state = Sha256::new();
        let mut file = input(&item.path, 1024 * MIB)?;
        let bytes = io::copy(&mut file, &mut state)?;
        ensure!(bytes == item.size, "검사 도중 파일 크기가 바뀌었습니다");
        item.digest = Some(state.finalize().into());
    }
    Ok(())
}
fn tree_with_limit(base: &Path, links: bool, workers: usize) -> Result<String> {
    let mut entries = Vec::new();
    tree_entries(base, links, 0, &mut entries)?;
    let mut work: Vec<_> = entries.iter_mut().filter(|e| e.link.is_none()).collect();
    let total: u64 = work
        .iter()
        .try_fold(0u64, |n, e| n.checked_add(e.size))
        .context("파일 크기 합계 오류")?;
    if workers < 2 || total < 32 * MIB || work.len() < 4 {
        digest_items(work)?;
    } else {
        work.sort_unstable_by_key(|e| std::cmp::Reverse(e.size));
        let mut groups: Vec<(u64, Vec<&mut TreeItem>)> =
            (0..workers).map(|_| (0, Vec::new())).collect();
        for entry in work {
            let group = groups
                .iter_mut()
                .min_by_key(|a| a.0)
                .context("작업 그룹 없음")?;
            group.0 += entry.size;
            group.1.push(entry);
        }
        std::thread::scope(|scope| -> Result<()> {
            let mut threads = Vec::new();
            let mut groups = groups.into_iter();
            let (_, first) = groups.next().context("첫 작업 그룹 없음")?;
            for (_, batch) in groups {
                threads.push(
                    std::thread::Builder::new().spawn_scoped(scope, move || digest_items(batch))?,
                );
            }
            digest_items(first)?;
            for thread in threads {
                thread
                    .join()
                    .map_err(|_| anyhow::anyhow!("파일 검증 작업이 중단되었습니다"))??;
            }
            Ok(())
        })?;
    }
    let mut h = Sha256::new();
    for entry in entries {
        h.update(if entry.link.is_some() { b"L" } else { b"F" });
        h.update(entry.path.strip_prefix(base)?.as_os_str().as_bytes());
        h.update([0]);
        if let Some(target) = entry.link {
            h.update(target.as_os_str().as_bytes());
            h.update([0]);
        } else {
            h.update(entry.digest.context("파일 지문 누락")?);
        }
    }
    Ok(format!("{:x}", h.finalize()))
}
pub fn tree(base: &Path, links: bool) -> Result<String> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(3));
    tree_with_limit(base, links, threads)
}

/// Scratch created by this invocation only. Never wrap a prefix in this type.
pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new(parent: &Path) -> Result<Self> {
        let path = parent.join(format!(".stage-{}", nonce()));
        create(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
pub(crate) fn fixture() -> (Scratch, Store) {
    let stage = Scratch::new(&env::temp_dir()).unwrap();
    let root = stage.0.clone();
    for name in [
        "data",
        "cache",
        "config",
        "state",
        "locks",
        "data/runtimes",
        "data/profiles",
    ] {
        create(&root.join(name)).unwrap();
    }
    (
        stage,
        Store {
            data: root.join("data"),
            cache: root.join("cache"),
            config: root.join("config"),
            state: root.join("state"),
            locks: root.join("locks"),
            trial_root: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn runtime_exchange_preserves_prior_tree_and_refuses_external_paths() {
        let (_base, s) = fixture();
        let root = s.data.join("runtimes");
        let old = root.join("wine-a");
        let incoming = Scratch::new(&root).unwrap();
        let staged = incoming.0.join("wine-a");
        let preserve = root.join("saved");
        create(&old).unwrap();
        create(&staged).unwrap();
        atomic(&old.join("test"), b"old").unwrap();
        atomic(&staged.join("test"), b"new").unwrap();
        assert!(install_dir(&staged, &old).is_err());
        assert!(exchange_dirs(&old, &staged).is_err());
        let alias = root.join("alias");
        symlink(&old, &alias).unwrap();
        assert!(exchange_dirs(&old, &alias).is_err());
        assert!(exchange_dirs(&old, &old).is_err());
        install_dir(&staged, &preserve).unwrap();
        exchange_dirs(&old, &preserve).unwrap();
        drop(incoming);
        assert_eq!(bytes(&old.join("test"), 3).unwrap(), b"new");
        assert_eq!(bytes(&preserve.join("test"), 3).unwrap(), b"old");
    }

    #[test]
    fn portable_store_never_falls_back_to_the_session() {
        let (base, _s) = fixture();
        let base = &base.0;
        assert!(Store::trial(base).is_err());
        atomic(&base.join(".ktn-local"), b"ktn-private-trial-v1\n").unwrap();
        for path in [
            "run",
            "data/kakaotalk-linux-launcher",
            "data/kakaotalk-linux-launcher/profiles",
            "data/kakaotalk-linux-launcher/runtimes",
            "cache/kakaotalk-linux-launcher",
            "config/kakaotalk-linux-launcher",
            "state/kakaotalk-linux-launcher",
            "run/kakaotalk-linux-launcher",
        ] {
            create(&base.join(path)).unwrap();
        }
        let s = Store::trial(base).unwrap();
        assert_eq!(s.data, base.join("data/kakaotalk-linux-launcher"));
        assert_eq!(s.locks, base.join("run/kakaotalk-linux-launcher"));
        assert!(s.is_trial());
        assert!(!base.join("interactive").exists());
        s.mark_interactive().unwrap();
        s.mark_interactive().unwrap();
        assert_eq!(
            fs::read(base.join("interactive")).unwrap(),
            b"interactive\n"
        );
        fs::rename(base.join("config"), base.join("other")).unwrap();
        symlink(base.join("other"), base.join("config")).unwrap();
        assert!(Store::trial(base).is_err());
    }

    #[test]
    fn parallel_and_serial_hashes_agree_including_symlinks() {
        let (_stage, s) = fixture();
        for (num, size) in [2, 10, 1, 4, 5, 12].iter().enumerate() {
            let dir = s.cache.join(num.to_string());
            create(&dir).unwrap();
            let f = dir.join("content");
            let file = File::create_new(&f).unwrap();
            file.set_len(size * MIB).unwrap();
            symlink("content", dir.join("alias")).unwrap();
        }
        let one = tree_with_limit(&s.cache, true, 1).unwrap();
        assert_eq!(one, tree_with_limit(&s.cache, true, 3).unwrap());
        assert!(tree_with_limit(&s.cache, false, 3).is_err());
        atomic(&s.cache.join("2/content"), b"updated").unwrap();
        assert_ne!(one, tree_with_limit(&s.cache, true, 3).unwrap());
    }
    #[test]
    fn owner_only_and_no_reuse() {
        let (_stage, s) = fixture();
        for id in [
            "",
            "/",
            "..",
            "alpha/beta",
            "x..",
            "-f",
            "a.b",
            "한",
            "..\\a",
            "a\nb",
            &"x".repeat(49),
        ] {
            assert!(valid_id(id).is_err());
        }
        let id = "abc_123-X";
        let p = s.data.join("profiles").join(id);
        assert!(s.select(id).is_err());
        create(&p).unwrap();
        assert!(create(&p).is_err());
        assert!(s.active().unwrap().is_none());
        s.select(id).unwrap();
        assert_eq!(s.active().unwrap().as_deref(), Some(id));
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(s.profile(id).is_err());
        atomic(&s.config.join("active"), br#""../x""#).unwrap();
        assert!(s.active().is_err());
    }
    #[test]
    fn shared_profile_store_serializes_different_session_directories() {
        let (_guard, s) = fixture();
        let (_other, mut alternate) = fixture();
        alternate.data.clone_from(&s.data);
        assert_ne!(s.state, alternate.state);
        assert_ne!(s.locks, alternate.locks);
        let first = s.lock().unwrap();
        assert_eq!(
            alternate
                .lock()
                .unwrap_err()
                .downcast_ref::<io::Error>()
                .unwrap()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        drop(first);
        drop(alternate.lock().unwrap());
        let state = lock(&s.state.join("transaction.lock")).unwrap();
        assert!(s.lock().is_err());
        drop(state);
        drop(s.lock().unwrap());
    }
    #[test]
    fn lock_can_be_reacquired_and_cannot_follow_links() {
        let (_stage, s) = fixture();
        let lock_one = s.lock().unwrap();
        let other = s.lock().unwrap_err();
        assert_eq!(
            other.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(lock_one);
        drop(s.lock().unwrap());
        let first = s.state.join("transaction.lock");
        let second = s.state.join("second.lock");
        symlink(&first, &second).unwrap();
        assert!(lock(&second).is_err());
        fs::hard_link(&first, s.state.join("third")).unwrap();
        assert!(s.lock().is_err());
    }
    #[test]
    fn reject_symlink_escape_and_unexpected_kinds() {
        let (_stage, s) = fixture();
        let source = s.state.join("file");
        atomic(&source, b"abc").unwrap();
        symlink(&s.state, s.cache.join("link")).unwrap();
        symlink(&source, s.cache.join("leaf")).unwrap();
        for target in ["link/file", "leaf", "../state/file", "/etc", "", "./leaf"] {
            assert!(under(&s.cache, Path::new(target)).is_err());
        }
        assert!(input(&s.cache.join("leaf"), 9).is_err());
        assert!(input(&s.cache, 9).is_err());
        assert!(tree(&s.cache, false).is_err());
        assert!(tree(&s.cache, true).is_ok());
        atomic(&s.cache.join("leaf"), b"updated").unwrap();
        assert_eq!(bytes(&source, 3).unwrap(), b"abc");
    }
    #[test]
    fn interrupted_download_cannot_publish_or_overwrite() {
        let (_stage, s) = fixture();
        let archive = s.cache.join("archive");
        atomic(&archive, b"cut").unwrap();
        let seal = s.data.join("runtimes").join("published");
        let tmp;
        {
            let scratch = Scratch::new(seal.parent().unwrap()).unwrap();
            tmp = scratch.0.clone();
            let dest = tmp.join("copy");
            assert!(copy_new(&archive, &dest, 2).is_err());
            copy_new(&archive, &dest, 10).unwrap();
            atomic(&archive, b"complete").unwrap();
            assert!(check(&dest, &hash(&archive).unwrap()).is_err());
            assert!(copy_new(&archive, &dest, 10).is_err());
            assert_eq!(bytes(&dest, 3).unwrap(), b"cut");
        }
        assert!(!tmp.exists());
        assert!(!seal.exists());
        assert!(space(&s.data, u64::MAX).is_err());
    }
    #[test]
    fn transaction_scratch_never_contains_a_profile() {
        let (_stage, s) = fixture();
        let owned = s.data.join("profiles").join("saved");
        create(&owned).unwrap();
        atomic(&owned.join("marker"), b"keep").unwrap();
        let before = tree(&owned, false).unwrap();
        let scratch = Scratch::new(&s.data).unwrap();
        symlink(&owned, scratch.0.join("fake")).unwrap();
        drop(scratch);
        assert_eq!(tree(&owned, false).unwrap(), before);
        let updated = owned.join("marker");
        atomic(&updated, b"changed").unwrap();
        assert_ne!(tree(&owned, false).unwrap(), before);
        assert_eq!(fs::metadata(updated).unwrap().mode() & 0o077, 0);
    }
}
