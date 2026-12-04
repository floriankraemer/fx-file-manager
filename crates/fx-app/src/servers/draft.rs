//! The Connect dialog's form as plain data: validation, and conversion to and from a profile.
//! Holds secrets while the dialog is open, so it has no `Debug`.

use crate::tab_groups::GroupColor;
use fx_core::{ProviderKind, RemotePath, ServerId};
use fx_remote::{
    FtpSecurity, S3Preset, Secrets, ServerConfig, ServerDraft, ServerProfile, WebDavPreset,
    ftp_default_port, nextcloud_webdav_address, s3_endpoint,
};

const DRIVE_START: &str = "/My Drive";
const SSH_DEFAULT_PORT: u16 = 22;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormKind {
    #[default]
    Ssh,
    Ftp,
    GoogleDrive,
    WebDav,
    S3,
}

impl FormKind {
    pub fn of(config: &ServerConfig) -> Self {
        match config {
            ServerConfig::Ssh { .. } => Self::Ssh,
            ServerConfig::Ftp { .. } => Self::Ftp,
            ServerConfig::WebDav { .. } => Self::WebDav,
            ServerConfig::S3 { .. } => Self::S3,
            ServerConfig::GoogleDrive { .. } => Self::GoogleDrive,
        }
    }

    pub fn provider(self) -> ProviderKind {
        match self {
            Self::Ssh => ProviderKind::Sftp,
            Self::Ftp => ProviderKind::Ftp,
            Self::GoogleDrive => ProviderKind::GoogleDrive,
            Self::WebDav => ProviderKind::WebDav,
            Self::S3 => ProviderKind::S3,
        }
    }
}

/// The icons a server can be given; the name is what `servers.toml` stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerIcon {
    Server,
    Cloud,
    Database,
    Globe,
}

impl ServerIcon {
    pub const ALL: [Self; 4] = [Self::Server, Self::Cloud, Self::Database, Self::Globe];

    pub fn name(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Cloud => "cloud",
            Self::Database => "database",
            Self::Globe => "globe",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.name() == name)
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Server => "connect.icon.server",
            Self::Cloud => "connect.icon.cloud",
            Self::Database => "connect.icon.database",
            Self::Globe => "connect.icon.globe",
        }
    }
}

/// The name a profile stores for a colour.
pub fn color_name(color: GroupColor) -> &'static str {
    match color {
        GroupColor::Blue => "blue",
        GroupColor::Purple => "purple",
        GroupColor::Cyan => "cyan",
        GroupColor::Orange => "orange",
        GroupColor::Yellow => "yellow",
        GroupColor::Pink => "pink",
        GroupColor::Green => "green",
        GroupColor::Gray => "gray",
        GroupColor::Red => "red",
    }
}

pub fn color_from_name(name: &str) -> Option<GroupColor> {
    GroupColor::ALL
        .into_iter()
        .find(|color| color_name(*color) == name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftError {
    MissingHost,
    InvalidHost,
    InvalidPort,
    MissingUser,
    MissingAddress,
    InvalidAddress,
    MissingBucket,
    MissingRegion,
    MissingAccountId,
    MissingEndpoint,
    MissingAccessKey,
    MissingSecretKey,
    MissingSessionToken,
    MissingClientId,
    MissingClientSecret,
    InvalidFolder,
}

impl DraftError {
    /// Catalog key of the message.
    pub fn key(self) -> &'static str {
        match self {
            Self::MissingHost => "connect.error.host",
            Self::InvalidHost => "connect.error.host_format",
            Self::InvalidPort => "connect.error.port",
            Self::MissingUser => "connect.error.user",
            Self::MissingAddress => "connect.error.address",
            Self::InvalidAddress => "connect.error.address_format",
            Self::MissingBucket => "connect.error.bucket",
            Self::MissingRegion => "connect.error.region",
            Self::MissingAccountId => "connect.error.account_id",
            Self::MissingEndpoint => "connect.error.endpoint",
            Self::MissingAccessKey => "connect.error.access_key",
            Self::MissingSecretKey => "connect.error.secret_key",
            Self::MissingSessionToken => "connect.error.session_token",
            Self::MissingClientId => "connect.error.client_id",
            Self::MissingClientSecret => "connect.error.client_secret",
            Self::InvalidFolder => "connect.error.folder",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftWarning {
    /// Passwords and files travel unencrypted.
    PlainFtp,
    /// A WebDAV address that does not use TLS.
    PlainHttp,
}

impl DraftWarning {
    pub fn key(self) -> &'static str {
        match self {
            Self::PlainFtp => "connect.warning.plain_ftp",
            Self::PlainHttp => "connect.warning.plain_http",
        }
    }
}

/// Which provider-specific S3 fields a preset asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct S3Fields {
    pub region: bool,
    pub endpoint: bool,
    pub account_id: bool,
}

pub fn s3_fields(preset: S3Preset) -> S3Fields {
    let (region, endpoint, account_id) = match preset {
        S3Preset::Aws | S3Preset::B2 => (true, false, false),
        S3Preset::R2 => (false, false, true),
        S3Preset::MinIO | S3Preset::Other => (true, true, false),
    };
    S3Fields {
        region,
        endpoint,
        account_id,
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct FormDraft {
    /// The saved server being edited; `None` for a new one.
    pub editing: Option<ServerId>,
    pub kind: FormKind,
    pub name: String,
    pub color: Option<GroupColor>,
    pub icon: Option<ServerIcon>,
    pub starting_folder: String,
    /// The SSH host or alias, or the FTP host.
    pub host: String,
    pub port: String,
    pub ftp_security: FtpSecurity,
    pub user: String,
    pub anonymous: bool,
    pub password: String,
    /// The FTP server folder or the WebDAV folder that becomes the browsing root.
    pub root: String,
    pub dav_preset: WebDavPreset,
    /// The WebDAV address, or the Nextcloud installation address.
    pub address: String,
    pub s3_preset: S3Preset,
    pub bucket: String,
    pub region: String,
    pub endpoint: String,
    pub account_id: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub temporary: bool,
    pub session_token: String,
    pub prefix: String,
    pub client_id: String,
    pub client_secret: String,
    pub account_email: String,
}

impl FormDraft {
    pub fn new(kind: FormKind) -> Self {
        let mut draft = Self {
            kind,
            ..Self::default()
        };
        if kind == FormKind::Ftp {
            draft.port = ftp_default_port(draft.ftp_security).to_string();
        }
        draft
    }

    pub fn from_server_draft(draft: ServerDraft) -> Self {
        let mut form = Self::new(FormKind::of(&draft.config));
        form.name = draft.name;
        form.starting_folder = folder_text(&draft.starting_folder);
        form.apply_config(&draft.config);
        form
    }

    pub fn from_profile(profile: &ServerProfile) -> Self {
        let mut form = Self::new(FormKind::of(&profile.config));
        form.editing = Some(profile.id.clone());
        form.name = profile.name.clone();
        form.color = profile.color.as_deref().and_then(color_from_name);
        form.icon = profile.icon.as_deref().and_then(ServerIcon::from_name);
        form.starting_folder = folder_text(&profile.starting_folder);
        form.apply_config(&profile.config);
        form
    }

    fn apply_config(&mut self, config: &ServerConfig) {
        match config {
            ServerConfig::Ssh {
                host_or_alias,
                port,
            } => {
                self.host.clone_from(host_or_alias);
                self.port = port.map(|p| p.to_string()).unwrap_or_default();
            }
            ServerConfig::Ftp { .. } => self.apply_ftp(config),
            ServerConfig::WebDav { .. } => self.apply_webdav(config),
            ServerConfig::S3 { .. } => self.apply_s3(config),
            ServerConfig::GoogleDrive {
                account_email,
                client_id,
            } => {
                self.account_email.clone_from(account_email);
                self.client_id.clone_from(client_id);
            }
        }
    }

    fn apply_ftp(&mut self, config: &ServerConfig) {
        let ServerConfig::Ftp {
            host,
            port,
            security,
            user,
            anonymous,
            root,
        } = config
        else {
            return;
        };
        self.host.clone_from(host);
        self.ftp_security = *security;
        self.port = port
            .unwrap_or_else(|| ftp_default_port(*security))
            .to_string();
        self.user.clone_from(user);
        self.anonymous = *anonymous;
        self.root.clone_from(root);
    }

    fn apply_webdav(&mut self, config: &ServerConfig) {
        let ServerConfig::WebDav {
            preset,
            address,
            user,
            anonymous,
            root,
        } = config
        else {
            return;
        };
        self.dav_preset = *preset;
        self.address = match preset {
            WebDavPreset::Nextcloud => split_nextcloud(address).0,
            WebDavPreset::Generic => address.clone(),
        };
        self.user = if user.is_empty() && *preset == WebDavPreset::Nextcloud {
            split_nextcloud(address).1
        } else {
            user.clone()
        };
        self.anonymous = *anonymous;
        self.root.clone_from(root);
    }

    fn apply_s3(&mut self, config: &ServerConfig) {
        let ServerConfig::S3 {
            preset,
            bucket,
            region,
            endpoint,
            account_id,
            access_key_id,
            temporary,
            prefix,
        } = config
        else {
            return;
        };
        self.s3_preset = *preset;
        self.bucket.clone_from(bucket);
        self.region.clone_from(region);
        self.endpoint.clone_from(endpoint);
        self.account_id.clone_from(account_id);
        self.access_key_id.clone_from(access_key_id);
        self.temporary = *temporary;
        self.prefix.clone_from(prefix);
    }

    /// Switching the security mode also switches the port, unless the user typed another one.
    pub fn set_ftp_security(&mut self, security: FtpSecurity) {
        let old_default = ftp_default_port(self.ftp_security).to_string();
        if self.port.trim().is_empty() || self.port.trim() == old_default {
            self.port = ftp_default_port(security).to_string();
        }
        self.ftp_security = security;
    }

    /// The port used when the field is blank, for the field's placeholder.
    pub fn default_port(&self) -> Option<u16> {
        match self.kind {
            FormKind::Ssh => Some(SSH_DEFAULT_PORT),
            FormKind::Ftp => Some(ftp_default_port(self.ftp_security)),
            _ => None,
        }
    }

    /// The WebDAV address a Nextcloud installation and user give; `None` while one of them is blank.
    pub fn generated_address(&self) -> Option<String> {
        nextcloud_webdav_address(&self.address, &self.user)
    }

    /// The name typed, or one derived from what was entered.
    pub fn display_name(&self) -> String {
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_owned();
        }
        let derived = match self.kind {
            FormKind::Ssh => host_of(&self.host).to_owned(),
            FormKind::Ftp => self.host.trim().to_owned(),
            FormKind::WebDav => address_host(&self.address),
            FormKind::S3 => self.bucket.trim().to_owned(),
            FormKind::GoogleDrive => self.account_email.trim().to_owned(),
        };
        if derived.is_empty() {
            return self.kind.provider().scheme().to_owned();
        }
        derived
    }

    pub fn to_config(&self) -> Result<ServerConfig, DraftError> {
        match self.kind {
            FormKind::Ssh => self.ssh_config(),
            FormKind::Ftp => self.ftp_config(),
            FormKind::WebDav => self.webdav_config(),
            FormKind::S3 => self.s3_config(),
            FormKind::GoogleDrive => Ok(ServerConfig::GoogleDrive {
                account_email: self.account_email.trim().to_owned(),
                client_id: required(&self.client_id, DraftError::MissingClientId)?,
            }),
        }
    }

    fn ssh_config(&self) -> Result<ServerConfig, DraftError> {
        Ok(ServerConfig::Ssh {
            host_or_alias: host_text(&self.host)?,
            port: parse_port(&self.port)?,
        })
    }

    fn ftp_config(&self) -> Result<ServerConfig, DraftError> {
        let default = ftp_default_port(self.ftp_security);
        Ok(ServerConfig::Ftp {
            host: host_text(&self.host)?,
            port: parse_port(&self.port)?.filter(|port| *port != default),
            security: self.ftp_security,
            user: self.login()?,
            anonymous: self.anonymous,
            root: self.root.trim().to_owned(),
        })
    }

    fn webdav_config(&self) -> Result<ServerConfig, DraftError> {
        let address = match self.dav_preset {
            WebDavPreset::Nextcloud => self.nextcloud_address()?,
            WebDavPreset::Generic => http_address(&self.address)?,
        };
        Ok(ServerConfig::WebDav {
            preset: self.dav_preset,
            address,
            user: self.login()?,
            anonymous: self.anonymous,
            root: self.root.trim().to_owned(),
        })
    }

    fn nextcloud_address(&self) -> Result<String, DraftError> {
        let installation = http_address(&self.address)?;
        let user = required(&self.user, DraftError::MissingUser)?;
        nextcloud_webdav_address(&installation, &user).ok_or(DraftError::InvalidAddress)
    }

    /// The user name, which an anonymous login leaves blank.
    fn login(&self) -> Result<String, DraftError> {
        if self.anonymous {
            return Ok(String::new());
        }
        required(&self.user, DraftError::MissingUser)
    }

    fn s3_config(&self) -> Result<ServerConfig, DraftError> {
        let shown = s3_fields(self.s3_preset);
        let keep = |show: bool, text: &str| {
            if show {
                text.trim().to_owned()
            } else {
                String::new()
            }
        };
        let (region, endpoint) = (
            keep(shown.region, &self.region),
            keep(shown.endpoint, &self.endpoint),
        );
        let account_id = keep(shown.account_id, &self.account_id);
        if s3_endpoint(self.s3_preset, &region, &account_id, &endpoint).is_none() {
            return Err(self.missing_s3_endpoint_part());
        }
        Ok(ServerConfig::S3 {
            preset: self.s3_preset,
            bucket: required(&self.bucket, DraftError::MissingBucket)?,
            region,
            endpoint,
            account_id,
            access_key_id: required(&self.access_key_id, DraftError::MissingAccessKey)?,
            temporary: self.temporary,
            prefix: self.prefix.trim().trim_matches('/').to_owned(),
        })
    }

    fn missing_s3_endpoint_part(&self) -> DraftError {
        match self.s3_preset {
            S3Preset::R2 => DraftError::MissingAccountId,
            S3Preset::B2 => DraftError::MissingRegion,
            _ => DraftError::MissingEndpoint,
        }
    }

    pub fn folder(&self) -> Result<RemotePath, DraftError> {
        if self.kind == FormKind::GoogleDrive {
            return RemotePath::new(DRIVE_START).map_err(|_| DraftError::InvalidFolder);
        }
        let text = self.starting_folder.trim();
        if text.is_empty() {
            return Ok(RemotePath::root());
        }
        RemotePath::new(text).map_err(|_| DraftError::InvalidFolder)
    }

    /// Secrets a new server cannot do without; an edit keeps the stored ones when these are blank.
    fn check_secrets(&self) -> Result<(), DraftError> {
        if self.editing.is_some() {
            return Ok(());
        }
        match self.kind {
            FormKind::S3 => {
                required(&self.secret_access_key, DraftError::MissingSecretKey)?;
                if self.temporary {
                    required(&self.session_token, DraftError::MissingSessionToken)?;
                }
                Ok(())
            }
            FormKind::GoogleDrive => {
                required(&self.client_secret, DraftError::MissingClientSecret).map(drop)
            }
            _ => Ok(()),
        }
    }

    pub fn validate(&self) -> Result<(), DraftError> {
        self.to_config()?;
        self.folder()?;
        self.check_secrets()
    }

    pub fn to_profile(&self, id: ServerId) -> Result<ServerProfile, DraftError> {
        Ok(ServerProfile {
            id,
            name: self.display_name(),
            color: self.color.map(|c| color_name(c).to_owned()),
            icon: self.icon.map(|i| i.name().to_owned()),
            starting_folder: self.folder()?,
            config: self.to_config()?,
        })
    }

    /// What goes to the keychain; blank values keep the stored secret.
    pub fn secrets(&self) -> Secrets {
        match self.kind {
            FormKind::Ftp | FormKind::WebDav if !self.anonymous => {
                Secrets::new().with("password", &self.password)
            }
            FormKind::S3 => self.s3_secrets(),
            FormKind::GoogleDrive => Secrets::new().with("client_secret", &self.client_secret),
            _ => Secrets::new(),
        }
    }

    fn s3_secrets(&self) -> Secrets {
        let secrets = Secrets::new().with("secret_access_key", &self.secret_access_key);
        if self.temporary {
            return secrets.with("session_token", &self.session_token);
        }
        secrets
    }

    pub fn warnings(&self) -> Vec<DraftWarning> {
        let mut warnings = Vec::new();
        let plain_ftp = self.kind == FormKind::Ftp && self.ftp_security == FtpSecurity::Plain;
        let plain_http = self.kind == FormKind::WebDav
            && self
                .address
                .trim()
                .to_ascii_lowercase()
                .starts_with("http://");
        if plain_ftp {
            warnings.push(DraftWarning::PlainFtp);
        }
        if plain_http {
            warnings.push(DraftWarning::PlainHttp);
        }
        warnings
    }
}

fn required(text: &str, missing: DraftError) -> Result<String, DraftError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(missing);
    }
    Ok(text.to_owned())
}

fn host_text(text: &str) -> Result<String, DraftError> {
    let host = required(text, DraftError::MissingHost)?;
    if host.contains(char::is_whitespace) || host.contains('/') {
        return Err(DraftError::InvalidHost);
    }
    Ok(host)
}

/// Blank is no port; zero is not a port.
fn parse_port(text: &str) -> Result<Option<u16>, DraftError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u16>() {
        Ok(port) if port > 0 => Ok(Some(port)),
        _ => Err(DraftError::InvalidPort),
    }
}

fn http_address(text: &str) -> Result<String, DraftError> {
    let address = required(text, DraftError::MissingAddress)?;
    let lower = address.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(DraftError::InvalidAddress);
    }
    Ok(address)
}

/// `~/projects` stays as typed: the SFTP provider reads a leading `~` as the login folder.
fn folder_text(path: &RemotePath) -> String {
    let text = path.as_str();
    if path.is_root() {
        return String::new();
    }
    match text.strip_prefix("/~") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => text[1..].to_owned(),
        _ => text.to_owned(),
    }
}

/// `user@host:port` to `host`.
fn host_of(text: &str) -> &str {
    let text = text.trim();
    let host = text.rsplit_once('@').map_or(text, |(_, host)| host);
    host.rsplit_once(':').map_or(host, |(host, _)| host)
}

fn address_host(address: &str) -> String {
    let rest = address
        .trim()
        .split_once("://")
        .map_or(address, |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or_default();
    host.to_owned()
}

/// `https://host/remote.php/dav/files/alex` to the installation `https://host` and the user `alex`.
fn split_nextcloud(address: &str) -> (String, String) {
    let Some(at) = address.find("/remote.php/") else {
        return (address.to_owned(), String::new());
    };
    let user = address[at..]
        .split("/files/")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_default();
    (address[..at].to_owned(), user.to_owned())
}
