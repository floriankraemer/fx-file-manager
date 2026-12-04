//! Opening a session: TCP, TLS, login and the one-time server probing.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use fx_core::{FsError, FsResult};
use suppaftp::rustls::crypto::aws_lc_rs::default_provider;
use suppaftp::rustls::{ClientConfig, RootCertStore};
use suppaftp::types::FileType;
use suppaftp::{FtpError, RustlsConnector, RustlsFtpStream};

use super::error::{from_ftp, login_failure, tls_failure};
use super::paths::resolve_base;
use crate::profile::{FtpSecurity, ServerConfig, ServerProfile};
use crate::secrets::Secrets;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const ANONYMOUS_USER: &str = "anonymous";
const ANONYMOUS_PASSWORD: &str = "anonymous@";

/// A logged-in control connection and what the server told us about itself.
pub(super) struct Session {
    pub ftp: RustlsFtpStream,
    pub mlst: bool,
    pub mlsd: bool,
    pub rest: bool,
    /// The server folder that `/` stands for.
    pub base: String,
}

/// Everything needed to open a session again after the connection was lost.
pub(super) struct Dialer {
    host: String,
    port: u16,
    security: FtpSecurity,
    user: String,
    password: String,
    root: String,
    tls: Arc<ClientConfig>,
}

fn tls_config() -> FsResult<Arc<ClientConfig>> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    #[cfg(feature = "test-ca")]
    let roots = trust_test_ca(roots)?;
    let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| FsError::Tls(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Lets the contract tests trust the throwaway CA of their FTP container (a DER file named by `FX_TEST_FTP_CA`).
#[cfg(feature = "test-ca")]
fn trust_test_ca(mut roots: RootCertStore) -> FsResult<RootCertStore> {
    let Some(path) = std::env::var_os("FX_TEST_FTP_CA") else {
        return Ok(roots);
    };
    let der = std::fs::read(path)?;
    roots
        .add(der.into())
        .map_err(|e| FsError::Tls(e.to_string()))?;
    Ok(roots)
}

fn open_socket(host: &str, port: u16) -> FsResult<TcpStream> {
    let addresses = (host, port)
        .to_socket_addrs()
        .map_err(|e| FsError::Connection(format!("cannot resolve {host}: {e}")))?;
    let mut last = FsError::Connection(format!("no address for {host}"));
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(socket) => return Ok(tuned(socket)?),
            Err(e) => last = FsError::Connection(format!("{address}: {e}")),
        }
    }
    Err(last)
}

fn tuned(socket: TcpStream) -> std::io::Result<TcpStream> {
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(IO_TIMEOUT))?;
    socket.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok(socket)
}

fn data_socket(address: std::net::SocketAddr) -> Result<TcpStream, FtpError> {
    TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
        .and_then(tuned)
        .map_err(FtpError::ConnectionError)
}

impl Dialer {
    pub(super) fn from_profile(profile: &ServerProfile, secrets: &Secrets) -> FsResult<Self> {
        let ServerConfig::Ftp {
            host,
            port,
            security,
            user,
            anonymous,
            root,
        } = &profile.config
        else {
            return Err(FsError::Unsupported);
        };
        let host = host.trim();
        if host.is_empty() {
            return Err(FsError::Connection("no host".to_owned()));
        }
        let (user, password) = credentials(user, *anonymous, secrets.get("password"))?;
        Ok(Self {
            host: host.to_owned(),
            port: port.unwrap_or_else(|| crate::ftp_default_port(*security)),
            security: *security,
            user,
            password,
            root: root.clone(),
            tls: tls_config()?,
        })
    }

    pub(super) fn open(&self) -> FsResult<Session> {
        let mut ftp = self.connect_secured()?;
        ftp.login(self.user.as_str(), self.password.as_str())
            .map_err(login_failure)?;
        prepare(&mut ftp)?;
        let features = probe_features(&mut ftp);
        let login_dir = ftp.pwd().map_err(from_ftp)?;
        Ok(Session {
            ftp,
            mlst: features.mlst,
            mlsd: features.mlst,
            rest: features.rest,
            base: resolve_base(&self.root, &login_dir)?,
        })
    }

    /// TLS is negotiated before any credential is sent, and a failure ends the attempt: never plain text.
    fn connect_secured(&self) -> FsResult<RustlsFtpStream> {
        let socket = open_socket(&self.host, self.port)?;
        let connector = RustlsConnector::from(Arc::clone(&self.tls));
        match self.security {
            FtpSecurity::Plain => self.greeted(RustlsFtpStream::connect_with_stream(socket)),
            FtpSecurity::Explicit => self
                .greeted(RustlsFtpStream::connect_with_stream(socket))?
                .into_secure(connector, &self.host)
                .map_err(tls_failure),
            FtpSecurity::Implicit => self.greeted(
                RustlsFtpStream::connect_secure_implicit_with_stream(socket, connector, &self.host),
            ),
        }
    }

    fn greeted(&self, stream: Result<RustlsFtpStream, FtpError>) -> FsResult<RustlsFtpStream> {
        let secure = self.security != FtpSecurity::Plain;
        let stream = stream.map_err(|e| if secure { tls_failure(e) } else { from_ftp(e) })?;
        Ok(stream.passive_stream_builder(data_socket))
    }
}

fn credentials(user: &str, anonymous: bool, password: Option<&str>) -> FsResult<(String, String)> {
    if anonymous {
        let password = password
            .filter(|p| !p.is_empty())
            .unwrap_or(ANONYMOUS_PASSWORD);
        return Ok((ANONYMOUS_USER.to_owned(), password.to_owned()));
    }
    let user = user.trim();
    if user.is_empty() {
        return Err(FsError::Auth("no user name".to_owned()));
    }
    Ok((user.to_owned(), password.unwrap_or_default().to_owned()))
}

fn prepare(ftp: &mut RustlsFtpStream) -> FsResult<()> {
    ftp.transfer_type(FileType::Binary).map_err(from_ftp)?;
    if let Err(e) = ftp.opts("UTF8", Some("ON")) {
        log::debug!("ftp: server does not switch to UTF-8: {e}");
    }
    Ok(())
}

struct Features {
    mlst: bool,
    rest: bool,
}

fn probe_features(ftp: &mut RustlsFtpStream) -> Features {
    let Ok(features) = ftp.feat() else {
        return Features {
            mlst: false,
            rest: false,
        };
    };
    let has = |name: &str| features.keys().any(|key| key.eq_ignore_ascii_case(name));
    Features {
        mlst: has("MLST"),
        rest: has("REST"),
    }
}
