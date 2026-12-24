//! The source that `Open program` opens (specification 25 §5.12).

use std::fs;

use super::main_source;

/// The `main.st` of the `src` folder in any letter case, else the first source there by name. Wrong behaviour caught:
/// a file that is no source, a folder that is called like one, a source outside `src`, and a project whose
/// sources have other names and that opens nothing.
#[test]
fn the_source_that_shows_what_a_project_runs() {
    let project = trust_test_support::unique_temp_path("main-source");
    let src = project.join("src");
    fs::create_dir_all(src.join("a.st")).expect("a folder with the name of a source");
    fs::write(project.join("main.st"), "").expect("a source outside src");
    fs::write(src.join("README.md"), "").expect("no source");
    assert_eq!(main_source(&project), None);
    for (new, shown) in [
        ("pumps.st", "pumps.st"),
        ("Config.ST", "Config.ST"),
        ("Main.st", "Main.st"),
        ("belt.st", "Main.st"),
    ] {
        fs::write(src.join(new), "").expect("a source");
        assert_eq!(main_source(&project), Some(src.join(shown)), "after {new}");
    }
    assert_eq!(main_source(&project.join("missing")), None);
    fs::remove_dir_all(&project).expect("removed");
}
