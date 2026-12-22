---
name: gortex-src-servers-10-dirs
description: "Work in the src/servers +10 dirs area — 387 symbols across 27 files (78% cohesion)"
---

# src/servers +10 dirs

387 symbols | 27 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/explorer/connect.rs`
- `crates/fx-app/src/explorer/server_actions.rs`
- `crates/fx-app/src/explorer/servers.rs`
- `crates/fx-app/src/servers/banner.rs`
- `crates/fx-app/src/servers/banner_tests.rs`
- `crates/fx-app/src/servers/book.rs`
- `crates/fx-app/src/servers/book_tests.rs`
- `crates/fx-app/src/servers/connection.rs`
- `crates/fx-app/src/servers/connection_tests.rs`
- `crates/fx-app/src/servers/entries.rs`
- `crates/fx-app/src/servers/fixtures.rs`
- `crates/fx-app/src/servers/path_bar.rs`
- `crates/fx-app/src/servers/signin.rs`
- `crates/fx-app/src/servers/suggest.rs`
- `crates/fx-app/src/servers/suggest_tests.rs`
- `crates/fx-app/src/servers/views_tests.rs`
- `crates/fx-core/src/fs/mod.rs`
- `crates/fx-core/src/location.rs`
- `crates/fx-core/src/location/tests.rs`
- `crates/fx-core/src/portable/fs.rs`
- `crates/fx-core/src/portable/mod.rs`
- `crates/fx-gui/src/views/connect/home.rs`
- `crates/fx-gui/src/views/servers_list.rs`
- `crates/fx-remote/src/profile.rs`
- `crates/fx-remote/src/provider.rs`
- `crates/fx-remote/tests/contract.rs`
- `crates/fx-remote/tests/http_stubs/webdav.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/explorer/connect.rs` | id, id, remove_saved_server, forget_recent_server, id, ... |
| `crates/fx-app/src/explorer/server_actions.rs` | id, close_server_tabs, id, remove_server_entry |
| `crates/fx-app/src/explorer/servers.rs` | folder, remove_server, detach_server, name, server, ... |
| `crates/fx-app/src/servers/banner.rs` | listing_age, input, input, reason, state, ... |
| `crates/fx-app/src/servers/banner_tests.rs` | no_banner_while_live_or_connecting, secs, a_disconnected_banner_has_no_reason, the_status_shows_the_identity_only_while_live, a_lost_connection_banner_explains_and_carries_diagnostics, ... |
| `crates/fx-app/src/servers/book.rs` | remember, server, forget_recent, ServerBook, move_server, ... |
| `crates/fx-app/src/servers/book_tests.rs` | servers_move_to_a_new_position_and_bad_moves_change_nothing, ids, remembering_the_same_folder_again_only_stamps_the_time, text, forgetting_a_recent_says_whether_it_existed, ... |
| `crates/fx-app/src/servers/connection.rs` | server, renew, entries, Live, poll, ... |
| `crates/fx-app/src/servers/connection_tests.rs` | id, dialer, poll_until_changed, a_forgotten_server_never_gets_an_old_attempt_back, only_the_current_connection_can_be_marked_lost, ... |
| `crates/fx-app/src/servers/entries.rs` | server_entries, profile, drive_roots, from, entry, ... |
| `crates/fx-app/src/servers/fixtures.rs` | list_error, dial, slow, remote_at, keep_alive, ... |
| `crates/fx-app/src/servers/path_bar.rs` | remote_breadcrumbs, location |
| `crates/fx-app/src/servers/signin.rs` | profile, client_secret, profile, entered_secret, start, ... |
| `crates/fx-app/src/servers/suggest.rs` | query, NetworkShare, matches, ssh_hosts, typed_rows, ... |
| `crates/fx-app/src/servers/suggest_tests.rs` | a_query_filters_case_insensitively_by_name_or_id, names, a_pasted_url_comes_first_as_a_url_row, sample_book, kinds, ... |
| `crates/fx-app/src/servers/views_tests.rs` | state_of, entries_list_saved_servers_then_connected_session_servers, liveness_follows_the_connection_state, breadcrumbs_list_each_folder_outermost_first_and_none_at_the_root, live, ... |
| `crates/fx-core/src/fs/mod.rs` | open_read, path, FileSystem, path, range, ... |
| `crates/fx-core/src/location.rs` | as_str, 0, S, serializer, deserialize, ... |
| `crates/fx-core/src/location/tests.rs` | server_id_accepts_url_safe_characters_only |
| `crates/fx-core/src/portable/fs.rs` | device, new |
| `crates/fx-core/src/portable/mod.rs` | open, device_url_parses_back_to_a_portable_location, a_device_root_is_a_portable_location_below_its_server, device_id, open_device, ... |
| `crates/fx-gui/src/views/connect/home.rs` | kind, forget_recent, group_heading, row_title, row, ... |
| `crates/fx-gui/src/views/servers_list.rs` | profile, id |
| `crates/fx-remote/src/profile.rs` | id, kind, starting_folder, ServerProfile, icon, ... |
| `crates/fx-remote/src/provider.rs` | connect, secrets, profile_start, profile, secrets, ... |
| `crates/fx-remote/tests/contract.rs` | profile, config, base |
| `crates/fx-remote/tests/http_stubs/webdav.rs` | connect_to, stub |

## Connected Communities

- **src/explorer +30 dirs** (31 cross-edges)
- **src/s3 +15 dirs** (12 cross-edges)
- **src/explorer +3 dirs · new** (9 cross-edges)
- **src/properties +13 dirs** (6 cross-edges)
- **src/devices +10 dirs** (5 cross-edges)
- **src/sftp +17 dirs** (5 cross-edges)
- **src/servers +2 dirs · ServerConfig** (5 cross-edges)
- **src/explorer +10 dirs** (4 cross-edges)
- **src/servers +2 dirs · ProviderKind** (3 cross-edges)
- **src/explorer +4 dirs** (2 cross-edges)
- **fx-cli/src +3 dirs** (2 cross-edges)
- **fx-app/src +6 dirs · find** (2 cross-edges)
- **src/servers +1 dirs · path** (2 cross-edges)
- **fx-app/src · load_remote_tab** (2 cross-edges)
- **src/explorer +13 dirs** (1 cross-edges)
- **src/views +4 dirs · new** (1 cross-edges)
- **fx-app/src +5 dirs** (1 cross-edges)
- **meta/windows +7 dirs** (1 cross-edges)
- **src/servers · DraftError** (1 cross-edges)
- **src/meta +2 dirs · bytes** (1 cross-edges)
- **fx-remote/src · block_on** (1 cross-edges)
- **fx-app/src +6 dirs · then** (1 cross-edges)
- **fx-remote/src +1 dirs** (1 cross-edges)
- **src/sys +16 dirs** (1 cross-edges)
- **src/bulk_rename +7 dirs** (1 cross-edges)
- **fx-app/src · notify** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-83")
explore(operation:"context", task:"understand src/servers +10 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
