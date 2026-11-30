# Archives

fx browses, extracts and creates `.zip`, `.tar`, `.tar.gz` (`.tgz`) and `.tar.zst` (`.tzst`) archives.
The format is chosen by the file name.
Existing archives are never edited.
Encrypted archives are not supported.
7z support is tracked in [issue #80](https://github.com/floriankraemer/fx-file-manager/issues/80).

## Browsing

Opening an archive shows it as a folder, in the same tab or in a new one.
Inside it everything is read-only: rename, delete, new folder, cut, paste, search, properties, "Open with…" and compression are hidden or disabled.
Opening a file inside an archive extracts that file into a private temporary folder and hands the copy to the system.
fx leaves these folders to the temporary file cleanup of the operating system.
Changes made to such a copy do not go back into the archive.
"Open with system handler" on an archive opens it in another program instead of browsing it.

## Extracting

- "Extract here" and "Extract to `name/`" work on archive files in a normal folder.
- Inside an archive they extract the selection next to the archive.
  The background menu extracts the whole archive.
- Copying entries and pasting them into a real folder extracts them, and so does dragging them onto a folder within fx.
  Entries cannot be dragged to other programs.

Extraction runs in the transfer panel and can be cancelled.
It never overwrites: an existing top-level name gets a numbered name instead.
Entries that would land outside the destination, such as `..` or absolute paths, are skipped and reported.
Symbolic links, hard links and special files are skipped and reported.
Setuid, setgid and sticky bits are removed.

## Limits

The `[archive]` limits in [settings](settings.md#archives) protect extraction against archive bombs.
They apply to extraction only.
Listing uses a fixed cap of 1,000,000 entries.
An extraction also keeps 100 MiB free at the destination.
When a limit is exceeded, the extraction stops, names the limit and removes what it created.

The ratio limit compares the whole stream for `.tar.gz` and `.tar.zst`, and each entry for `.zip`.
Highly compressible data in `.tar.gz` or `.tar.zst`, such as large runs of zeros, can legitimately exceed 1000:1.
Raise `max_ratio` to extract such an archive.

## Compressing

Select entries in a normal folder.

- "Compress to `name.zip`" creates a zip file with normal compression right away.
- "Compress…" asks for the name, the format and the level (none, fast, normal or best).
  A plain `.tar` has no level.

An existing file is never replaced.
Symbolic links are stored as links and are not followed.
Special files are skipped and reported.

## Timestamps

Zip listings take the time from the DOS timestamp of each entry.
It carries no time zone, and fx reads it as UTC, so zips written by other tools can show times shifted by the local offset.
