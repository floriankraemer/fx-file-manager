use super::MIN_RESULT_CAP;
use super::choices::GlobScopeChoice;
use fx_search::SearchConfig;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const MIN_INDEX_AGE_MINUTES: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchSettings {
    /// Most matches a search delivers before it stops; at least `MIN_RESULT_CAP` after loading.
    pub result_cap: usize,
    /// What a glob query is matched against.
    pub glob_scope: GlobScopeChoice,
    /// Match case: `a` no longer finds `A`.
    pub case_sensitive: bool,
    /// Show a notice before searching from a filesystem root.
    pub warn_root: bool,
    /// Let search engines and indexes answer; off means every search walks the disk and no other program is contacted.
    pub use_indexes: bool,
    /// `"auto"` or an engine id; applies only with `use_indexes`.
    pub engine: String,
    /// Oldest index, in minutes, that `"auto"` still trusts; at least 1 after loading.
    pub max_index_age: u64,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            result_cap: 100_000,
            glob_scope: GlobScopeChoice::default(),
            case_sensitive: false,
            warn_root: true,
            use_indexes: true,
            engine: "auto".to_owned(),
            max_index_age: 60,
        }
    }
}

impl SearchSettings {
    pub(super) fn normalize(&mut self) {
        self.result_cap = self.result_cap.max(MIN_RESULT_CAP);
        self.max_index_age = self.max_index_age.max(MIN_INDEX_AGE_MINUTES);
        self.engine = match self.engine.trim() {
            "" => "auto".to_owned(),
            id => id.to_owned(),
        };
    }

    /// The part of these settings that steers engine choice.
    pub fn engine_config(&self) -> SearchConfig {
        SearchConfig {
            use_indexes: self.use_indexes,
            engine: self.engine.clone(),
            max_index_age: Duration::from_secs(self.max_index_age * 60),
        }
    }
}
