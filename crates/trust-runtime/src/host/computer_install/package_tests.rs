//! Specification 34 TARGET-11, "What is installed": the package of the computer's platform,
//! checked against the release's `SHA256SUMS` before it is sent. The sums are `sha256sum`'s of
//! the test bytes, worked out by hand.

use super::*;

const BYTES: &[u8] = b"truST package for the tests";
const SUM: &str = "50773f0fb5e4c5f11f194f14aad2dacac2c577343adc094e3f7d1939332c4a96";
const OTHER: &str = "1613ba692e199cf9e584794e56943f5857f7d95d346848bfe68ace0701a34fcf";
const PACKAGE: &str = "trust-runtime-linux-armhf.tar.gz";

/// A folder of the test's own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = trust_test_support::unique_temp_path(&format!("trust-package-{name}"));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_package_from_a_file_is_checked_against_the_sums_beside_it() {
    // `--from`: the release's `SHA256SUMS` lies beside the file and lists its sum, with the
    // folder the release job kept it in. Catches a file sent unchecked.
    let folder = Folder::new("from");
    let file = folder.0.join(PACKAGE);
    std::fs::write(&file, BYTES).unwrap();
    std::fs::write(folder.0.join(SUMS), format!("{SUM}  dist/{PACKAGE}\n")).unwrap();
    assert_eq!(
        from_file(&file, Platform::LinuxArmhf, "bbb.local", "0.46.0"),
        Ok(Package {
            file: file.clone(),
            name: String::from(PACKAGE),
            sha256: String::from(SUM),
            size: 27,
        })
    );
    std::fs::write(folder.0.join(SUMS), format!("{OTHER}  {PACKAGE}\n")).unwrap();
    assert_eq!(
        from_file(&file, Platform::LinuxArmhf, "bbb.local", "0.46.0"),
        Err(format!(
            "The package {PACKAGE} is not the one of the release: its SHA-256 is {SUM}, and the \
             release lists {OTHER}. Try again."
        ))
    );
    std::fs::write(
        folder.0.join(SUMS),
        format!("{SUM}  trust-runtime-linux-x64.tar.gz\n"),
    )
    .unwrap();
    assert_eq!(
        from_file(&file, Platform::LinuxArmhf, "bbb.local", "0.46.0"),
        Err(format!(
            "The release of truST 0.46.0 has no package {PACKAGE} for this computer."
        ))
    );
}

#[test]
fn a_package_of_another_platform_is_refused_by_its_name() {
    let folder = Folder::new("platform");
    let file = folder.0.join("trust-runtime-linux-x64.tar.gz");
    std::fs::write(&file, BYTES).unwrap();
    assert_eq!(
        from_file(&file, Platform::LinuxArmhf, "bbb.local", "0.46.0"),
        Err(format!(
            "bbb.local needs the package {PACKAGE}, not trust-runtime-linux-x64.tar.gz."
        ))
    );
}

#[test]
fn a_package_downloaded_before_is_used_again_without_the_network() {
    // `packages/v<version>/` of truST's data folder keeps the package with the release's sums;
    // an install from a computer that has gone offline since then still works. The address
    // below answers nothing, so a download would fail.
    let data = Folder::new("data");
    let folder = packages_folder(&data.0, "0.46.0");
    assert!(folder.ends_with("packages/v0.46.0"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(PACKAGE), BYTES).unwrap();
    std::fs::write(folder.join(SUMS), format!("{SUM}  {PACKAGE}\n")).unwrap();
    let mut reported = Vec::new();
    let package = download(
        &data.0,
        "http://127.0.0.1:9/",
        "0.46.0",
        Platform::LinuxArmhf,
        &mut |bytes, total| reported.push((bytes, total)),
    )
    .unwrap();
    assert_eq!(package.sha256, SUM);
    assert_eq!(reported, [(27, Some(27))]);
}

#[test]
fn a_download_is_checked_kept_with_its_sums_and_refused_when_it_differs() {
    // Catches a download kept when its sum differs, and a partial file left behind.
    let data = Folder::new("download");
    let (base, server) = serve(vec![
        (
            format!("/v0.46.0/{SUMS}"),
            format!("{SUM}  dist/{PACKAGE}\n").into_bytes(),
        ),
        (format!("/v0.46.0/{PACKAGE}"), BYTES.to_vec()),
        (
            format!("/v0.47.0/{SUMS}"),
            format!("{OTHER}  {PACKAGE}\n").into_bytes(),
        ),
        (format!("/v0.47.0/{PACKAGE}"), BYTES.to_vec()),
    ]);
    let package = download(
        &data.0,
        &base,
        "0.46.0",
        Platform::LinuxArmhf,
        &mut |_, _| {},
    )
    .unwrap();
    let folder = packages_folder(&data.0, "0.46.0");
    assert_eq!(package.file, folder.join(PACKAGE));
    assert_eq!(std::fs::read(&package.file).unwrap(), BYTES);
    assert_eq!(
        std::fs::read_to_string(folder.join(SUMS)).unwrap(),
        format!("{SUM}  dist/{PACKAGE}\n")
    );
    assert_eq!(
        download(
            &data.0,
            &base,
            "0.47.0",
            Platform::LinuxArmhf,
            &mut |_, _| {}
        ),
        Err(format!(
            "The package {PACKAGE} is not the one of the release: its SHA-256 is {SUM}, and the \
             release lists {OTHER}. Try again."
        ))
    );
    let left: Vec<_> = std::fs::read_dir(packages_folder(&data.0, "0.47.0"))
        .unwrap()
        .collect();
    assert!(left.is_empty(), "nothing is kept of a refused download");
    drop(server);
}

/// A server of `files` by their paths, at `http://127.0.0.1:<port>/`, until the test ends.
fn serve(files: Vec<(String, Vec<u8>)>) -> (String, std::thread::JoinHandle<()>) {
    let server = tiny_http::Server::http("127.0.0.1:0").expect("a server");
    let port = server.server_addr().to_ip().expect("an address").port();
    let handle = std::thread::spawn(move || {
        for _ in 0..4 {
            let Ok(request) = server.recv() else {
                return;
            };
            let found = files
                .iter()
                .find(|(path, _)| *path == request.url())
                .map(|(_, bytes)| bytes.clone());
            let _ = match found {
                Some(bytes) => request.respond(tiny_http::Response::from_data(bytes)),
                None => request.respond(tiny_http::Response::empty(404)),
            };
        }
    });
    (format!("http://127.0.0.1:{port}/"), handle)
}
