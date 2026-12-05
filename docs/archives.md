# Archives

fx browses, extracts and creates `.zip`, `.tar`, `.tar.gz` (`.tgz`) and `.tar.zst` (`.tzst`) archives.
The format is chosen by the file name.
Existing archives are never edited.
Encrypted archives are not supported.
7z support is tracked in [issue #80](https://github.com/floriankraemer/fx-file-manager/issues/80).

## Browsing

![A zip archive opened as a folder in its own tab](images/features/archive-browse.png)

Opening an archive shows it as a folder, in the same tab or in a new one.
Inside it everything is read-only: rename, delete, new folder, cut, paste, search, properties, "Open with…" and compression are hidden or disabled.
Opening a file inside an archive extracts that file into a private temporary folder and hands the copy to the system.
The copy is read-only, because changes to it would not go back into the archive.
At startup fx removes its own such folders that are more than a day old.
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
So are names longer than 4096 bytes.
Extracting a selection ignores unsafe names elsewhere in the archive.
Symbolic links, hard links and special files are skipped and reported.
Setuid, setgid, sticky and the group and other write bits are removed.
The download mark of the archive (`Zone.Identifier` on Windows, `com.apple.quarantine` on macOS) is copied to every extracted file.

## Limits

The `[archive]` limits in [settings](settings.md#archives) protect against archive bombs.
`max_entries` applies to browsing and extraction, and folders implied by file names count too.
Browsing a `.tar.gz` or `.tar.zst` also stops at `max_total_gib` and `max_ratio`.
An extraction also keeps 100 MiB free at the destination.
When a limit is exceeded, the extraction stops, names the limit and removes what it created.

The ratio limit compares the whole archive for the tar formats, sparse files included, and each entry for `.zip`.
It is enforced only once the output passes 1 GiB, because files full of zeros legitimately exceed 1000:1.
Raise `max_ratio` to extract a larger archive of that kind.
Tar headers, such as long names, may take at most about 1 MiB per entry.

## Compressing

Select entries in a normal folder.

- "Compress to `name.zip`" creates a zip file with normal compression right away.
- "Compress…" asks for the name, the format and the level (none, fast, normal or best).
  A plain `.tar` has no level.

An existing file is never replaced.
Symbolic links are stored as links and are not followed.
Special files are skipped and reported.
On Linux and macOS, names containing a backslash are reported and left out, because they would not extract under the same name.

## Timestamps

Zip listings take the time from the DOS timestamp of each entry.
It carries no time zone, and fx reads it as UTC, so zips written by other tools can show times shifted by the local offset.
