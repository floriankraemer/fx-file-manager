//! Passwords, keys and tokens live in the OS keychain, one entry per (server id, secret name).

use crate::profile::ServerProfile;
use fx_core::ServerId;
use keyring_core::{CredentialStore, Entry};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

const SERVICE: &str = "fx-explorer";

#[derive(Debug)]
pub struct SecretError(String);

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "keychain: {}", self.0)
    }
}

impl std::error::Error for SecretError {}

impl From<keyring_core::Error> for SecretError {
    fn from(e: keyring_core::Error) -> Self {
        Self(e.to_string())
    }
}

/// The secrets of one server by name, as handed to a provider. Never printed.
#[derive(Clone, Default)]
pub struct Secrets(BTreeMap<String, String>);

impl Secrets {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.0.insert(name.to_owned(), value.to_owned());
        self
    }

    /// These values with every non-blank entered value laid over them: a blank field keeps the stored secret.
    pub fn overlaid_with(mut self, entered: &Secrets) -> Self {
        for (name, value) in entered.0.iter().filter(|(_, value)| !value.is_empty()) {
            self.0.insert(name.clone(), value.clone());
        }
        self
    }

    /// Whether no field holds a value, as for a form whose secret fields were left alone.
    pub fn is_blank(&self) -> bool {
        self.0.values().all(String::is_empty)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }
}

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()
    }
}

/// A new connection per operation, so a keychain that starts or restarts later is picked up.
/// The default store is only ever set by tests.
fn store() -> keyring_core::Result<Arc<CredentialStore>> {
    keyring_core::get_default_store().map_or_else(os_store, Ok)
}

#[cfg(windows)]
fn os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "macos")]
fn os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

fn entry(server: &ServerId, name: &str) -> Result<Entry, SecretError> {
    Ok(store()?.build(SERVICE, &format!("{server}/{name}"), None)?)
}

fn read_secret(server: &ServerId, name: &str) -> Result<Option<String>, SecretError> {
    match entry(server, name)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn store_secret(server: &ServerId, name: &str, value: &str) -> Result<(), SecretError> {
    Ok(entry(server, name)?.set_password(value)?)
}

pub fn delete_secret(server: &ServerId, name: &str) -> Result<(), SecretError> {
    match entry(server, name)?.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Removes every secret a profile can have; used when the server is removed.
pub fn delete_secrets(profile: &ServerProfile) -> Result<(), SecretError> {
    profile
        .secret_names()
        .iter()
        .try_for_each(|name| delete_secret(&profile.id, name))
}

/// Saves the non-blank values of an edit form; a blank value keeps the stored secret.
pub fn store_secrets_unless_blank(server: &ServerId, values: &Secrets) -> Result<(), SecretError> {
    values
        .0
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .try_for_each(|(name, value)| store_secret(server, name, value))
}

/// Reads the stored secrets of a profile; missing ones are simply absent.
pub fn load_secrets(profile: &ServerProfile) -> Result<Secrets, SecretError> {
    let mut secrets = Secrets::new();
    for name in profile.secret_names() {
        if let Some(value) = read_secret(&profile.id, name)? {
            secrets = secrets.with(name, &value);
        }
    }
    Ok(secrets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ServerConfig;

    #[test]
    fn values_are_stored_by_name() {
        let secrets = Secrets::new().with("password", "pw");
        assert_eq!(secrets.get("password"), Some("pw"));
        assert_eq!(secrets.get("other"), None);
    }

    #[test]
    fn later_values_replace_earlier_ones() {
        assert_eq!(
            Secrets::new().with("a", "1").with("a", "2").get("a"),
            Some("2")
        );
    }

    #[test]
    fn entered_values_overlay_stored_ones() {
        let stored = Secrets::new().with("password", "old").with("token", "t");
        let merged = stored.overlaid_with(&Secrets::new().with("password", "new"));
        assert_eq!(merged.get("password"), Some("new"));
        assert_eq!(merged.get("token"), Some("t"));
    }

    #[test]
    fn blank_entered_values_keep_the_stored_secret() {
        let merged = Secrets::new()
            .with("password", "old")
            .overlaid_with(&Secrets::new().with("password", "").with("extra", ""));
        assert_eq!(merged.get("password"), Some("old"));
        assert_eq!(merged.get("extra"), None);
    }

    #[test]
    fn blankness_ignores_empty_values() {
        assert!(Secrets::new().is_blank());
        assert!(Secrets::new().with("a", "").is_blank());
        assert!(!Secrets::new().with("a", "").with("b", "x").is_blank());
    }

    #[test]
    fn debug_output_lists_names_and_never_values() {
        let text = format!("{:?}", Secrets::new().with("password", "hunter2"));
        assert!(text.contains("password"));
        assert!(!text.contains("hunter2"));
    }

    #[test]
    fn secret_error_names_the_keychain() {
        assert_eq!(SecretError("boom".to_owned()).to_string(), "keychain: boom");
    }

    fn profile(id: &str) -> ServerProfile {
        memory_keychain::install();
        ServerProfile {
            id: ServerId::new(id).unwrap(),
            name: "s".to_owned(),
            color: None,
            icon: None,
            starting_folder: fx_core::RemotePath::root(),
            config: ServerConfig::Ftp {
                host: "h".to_owned(),
                port: None,
                security: crate::profile::FtpSecurity::Plain,
                user: "u".to_owned(),
                anonymous: false,
                root: String::new(),
            },
        }
    }

    #[test]
    fn saved_secrets_load_again_and_blank_fields_keep_them() {
        let profile = profile("secrets-roundtrip");
        let name = profile.secret_names()[0];
        assert!(load_secrets(&profile).unwrap().is_blank());
        store_secret(&profile.id, name, "old").unwrap();
        let blank = Secrets::new().with(name, "");
        store_secrets_unless_blank(&profile.id, &blank).unwrap();
        assert_eq!(load_secrets(&profile).unwrap().get(name), Some("old"));
        let entered = Secrets::new().with(name, "new");
        store_secrets_unless_blank(&profile.id, &entered).unwrap();
        assert_eq!(load_secrets(&profile).unwrap().get(name), Some("new"));
        delete_secrets(&profile).unwrap();
        assert_eq!(load_secrets(&profile).unwrap().get(name), None);
        delete_secret(&profile.id, name).unwrap();
    }

    #[test]
    fn a_failing_keychain_is_an_error_not_a_missing_secret() {
        let profile = profile(memory_keychain::BROKEN);
        let name = profile.secret_names()[0];
        assert!(load_secrets(&profile).is_err());
        assert!(store_secret(&profile.id, name, "v").is_err());
        assert!(delete_secrets(&profile).is_err());
    }

    /// Stands in for the OS keychain, with one key that always fails.
    mod memory_keychain {
        use keyring_core::api::{Credential, CredentialApi, CredentialStoreApi};
        use keyring_core::{Entry, Error, Result};
        use std::any::Any;
        use std::collections::{BTreeMap, HashMap};
        use std::sync::{Arc, Mutex, Once};

        /// Every call for this server fails.
        pub const BROKEN: &str = "secrets-broken";

        static STORE: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());

        struct Item(String);

        #[derive(Debug)]
        struct Keychain;

        pub fn install() {
            static ONCE: Once = Once::new();
            ONCE.call_once(|| keyring_core::set_default_store(Arc::new(Keychain)));
        }

        impl CredentialStoreApi for Keychain {
            fn vendor(&self) -> String {
                "fx test".to_owned()
            }

            fn id(&self) -> String {
                "memory".to_owned()
            }

            fn build(
                &self,
                _service: &str,
                user: &str,
                _modifiers: Option<&HashMap<&str, &str>>,
            ) -> Result<Entry> {
                Ok(Entry::new_with_credential(Arc::new(Item(user.to_owned()))))
            }

            fn as_any(&self) -> &dyn Any {
                self
            }
        }

        impl Item {
            fn key(&self) -> Result<&str> {
                let locked = || Error::NoStorageAccess("locked".into());
                let open = !self.0.starts_with(BROKEN);
                open.then_some(self.0.as_str()).ok_or_else(locked)
            }
        }

        impl CredentialApi for Item {
            fn set_secret(&self, secret: &[u8]) -> Result<()> {
                let key = self.key()?.to_owned();
                STORE.lock().unwrap().insert(key, secret.to_vec());
                Ok(())
            }

            fn get_secret(&self) -> Result<Vec<u8>> {
                let found = STORE.lock().unwrap().get(self.key()?).cloned();
                found.ok_or(Error::NoEntry)
            }

            fn delete_credential(&self) -> Result<()> {
                let removed = STORE.lock().unwrap().remove(self.key()?);
                removed.map(drop).ok_or(Error::NoEntry)
            }

            fn get_credential(&self) -> Result<Option<Arc<Credential>>> {
                Ok(None)
            }

            fn get_specifiers(&self) -> Option<(String, String)> {
                None
            }

            fn as_any(&self) -> &dyn Any {
                self
            }
        }
    }
}
