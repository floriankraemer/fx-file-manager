use super::*;
use std::error::Error;

fn convert(kind: io::ErrorKind) -> FsError {
    io::Error::from(kind).into()
}

#[test]
fn io_kinds_map_to_the_matching_variant() {
    assert!(matches!(
        convert(io::ErrorKind::NotFound),
        FsError::NotFound
    ));
    assert!(matches!(
        convert(io::ErrorKind::PermissionDenied),
        FsError::PermissionDenied
    ));
    assert!(matches!(
        convert(io::ErrorKind::AlreadyExists),
        FsError::AlreadyExists
    ));
    assert!(matches!(
        convert(io::ErrorKind::Unsupported),
        FsError::Unsupported
    ));
}

#[test]
fn dropped_connection_kinds_mean_connection_lost() {
    for kind in [
        io::ErrorKind::ConnectionReset,
        io::ErrorKind::ConnectionAborted,
        io::ErrorKind::BrokenPipe,
        io::ErrorKind::NotConnected,
        io::ErrorKind::TimedOut,
        io::ErrorKind::UnexpectedEof,
    ] {
        assert!(convert(kind).is_connection_lost(), "{kind:?}");
    }
}

#[test]
fn other_io_errors_stay_io_and_are_not_a_lost_connection() {
    let error = convert(io::ErrorKind::InvalidData);
    assert!(matches!(error, FsError::Io(_)));
    assert!(!error.is_connection_lost());
    assert!(error.source().is_some());
}

#[test]
fn only_io_has_a_source() {
    assert!(FsError::NotFound.source().is_none());
    assert!(FsError::Auth("x".into()).source().is_none());
}

#[test]
fn display_carries_the_detail() {
    assert_eq!(
        FsError::Connection("eof".into()).to_string(),
        "connection lost: eof"
    );
    assert_eq!(
        FsError::Auth("bad key".into()).to_string(),
        "authentication failed: bad key"
    );
    assert_eq!(
        FsError::Tls("expired".into()).to_string(),
        "TLS error: expired"
    );
    assert_eq!(
        FsError::Protocol("550".into()).to_string(),
        "protocol error: 550"
    );
    assert_eq!(FsError::NotFound.to_string(), "no such file or directory");
    assert_eq!(FsError::PermissionDenied.to_string(), "permission denied");
    assert_eq!(FsError::AlreadyExists.to_string(), "already exists");
    assert_eq!(
        FsError::Unsupported.to_string(),
        "not supported by this server"
    );
}

#[test]
fn list_errors_convert() {
    use crate::list::ListError;
    let path = std::path::PathBuf::from("/x");
    assert!(matches!(
        FsError::from(ListError::NotFound(path.clone())),
        FsError::NotFound
    ));
    assert!(matches!(
        FsError::from(ListError::PermissionDenied(path.clone())),
        FsError::PermissionDenied
    ));
    assert!(matches!(
        FsError::from(ListError::NotADirectory(path.clone())),
        FsError::Io(_)
    ));
    let io = ListError::Io(path, io::Error::from(io::ErrorKind::TimedOut));
    assert!(FsError::from(io).is_connection_lost());
}
