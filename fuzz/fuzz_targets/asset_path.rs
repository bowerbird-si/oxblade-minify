//! The asset route's file logic on random request paths (`assets::serve`): no panic, and only a
//! `.css` or `.js` file inside the storage directory is ever served.
//!
//! The input is the path the route would decode the request to. The application directory is built
//! once, with a stylesheet outside the storage directory, symlinks that leave it, loop and dangle,
//! a directory named like a stylesheet, and files of other kinds.

#![no_main]

use std::path::PathBuf;
use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use oxblade_minify::assets::{AssetSettings, Served, serve};

/// The files inside the storage directory, by content: each says which file it is. Two symlinks
/// serve a file of this list again: `css/link.css` is `css/target.css`, and `link-dir` is `css`.
const INSIDE: [(&str, &[u8], bool); 11] = [
    ("css/app.css", b"body{color:red}\n", false),
    ("css/nested/theme.css", b"/* nested */\n", false),
    ("css/target.css", b"/* target */\n", false),
    ("css/with space.css", b"/* space */\n", false),
    ("css/%2e.css", b"/* percent */\n", false),
    ("css/dir.css/inner.css", b"/* inner */\n", false),
    ("UPPER.CSS", b"/* upper */\n", false),
    ("app.Js", b"/* mixed */\n", true),
    (".css", b"/* dotfile */\n", false),
    ("js/app.js", b"var a=1;\n", true),
    ("js/with-semicolon.js", b"var a = 1\nvar b = 2\n", true),
];

fuzz_target!(|data: &[u8]| {
    let base = application();
    let file = String::from_utf8_lossy(data);
    let settings = AssetSettings {
        storage: "resources",
        max_bytes: u64::MAX,
        minify: false,
        obfuscate: false,
        insert_semicolon_css: false,
        insert_semicolon_js: false,
    };

    let Ok(Served::Content { bytes, javascript }) = serve(base, &file, &settings) else {
        return;
    };

    let served = INSIDE.iter().find(|(_, content, _)| *content == bytes).unwrap_or_else(|| {
        panic!("{file:?} is served with {} bytes that belong to no file inside the storage directory", bytes.len())
    });

    assert_eq!(served.2, javascript, "{file:?}: the content type follows the file that is served");
});

/// The application directory, built once for the process.
fn application() -> &'static std::path::Path {
    static BASE: OnceLock<PathBuf> = OnceLock::new();

    BASE.get_or_init(|| {
        let base = std::env::temp_dir().join(format!("oxblade-minify-fuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        for (path, content, _) in INSIDE {
            let full = base.join("resources").join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, content).unwrap();
        }

        // outside the storage directory
        std::fs::create_dir_all(base.join("secret")).unwrap();
        std::fs::write(base.join("secret/secret.css"), b"/* secret */\n").unwrap();

        // inside it, but of no served kind
        for (path, content) in [
            ("resources/notes.txt", &b"not an asset"[..]),
            ("resources/views/page.blade.php", b"<html>view</html>"),
            ("resources/css/no-extension", b"/* none */"),
            ("resources/css/trailing-dot.", b"/* dot */"),
            ("resources/css/app.css.bak", b"/* bak */"),
            ("resources/archive.css.zip", b"PK not a stylesheet"),
        ] {
            let full = base.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, content).unwrap();
        }

        // symlinks: one to a file inside, one to a directory inside, the others out, around or nowhere
        for (link, target) in [
            ("resources/css/link.css", "target.css"),
            ("resources/link-dir", "css"),
            ("resources/css/escape.css", "../../secret/secret.css"),
            ("resources/css/loop.css", "loop.css"),
            ("resources/css/dangling.css", "missing.css"),
            ("resources/css/link.txt", "../../secret/secret.css"),
        ] {
            std::os::unix::fs::symlink(target, base.join(link)).unwrap();
        }

        base
    })
}
