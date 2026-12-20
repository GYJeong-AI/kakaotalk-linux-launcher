//! Short-lived progress feedback during first installation. Never stays active during chat.
use std::io::Write;
use std::process::{Child, Command, Stdio};
pub struct Progress(Option<Child>);
impl Progress {
    pub fn start(gui: bool) -> Self {
        let child = if gui {
            Command::new("/usr/bin/zenity")
                .args([
                    "--progress",
                    "--no-cancel",
                    "--auto-close",
                    "--no-markup",
                    "--width=480",
                    "--title=리눅스 카카오톡 런처",
                    "--percentage=1",
                    "--text=준비 상태 확인 중",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        } else {
            None
        };
        Self(child)
    }
    pub fn report(&mut self, step: u8, label: &'static str) {
        if let Some(child) = &mut self.0
            && let Some(pipe) = &mut child.stdin
        {
            // Only compile-time step labels are accepted here. Never write a path or link.
            let _ = writeln!(pipe, "{step}\n# {label}");
        }
    }
    pub fn close(&mut self) {
        if let Some(mut child) = self.0.take() {
            if let Some(mut pipe) = child.stdin.take() {
                let _ = writeln!(pipe, "100");
            }
            for _ in 0..10 {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            // This child is only our own progress dialog.
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for Progress {
    fn drop(&mut self) {
        self.close();
    }
}
