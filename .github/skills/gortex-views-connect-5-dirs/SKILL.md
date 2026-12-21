---
name: gortex-views-connect-5-dirs
description: "Work in the views/connect +5 dirs area — 149 symbols across 10 files (75% cohesion)"
---

# views/connect +5 dirs

149 symbols | 10 files | 75% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-app/src/bulk_rename/rule.rs`
- `crates/fx-app/src/explorer/connect.rs`
- `crates/fx-gui/src/views/bulk_rename/footer.rs`
- `crates/fx-gui/src/views/bulk_rename/mod.rs`
- `crates/fx-gui/src/views/connect/form.rs`
- `crates/fx-gui/src/views/connect/home.rs`
- `crates/fx-gui/src/views/connect/mod.rs`
- `crates/fx-gui/src/views/connect/widgets.rs`
- `crates/fx-gui/src/views/servers_list.rs`
- `crates/fx-remote/src/ftp/read.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-app/src/bulk_rename/rule.rs` | Step, enabled, rule |
| `crates/fx-app/src/explorer/connect.rs` | move_server, cancel_drive_sign_in, to, save_draft, from, ... |
| `crates/fx-gui/src/views/bulk_rename/footer.rs` | label, primary_and_cancel, ui, ready |
| `crates/fx-gui/src/views/bulk_rename/mod.rs` | explorer, finish, state, state, ctx, ... |
| `crates/fx-gui/src/views/connect/form.rs` | apply, explorer, form, show, start_test, ... |
| `crates/fx-gui/src/views/connect/home.rs` | new |
| `crates/fx-gui/src/views/connect/mod.rs` | edit, show, state, State, explorer, ... |
| `crates/fx-gui/src/views/connect/widgets.rs` | open, section, add, label, title, ... |
| `crates/fx-gui/src/views/servers_list.rs` | ui, rect, step, state, explorer, ... |
| `crates/fx-remote/src/ftp/read.rs` | drop |

## Connected Communities

- **views/connect +2 dirs** (5 cross-edges)
- **src/views +10 dirs** (5 cross-edges)
- **src/explorer +10 dirs** (4 cross-edges)
- **src/bulk_rename +2 dirs · Status** (3 cross-edges)
- **views/connect · notice** (2 cross-edges)
- **src/s3 +15 dirs** (2 cross-edges)
- **src/servers +10 dirs** (2 cross-edges)
- **src/explorer +13 dirs** (2 cross-edges)
- **views/connect · text_row** (2 cross-edges)
- **src/explorer +3 dirs · new** (2 cross-edges)
- **views/properties +1 dirs** (1 cross-edges)
- **src/views · width** (1 cross-edges)
- **src/views +4 dirs · new** (1 cross-edges)
- **views/properties +4 dirs** (1 cross-edges)
- **src/servers +2 dirs · ServerConfig** (1 cross-edges)
- **fx-app/src · take_drive_sign_in** (1 cross-edges)
- **src/views · hovered** (1 cross-edges)
- **fx-app/src +5 dirs** (1 cross-edges)
- **src/explorer +1 dirs · paint_cells** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-284")
explore(operation:"context", task:"understand views/connect +5 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
