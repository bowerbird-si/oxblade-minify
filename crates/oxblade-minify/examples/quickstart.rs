//! Quick start: the README shows this program, and CI builds and runs it.

use oxblade_minify::document::{self, Stage};

fn main() {
    // PHP: the three middleware over one response, registered in the README's order for Laravel 11+
    let options = document::Options {
        stages: vec![Stage::Html, Stage::Css, Stage::Javascript],
        ..document::Options::default()
    };

    let page = br#"<!DOCTYPE html>
<html lang="en">
<head>
    <style>
        h1 { color: #aabbcc }
    </style>
</head>
<body>
    <h1>Title</h1>
    <!-- a comment -->
    <script>
        var a = 1;
    </script>
</body>
</html>
"#;

    let minified = document::minify(page, &options).unwrap_or_default();

    println!("{}", String::from_utf8_lossy(&minified));
}
