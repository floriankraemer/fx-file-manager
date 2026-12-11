//! Windows Search: SQL over the `SystemIndex` catalog, run through PowerShell's OLE DB provider so
//! the binary pulls in no OLE DB bindings. Whether the root is indexed is asked of the crawl scope
//! manager, which is cheap; an unknown answer means the walk takes over.

use crate::query::SearchQuery;

/// `SCOPE` and `LIKE` pre-filter only: `%` and `_` typed by the user stay wildcards, which can
/// only widen the result; `matches` decides.
pub fn sql(root: &str, query: &SearchQuery) -> String {
    let scope = format!("SCOPE='file:{}'", quote(root.trim_end_matches(['\\', '/'])));
    let select = "SELECT System.ItemPathDisplay FROM SystemIndex WHERE";
    match like_pattern(query) {
        Some(like) => format!(
            "{select} {scope} AND System.FileName LIKE '{}'",
            quote(&like)
        ),
        None => format!("{select} {scope}"),
    }
}

fn quote(text: &str) -> String {
    text.replace('\'', "''")
}

fn like_pattern(query: &SearchQuery) -> Option<String> {
    let text = String::from_utf8_lossy(query.pattern_bytes());
    if query.matches_relative() || text.is_empty() {
        return None;
    }
    if query.is_glob() {
        return Some(text.replace(['*', '?'], "%"));
    }
    Some(format!("%{text}%"))
}

/// The `file:` URL the crawl scope manager is asked about.
pub fn scope_url(root: &str) -> String {
    let slashed = root.replace('\\', "/");
    format!("file:///{}/", slashed.trim_matches('/'))
}

#[cfg(windows)]
mod service;
#[cfg(windows)]
pub use service::WindowsSearchEngine;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{GlobScope, SearchOptions};

    fn sql_for(text: &str, scope: GlobScope) -> String {
        let options = SearchOptions {
            scope,
            ..SearchOptions::default()
        };
        sql("C:\\Users\\o'x\\", &SearchQuery::new(text, options))
    }

    #[test]
    fn sql_scopes_the_root_and_widens_the_name_filter() {
        let head =
            "SELECT System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:C:\\Users\\o''x'";
        assert_eq!(
            sql_for("Rep'", GlobScope::Name),
            format!("{head} AND System.FileName LIKE '%rep''%'")
        );
        assert_eq!(
            sql_for("a?c*", GlobScope::Name),
            format!("{head} AND System.FileName LIKE 'a%c%'")
        );
        assert_eq!(sql_for("", GlobScope::Name), head);
        assert_eq!(sql_for("a/*.md", GlobScope::RelativePath), head);
    }

    #[test]
    fn scope_url_uses_forward_slashes_and_a_trailing_slash() {
        assert_eq!(scope_url("C:\\Users\\x"), "file:///C:/Users/x/");
        assert_eq!(scope_url("D:\\"), "file:///D:/");
    }
}
