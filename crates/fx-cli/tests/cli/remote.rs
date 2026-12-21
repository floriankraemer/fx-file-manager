//! Saved-server locations through the real binary, with the config folder redirected to a temp dir.

use crate::support::{fails, fx};
use std::path::Path;
use std::process::Command;

/// `fx` with every platform's config location inside `root`, holding one SSH server per `(id, host)`.
fn fx_with_servers(root: &Path, servers: &[(&str, &str)]) -> Command {
    let book: String = servers
        .iter()
        .map(|(id, host)| {
            format!(
                "[[server]]\nid = \"{id}\"\nname = \"{id}\"\n[server.config]\n\
                 kind = \"ssh\"\nhost_or_alias = \"{host}\"\n"
            )
        })
        .collect();
    let config = root.join("config");
    let mac = root.join("Library").join("Application Support");
    for base in [&config, &mac] {
        std::fs::create_dir_all(base.join("fx")).unwrap();
        std::fs::write(base.join("fx").join("servers.toml"), &book).unwrap();
    }
    let mut cmd = fx();
    cmd.env("XDG_CONFIG_HOME", &config)
        .env("APPDATA", &config)
        .env("HOME", root)
        .env("USERPROFILE", root);
    cmd
}

#[test]
fn an_unknown_server_names_the_saved_ones() {
    let dir = tempfile::tempdir().unwrap();
    let stderr = fails(fx_with_servers(dir.path(), &[("box", "box")]).arg("sftp://nope/"));
    assert!(stderr.contains("unknown server `nope`"), "{stderr}");
    assert!(stderr.contains("(known: box)"), "{stderr}");
}

#[test]
fn a_url_of_another_scheme_than_the_saved_server_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let stderr = fails(fx_with_servers(dir.path(), &[("box", "box")]).args(["walk", "ftp://box/"]));
    assert!(
        stderr.contains("is a sftp:// server, not ftp://"),
        "{stderr}"
    );
}

#[test]
fn a_server_that_cannot_be_dialled_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    // A host `ssh` could read as an option is refused before anything is started.
    let stderr = fails(fx_with_servers(dir.path(), &[("box", "-bad")]).arg("sftp://box/"));
    assert!(
        stderr.contains("box") || stderr.contains("sftp://"),
        "{stderr}"
    );
}

/// A fake `ssh` on `PATH` that serves the local file system with the system's `sftp-server`.
#[cfg(unix)]
mod over_sftp {
    use super::*;
    use crate::support::{ok, tree};
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn sftp_server() -> Option<PathBuf> {
        [
            "/usr/lib/openssh/sftp-server",
            "/usr/libexec/openssh/sftp-server",
            "/usr/libexec/sftp-server",
            "/usr/lib/ssh/sftp-server",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
    }

    /// `None` (the test is skipped) where OpenSSH's server part is not installed.
    fn fx_over_fake_ssh(root: &Path) -> Option<Command> {
        let server = sftp_server()?;
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = -G ] && exit 0\nexec {}\n",
            server.display()
        );
        let ssh = bin.join("ssh");
        std::fs::write(&ssh, script).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut cmd = fx_with_servers(root, &[("box", "box")]);
        let path = std::env::var("PATH").unwrap_or_default();
        cmd.env("PATH", format!("{}:{path}", bin.display()));
        Some(cmd)
    }

    fn url(path: &Path) -> String {
        format!("sftp://box{}", path.display())
    }

    #[test]
    fn a_saved_server_is_listed_and_walked() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir(&data).unwrap();
        tree(&data);
        let Some(mut list) = fx_over_fake_ssh(dir.path()) else {
            return;
        };

        let (stdout, stderr) = ok(list.arg(url(&data)).arg("--names"));
        assert!(stdout.lines().any(|l| l == "- a.txt"), "{stdout}");
        assert!(stdout.lines().any(|l| l == "d sub"), "{stdout}");
        assert!(
            stderr.contains("2 entries · ") && stderr.contains("sftp"),
            "{stderr}"
        );

        let mut walk = fx_over_fake_ssh(dir.path()).unwrap();
        let (stdout, stderr) = ok(walk.arg("walk").arg(url(&data)).arg("--print"));
        let nested = url(&data.join("sub").join("b.txt"));
        assert!(stdout.lines().any(|l| l == nested), "{stdout}");
        assert!(stderr.contains("2 files, 1 dir, 0 symlinks · "), "{stderr}");
    }

    #[test]
    fn a_missing_remote_folder_names_the_url() {
        let dir = tempfile::tempdir().unwrap();
        let missing = url(&dir.path().join("missing"));
        let Some(mut cmd) = fx_over_fake_ssh(dir.path()) else {
            return;
        };
        let stderr = fails(cmd.arg(&missing));
        assert!(stderr.contains(&missing), "{stderr}");
    }
}
