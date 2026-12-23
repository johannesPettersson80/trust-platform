//! Specification 52 RC-64: each path of the web IDE and the ADS setup page answers its own file.

use super::TEXTS;

fn file(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/web/ui")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn each_path_has_the_text_of_its_file() {
    // Catches a row of the table with another row's file, a style sheet whose parts are missing or out
    // of order, and a build that writes another text than it read.
    let joined = |folder: &str, parts: std::ops::RangeInclusive<u32>| -> Vec<u8> {
        parts
            .flat_map(|part| file(&format!("chunks/{folder}-css/{folder}-{part:02}.css")))
            .collect()
    };
    for (path, text) in TEXTS {
        let expected = match *path {
            "/setup/ads.css" => file("ads_setup.css"),
            "/setup/ads.js" => file("ads_setup.js"),
            "/ide/base.css" => joined("base", 1..=1),
            "/ide/ide.css" => joined("ide", 1..=9),
            path => file(path.strip_prefix("/ide/").expect("a file of the web IDE")),
        };
        assert!(text.bytes() == expected, "{path} answers another text");
    }
}
