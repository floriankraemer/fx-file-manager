//! Sidebar locations and breadcrumb segments. Pure path logic plus filesystem existence checks.

use crate::place_group::PlaceGroup;
use crate::settings::home_dir;
use crate::state::Bookmark;
use fx_core::{Device, DeviceKind, discover_devices, discover_portable_devices};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub label: String,
    pub path: PathBuf,
    pub group: PlaceGroup,
    /// Index in the bookmark list, for bookmark places.
    pub bookmark: Option<usize>,
    /// UNC path behind a mapped network drive, e.g. `\\server\share`.
    pub share: Option<String>,
    /// The device this place stands for; `None` for folders and distributions.
    pub device: Option<Device>,
}

impl Place {
    /// The removable, network or phone device that holds `path`, if any. Fixed drives never count as gone.
    pub fn device_holding<'a>(places: &'a [Place], path: &Path) -> Option<&'a Device> {
        places
            .iter()
            .filter_map(|place| place.device.as_ref())
            .filter(|device| device.kind != DeviceKind::Fixed && path.starts_with(&device.path))
            .max_by_key(|device| device.path.components().count())
    }

    /// Sidebar text: the label, followed by the network share when `show_share` is set and there is one.
    pub fn title(&self, show_share: bool) -> String {
        match &self.share {
            Some(share) if show_share => format!("{} ({share})", self.label),
            _ => self.label.clone(),
        }
    }
}

/// Home-relative folders shown when they exist.
const USER_DIRS: [&str; 6] = [
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Music",
    "Videos",
];

#[cfg(windows)]
const ROOT_LABEL: &str = "\\";
#[cfg(not(windows))]
const ROOT_LABEL: &str = "/";

/// Home and its existing standard folders, then the filesystem roots.
/// Probes the filesystem and can block on a dead mount, so call it off the UI thread.
pub(crate) fn places() -> Vec<Place> {
    let mut out = Vec::new();
    if let Some(home) = home_dir() {
        out.extend(existing(
            std::iter::once((crate::t("places.home").to_owned(), home.clone())).chain(
                USER_DIRS
                    .iter()
                    .map(|name| ((*name).to_owned(), home.join(name))),
            ),
        ));
    }
    out.extend(discover_devices().into_iter().map(device_place));
    #[cfg(windows)]
    out.extend(distro_places(crate::wsl::distro_names()));
    out
}

/// Phones and cameras. Enumerating them goes through the shell and can block, so it is separate from [`places`].
pub(crate) fn portable_places() -> Vec<Place> {
    discover_portable_devices()
        .into_iter()
        .map(device_place)
        .collect()
}

/// Network mounts get their own group; everything else a device offers lives under Devices.
fn device_place(device: Device) -> Place {
    let network = device.kind == DeviceKind::Network;
    Place {
        label: device.label.clone(),
        path: device.path.clone(),
        group: if network {
            PlaceGroup::Network
        } else {
            PlaceGroup::Devices
        },
        bookmark: None,
        share: (network && cfg!(windows)).then(|| device.source.clone()),
        device: Some(device),
    }
}

/// Retranslates the labels of `places` in place, without probing anything.
pub fn relabel_places(places: &mut [Place]) {
    let home = home_dir();
    for place in places
        .iter_mut()
        .filter(|p| p.group == PlaceGroup::Places && Some(&p.path) == home.as_ref())
    {
        place.label = crate::t("places.home").to_owned();
    }
}

/// One place per local bookmark, in order. Touches no filesystem: a bookmark stays even when its folder is gone.
/// Remote bookmarks are not listed: the folder tree only shows local folders.
pub fn bookmark_places(bookmarks: &[Bookmark]) -> Vec<Place> {
    bookmarks
        .iter()
        .enumerate()
        .filter_map(|(index, b)| {
            Some(Place {
                label: b.label.clone(),
                path: b.path.as_local()?.to_path_buf(),
                group: PlaceGroup::Bookmarks,
                bookmark: Some(index),
                share: None,
                device: None,
            })
        })
        .collect()
}

/// Each segment of `path` with the path that ends at it. The root segment is labelled `/` on Unix.
pub fn breadcrumbs(path: &Path) -> Vec<(String, PathBuf)> {
    let mut acc = PathBuf::new();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut after_prefix = false;
    for component in path.components() {
        acc.push(component);
        match component {
            // A Windows root directly after its drive prefix extends that segment, so `C:` becomes `C:\`.
            Component::RootDir if after_prefix => {
                if let Some(last) = out.last_mut() {
                    last.1 = acc.clone();
                }
            }
            Component::RootDir => out.push((ROOT_LABEL.to_owned(), acc.clone())),
            _ => out.push((
                component.as_os_str().to_string_lossy().into_owned(),
                acc.clone(),
            )),
        }
        after_prefix = matches!(component, Component::Prefix(_));
    }
    out
}

fn existing(candidates: impl Iterator<Item = (String, PathBuf)>) -> Vec<Place> {
    candidates
        .filter(|(_, path)| path.is_dir())
        .map(|(label, path)| Place {
            label,
            path,
            group: PlaceGroup::Places,
            bookmark: None,
            share: None,
            device: None,
        })
        .collect()
}

/// Names of Docker's internal helper distros, which are not meant to be browsed.
#[cfg(any(windows, test))]
const HIDDEN_DISTROS: [&str; 2] = ["docker-desktop", "docker-desktop-data"];

#[cfg(any(windows, test))]
fn distro_places(names: Vec<String>) -> Vec<Place> {
    let mut places: Vec<Place> = names
        .into_iter()
        .filter(|name| !HIDDEN_DISTROS.contains(&name.as_str()))
        .map(|name| Place {
            path: PathBuf::from(format!("\\\\wsl.localhost\\{name}")),
            label: name,
            group: PlaceGroup::Wsl,
            bookmark: None,
            share: None,
            device: None,
        })
        .collect();
    places.sort_by(|a, b| a.label.cmp(&b.label));
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_appends_share_only_when_enabled() {
        let mut place = Place {
            label: "A:".to_owned(),
            path: PathBuf::from("A:\\"),
            group: PlaceGroup::Devices,
            bookmark: None,
            share: Some(r"\\midgard\data".to_owned()),
            device: None,
        };
        assert_eq!(place.title(true), r"A: (\\midgard\data)");
        assert_eq!(place.title(false), "A:");
        place.share = None;
        assert_eq!(place.title(true), "A:");
    }

    #[test]
    fn relabel_translates_only_the_home_place() {
        let home = home_dir().unwrap_or_else(|| PathBuf::from("/home"));
        let place = |label: &str, path: PathBuf| Place {
            label: label.to_owned(),
            path,
            group: PlaceGroup::Places,
            bookmark: None,
            share: None,
            device: None,
        };
        let mut listed = vec![
            place("stale", home.clone()),
            place("Documents", home.join("Documents")),
        ];
        relabel_places(&mut listed);
        assert_eq!(listed[0].label, crate::t("places.home"));
        assert_eq!(listed[1].label, "Documents");
    }

    #[test]
    fn bookmarks_become_places_without_touching_the_filesystem() {
        let places = bookmark_places(&[Bookmark {
            label: "Gone".to_owned(),
            path: PathBuf::from("/definitely/not/here").into(),
        }]);
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].group, PlaceGroup::Bookmarks);
        assert_eq!(places[0].label, "Gone");
        assert_eq!(places[0].share, None);
    }

    #[test]
    fn distros_are_sorted_wsl_places_without_docker_helpers() {
        let found = distro_places(vec![
            "Ubuntu".to_owned(),
            "docker-desktop".to_owned(),
            "Debian".to_owned(),
        ]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].label, "Debian");
        assert_eq!(found[0].path, PathBuf::from(r"\\wsl.localhost\Debian"));
        assert_eq!(found[1].label, "Ubuntu");
        assert_eq!(found[1].group, PlaceGroup::Wsl);
    }

    #[cfg(unix)]
    #[test]
    fn breadcrumbs_of_usr_lib() {
        assert_eq!(
            breadcrumbs(Path::new("/usr/lib")),
            [
                ("/".to_owned(), PathBuf::from("/")),
                ("usr".to_owned(), PathBuf::from("/usr")),
                ("lib".to_owned(), PathBuf::from("/usr/lib")),
            ]
        );
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    fn device(path: PathBuf, kind: DeviceKind) -> Device {
        Device {
            path,
            label: "dev".to_owned(),
            kind,
            source: "source".to_owned(),
            offline: false,
        }
    }

    #[test]
    fn the_innermost_device_that_can_go_away_holds_a_path() {
        let root = PathBuf::from("mnt");
        let places = [
            device_place(device(root.clone(), DeviceKind::Removable)),
            device_place(device(root.join("usb"), DeviceKind::Removable)),
            device_place(device(root.join("usb").join("disk"), DeviceKind::Fixed)),
        ];
        let held = |path: PathBuf| Place::device_holding(&places, &path).map(|d| d.path.clone());
        let file = root.join("usb").join("disk").join("f");
        assert_eq!(held(file), Some(root.join("usb")));
        assert_eq!(held(PathBuf::from("home")), None);
    }

    #[test]
    fn only_network_devices_go_into_the_network_group() {
        let network = device_place(device("n".into(), DeviceKind::Network));
        assert_eq!(network.group, PlaceGroup::Network);
        assert_eq!(network.share.is_some(), cfg!(windows));
        let stick = device_place(device("s".into(), DeviceKind::Removable));
        assert_eq!(stick.group, PlaceGroup::Devices);
        assert_eq!(stick.share, None);
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_root_is_one_breadcrumb() {
        assert_eq!(
            breadcrumbs(Path::new(r"C:\Users")),
            [
                ("C:".to_owned(), PathBuf::from(r"C:\")),
                ("Users".to_owned(), PathBuf::from(r"C:\Users")),
            ]
        );
    }
}
