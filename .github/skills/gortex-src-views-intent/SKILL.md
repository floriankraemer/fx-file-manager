---
name: gortex-src-views-intent
description: "Work in the src/views · Intent area — 147 symbols across 9 files (74% cohesion)"
---

# src/views · Intent

147 symbols | 9 files | 74% cohesion

## When to Use

Use this skill when working on files in:
- `crates/fx-gui/src/views/menu.rs`
- `crates/fx-gui/src/views/tabs/chip.rs`
- `crates/fx-gui/src/views/tabs/intent.rs`
- `crates/fx-gui/src/views/tabs/layout.rs`
- `crates/fx-gui/src/views/tabs/list.rs`
- `crates/fx-gui/src/views/tabs/overflow.rs`
- `crates/fx-gui/src/views/tabs/strip.rs`
- `crates/fx-gui/src/views/tabs/tab.rs`
- `crates/fx-gui/src/views/tabs/tab_menu.rs`

## Key Files

| File | Symbols |
|------|---------|
| `crates/fx-gui/src/views/menu.rs` | submenu, dot_item, ui, ui, shortcut, ... |
| `crates/fx-gui/src/views/tabs/chip.rs` | display_name, ui, group, width, name |
| `crates/fx-gui/src/views/tabs/intent.rs` | NewGroup, 0, 0, 0, Close, ... |
| `crates/fx-gui/src/views/tabs/layout.rs` | explorer, Item, Tab, items, 0, ... |
| `crates/fx-gui/src/views/tabs/list.rs` | rect, index, group, intents, explorer, ... |
| `crates/fx-gui/src/views/tabs/overflow.rs` | row, right, button_rect |
| `crates/fx-gui/src/views/tabs/strip.rs` | rect, tab_color, intents, row, intents, ... |
| `crates/fx-gui/src/views/tabs/tab.rs` | title, dot, selected, Look, full_path |
| `crates/fx-gui/src/views/tabs/tab_menu.rs` | tab, move_to_group, ui, intents, show, ... |

## Connected Communities

- **src/explorer +13 dirs** (20 cross-edges)
- **src/explorer +4 dirs** (13 cross-edges)
- **src/explorer +30 dirs** (5 cross-edges)
- **src/explorer +10 dirs** (4 cross-edges)
- **src/servers +5 dirs** (4 cross-edges)
- **src/views · arrows** (3 cross-edges)
- **fx-app/src +6 dirs · find** (3 cross-edges)
- **views/tabs +1 dirs** (3 cross-edges)
- **src/views +4 dirs · Action** (2 cross-edges)
- **src/devices +10 dirs** (2 cross-edges)
- **src/views +10 dirs** (2 cross-edges)
- **src/views · harness** (1 cross-edges)
- **fx-app/src +6 dirs · then** (1 cross-edges)
- **src/views · gap** (1 cross-edges)
- **src/views · scroll_area** (1 cross-edges)
- **src/properties +6 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-350")
explore(operation:"context", task:"understand src/views · Intent", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
