//! The real Secret Service store, pointed at a bus that does not exist so no keychain is touched.
//! A child process gets that address, as the environment of a running test cannot be changed safely.
#![cfg(all(unix, not(target_os = "macos")))]

use fx_core::ServerId;
use std::process::Command;

const CHILD: &str = "FX_TEST_UNREACHABLE_KEYCHAIN";
const TEST: &str = "an_unreachable_keychain_is_an_error";

#[test]
fn an_unreachable_keychain_is_an_error() {
    if std::env::var_os(CHILD).is_some() {
        let id = ServerId::new("unreachable").unwrap();
        let error = fx_remote::delete_secret(&id, "password").unwrap_err();
        assert!(error.to_string().starts_with("keychain: "), "{error}");
        return;
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(CHILD, "1")
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/nonexistent/fx-test-bus",
        )
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{report}");
    assert!(report.contains("1 passed"), "{report}");
}
