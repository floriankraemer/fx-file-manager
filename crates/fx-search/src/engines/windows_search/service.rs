//! The Windows-only half: COM scope check and the PowerShell query process.

use super::{scope_url, sql};
use crate::engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchRequest,
};
use crate::engines::subprocess::{path_of, stream_records};
use crate::filter::HitFilter;
use crate::types::SearchEvent;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Search::{CSearchManager, ISearchManager};
use windows::core::{HSTRING, w};

const SQL_VARIABLE: &str = "FX_SEARCH_SQL";
const SCRIPT: &str = "$c = New-Object System.Data.OleDb.OleDbConnection \
\"Provider=Search.CollatorDSO;Extended Properties='Application=Windows';\"; \
$c.Open(); $q = $c.CreateCommand(); $q.CommandText = $env:FX_SEARCH_SQL; \
$r = $q.ExecuteReader(); $o = [Console]::OpenStandardOutput(); \
while ($r.Read()) { $b = [Text.Encoding]::UTF8.GetBytes($r.GetString(0) + [char]0); \
$o.Write($b, 0, $b.Length) }";

/// The index is kept current by the Windows Search service, so it reports no age.
pub struct WindowsSearchEngine;

impl SearchEngine for WindowsSearchEngine {
    fn id(&self) -> &'static str {
        "windows-search"
    }

    fn name_key(&self) -> &'static str {
        "search.engine.windows_search"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            live: false,
            relative_path_glob: false,
        }
    }

    fn availability(&self, root: &Path) -> Availability {
        match in_crawl_scope(&root.to_string_lossy()) {
            Ok(true) => Availability::Ready { index_as_of: None },
            Ok(false) => Availability::NotCovered,
            Err(why) => Availability::Unavailable(why),
        }
    }

    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError> {
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env(SQL_VARIABLE, sql(&req.root.to_string_lossy(), req.query));
        let mut filter = HitFilter::new(req.root, req.query, sink);
        stream_records(cmd, req.progress, &[0], |record| {
            req.progress.scanned.fetch_add(1, Relaxed);
            filter.push(&path_of(record));
            filter.accepted() < req.limit
        })?;
        Ok(SearchOutcome {
            scanned: req.progress.scanned(),
            dropped_stale: filter.finish(),
            ..SearchOutcome::default()
        })
    }
}

fn in_crawl_scope(root: &str) -> Result<bool, String> {
    let unavailable = |e: windows::core::Error| format!("Windows Search: {e}");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let manager: ISearchManager =
            CoCreateInstance(&CSearchManager, None, CLSCTX_ALL).map_err(unavailable)?;
        let catalog = manager.GetCatalog(w!("SystemIndex")).map_err(unavailable)?;
        let scope = catalog.GetCrawlScopeManager().map_err(unavailable)?;
        let included = scope
            .IncludedInCrawlScope(&HSTRING::from(scope_url(root)))
            .map_err(unavailable)?;
        Ok(included.as_bool())
    }
}
