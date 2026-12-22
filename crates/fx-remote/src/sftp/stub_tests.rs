//! Operations against an in-memory stand-in for the remote `sftp-server`.

use super::fs::SftpFs;
use crate::runtime::runtime;
use fx_core::{FileSystem, FsError, RemotePath};
use openssh_sftp_client::{Sftp, SftpOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const INIT: u8 = 1;
const VERSION: u8 = 2;
const OPEN: u8 = 3;
const WRITE: u8 = 6;
const LSTAT: u8 = 7;
const MKDIR: u8 = 14;
const REALPATH: u8 = 16;
const STATUS: u8 = 101;
const HANDLE: u8 = 102;
const NAME: u8 = 104;
const ATTRS: u8 = 105;
const OK: u32 = 0;
const FAILURE: u32 = 4;

fn string(text: &str) -> Vec<u8> {
    let mut out = (text.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(text.as_bytes());
    out
}

fn status(code: u32) -> (u8, Vec<u8>) {
    let mut body = code.to_be_bytes().to_vec();
    body.extend(string(""));
    body.extend(string(""));
    (STATUS, body)
}

/// Every path exists, folders cannot be made and writes fail when `full`.
fn reply(kind: u8, full: bool) -> (u8, Vec<u8>) {
    match kind {
        OPEN => (HANDLE, string("h")),
        WRITE if full => status(FAILURE),
        MKDIR => status(FAILURE),
        LSTAT => (ATTRS, 0u32.to_be_bytes().to_vec()),
        REALPATH => {
            let mut body = 1u32.to_be_bytes().to_vec();
            body.extend(string("/home"));
            body.extend(string("/home"));
            body.extend(0u32.to_be_bytes());
            (NAME, body)
        }
        _ => status(OK),
    }
}

async fn serve(mut stream: DuplexStream, full: bool) -> io::Result<()> {
    loop {
        let len = stream.read_u32().await? as usize;
        let mut packet = vec![0; len];
        stream.read_exact(&mut packet).await?;
        let (kind, body) = match packet[0] {
            INIT => (VERSION, 3u32.to_be_bytes().to_vec()),
            other => {
                let (kind, rest) = reply(other, full);
                (kind, [&packet[1..5], &rest].concat())
            }
        };
        stream.write_u32(body.len() as u32 + 1).await?;
        stream.write_u8(kind).await?;
        stream.write_all(&body).await?;
    }
}

fn connected(full: bool) -> SftpFs {
    let (client, server) = tokio::io::duplex(64 * 1024);
    runtime().handle().spawn(serve(server, full));
    let (read, write) = tokio::io::split(client);
    let sftp = runtime()
        .block_on(Sftp::new(write, read, SftpOptions::new()))
        .expect("the stand-in speaks SFTP");
    SftpFs::new(runtime(), sftp, PathBuf::from("/home"))
}

fn path(text: &str) -> RemotePath {
    RemotePath::new(text).unwrap()
}

#[test]
fn a_failed_mkdir_of_a_taken_name_says_it_exists() {
    let fs = connected(false);
    assert!(matches!(
        fs.mkdir(&path("/taken")),
        Err(FsError::AlreadyExists)
    ));
}

#[test]
fn rename_refuses_a_taken_target() {
    let fs = connected(false);
    assert!(matches!(
        fs.rename(&path("/a"), &path("/b")),
        Err(FsError::AlreadyExists)
    ));
}

#[test]
fn permissions_and_keep_alive_reach_the_server() {
    let fs = connected(false);
    fs.set_permissions(&path("~/f"), 0o100_644).unwrap();
    fs.keep_alive().unwrap();
}

#[test]
fn a_flushed_upload_commits() {
    let fs = connected(false);
    let mut writer = fs.create_new(&path("/new"), None).unwrap();
    writer.write_all(b"data").unwrap();
    writer.flush().unwrap();
    writer.commit().unwrap();
}

#[test]
fn a_refused_write_is_reported_by_flush() {
    let fs = connected(true);
    let mut writer = fs.create_new(&path("/new"), None).unwrap();
    let written = writer.write_all(b"data").and_then(|()| writer.flush());
    assert!(written.is_err());
}
