use std::path::Path;
use std::process::{Command, Output};

pub fn fx() -> Command {
    Command::new(env!("CARGO_BIN_EXE_fx"))
}

pub fn run(cmd: &mut Command) -> (Output, String, String) {
    let out = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (out, stdout, stderr)
}

/// Succeeds or panics with stderr; returns (stdout, stderr).
pub fn ok(cmd: &mut Command) -> (String, String) {
    let (out, stdout, stderr) = run(cmd);
    assert!(out.status.success(), "{stderr}");
    (stdout, stderr)
}

/// Fails or panics; returns stderr.
pub fn fails(cmd: &mut Command) -> String {
    let (out, _, stderr) = run(cmd);
    assert!(!out.status.success(), "{stderr}");
    stderr
}

/// `a.txt` (5 bytes) and `sub/b.txt`.
pub fn tree(root: &Path) {
    std::fs::write(root.join("a.txt"), "hello").unwrap();
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::write(root.join("sub").join("b.txt"), "b").unwrap();
}
