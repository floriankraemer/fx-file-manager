# Search engines

Recursive search runs through one interface, `SearchEngine`, in the `fx-search` crate.
The live walk is one engine.
The others ask an index that is already on the machine: Everything and Windows Search on Windows, Spotlight on macOS, plocate on Linux.
There is no index of our own.

## How an engine is chosen

`EngineRegistry::pick` runs on the search worker, because asking an engine may do I/O.
It reads the `search.*` settings, see [Settings](settings.md#search):

- `use_indexes = false` always picks the walk and contacts no other program.
- `engine = "auto"` takes the first index engine that is ready for the folder and not older than `max_index_age`.
  An index of unknown age counts as fresh.
  When none qualifies, the walk answers.
- `engine = "<id>"` takes that engine.
  If it is unknown, does not index the folder or is unavailable, the walk answers and the result carries a `FallbackReason`.
  The status bar shows it, the console prints it.

The walk is always last in the registry and always ready, so a search never fails because an index is missing.

## What the user sees

- The status bar names the engine and, for an index, how old it is: "1,204 matches · Everything, updated 2 minutes ago".
- A fallback is spelled out: "Everything is not available (not running), searched live".
- Index hits whose file no longer exists are dropped, and the status bar says how many.
- "Search live instead" on index results runs the same query on the walk once, without changing the settings.
- The Search page of the settings dialog has the master switch, the engine list with what the last probe found for the current folder, and the maximum index age.
- `fx find --engine ID` and `fx engines` do the same from the console, see [Console app](console.md#engines).

## The contract

Every engine keeps these rules, and `crates/fx-search/tests/contract.rs` checks them against a naive `std::fs` walk:

1. Hits lie below the search root and are never the root itself.
2. Every hit passes `SearchQuery::matches`: the same substring or glob rules, the same case rule, the same name or relative-path scope as the walk.
   An index may pre-filter, but the final decision is made by `HitFilter`.
3. Index hits are verified on disk.
   A hit that no longer exists is counted in `SearchOutcome::dropped_stale` and never delivered.
4. Hidden entries follow the same rule as the walk; the app also filters them before delivery.
5. `SearchProgress::cancel` stops the engine within 20 ms; `sink` is not called after `search` returns.
6. `availability` is cheap and never walks the tree.
7. `search` may call the sink from any thread, and delivers hits in batches.

The app enforces the result cap, so an engine only has to honor `limit` as an upper bound.
Engines that are not the walk may report fewer hits than the oracle when their index lags; the contract tests for those are `#[ignore]`d and run by hand on a machine that has the index.

## Engines

| Id | OS | How it answers | Index age |
|----|----|----------------|-----------|
| `walk` | all | the parallel directory walk of `fx-core` | none, live |
| `plocate` | Linux | runs `plocate` against the system database | modification time of the database |
| `spotlight` | macOS | runs `mdfind -onlyin ROOT` | none, the index follows the disk within seconds |
| `everything` | Windows | the Everything IPC window, wire format spoken directly | none, the index follows the disk |
| `windows_search` | Windows | SQL over the `SystemIndex` catalog; the crawl scope manager says whether the root is indexed | none |

Engines that are not compiled for the OS do not appear in the settings or in `fx engines`.

## Adding an engine

1. Add a module in `crates/fx-search/src/engines/` and implement `SearchEngine`.
   Give it a stable `id` (it is stored in `settings.toml`) and a `name_key` such as `search.engine.myengine`.
2. Return it from `platform_engines` in `engines/mod.rs` for the OS it belongs to, best engine first.
3. Route every candidate path through `HitFilter`, so the contract holds without extra code.
4. Add the display name to `[search.engine]` in all six catalogs under `crates/fx-app/locales`.
5. Add the engine to the contract suite.
   Use the `testing` feature's fake engine to test registry and app behavior without the real index.
6. Add the id to the list in [Settings](settings.md#search) and the table above.
