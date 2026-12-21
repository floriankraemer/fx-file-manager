---
name: gortex-src-sftp-17-dirs
description: "Work in the src/sftp +17 dirs area — 177 symbols across 31 files (55% cohesion)"
---

# src/sftp +17 dirs

177 symbols | 31 files | 55% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/servers/fixtures.rs`
- `crates/fx-app/src/servers/ssh_config.rs`
- `crates/fx-cli/src/remote.rs`
- `crates/fx-core/src/archive/create_walk.rs`
- `crates/fx-core/src/archive/index.rs`
- `crates/fx-core/src/copy/remote/endpoint.rs`
- `crates/fx-core/src/copy/remote/place.rs`
- `crates/fx-core/src/fs/error.rs`
- `crates/fx-core/src/fs/error/tests.rs`
- `crates/fx-core/src/meta/change.rs`
- `crates/fx-core/src/portable/com.rs`
- `crates/fx-core/src/portable/mod.rs`
- `crates/fx-core/src/sys/unix_copy/linux_tests.rs`
- `crates/fx-gui/src/app.rs`
- `crates/fx-gui/src/views/tab_drag.rs`
- `crates/fx-remote/src/ftp/error.rs`
- `crates/fx-remote/src/gdrive/auth.rs`
- `crates/fx-remote/src/gdrive/errors.rs`
- `crates/fx-remote/src/s3/connect.rs`
- `crates/fx-remote/src/s3/copy.rs`
- `crates/fx-remote/src/s3/errors.rs`
- `crates/fx-remote/src/s3/keys.rs`
- `crates/fx-remote/src/secrets.rs`
- `crates/fx-remote/src/sftp/connect.rs`
- `crates/fx-remote/src/sftp/error.rs`
- `crates/fx-remote/src/sftp/ops.rs`
- `crates/fx-remote/src/sftp/process.rs`
- `crates/fx-remote/src/sftp/read.rs`
- `crates/fx-remote/src/test_support.rs`
- `crates/fx-remote/src/webdav/http.rs`
- `crates/fx-remote/tests/http_stubs/webdav.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/servers/fixtures.rs` | clone_error, error |
| `crates/fx-app/src/servers/ssh_config.rs` | line, host_names |
| `crates/fx-cli/src/remote.rs` | connect_error, connect_errors_name_the_server_and_a_missing_feature, e, location |
| `crates/fx-core/src/archive/create_walk.rs` | exclude, path, excluded |
| `crates/fx-core/src/archive/index.rs` | path, contains |
| `crates/fx-core/src/copy/remote/endpoint.rs` | io_error, e |
| `crates/fx-core/src/copy/remote/place.rs` | job, place_file |
| `crates/fx-core/src/fs/error.rs` | Connection, AlreadyExists, Protocol, NotFound, 0, ... |
| `crates/fx-core/src/fs/error/tests.rs` | dropped_connection_kinds_mean_connection_lost, convert, other_io_errors_stay_io_and_are_not_a_lost_connection, kind |
| `crates/fx-core/src/meta/change.rs` | anything_else_is_not_octal, text, parse_octal, octal_text_of_three_or_four_digits_is_read |
| `crates/fx-core/src/portable/com.rs` | error, shell_error |
| `crates/fx-core/src/portable/mod.rs` | error_of_hresult, denied_exists_and_unknown_hresults_map_to_their_errors, code, message |
| `crates/fx-core/src/sys/unix_copy/linux_tests.rs` | preallocation_reports_its_errors_and_reserves_the_size |
| `crates/fx-gui/src/app.rs` | ctx, forget_emptied_windows |
| `crates/fx-gui/src/views/tab_drag.rs` | others, pointer, source, locate |
| `crates/fx-remote/src/ftp/error.rs` | from_file_unavailable, labels, from_reply, code_550_is_decided_by_its_text, error, ... |
| `crates/fx-remote/src/gdrive/auth.rs` | e, response, token_error, rejected_by_google |
| `crates/fx-remote/src/gdrive/errors.rs` | tls_text_is_recognised, looks_like_tls, fs_to_io, e, io_conversion_keeps_lost_connections_recognisable, ... |
| `crates/fx-remote/src/s3/connect.rs` | config, preset, bucket_of, bucket, url_style |
| `crates/fx-remote/src/s3/copy.rs` | removal_failed, error |
| `crates/fx-remote/src/s3/errors.rs` | err, from_status_only, is_builder, from_transport, classify_transport, ... |
| `crates/fx-remote/src/s3/keys.rs` | keys_that_cannot_be_shown_as_a_name_are_refused, name, child_name, check_name, dir, ... |
| `crates/fx-remote/src/secrets.rs` | debug_output_lists_names_and_never_values |
| `crates/fx-remote/src/sftp/connect.rs` | explain_failure, error, stderr |
| `crates/fx-remote/src/sftp/error.rs` | a_changed_host_key_is_an_auth_error_with_the_remedy, anything_else_is_a_connection_failure, is_generic_failure, refused_credentials_keep_the_server_text, error, ... |
| `crates/fx-remote/src/sftp/ops.rs` | path, sftp, from, refine_taken, sftp, ... |
| `crates/fx-remote/src/sftp/process.rs` | drain_stderr, stderr |
| `crates/fx-remote/src/sftp/read.rs` | into_io, error |
| `crates/fx-remote/src/test_support.rs` | label, error |
| `crates/fx-remote/src/webdav/http.rs` | status, location, error, error, tls_trouble_is_recognised_in_error_text, ... |
| `crates/fx-remote/tests/http_stubs/webdav.rs` | an_unreachable_server_is_a_lost_connection |

## Connected Communities

- **src/properties +13 dirs** (4 cross-edges)
- **src/explorer +3 dirs · new** (3 cross-edges)
- **fx-core · Endpoint** (3 cross-edges)
- **src/s3 +15 dirs** (3 cross-edges)
- **src/explorer +30 dirs** (2 cross-edges)
- **copy/pipeline +36 dirs** (1 cross-edges)
- **src/bulk_rename +7 dirs** (1 cross-edges)
- **src/views +4 dirs · new** (1 cross-edges)
- **src/explorer +5 dirs** (1 cross-edges)
- **src/servers +10 dirs** (1 cross-edges)
- **fx-gui/src · dispatch** (1 cross-edges)
- **src/gdrive +1 dirs** (1 cross-edges)
- **src/views +10 dirs** (1 cross-edges)
- **src/servers +3 dirs · S3Preset** (1 cross-edges)
- **tests/http_stubs · start · s3** (1 cross-edges)
- **src/meta +2 dirs · bytes** (1 cross-edges)
- **fx-cli/src +3 dirs** (1 cross-edges)
- **meta/windows +7 dirs** (1 cross-edges)
- **src/explorer +13 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-169")
explore(operation:"context", task:"understand src/sftp +17 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
