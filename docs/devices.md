# Devices and network

The sidebar lists the storage that is attached to this computer in two groups, **Devices** and **Network**.
Servers that you connect to by address have their own group, see [Remote servers](remote.md).
Each group can be moved or hidden in Settings > Appearance > Sidebar, see [Settings](settings.md#sidebar).

![Sidebar with the Devices group](images/features/sidebar-servers.png)

## What the groups list

| Group | Contents |
| --- | --- |
| Devices | The file system root, fixed and removable volumes, optical drives, and phones and cameras |
| Network | Mapped network drives and network file systems that the OS has mounted |

Discovery runs on a worker thread, because a dead mount can block the OS.

| OS | How fx finds devices |
| --- | --- |
| Linux | Reads `/proc/self/mountinfo`. It keeps block devices and removable media, and skips pseudo file systems, loop and snap mounts, system folders and extra mounts of a file system that is already listed. USB sticks and cards that were mounted by hand count as removable, because the kernel flags them. GVfs mounts (phones, cameras, SFTP and SMB folders that a desktop opened) are the folders in `$XDG_RUNTIME_DIR/gvfs`; fx lists them without opening them. NFS and CIFS mounts go to Network. |
| Windows | Asks each drive letter for its type and, for fixed disks, the bus type, so USB disks count as removable. Mapped drives go to Network, and remembered ones that are not connected stay listed as offline. Phones and cameras come from the shell namespace. |
| macOS | Lists the mounts directly below `/Volumes`. Network volumes go to Network. |

On Windows, `show_share_names` adds the share behind a mapped letter to its label, for example `A: (\\server\data)`.
The share name comes from the connection list of Windows, so an offline share does not slow the sidebar.

## Free space

Each local and removable device shows a thin capacity bar under its row and the free space at the right edge, for example "212 GB free".
The tooltip of the bar reads "212 GB free of 500 GB".
A device with less than 10% free shows a warning icon, and the text turns red.

- fx measures a device with one capacity call of the OS, the same one a `df` uses.
  That call is cheap and local, so it never reads folders.
- Only devices where that call cannot hang are measured: local file systems of a known type.
  Network file systems (NFS, SMB), FUSE mounts, optical drives without a disc, phones and cameras and every server are never asked.
  A dead network mount can therefore not stall the sidebar.
- Measurements run on worker threads and are refreshed on events only: when the sidebar loads, when a transfer that wrote to the device ends, and when a window gains focus.
  A device is measured at most once every 5 seconds, and not again while a measurement of it is still running.
- The settings `show_free_space_bar` and `show_free_space` (both default `true`, Settings > Appearance > Sidebar) switch the bar and the free space value off separately.
  With both off, nothing is measured at all, not only hidden.

## Eject, safely remove, unmount, disconnect

The context menu of a device offers what the OS offers for it.
A removable device or an optical drive also has an eject button in its row.
The action runs on a worker thread.
When the OS refuses, for example because the device is busy, a notice names the reason.
After a success the sidebar and the free space are read again.

| Device | Linux | Windows | macOS |
| --- | --- | --- | --- |
| USB stick, card | Eject: unmounts, then ejects or powers off the drive through UDisks2 | Safely remove: asks Windows to eject the device and reports a veto, such as the program that holds it open | Eject: `diskutil eject` |
| Optical drive | Eject (UDisks2) | Eject the media | Eject: `diskutil eject` |
| Fixed disk | Unmount (not for the root) | none | none |
| Network drive or mount | Unmount | Disconnect | Unmount (`umount`) |
| Offline network drive | n/a | Reconnect or Disconnect | n/a |
| GVfs mount | Unmount (`gio mount -u`) or Reconnect (`gio mount`) | n/a | n/a |
| Phone or camera | Unmount, as a GVfs mount | none; unplug it | none |

A mapped drive that Windows disconnects stays in the list, because Windows remembers it.
Removable drives are not watched for changes on Windows, because an open directory handle blocks ejecting.

## Unavailable devices

A folder that fails to list on a removable, network or phone device shows a banner above the listing: "NAME is not available", with the note "The device was removed or is offline."
Where the OS has a reconnect action for the device, the banner has a **Reconnect** button.
That is the case for GVfs mounts and for remembered network drives on Windows.
Bookmarks of an unmounted folder stay in the sidebar, dimmed, and work again after the device returns; fx checks them when a window gains focus.

## SMB shares on Windows

Mapped drives appear in Network.
To add one, use "Connect network folder…" in the background menu of a folder, or the SMB share tile of the Connect to Server dialog (Ctrl+Shift+S).
Pasting `smb://server/share` or `\\server\share` into the search field of that dialog does the same.

The dialog takes:

- The share, as `\\server\share`, `//server/share` or `smb://server/share`, with or without a sub folder.
- A drive letter from the free ones, or none.
  Without a letter the share opens by its UNC path.
- "Reconnect at sign-in", which keeps the connection in the Windows profile.
- "Use other credentials", which makes Windows ask for a user name and password.

fx calls `WNetAddConnection2`, so Windows keeps and manages the credentials.
Connecting runs in the background, and the share opens in the tab when it is ready.
A failure shows "Could not connect SHARE: REASON".

On Linux and macOS fx does not mount SMB itself.
Mount the share with your desktop or with `mount`, and it appears under Network or Devices.

## Windows portable devices

Phones and cameras that Windows exposes as portable devices (MTP, PTP) are listed under Devices as "Phone or camera", and open as folders like any other.
The device has no path on disk, so fx addresses it as `wpd://<device>/<storage>/<folder>/<file>` internally.

- The first level lists the storages of the device.
- You can create, rename, copy to and from, and delete files.
  The shell hands out streams that belong to one thread, so each transfer goes through a temporary file on your computer.
- Free space is not measured for these devices.
- fx offers no eject action, because the device is not mounted.
  If you unplug it, its folder fails to list; plug it in again and reload the folder.

## Cloud placeholders on Windows

Folders that a sync provider manages (OneDrive, Dropbox, Google Drive for desktop and similar) hold placeholders: files that are listed but may not be on this computer yet.
fx reads their state from the file attributes in the listing, so showing it costs no network access and no extra call per file.

- A **Status** column appears by itself in folders that hold placeholders, and is not part of the saved column list.
  - Online only: opening the file downloads it.
  - On this device: downloaded, and the provider may free the space again.
    A downloaded file that was never pinned carries no marker of its own, so the list shows it as local once any file in the folder is a placeholder.
  - Always keep: downloaded and kept by your choice.
- The context menu has a **Windows** submenu when the selection contains a placeholder:
  - "Always keep on this device" asks the provider to download the files and keep them.
  - "Free up space" gives the space back and leaves the names in place.
  fx sets the pin attributes and the provider does the work, so the new state shows once the folder is listed again.
  A failure shows "Cannot change NAME: REASON".
- fx draws no thumbnails and no previews for online-only files, because that would download them.

Placeholders are a Windows feature.
On other systems the Status column and the submenu never appear.
