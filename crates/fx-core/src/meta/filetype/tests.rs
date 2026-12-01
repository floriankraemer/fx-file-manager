use super::*;

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn dirs(root: &Path) -> XdgDirs {
    XdgDirs {
        data: vec![root.join("home"), root.join("sys")],
        config: vec![root.join("config")],
    }
}

#[cfg(unix)]
fn env(pairs: &[(&str, &str)]) -> XdgDirs {
    XdgDirs::from_env(|name| {
        pairs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| OsString::from(v))
    })
}

#[cfg(unix)]
fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[cfg(unix)]
#[test]
fn defaults_follow_home_and_empty_variables_are_unset() {
    let got = env(&[("HOME", "/h"), ("XDG_DATA_HOME", "")]);
    assert_eq!(
        got.data,
        paths(&["/h/.local/share", "/usr/local/share", "/usr/share"])
    );
    assert_eq!(got.config, paths(&["/h/.config", "/etc/xdg"]));
}

#[cfg(unix)]
#[test]
fn variables_replace_the_defaults_and_no_home_adds_nothing() {
    let got = env(&[("XDG_DATA_DIRS", "/a:/b"), ("XDG_CONFIG_HOME", "/c")]);
    assert_eq!(got.data, paths(&["/a", "/b"]));
    assert_eq!(got.config, paths(&["/c", "/etc/xdg"]));
}

#[test]
fn globs_prefer_weight_then_length_and_respect_case() {
    let globs = Globs::parse(
        "# comment\n50:text/plain:*.txt\n60:text/heavy:*.txt\nbad:x/y:*.z\n50:x/short:*.gz\n\
         50:x/tar:*.tar.gz\n50:text/x-make:makefile\n50:text/x-c++:*.C:cs\n50:only/two",
    );
    assert_eq!(globs.mime_for("a.TXT"), Some("text/heavy"));
    assert_eq!(globs.mime_for("a.tar.gz"), Some("x/tar"));
    assert_eq!(globs.mime_for("a.gz"), Some("x/short"));
    assert_eq!(globs.mime_for("Makefile"), Some("text/x-make"));
    assert_eq!(globs.mime_for("a.C"), Some("text/x-c++"));
    assert_eq!(globs.mime_for("a.c"), None);
    assert_eq!(globs.mime_for("makefile.bak"), None);
    assert_eq!(globs.mime_for("a.z"), None);
}

#[test]
fn globs_of_all_data_dirs_are_joined_and_missing_files_are_fine() {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "sys/mime/globs2", "50:text/plain:*.txt\n");
    assert_eq!(
        dirs(root.path()).globs().mime_for("a.txt"),
        Some("text/plain")
    );
    assert_eq!(XdgDirs::default().globs().mime_for("a.txt"), None);
}

#[test]
fn descriptions_are_translated_with_an_english_fallback() {
    let root = tempfile::tempdir().unwrap();
    put(
        root.path(),
        "sys/mime/text/x-sh.xml",
        "<mime-type><comment>Shell &lt;script&gt; &amp; co</comment>\
         <comment xml:lang=\"de\">Skript</comment></mime-type>",
    );
    let dirs = dirs(root.path());
    assert_eq!(
        dirs.description("text/x-sh", "de").as_deref(),
        Some("Skript")
    );
    assert_eq!(
        dirs.description("text/x-sh", "fr").as_deref(),
        Some("Shell <script> & co")
    );
    assert_eq!(dirs.description("text/none", "en"), None);
}

#[test]
fn a_description_without_a_comment_or_outside_the_database_is_none() {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "sys/mime/a/b.xml", "<comment></comment>");
    put(root.path(), "sys/mime/a/c.xml", "<comment>open");
    put(root.path(), "sys/secret.xml", "<comment>secret</comment>");
    let dirs = dirs(root.path());
    assert_eq!(dirs.description("a/b", "en"), None);
    assert_eq!(dirs.description("a/c", "en"), None);
    assert_eq!(dirs.description("../secret", "en"), None);
    let absolute = root.path().join("sys/secret");
    assert_eq!(dirs.description(absolute.to_str().unwrap(), "en"), None);
}

fn app(name: &str) -> String {
    format!("[Desktop Entry]\nName={name}\nName[de]={name} DE\n[Other]\nName=no\n")
}

#[test]
fn the_users_choice_beats_the_cache_and_skips_missing_apps() {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "sys/applications/vim.desktop", &app("Vim"));
    put(root.path(), "sys/applications/ed.desktop", &app("Ed"));
    put(
        root.path(),
        "sys/applications/mimeinfo.cache",
        "[MIME Cache]\ntext/plain=ed.desktop;\n",
    );
    let dirs = dirs(root.path());
    assert_eq!(dirs.default_app("text/plain", "en").as_deref(), Some("Ed"));
    put(
        root.path(),
        "config/mimeapps.list",
        "[Added Associations]\ntext/plain=ed.desktop\n[Default Applications]\n\
         text/plain = gone.desktop;vim.desktop;\n",
    );
    assert_eq!(dirs.default_app("text/plain", "en").as_deref(), Some("Vim"));
    assert_eq!(
        dirs.default_app("text/plain", "de").as_deref(),
        Some("Vim DE")
    );
}

#[test]
fn no_association_or_a_path_as_id_gives_no_app() {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "sys/evil.desktop", &app("Evil"));
    // The folder must exist for `../` to resolve, so only the check keeps the app out.
    put(root.path(), "sys/applications/other.desktop", &app("Other"));
    put(
        root.path(),
        "config/mimeapps.list",
        "[Default Applications]\ntext/plain=../evil.desktop;\ntext/empty=\n\
         [Other]\nimage/png=x.desktop\n",
    );
    let dirs = dirs(root.path());
    for mime in ["text/plain", "text/empty", "image/png"] {
        assert_eq!(dirs.default_app(mime, "en"), None, "{mime}");
    }
}
