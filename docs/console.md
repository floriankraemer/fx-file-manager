# Console app

The `fx` binary lists, walks, copies and moves from the command line.

```
fx [PATH]  [--names] [--no-sort] [--backend native|std] [--storage ssd|hdd|network|removable] [--quiet]
fx walk [PATH] [--print] [--backend native|std] [--storage ssd|hdd|network|removable] [--quiet]
fx find PATH PATTERN [--engine auto|ID] [--relative] [--case-sensitive] [--backend native|std] [--storage ssd|hdd|network|removable] [--quiet]
fx engines [PATH]
fx cp SRC... DEST [--conflict POLICY] [--storage KIND] [--workers N] [--method METHOD] [--schedule SCHEDULE] [--quiet]
fx mv SRC... DEST [same options as cp]
```

## Saved servers

`fx` and `fx walk` accept a location URL of a saved server, such as `fx walk sftp://prod-api/srv --print`.
The scheme (`sftp`, `ftp`, `webdav`, `s3`, `gdrive`) must match the kind of the server, and the host part is the server id from `servers.toml` in the config directory, next to `settings.toml`.
The command reads the profile there and the secrets from the OS keychain, connects, and lists through the same file system layer as the app.
A remote walk is sequential, does not follow symlinks and prints full URLs with `--print`.
Folders below the start that cannot be read are reported on stderr as `unreadable: URL: ERROR`; an unreadable start folder fails the command.
`--backend` and `--storage` only affect local paths.

An unknown server id, a scheme that does not match the server, missing secrets and a build without the provider's cargo feature each end with a message that names the cause.
`fx find`, `fx cp` and `fx mv` refuse server locations.
Local paths take the same code path as before.

## Find

`fx find PATH PATTERN` prints the paths below `PATH` whose name matches `PATTERN`, unordered, as the walk produces them.
Plain text is a substring, matched case-insensitively (ASCII letters only) unless `--case-sensitive` is given.
A pattern with `*` or `?` is a wildcard match on the name, or on the path relative to `PATH` with `--relative`; the same case rule applies.
Folders that cannot be read are reported on stderr as `unreadable: PATH: ERROR` and the walk goes on.
`--engine` picks the search engine: `auto` (the default) uses a fresh index that covers `PATH` and walks otherwise, `walk` always walks, and an engine id from `fx engines` uses that engine.
An engine that is unknown, unavailable or does not cover `PATH` is replaced by the walk, and the summary line says so.
`--backend` and `--storage` only apply to the walk.
The summary line reports matches, folders scanned (or index records examined), the number of unreadable folders, the time to the first result, the total time, the environment and the engine used, with the age of its index when it has one.
`--quiet` skips the match output and the unreadable-folder lines, which is what the benchmarks use.

## Engines

`fx engines [PATH]` lists every search engine compiled into this build, whether it is a live walk or an index, whether it can search `PATH` (the current folder by default) and how old its index is.

```
ENGINE           KIND   STATE
plocate          index  ready, updated 3 hours ago
walk             live   ready
```

The states are `ready`, `does not index this folder` and `unavailable: REASON`.
See [Search engines](search-engines.md).

## Copy and move

`fx cp` follows `cp -a`: with an existing folder as `DEST` every source is copied into it, and with a single source and a new `DEST` the copy gets that name.
`fx mv` renames on the same volume and otherwise copies, flushes and then deletes each source that was copied completely.
See [Copy engine](copy-engine.md) for how the plan is chosen.

- `--conflict skip|overwrite|keep-both|overwrite-if-newer|skip-identical` (default `skip`): what to do with existing entries.
  Folders always merge.
  `skip-identical` resumes an interrupted copy.
- `--storage`, `--workers`, `--method`, `--schedule`: override the plan, for benchmarks.
  `--method` forces a single data method with no fallback (`ficlone`, `copy-file-range`, `sendfile`, `clonefileat`, `copyfile2`, `duplicate-extents`, `read-write`).
  `--schedule` is `streaming`, `two-phase` (disk order by extent) or `two-phase-inode`.
- `--quiet` hides the progress line on stderr.

The summary line reports files, bytes, clones, skips, the time and the plan used.
The exit code is non-zero if any item failed.
