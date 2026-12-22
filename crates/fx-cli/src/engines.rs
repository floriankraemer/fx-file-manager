//! `fx engines`: the compiled-in search engines and what each one can do for a folder.

use fx_app::format_age_long;
use fx_search::{Availability, EngineRegistry, SearchEngine};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(clap::Args)]
pub(crate) struct EnginesArgs {
    /// Folder to check each engine against.
    #[arg(default_value = ".")]
    path: PathBuf,
}

pub(crate) fn run(args: &EnginesArgs) -> Result<(), Box<dyn std::error::Error>> {
    crate::remote::reject("engines", &[args.path.as_path()])?;
    let root = std::fs::canonicalize(&args.path).unwrap_or_else(|_| args.path.clone());
    println!("{:<16} {:<6} STATE", "ENGINE", "KIND");
    let registry = EngineRegistry::default_engines();
    for engine in registry.engines() {
        println!("{}", row(engine, &root));
    }
    Ok(())
}

fn row(engine: &dyn SearchEngine, root: &Path) -> String {
    let kind = if engine.capabilities().live {
        "live"
    } else {
        "index"
    };
    let state = availability_text(&engine.availability(root), SystemTime::now());
    format!("{:<16} {kind:<6} {state}", engine.id())
}

pub(crate) fn availability_text(availability: &Availability, now: SystemTime) -> String {
    match availability {
        Availability::Ready { index_as_of: None } => "ready".to_owned(),
        Availability::Ready {
            index_as_of: Some(as_of),
        } => format!("ready, {}", age_text(*as_of, now)),
        Availability::NotCovered => "does not index this folder".to_owned(),
        Availability::Unavailable(reason) => format!("unavailable: {reason}"),
    }
}

/// `updated 2 minutes ago`
pub(crate) fn age_text(as_of: SystemTime, now: SystemTime) -> String {
    let age = now.duration_since(as_of).unwrap_or_default();
    format!("updated {} ago", format_age_long(age))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn availability_reads_as_one_phrase() {
        let now = SystemTime::now();
        let ready = Availability::Ready { index_as_of: None };
        assert_eq!(availability_text(&ready, now), "ready");
        let aged = Availability::Ready {
            index_as_of: Some(now - Duration::from_secs(120)),
        };
        assert_eq!(
            availability_text(&aged, now),
            "ready, updated 2 minutes ago"
        );
        let down = Availability::Unavailable("not running".into());
        assert_eq!(availability_text(&down, now), "unavailable: not running");
    }
}
