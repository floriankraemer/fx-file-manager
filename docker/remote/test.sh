#!/usr/bin/env bash
# Starts SFTP, FTP, WebDAV and S3 servers in Docker, runs the fx-remote contract tests against them, tears everything down.
set -euo pipefail
cd "$(dirname "$0")/../.."

export FX_TEST_DIR
FX_TEST_DIR="$(mktemp -d)"
compose=(docker compose -p fx-remote-test -f docker/remote/compose.yml)
agent_pid=""

cleanup() {
  local status=$?
  [[ "$status" -eq 0 ]] || "${compose[@]}" logs --tail 30 >&2 || true
  "${compose[@]}" --profile tools down --volumes --remove-orphans >/dev/null 2>&1 || true
  [[ -z "$agent_pid" ]] || kill "$agent_pid" 2>/dev/null || true
  rm -rf "$FX_TEST_DIR"
}
trap cleanup EXIT

# Docker accepts connections on a published port before the server behind it listens,
# so readiness is a real answer: the banner of SSH and FTP, a response from the HTTP servers.
wait_until() {
  for _ in $(seq 1 60); do
    "$@" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "not ready: $*" >&2
  return 1
}

greets() {
  ( exec 3<>"/dev/tcp/127.0.0.1/$1" && read -r -t 2 line <&3 && [[ $line == "$2"* ]] ) 2>/dev/null
}

make_keys() {
  mkdir -p "$FX_TEST_DIR/ssh" "$FX_TEST_DIR/ftp"
  ssh-keygen -q -t ed25519 -N "" -f "$FX_TEST_DIR/ssh/id_ed25519"
  eval "$(ssh-agent -s)" >/dev/null
  agent_pid="$SSH_AGENT_PID"
  ssh-add -q "$FX_TEST_DIR/ssh/id_ed25519"
  # A fresh container has a fresh host key; a stale entry would make ssh refuse it.
  ssh-keygen -R "[127.0.0.1]:2222" >/dev/null 2>&1 || true
}

make_certificates() {
  local d="$FX_TEST_DIR/ftp"
  openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj "/CN=fx test CA" \
    -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign" \
    -keyout "$d/ca.key" -out "$d/ca.pem" 2>/dev/null
  openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout "$d/server.key" -out "$d/server.csr" 2>/dev/null
  printf 'subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n' >"$d/ext"
  openssl x509 -req -in "$d/server.csr" -CA "$d/ca.pem" -CAkey "$d/ca.key" -CAcreateserial -days 1 -extfile "$d/ext" -out "$d/server.pem" 2>/dev/null
  cat "$d/server.key" "$d/server.pem" >"$d/pure-ftpd.pem"
  chmod 600 "$d/pure-ftpd.pem"
  openssl x509 -in "$d/ca.pem" -outform DER -out "$d/ca.der"
}

make_keys
make_certificates
"${compose[@]}" up -d sftp ftp webdav s3
wait_until greets 2222 SSH-
wait_until greets 2121 220
wait_until curl -sf -o /dev/null -u fx:fxpass -X PROPFIND http://127.0.0.1:8081/
wait_until curl -sf -o /dev/null http://127.0.0.1:9000/minio/health/live
"${compose[@]}" --profile tools run --rm mc

export FX_TEST_SFTP_HOST=fx@127.0.0.1 FX_TEST_SFTP_PORT=2222 FX_TEST_SFTP_BASE=/config
export FX_TEST_FTP_HOST=127.0.0.1 FX_TEST_FTP_PORT=2121 FX_TEST_FTP_USER=fx FX_TEST_FTP_PASSWORD=fxpass FX_TEST_FTP_CA="$FX_TEST_DIR/ftp/ca.der"
export FX_TEST_WEBDAV_ADDRESS=http://127.0.0.1:8081 FX_TEST_WEBDAV_USER=fx FX_TEST_WEBDAV_PASSWORD=fxpass
export FX_TEST_S3_ENDPOINT=http://127.0.0.1:9000 FX_TEST_S3_BUCKET=fxbucket FX_TEST_S3_KEY=fxkey FX_TEST_S3_SECRET=fxsecret123

# Word splitting is wanted: coverage passes "cargo llvm-cov --no-report".
${FX_TEST_CARGO:-cargo test} -p fx-remote --test contract -- --test-threads=4 "$@"
