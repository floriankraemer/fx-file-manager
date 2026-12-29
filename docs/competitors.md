# Competitor comparison

How fx compares with three other modern file managers.
The competitor data comes from the vendors' own websites, read on 2026-12-08.
It is marketing text, not tested behavior, and vendors change prices and features often.
Check the linked pages before you rely on a row.
fx data comes from this documentation, see [Features](features.md).

## Summary

| | fx | [File Pilot](https://filepilot.tech/) | [Max Commander](https://sterling.ltd/products/max-commander) | [Arbora](https://arborafm.dev/features) |
| --- | --- | --- | --- | --- |
| Platforms | Linux, Windows ([macOS not supported](macos.md)) | Windows (others planned) | Windows | macOS, Windows, Linux |
| Source | Open source, GPL-3.0-only | Closed (source sale planned, not open source) | Closed | Closed |
| Model | Free | Free beta, paid v1 license | Free edition plus paid Pro | Free Community edition plus paid Pro |
| Paid price | none | Not found on the fetched page | €15 Founder offer (100 licenses), then €25 | Personal $29 beta / $49 regular, Commercial $99 beta / $149 regular |
| Payment type | none | One-time, one year of updates (Pro: all updates) | One-time, lifetime updates; optional update subscription mentioned | One-time, lifetime updates, 30-day money back |
| Trial | not needed | Free beta | Free edition | Free edition, 14-day Pro trial |
| Account needed | no | not stated | no | no |

## Pricing

- **fx** is free software under GPL-3.0-only.
  Every feature is available to everyone.
- **File Pilot** is free during its public beta (v0.8.5).
  A v1 license is a one-time purchase with four tiers: Essential, Team, Pro and Team Pro.
  Essential and Team include one year of updates.
  Pro and Team Pro include all future updates, early builds and priority support.
  Early buyers get 20% off.
  The fetched pricing page showed no amounts.
- **Max Commander** has a free edition without registration.
  Pro costs €15 as a Founder offer (limited to 100 licenses) and €25 afterwards.
  The page does not say whether the update subscription it mentions has a price.
- **Arbora** has a free Community edition, limited to one remote connection at a time.
  Pro Personal and Pro Commercial are one-time purchases with an offline license key.

## Feature comparison

Legend: **Free** is available without paying. **Paid** needs a paid license. "–" means the vendor does not list the feature.
For File Pilot the beta is free and the pages do not split features by tier, so each listed feature is shown as Free (beta).
For Max Commander, features the pages do not label Pro are shown as Free, but the page never says so explicitly.

| Feature | fx | File Pilot | Max Commander | Arbora |
| --- | --- | --- | --- | --- |
| Tabs | Free | Free (beta) | – | Free |
| Tab groups | Free | – | – | – |
| Dual panes | – | Free (beta, any panel layout) | Free | Free |
| Command palette | Free | Free (beta) | Free | Free |
| Customizable shortcuts | Free | Free (beta) | Free | Free |
| Themes | Free, 27 built in | Free (beta) | – | Free, 12 palettes |
| Layouts / workspaces | – | Free (beta, saved layouts) | Paid (profiles and workspaces) | Paid (project workspaces) |
| Recursive name search | Free, no index | Free (beta) | – | Free (filename and ripgrep text search) |
| Text-in-file search | – | – | – | Free |
| Batch rename | Free (rules, EXIF and ID3 tokens, preview, rollback) | Free (beta) | Free | Free (live diffs) |
| Undo / redo | Free (rename, move, trash, copy, servers) | – | – | Free (session undo) |
| Preview pane | Free (text, images) | Free (beta, inspector) | Free (images, video, Markdown, code) | Free (code, Office, PDF, media) |
| Image thumbnails | Free | – | – | – |
| Archives as folders | Free (zip, tar, tar.gz, tar.zst) | – | Free | Free (ZIP, TAR, 7z) |
| Create archives | Free | – | – | – |
| SFTP / SSH | Free | – | Free | Paid (one shared connection in Free) |
| FTP / FTPS | Free | – | Free | Paid (one shared connection in Free) |
| WebDAV | Free | – | – | Paid (one shared connection in Free) |
| Amazon S3 | Free | – | – | Paid (one shared connection in Free) |
| Google Drive | Free | – | – | Paid (one shared connection in Free) |
| Server-to-server copy | Free | – | – | Paid |
| Copy engine tuned per storage type | Free | – | – | – |
| Pause / cancel transfers | Free | – | – | Free (transfer queue) |
| Device list, eject, capacity | Free | – | – | – |
| Cloud sync file state | Free (Windows) | – | Free | – |
| Integrated terminal | – | – | – | Free |
| Git status in list | – | – | Free (status); Paid (history, diffs) | – |
| Duplicate finder | – | – | Paid | Paid |
| Disk space analyzer | – | – | Paid | – |
| Folder compare / sync | – | – | – | Paid |
| Tags / labels | – | – | Paid | – |
| Plugins | – | – | Free | – |
| Music / media player | – | – | Free | – |
| LAN share server | – | – | Free | – |
| Console app | Free (`fx`) | – | – | – |
| Languages | 6 | not stated | not stated | not stated |

## Reading the table

- fx is the only one of the four that is open source and free in full.
- fx is also the only one that lists tab groups, media thumbnails, device ejection, a console app and archive creation.
- The gaps in fx are dual panes, an integrated terminal, content search, Git integration, a duplicate finder, a disk space analyzer, folder sync and plugins.
- Arbora puts multi-server remote access behind its paid tier.
  fx and Max Commander include remote protocols in the free edition, with different protocol lists.
- File Pilot is the closest in spirit on speed, but is Windows only.

## Sources

- https://filepilot.tech/ and https://filepilot.tech/pricing
- https://sterling.ltd/products/max-commander and https://sterling.ltd/pricing
- https://arborafm.dev/features and https://arborafm.dev/license
