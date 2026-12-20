use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-env-changed=KTN_MINGW_CC");
    let cc = env::var_os("KTN_MINGW_CC").unwrap_or_else(|| "x86_64-w64-mingw32-gcc-posix".into());
    for name in ["window", "session"] {
        println!("cargo:rerun-if-changed=native/{name}.c");
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{name}.exe"));
        let ok = Command::new(&cc)
            .args([
                "-std=c11",
                "-Os",
                "-s",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wl,--no-insert-timestamp",
                "-municode",
                "-mwindows",
                &format!("native/{name}.c"),
                "-o",
            ])
            .arg(out)
            .arg("-luser32")
            .status()
            .expect("Install gcc-mingw-w64-x86-64-posix");
        assert!(ok.success(), "could not compile {name}");
    }
}
