//! Trust policy for the specific, measured release. Fail closed on unknown builds.
use crate::store::{self, MIB, Scratch, Store};
use anyhow::{Context, Result, ensure};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

pub const VERSION: &str = "26.11.0.552";
pub const QT: &str = "6.10.3.0";
pub const SETUP: &str = "686250d40937f09786c0dd840be1874ea13bb766ec780f9c8ee82439a40e0216";
pub const UI: &str = "9e227efbed7827215564d8a82f59222d7d8eecd9c53ba82ae82d520cafc672bc";
pub const APP_TREE: &str = "caee0549a0fac7dc6d271bf9104806a9ef3aa182b1acfe70b56e8d7508be452c";
const LEAF: &str = "sha256:5f6a977effee198d6e4b7c2f5943285fe97be2a18a18019e9fb437cf0db0b88f";
const DEV_TOOL: &str = "d0c66120a808af816f08c4bed89e0f9cfd2f5008ae341772c7769448063b7bed";
const CA: &str = "/etc/ssl/certs/ca-certificates.crt";
// The pinned setup and installed UI contain the same PKCS#7 certificates.
// This is used solely to validate CRLs before caching. The final Authenticode
// check still uses the system trust anchors, never this extracted bundle.
const CERTS: &str = "6e95e7cbb507a0b3fc4dfd872f1daa73953c05788750ccfa60898751333561af";
const ISSUERS: [&str; 2] = [
    r"issuer=CN=DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1,O=DigiCert\, Inc.,C=US",
    r"issuer=CN=DigiCert Trusted G4 TimeStamping RSA4096 SHA256 2025 CA1,O=DigiCert\, Inc.,C=US",
];
const CRLS: [&str; 2] = [
    "DigiCertTrustedG4CodeSigningRSA4096SHA3842021CA1",
    "DigiCertTrustedG4TimeStampingRSA4096SHA2562025CA1",
];

pub fn tool() -> Result<PathBuf> {
    let system = Path::new("/usr/bin/osslsigncode");
    if system.is_file() {
        return Ok(system.into());
    }
    // Local source builds may use the matching Ubuntu binary next to the build.
    let exe = std::env::current_exe()?;
    let dev = exe
        .parent()
        .context("도구 경로 오류")?
        .join("libexec/osslsigncode");
    store::check(&dev, DEV_TOOL).context("Ubuntu osslsigncode 패키지가 필요합니다")?;
    Ok(dev)
}

pub const OFFICIAL_SETUP: &str = "https://lk.kakaocdn.net/talkpc/talk/qwin64/KakaoTalk_Setup.exe";

pub fn download(url: &str, dest: &Path, limit: u64) -> Result<()> {
    // URLs come exclusively from the built-in table, never from an installer,
    // input link, profile or certificate. CRL signatures are checked independently.
    let proto = if url == OFFICIAL_SETUP || url.starts_with("https://dl.winehq.org/") {
        "=https"
    } else {
        ensure!(
            url.starts_with("http://crl3.digicert.com/"),
            "허용되지 않는 주소입니다"
        );
        "=http"
    };
    let ok = Command::new("/usr/bin/curl")
        .env_clear()
        .env("LC_ALL", "C")
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--proto",
            proto,
            "--connect-timeout",
            "15",
            "--max-time",
            "420",
            "--retry",
            "2",
            "--max-filesize",
        ])
        .arg(limit.to_string())
        .arg("--output")
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .status()?;
    ensure!(
        ok.success(),
        "필수 파일을 내려받지 못했습니다. 네트워크 또는 인증서 상태를 확인하세요"
    );
    ensure!(
        store::input(dest, limit)?.metadata()?.len() > 0,
        "빈 다운로드입니다"
    );
    Ok(())
}
fn canonical_certs(text: &str) -> Result<String> {
    let mut pem = String::new();
    let mut inside = false;
    for line in text.lines() {
        match line {
            "-----BEGIN CERTIFICATE-----" => {
                ensure!(!inside, "nested certificate");
                inside = true;
            }
            "-----END CERTIFICATE-----" => {
                ensure!(inside, "unmatched certificate");
                pem.push_str(line);
                pem.push_str("\n\n");
                inside = false;
                continue;
            }
            _ if !inside => continue,
            _ => {}
        }
        pem.push_str(line);
        pem.push('\n');
    }
    ensure!(!inside && !pem.is_empty(), "incomplete certificate chain");
    Ok(pem)
}
fn certificates(verifier: &Path, signed: &Path, tmp: &Path) -> Result<PathBuf> {
    let p7 = tmp.join("signed.p7");
    let certs = tmp.join("certs.pem");
    let status = Command::new(verifier)
        .env_clear()
        .args(["extract-signature", "-pem", "-in"])
        .arg(signed)
        .arg("-out")
        .arg(&p7)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    ensure!(status.success(), "공식 앱의 서명을 추출하지 못했습니다");
    // OpenSSL 3.0 lacks pkcs7 -quiet. Normalize only the public PEM
    // certificates, in order, and require exactly the same pinned bytes.
    let output = Command::new("/usr/bin/openssl")
        .env_clear()
        .args(["pkcs7", "-in"])
        .arg(p7)
        .arg("-print_certs")
        .stdin(Stdio::null())
        .output()?;
    ensure!(
        output.status.success(),
        "공식 앱의 인증서를 확인하지 못했습니다"
    );
    let pem = canonical_certs(std::str::from_utf8(&output.stdout)?)?;
    store::atomic(&certs, pem.as_bytes())?;
    store::check(&certs, CERTS).context("지원하는 앱의 인증서 목록과 다릅니다")?;
    Ok(certs)
}
fn fresh(p: &Path, certs: &Path, which: usize) -> Result<()> {
    store::input(p, 8 * MIB)?;
    let output = Command::new("/usr/bin/openssl")
        .env_clear()
        .args(["crl", "-in"])
        .arg(p)
        .args(["-verify", "-no-CApath", "-no-CAstore", "-CAfile"])
        .arg(certs)
        .args([
            "-noout",
            "-dateopt",
            "iso_8601",
            "-lastupdate",
            "-nextupdate",
            "-issuer",
            "-nameopt",
            "RFC2253",
        ])
        .output()?;
    ensure!(
        output.status.success(),
        "폐기 목록의 서명을 확인하지 못했습니다"
    );
    let out = std::str::from_utf8(&output.stdout)?;
    let lines = out.lines().collect::<Vec<_>>();
    ensure!(
        lines.len() == 3 && lines[2] == ISSUERS[which],
        "폐기 목록의 발급자가 다릅니다"
    );
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let date = |v: &str| -> Result<u64> {
        let val = Command::new("/usr/bin/date")
            .env_clear()
            .args(["-u", "-d", v, "+%s"])
            .output()?;
        ensure!(val.status.success(), "서명 날짜 오류");
        Ok(std::str::from_utf8(&val.stdout)?.trim().parse()?)
    };
    ensure!(
        date(
            lines[0]
                .strip_prefix("lastUpdate=")
                .context("발행일 누락")?
        )? <= now
            && now
                < date(
                    lines[1]
                        .strip_prefix("nextUpdate=")
                        .context("만료일 누락")?
                )?,
        "인증서 폐기 목록이 만료되었거나 시계가 잘못되었습니다"
    );
    Ok(())
}
struct List {
    local: PathBuf,
    cache: PathBuf,
    downloaded: bool,
}
impl List {
    fn save(&self) -> Result<()> {
        if self.downloaded {
            store::atomic(&self.cache, &store::bytes(&self.local, 8 * MIB)?)?;
        }
        Ok(())
    }
}

fn crl(s: &Store, which: usize, tmp: &Path, certs: &Path) -> Result<List> {
    let name = CRLS[which];
    let target = s.cache.join(format!("{name}.pem"));
    // Only verify the private snapshot subsequently passed to osslsigncode.
    // A corrupt, swapped or expired cache entry triggers a single refresh
    // of that list. Never retry a rejected signature with weaker options.
    let pem = tmp.join(format!("{name}.pem"));
    if let Ok(bytes) = store::bytes(&target, 8 * MIB) {
        store::atomic(&pem, &bytes)?;
        if fresh(&pem, certs, which).is_ok() {
            return Ok(List {
                local: pem,
                cache: target,
                downloaded: false,
            });
        }
    }
    let der = tmp.join(format!("{name}.crl"));
    let pem = tmp.join(format!("{name}.fresh.pem"));
    download(
        &format!("http://crl3.digicert.com/{name}.crl"),
        &der,
        5 * MIB,
    )?;
    let status = Command::new("/usr/bin/openssl")
        .env_clear()
        .args(["crl", "-inform", "DER", "-in"])
        .arg(&der)
        .arg("-out")
        .arg(&pem)
        .stderr(Stdio::null())
        .status()?;
    ensure!(status.success(), "인증서 폐기 목록 변환에 실패했습니다");
    fresh(&pem, certs, which)?;
    Ok(List {
        local: pem,
        cache: target,
        downloaded: true,
    })
}
fn proof(text: &str) -> bool {
    let required = [
        "Leaf hash match: ok",
        "Timestamp Server Signature CRL verification: ok",
        "Timestamp Server Signature verification: ok",
        "Signature CRL verification: ok",
        "Signature verification: ok",
        "Number of verified signatures: 1",
        "Succeeded",
    ];
    required
        .iter()
        .all(|m| text.lines().any(|l| l.trim() == *m))
        && text.lines().any(|l| {
            l.trim()
                .starts_with("Subject: CN=Kakao Corp.,O=Kakao Corp.,")
                || l.trim() == "Subject: /C=KR/ST=Jeju-do/L=Jeju-si/O=Kakao Corp./CN=Kakao Corp."
        })
}
fn signature(s: &Store, path: &Path, digest: &str) -> Result<()> {
    let verifier = tool()?;
    let tmp = Scratch::new(&s.cache)?;
    let certs = certificates(&verifier, path, &tmp.0)?;
    let code = crl(s, 0, &tmp.0, &certs)?;
    let tsa = crl(s, 1, &tmp.0, &certs)?;
    let out = Command::new(verifier)
        .env_clear()
        .env("LC_ALL", "C")
        .args([
            "verify",
            "-ignore-cdp",
            "-require-leaf-hash",
            LEAF,
            "-CAfile",
            CA,
            "-TSA-CAfile",
            CA,
            "-CRLfile",
        ])
        .arg(&code.local)
        .arg("-TSA-CRLfile")
        .arg(&tsa.local)
        .arg("-in")
        .arg(path)
        .output()?;
    ensure!(
        out.status.success() && proof(&String::from_utf8_lossy(&out.stdout)),
        "카카오 발행자·파일 서명·신뢰 체인·타임스탬프·폐기 검증을 통과하지 못했습니다. 실행을 차단했습니다"
    );
    store::check(path, digest).context("서명 검사 중 파일이 변경되었습니다")?;
    code.save()?;
    tsa.save()
}
pub fn trusted(s: &Store, path: &Path, digest: &str) -> Result<()> {
    store::check(path, digest)
        .context("이 빌드에서 검증되지 않은 앱입니다. 최신 공식 파일과 지원 버전을 확인하세요")?;
    signature(s, path, digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pem_preserves_order_and_rejects_partial_input() {
        let pem = "-----BEGIN CERTIFICATE-----\nQQ==\n-----END CERTIFICATE-----\n\n";
        assert_eq!(
            canonical_certs(&format!("subject=test\n{pem}issuer=test\n{pem}")).unwrap(),
            pem.repeat(2)
        );
        for malformed in [
            "",
            "-----END CERTIFICATE-----",
            "-----BEGIN CERTIFICATE-----",
            "-----BEGIN CERTIFICATE-----\n-----BEGIN CERTIFICATE-----",
        ] {
            assert!(canonical_certs(malformed).is_err());
        }
    }
    #[test]
    fn summary_alone_never_suffices() {
        assert!(!proof("Signature verification: ok\nSucceeded\n"));
        assert!(!proof(
            "Subject: CN=Kakao Corp.,O=Kakao Corp.,\nLeaf hash match: ok\nSucceeded\n"
        ));
    }

    #[test]
    fn requires_both_crls_and_the_exact_leaf_and_time_proofs() {
        let ok = [
            "Subject: CN=Kakao Corp.,O=Kakao Corp.,C=KR",
            "Leaf hash match: ok",
            "Timestamp Server Signature CRL verification: ok",
            "Timestamp Server Signature verification: ok",
            "Signature CRL verification: ok",
            "Signature verification: ok",
            "Number of verified signatures: 1",
            "Succeeded",
        ];
        assert!(proof(&ok.join("\n")));
        let mut noble = ok;
        noble[0] = "Subject: /C=KR/ST=Jeju-do/L=Jeju-si/O=Kakao Corp./CN=Kakao Corp.";
        assert!(proof(&noble.join("\n")));
        noble[0] = "Subject: /C=KR/ST=Jeju-do/L=Jeju-si/O=Kakao Corp./CN=Kakao Corp.fake";
        assert!(!proof(&noble.join("\n")));
        for i in 0..ok.len() {
            let mut lines = ok;
            lines[i] = "missing";
            assert!(!proof(&lines.join("\n")));
        }
    }

    #[test]
    fn unchanged_cache_entries_are_never_rewritten() {
        let (_dir, s) = store::fixture();
        let mut list = List {
            cache: s.cache.join("prior.pem"),
            local: s.cache.join("test.pem"),
            downloaded: false,
        };
        store::atomic(&list.cache, b"prior").unwrap();
        store::atomic(&list.local, b"new").unwrap();
        list.save().unwrap();
        assert_eq!(store::bytes(&list.cache, 32).unwrap(), b"prior");
        list.downloaded = true;
        list.save().unwrap();
        assert_eq!(store::bytes(&list.cache, 32).unwrap(), b"new");
    }
}
