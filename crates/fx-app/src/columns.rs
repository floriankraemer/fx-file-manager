//! The columns of the file list. Which are shown, their order and widths live in `Settings`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListColumn {
    Name,
    Ext,
    Size,
    Modified,
    Created,
    Age,
    /// Cloud sync state. Not a saved column: it appears on its own in folders that hold placeholders, see [`crate::Settings::visible_columns`].
    Status,
}

impl ListColumn {
    pub const ALL: [ListColumn; 6] = [
        ListColumn::Name,
        ListColumn::Ext,
        ListColumn::Size,
        ListColumn::Modified,
        ListColumn::Created,
        ListColumn::Age,
    ];

    /// In the current UI language.
    pub fn label(self) -> &'static str {
        crate::t(match self {
            Self::Name => "col.name",
            Self::Ext => "col.ext",
            Self::Size => "col.size",
            Self::Modified => "col.modified",
            Self::Created => "col.created",
            Self::Age => "col.age",
            Self::Status => "cloud.status",
        })
    }

    /// Header text; the extension column abbreviates to fit.
    pub fn header(self) -> &'static str {
        match self {
            Self::Ext => crate::t("col_short.ext"),
            _ => self.label(),
        }
    }

    /// Name is the only column the user cannot hide: a listing needs something to name its rows.
    pub fn hideable(self) -> bool {
        self != Self::Name
    }

    pub fn default_width(self) -> f32 {
        match self {
            Self::Name => 260.0,
            Self::Ext => 60.0,
            Self::Size => 80.0,
            Self::Modified | Self::Created => 140.0,
            Self::Age => 56.0,
            Self::Status => 120.0,
        }
    }

    pub fn min_width(self) -> f32 {
        match self {
            Self::Name => 160.0,
            Self::Ext => 30.0,
            Self::Size => 50.0,
            Self::Modified | Self::Created => 80.0,
            Self::Age => 40.0,
            Self::Status => 80.0,
        }
    }
}

/// The text of a cloud status, in the current UI language.
pub fn cloud_status_label(status: fx_core::CloudStatus) -> &'static str {
    use fx_core::CloudStatus;
    crate::t(match status {
        CloudStatus::OnlineOnly => "cloud.online_only",
        CloudStatus::Local => "cloud.local",
        CloudStatus::AlwaysKeep => "cloud.always_keep",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fx_core::CloudStatus;

    #[test]
    fn only_the_extension_header_is_abbreviated() {
        for column in ListColumn::ALL.into_iter().chain([ListColumn::Status]) {
            let expected = if column == ListColumn::Ext {
                crate::t("col_short.ext")
            } else {
                column.label()
            };
            assert_eq!(column.header(), expected, "{column:?}");
            assert!(!column.label().contains('_'), "{column:?}");
        }
    }

    #[test]
    fn default_widths_respect_the_minimum_and_only_name_is_fixed() {
        for column in ListColumn::ALL.into_iter().chain([ListColumn::Status]) {
            assert!(column.min_width() > 0.0, "{column:?}");
            assert!(column.default_width() >= column.min_width(), "{column:?}");
            assert_eq!(column.hideable(), column != ListColumn::Name);
        }
    }

    #[test]
    fn every_cloud_status_has_its_own_label() {
        let labels = [
            CloudStatus::OnlineOnly,
            CloudStatus::Local,
            CloudStatus::AlwaysKeep,
        ]
        .map(cloud_status_label);
        assert!(labels.iter().all(|l| !l.is_empty() && !l.contains('_')));
        assert!(labels[0] != labels[1] && labels[1] != labels[2] && labels[0] != labels[2]);
    }
}
