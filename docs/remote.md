# Remote servers

fx opens folders on other machines and cloud services as tabs, next to your local folders.
Five kinds of server are supported:

| Kind | URL scheme | Notes |
| --- | --- | --- |
| [SSH (SFTP)](#ssh-sftp) | `sftp://` | Uses the OpenSSH client of the system |
| [FTP (FTPS)](#ftp-ftps) | `ftp://` | Explicit TLS, implicit TLS or plain |
| [WebDAV](#webdav) | `webdav://` | Nextcloud, ownCloud and generic servers |
| [S3](#s3) | `s3://` | Amazon S3, Cloudflare R2, Backblaze B2, MinIO and others |
| [Google Drive](#google-drive) | `gdrive://` | My Drive, shared drives and files shared with you |

The URL scheme is how fx writes a location internally and how the [console app](console.md) addresses a server.
The host part of the URL is the id of a saved server, not a network host name.
Phones and cameras on Windows use the `wpd://` scheme and need no saved server, see [Devices and network](devices.md#windows-portable-devices).

## Connecting

![Connect to server dialog](images/features/connect-dialog.png)

Open the Connect to Server dialog with Ctrl+Shift+S, with File > Connect to Server…, or with "Connect to server…" in the Servers group of the sidebar.
The command id is `connect_to_server` in the `[keymap]` table, see [Settings](settings.md#keyboard).

The dialog has two parts.

- **Open a server** is a search field above a list.
  Without a query the list shows the recent servers, then the other saved servers.
  With a query it shows matching recent servers, saved servers and, when "Show SSH config hosts" is on, the `Host` aliases of `~/.ssh/config`.
  A pasted URL or a typed `user@host` comes first.
  Up and Down move the selection, Enter connects, Ctrl+Enter opens the server in a new tab, Del removes the selected recent entry while the field is empty, and Esc closes the dialog.
- **New connection** shows one tile per connection type: SSH / SFTP, FTP / FTPS, Google Drive, WebDAV, S3 and, on Windows, SMB share.
  A tile opens a form for that type.
  The SMB tile opens the Connect network folder dialog, see [Devices and network](devices.md#smb-shares-on-windows).

Every form has a name, a starting folder, and an Appearance group with a colour and an icon that mark the server in the sidebar and on its tabs.
"Test connection" connects and reports the time without opening a tab.
"Save and connect" stores the server and opens it.
The fields that belong to one type are described in the section of that type below.

### Pasted addresses

The search field turns an address into a prefilled New connection form.
Nothing connects until you press "Save and connect".
A password in the address is dropped.

| You paste | fx prepares |
| --- | --- |
| `sftp://user@host:2222/srv`, `ssh://…` | An SSH server, starting in `/srv` |
| `user@host`, `user@host:2222` | An SSH server |
| `ftp://host/pub`, `ftpes://…` | An FTP server with explicit TLS |
| `ftps://host` | An FTP server with implicit TLS |
| `https://host/path`, `davs://…` | A WebDAV server over TLS |
| `http://host/path`, `dav://…` | A WebDAV server without TLS, with a warning |
| `https://cloud.example/remote.php/dav/files/me/` | A Nextcloud server (any path that contains `/remote.php/`) |
| `s3://bucket/prefix` | An Amazon S3 bucket |
| `https://bucket.s3.eu-west-1.amazonaws.com/key` | The same, with bucket, region and prefix read from the address; path-style addresses work too |
| `https://<account>.r2.cloudflarestorage.com/bucket/key` | A Cloudflare R2 bucket |
| `https://s3.<region>.backblazeb2.com/…` | A Backblaze B2 bucket |
| `smb://server/share`, `\\server\share` | An SMB share, opened as a Windows network folder |

## Saved servers

![Servers group of the sidebar](images/features/sidebar-servers.png)

A saved server is a profile in `servers.toml`, in the configuration folder next to `settings.toml` (`$XDG_CONFIG_HOME/fx`, `~/.config/fx`, `%APPDATA%\fx` or the macOS equivalent).
The sidebar lists saved servers in the Servers group, in the order of the file.
A server you connected to without saving is listed too, with "Remove from sidebar" in its menu instead of "Remove saved server".

`servers.toml` holds no secrets.
fx rewrites it on every change.
A file that cannot be parsed is moved to `servers.toml.corrupt` and fx starts with an empty list.

```toml
[[server]]
id = "prod-api"
name = "Production API"
starting_folder = "/srv"

[server.config]
kind = "ssh"
host_or_alias = "deploy@prod.example.com"

[[server]]
id = "media-archive"
name = "Media archive"
starting_folder = "/"

[server.config]
kind = "s3"
preset = "aws"
bucket = "media-archive"
region = "eu-central-1"
access_key_id = "AKIA…"

[[recent]]
server = "prod-api"
folder = "/srv/app"
opened = 1796000000
```

- `id` is made from the name when you save and holds only letters, digits, `.`, `-` and `_`.
  Keychain entries and URLs use it, so do not rename it by hand.
- `[[recent]]` remembers the last folder of the five most recently opened servers.
- Edit a server with "Edit saved server…" in its menu, or in Settings > Servers > "Manage saved servers…".
  That list shows name, type, address and last use, and its order is the sidebar order.
  Drag rows, or press Alt+Up and Alt+Down, to reorder.
- "Remove saved server" deletes the profile and its keychain entries.
  For a Google Drive server, "Remove and sign out" also revokes the token at Google.

### Secrets

Passwords, keys and tokens live in the keychain of the operating system, one entry per server and secret, under the service name `fx-explorer` and the account `<server id>/<secret name>`.

| OS | Keychain |
| --- | --- |
| Linux | Secret Service over D-Bus (GNOME Keyring, KWallet and compatible) |
| macOS | Keychain |
| Windows | Credential Manager |

| Server | Secrets |
| --- | --- |
| SSH | none; authentication is the job of `ssh` |
| FTP, WebDAV | `password` |
| S3 | `secret_access_key`, and `session_token` for temporary credentials |
| Google Drive | `client_secret`, `refresh_token` |

Leave a secret field blank when editing a server to keep the stored value.
Without a running keychain service a connection fails with a message that starts with `keychain:`.

## SSH (SFTP)

fx runs the `ssh` program of your system as the transport, on every OS, and speaks SFTP over it.
Install OpenSSH if `ssh` is not on the `PATH`; on Windows that is the optional OpenSSH Client feature.
Anything your `~/.ssh/config` knows therefore works: aliases, users, ports, identity files and `ProxyJump`.

- Host or SSH alias: an alias, a host name, `user@host` or `user@host:port`.
  An entry that starts with `-` is refused, so it cannot become an `ssh` option.
- Port: blank takes the value from your SSH configuration, else 22.
- Starting folder: an absolute path, `~` or `~/…`.

How `ssh` is called:

- `BatchMode=yes`: `ssh` never asks anything.
  fx cannot type a password or a key passphrase.
  Load protected keys into `ssh-agent` before connecting.
- `StrictHostKeyChecking=accept-new`: the key of an unknown host is added to `known_hosts`, and a changed key is refused.
  Fix a refused key yourself, for example with `ssh-keygen -R host`, after you have checked why it changed.
- `ConnectTimeout=15` and `ServerAliveInterval=15`.

If a connection fails, the details of the banner show what `ssh` printed.
"Open SSH terminal" in the server menu starts `ssh` for the same destination in a terminal program of your system.

## FTP (FTPS)

| Field | Meaning |
| --- | --- |
| Host, Port | Default port 21 (explicit) or 990 (implicit) |
| Security | Explicit TLS (default): starts plain and upgrades with `AUTH TLS`. Implicit TLS: TLS from the first byte. Plain FTP: no encryption. |
| Anonymous login, Username, Password | Stored as described under [Secrets](#secrets) |
| Server folder | Blank uses the login folder. An absolute path becomes the root of what you browse. |

- fx never falls back to plain FTP when TLS fails.
  The connection fails and says why.
- Plain FTP shows a warning in the form: it sends your password and files unencrypted.
- The server certificate has to chain to a root certificate from the Mozilla set bundled with fx.
  A self-signed or private-CA certificate is refused, and there is no switch to accept it.
- Listings use `MLSD` and `MLST` when the server offers them, else `LIST`.
  Names are sent as UTF-8.
  Reads resume with `REST` when the server supports it.
- An upload goes to a hidden temporary name and is renamed to the final name when it is complete, so a dropped connection leaves no half file under the real name.
  A server that rejects `RNFR` and `RNTO` makes the connection read-only.
- A move on one FTP server is a copy followed by a delete.

## WebDAV

| Field | Meaning |
| --- | --- |
| Service | Nextcloud / ownCloud Classic, or WebDAV / NAS |
| Installation address | Nextcloud: the address of the installation |
| WebDAV address | Generic: the full address of the WebDAV collection, `http://` or `https://` |
| Username, Password | For Nextcloud use an app password: Security in your Nextcloud settings |
| Folder | Becomes the root of what you browse |

- fx does not follow redirects.
  The one exception is the trailing-slash redirect of a collection, which is the same resource.
  Any other redirect is an error that names the final address; use that address.
- A `http://` address shows a warning in the form: the password and the files travel unencrypted.
- A certificate that does not validate fails the connection.
- An upload is written to a temporary file on your machine first, because HTTP needs the length up front.
  It is then sent with `If-None-Match: *`, so an existing file is never overwritten.
  An overwrite you confirmed is staged beside the target and swapped in by rename.
- Copy and move on one server use `COPY` and `MOVE` with `Overwrite: F`.

## S3

One server is one bucket.
Choose a provider, which decides how the endpoint is built.

| Provider | Needs | Endpoint |
| --- | --- | --- |
| Amazon S3 | Region | `https://s3.<region>.amazonaws.com` |
| Cloudflare R2 | Account ID (32 characters) | `https://<id>.r2.cloudflarestorage.com`, region `auto` |
| Backblaze B2 | Region; the application key ID and key go in as access key and secret | `https://s3.<region>.backblazeb2.com` |
| MinIO | Region, endpoint (the S3 API, not the console) | The endpoint you give |
| Other S3-compatible | Endpoint without the bucket | The endpoint you give, with path-style addressing |

Further fields: bucket name, access key ID, secret access key, and a starting prefix that becomes the root of what you browse.
"Use temporary credentials" adds a session token field.
The credentials need `s3:ListBucket`, `s3:GetObject`, `s3:PutObject` and `s3:DeleteObject`.

- S3 has no folders.
  fx shows key prefixes as folders and creates a folder as a zero-byte object named `prefix/`, so it survives while it is empty.
- Uploads go through a temporary file on your machine and end in one conditional `PUT` that never replaces an existing key.
  A single object can therefore be at most 5 GiB.
  Multipart uploads are not supported yet, and a larger file fails with a message that says so.
- A response that redirects is refused.
  The message tells you to check the region and the endpoint.
- Deleting is permanent: S3 has no trash.

## Google Drive

fx signs in with an OAuth client that you create in your own Google Cloud project.
There is no client built into fx, so no one but you holds the keys to your Drive, and the token never passes through a third party.
The setup takes about ten minutes and is done once; one client can serve several Google accounts.
The names of menus in the Google Cloud Console change from time to time, so follow the intent of each step.

### Create an OAuth client

1. Open the [Google Cloud Console](https://console.cloud.google.com/) and sign in with the Google account that owns the Drive, or any account if you only need a client.
2. Open the project picker at the top, choose **New project**, name it (for example `fx`) and create it.
   Make sure the new project is the selected one.
3. Open **APIs & Services > Library**, search for **Google Drive API** and press **Enable**.
4. Open **APIs & Services > OAuth consent screen**.
   Newer consoles call this area **Google Auth Platform** and split it into Branding, Audience and Data access.
   - Choose the user type **External**.
     A personal Google account can only use External.
   - Fill in the app name (for example `fx`), a support email and a developer contact email.
     No logo, domain or scope is needed; fx asks for its access when you sign in.
   - Under **Test users** (Audience), add the Google account you will sign in with.
     While the app is in **Testing**, only the listed test users can sign in.
5. Decide how long the sign-in should last.
   - In **Testing** mode Google expires a refresh token after 7 days.
     fx then shows "Renew sign-in", and you sign in again once a week.
   - To avoid that, publish the app: **Audience > Publish app**, so the status becomes **In production**.
     Google does not review an app for personal use that way, but it shows a warning at sign-in (see below), and an app that was never verified is limited to 100 users.
6. Open **APIs & Services > Credentials**, choose **Create credentials > OAuth client ID**, set the application type to **Desktop app**, name it and create it.
   A dialog shows the **client ID** and the **client secret**.
   Copy both.
   The secret stays available under the client in the Credentials list.

### Sign in from fx

1. Open Connect to Server and choose the Google Drive tile.
   "How to create one" in the form links to these steps.
2. Enter a name for the server, the account (your Google email), the OAuth client ID and the client secret.
3. Press "Sign in and connect".
   Your browser opens at Google.
   Choose the account and allow access to Google Drive.
4. The page tells you to return to fx.
   fx shows "Waiting for the browser…" until Google answers, then opens your Drive.

The warning "Google hasn't verified this app" is expected for an app you published without review, and for a test app.
Choose **Advanced**, then **Go to fx (unsafe)**, which is your own client.
Google asks for full Drive access (`https://www.googleapis.com/auth/drive`), because fx has to read, create and change any file, not only files it created.

What fx stores: the client secret and a refresh token, both in the keychain.
fx never sees your Google password.
The sign-in uses PKCE and a redirect to `127.0.0.1` on a random port, which the Desktop app client type allows.
"Renew sign-in" starts the browser flow again, for example after the refresh token expired.

### What Drive looks like in fx

- The root lists **My Drive**, **Shared drives** and **Shared with me**.
- Google Docs, Sheets, Slides and Drawings are not files with bytes.
  fx exports them when you read or copy them, as `.docx`, `.xlsx`, `.pptx` and `.png`, and shows them with that extension.
  Forms, Sites and other types without an export are listed but cannot be read.
- A shortcut to a folder is listed as a link.
  A recursive copy skips it.
- Delete moves to the Drive trash, where you can restore it.
- Uploads are spooled to a temporary file and sent as a resumable upload in 8 MiB chunks.
- Copy and move inside one drive are done by Google.
  A folder cannot be copied by Google, so fx copies its files one by one.
  A move between My Drive and a shared drive streams through your machine.

## Capabilities and limits

What a server can do decides which commands are enabled.
A command a server cannot do is disabled; if a command arrives anyway, a notice reads "This server does not support that" or "This server is read-only".

| Server | Write | Rename | Permissions | Server-side copy | Server-side move | Resumed reads | Trash |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SSH (SFTP) | yes | yes | yes | no | yes | yes | no |
| FTP (FTPS) | yes, unless the server rejects rename | no | no | no | no | with `REST` | no |
| WebDAV | yes | yes | no | yes | yes | yes | no |
| S3 | yes | yes | no | yes | yes | yes | no |
| Google Drive | yes | yes | no | yes (files, in one drive) | yes | yes | yes |

- Without a trash, Delete asks "Delete N items permanently?" and says that the items cannot be recovered.
- A file on a server cannot be opened with a local program yet, because there is no local copy.
  Copy it to your computer first; fx tells you so.
- Thumbnails of remote folders are off by default, because each one downloads image data.
  Turn them on in Settings > Servers.
- Windows portable devices are not servers in this table; they can write and rename and nothing else.

## Connection loss and reconnecting

fx keeps one connection per server and shares it between the tabs and the transfers that use it.
A keep-alive probe checks an idle connection every 30 seconds by default (Settings > Servers; 0 turns it off).
A probe or a request that fails marks the connection as lost.

- The sidebar shows the state of each server: connected, connecting, connection lost or not connected.
- A tab of a lost server keeps its last listing and shows a banner above it: "Connection to X lost." and how old the listing is.
  Changes are disabled meanwhile.
  **Reconnect** connects again, **Details** copies the diagnostics to the clipboard, and **Cancel** leaves the navigation that did not connect.
- "Disconnect" in the server menu closes the connection.
  If tabs or transfers use it, a dialog lists them first.
  Disconnecting stops those transfers, and partial files can stay on the server.
  Open SSH terminals keep running.
- With "Restore remote tabs on start", tabs of servers reopen after a restart but stay disconnected until you use them.
- The connect timeout is 15 seconds by default (Settings > Servers).

## Transfers

Copy, move and drag and drop work between local folders and servers, and between two servers.
Transfers use the same progress, pause, cancel and conflict dialogs as local ones, see [Copy engine](copy-engine.md#remote-endpoints).

- Bytes go through your machine, unless both sides are on **one server** and that server can copy or move by itself (see the table above).
  Then the server does the work and nothing is downloaded.
  If the server refuses, fx streams the file instead.
- Moves between a server and another place copy first and delete the source afterwards, and only when the whole tree arrived without errors or skips.
- A name is only ever created exclusively.
  "Overwrite" stages the new file beside the old one and swaps it in by rename, so a failed upload keeps the old file.
  A server without rename, such as FTP, cannot replace a file; use "Keep both" or "Skip" there.
- Settings > Servers > "Parallel transfers per server" (default 4) sets how many files move at once on one connection.

## Security notes

- Certificates are always validated for FTPS, WebDAV over HTTPS, S3 and Google.
  There is no option to ignore a failure.
- `http://` for WebDAV and plain FTP are possible, and the forms warn about them.
  fx never switches from encrypted to plain FTP by itself.
- Secrets never reach `settings.toml`, `servers.toml` or the log.
  Pasted addresses lose their passwords.
- SSH relies on your `known_hosts`: unknown hosts are remembered on first use, changed keys are refused.
- Google access is limited to the OAuth client you created, and "Remove and sign out" revokes it.

## Console app

`fx` and `fx walk` list and walk saved servers by location URL, for example `fx walk sftp://prod-api/srv --print`.
The command reads the profile from `servers.toml` and the secrets from the keychain.
See [Console app](console.md#saved-servers).
