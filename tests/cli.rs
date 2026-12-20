//! The desktop or a short-lived pipeline may close a diagnostic stream early.
use std::{
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
};

fn disconnected() -> std::io::Result<Stdio> {
    let (sink, output) = UnixStream::pair()?;
    drop(sink);
    Ok(OwnedFd::from(output).into())
}

#[test]
fn closed_stdout_does_not_abort() -> std::io::Result<()> {
    let result = Command::new(env!("CARGO_BIN_EXE_kakaotalk-linux-launcher"))
        .arg("--help")
        .stdout(disconnected()?)
        .output()?;
    assert!(
        result.status.success(),
        "exit code {:?}",
        result.status.code()
    );
    assert!(result.stderr.is_empty());
    Ok(())
}

#[test]
fn closed_stderr_keeps_original_failure() -> std::io::Result<()> {
    let result = Command::new(env!("CARGO_BIN_EXE_kakaotalk-linux-launcher"))
        .arg("unknown")
        .stderr(disconnected()?)
        .output()?;
    assert_eq!(result.status.code(), Some(1));
    Ok(())
}
