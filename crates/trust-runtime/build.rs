fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "full")]
    web_files::compress();

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        println!("cargo:rustc-link-arg-bin=trust-runtime=/STACK:8388608");
    } else {
        println!("cargo:rustc-link-arg-bin=trust-runtime=-Wl,--stack,8388608");
    }
}

/// The web pages' scripts and style sheets, compressed for the program to hold (specification 52
/// RC-64).
#[cfg(feature = "full")]
mod web_files {
    use std::fs;
    use std::io::Write as _;
    use std::path::{Path, PathBuf};

    use flate2::write::GzEncoder;
    use flate2::Compression;

    /// The folder of the web pages' files.
    const PAGES: &str = "src/web/ui";
    /// The folder in it whose folders each hold the parts of one style sheet.
    const PARTS: &str = "chunks";

    /// Writes each script and style sheet of [`PAGES`] below `<OUT_DIR>/web`, at its path there with
    /// `.gz` behind it, and leaves nothing of an earlier build there, so that a file that is gone is
    /// missing. A style sheet in parts is one file, `chunks/<its folder>.css.gz`, its parts in the order
    /// of their names.
    pub fn compress() {
        println!("cargo:rerun-if-changed={PAGES}");
        let pages = Path::new(PAGES);
        let out =
            PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("web");
        if out.exists() {
            fs::remove_dir_all(&out).expect("the files of the earlier build go");
        }
        for parts in entries(&pages.join(PARTS)) {
            if !parts.is_dir() {
                continue;
            }
            let sheet = entries(&parts);
            let sheet = sheet.iter().filter(|part| is(part, "css"));
            let sheet: Vec<u8> = sheet.flat_map(|part| read(part)).collect();
            let name = below(&parts, pages).with_extension("css");
            write(&out.join(name), &sheet);
        }
        compress_folder(pages, pages, &out);
    }

    /// Compresses the scripts and style sheets of `folder` and its folders, but for [`PARTS`].
    fn compress_folder(folder: &Path, pages: &Path, out: &Path) {
        for path in entries(folder) {
            if path.is_dir() {
                if !path.ends_with(PARTS) {
                    compress_folder(&path, pages, out);
                }
            } else if is(&path, "js") || is(&path, "css") {
                write(&out.join(below(&path, pages)), &read(&path));
            }
        }
    }

    /// Whether the file `path` is of the kind `kind`, by its name.
    fn is(path: &Path, kind: &str) -> bool {
        path.extension().is_some_and(|extension| extension == kind)
    }

    /// The paths in `folder`, in the order of their names.
    fn entries(folder: &Path) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = fs::read_dir(folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
            .map(|entry| entry.expect("an entry of the folder").path())
            .collect();
        paths.sort();
        paths
    }

    fn below<'a>(path: &'a Path, pages: &Path) -> &'a Path {
        path.strip_prefix(pages)
            .expect("a path of the pages' folder")
    }

    fn read(path: &Path) -> Vec<u8> {
        fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// Writes `text`, compressed, to `path` with `.gz` behind it.
    fn write(path: &Path, text: &[u8]) {
        let mut target = path.as_os_str().to_owned();
        target.push(".gz");
        let target = PathBuf::from(target);
        fs::create_dir_all(target.parent().expect("a folder")).expect("a folder for the file");
        let mut packed = GzEncoder::new(Vec::new(), Compression::best());
        packed.write_all(text).expect("a file in memory");
        fs::write(&target, packed.finish().expect("a file in memory"))
            .unwrap_or_else(|error| panic!("{}: {error}", target.display()));
    }
}
