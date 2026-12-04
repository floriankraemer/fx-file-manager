//! Passwords, keys and tokens live in the OS keychain, one entry per (server id, secret name).

use crate::profile::ServerProfile;
use fx_core::ServerId;
use keyring::Entry;
use std::collections::BTreeMap;
use std::fmt;

const SERVICE: &str = "fx-explorer";

#[derive(Debug)]
pub struct SecretError(String);

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "keychain: {}", self.0)
    }
}

impl std::error::Error for SecretError {}

impl From<keyring::Error> for SecretError {
    fn from(e: keyring::Error) -> Self {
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

fn entry(server: &ServerId, name: &str) -> Result<Entry, SecretError> {
    Ok(Entry::new(SERVICE, &format!("{server}/{name}"))?)
}

fn read_secret(server: &ServerId, name: &str) -> Result<Option<String>, SecretError> {
    match entry(server, name)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn store_secret(server: &ServerId, name: &str, value: &str) -> Result<(), SecretError> {
    Ok(entry(server, name)?.set_password(value)?)
}

pub fn delete_secret(server: &ServerId, name: &str) -> Result<(), SecretError> {
    match entry(server, name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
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
