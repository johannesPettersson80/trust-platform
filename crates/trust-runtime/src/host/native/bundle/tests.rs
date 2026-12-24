//! The toolchain bundle of specification 44 §4.6: its manifest and check, and its install from a
//! file and from a release.

use std::path::{Path, PathBuf};

use super::super::toolchain::MACRO_LIBRARY;
use super::pack::{pack, rust_parts};
use super::*;

/// A new, empty folder of its own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = trust_test_support::unique_temp_path(&format!(
            "trust-bundle-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        std::fs::create_dir_all(&path).expect("a test folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The files of a small bundle: a compiler and a library's `LIBRARY`.
const FILES: [(&str, &str); 2] = [
    ("bin/rustc", "#!/bin/sh\necho rustc 1.99.0\n"),
    (
        "lib/riscv32imac-unknown-none-elf/LIBRARY",
        "trust-plc-lib 9.9.9\n",
    ),
];

/// The manifest of [`FILES`] for truST `version` on `platform`.
fn manifest(sources: &Path, version: &str, platform: &str) -> Manifest {
    Manifest {
        format: MANIFEST_FORMAT,
        trust: version.to_string(),
        platform: platform.to_string(),
        rustc: String::from("1.99.0"),
        program_library: String::from("trust-plc-lib 9.9.9"),
        targets: vec![String::from("riscv32imac-unknown-none-elf")],
        files: FILES
            .iter()
            .map(|(path, _)| {
                let (sha256, bytes) = file_sha256(&sources.join(path)).expect("a source");
                ManifestFile {
                    path: (*path).to_string(),
                    bytes,
                    sha256,
                    executable: path.starts_with("bin/"),
                }
            })
            .collect(),
    }
}

/// The sources of [`FILES`] in `folder/sources`, by their paths in the bundle.
fn sources(folder: &Path) -> (PathBuf, Vec<(String, PathBuf)>) {
    let root = folder.join("sources");
    let parts = FILES
        .iter()
        .map(|(path, text)| {
            let source = root.join(path);
            std::fs::create_dir_all(source.parent().expect("a parent")).expect("a folder");
            std::fs::write(&source, text).expect("a source");
            ((*path).to_string(), source)
        })
        .collect();
    (root, parts)
}

/// A bundle archive of [`FILES`] whose manifest is `manifest` with `change` applied.
fn archive(folder: &Path, name: &str, change: impl FnOnce(&mut Manifest)) -> (PathBuf, Manifest) {
    let (root, parts) = sources(folder);
    let mut manifest = manifest(&root, "9.9.9", "linux-x64");
    change(&mut manifest);
    let archive = folder.join(name);
    pack(&manifest, &parts, &archive).expect("the archive is packed");
    (archive, manifest)
}

/// The events of an install of `archive`, a small one, into `installed`.
fn told(archive: &Path, installed: &Path) -> [Progress; 4] {
    let total = std::fs::metadata(archive).expect("the archive").len();
    [
        Progress::Unpack { bytes: 0, total },
        Progress::Unpack {
            bytes: total,
            total,
        },
        Progress::Verify,
        Progress::Installed {
            folder: installed.to_path_buf(),
        },
    ]
}

fn installer(folder: &Path) -> Installer {
    Installer {
        toolchains: folder.join("toolchains"),
        version: String::from("9.9.9"),
        platform: String::from("linux-x64"),
    }
}

/// The folders an install leaves in `toolchains/`, without the lock file.
fn left(installer: &Installer) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(&installer.toolchains)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name != ".lock")
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Specification 44 §4.6: a bundle file installs into `toolchains/<version>/` after its files are
/// checked against its manifest, the compiler marked executable; a second install finds it in place
/// and does nothing. Catches an install that skips the check, puts the bundle elsewhere than where
/// the tools look, leaves the compiler unrunnable, or unpacks the archive again for every build.
#[test]
fn a_bundle_installs_from_a_file_and_holds_what_its_manifest_names() {
    let folder = Folder::new("install");
    let (archive, packed) = archive(&folder.0, "bundle.tar.gz", |_| {});
    let installer = installer(&folder.0);
    let mut events = Vec::new();
    let installed = installer
        .install_file(&archive, &mut |event| events.push(event))
        .expect("the bundle installs");
    assert_eq!(installed, folder.0.join("toolchains/9.9.9"));
    assert_eq!(events, told(&archive, &installed));
    assert_eq!(verify(&installed).expect("the bundle checks"), packed);
    assert_eq!(
        std::fs::read_to_string(installed.join("lib/riscv32imac-unknown-none-elf/LIBRARY"))
            .expect("LIBRARY"),
        "trust-plc-lib 9.9.9\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(installed.join("bin/rustc"))
            .expect("rustc")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
    }
    assert_eq!(left(&installer), ["9.9.9"]);

    let mut again = Vec::new();
    installer
        .install_file(&archive, &mut |event| again.push(event))
        .expect("the bundle is in place");
    assert_eq!(again, [Progress::Installed { folder: installed }]);
}

/// Specification 44 §4.6: a bundle a file of which is not the one its manifest names, one with a
/// file its manifest does not list, one of another platform, one of another manifest format, and
/// one with a path outside the bundle are refused, and none leaves a folder behind. Catches an
/// install that trusts the archive, keeps a half-checked bundle where the tools would use it, or
/// writes outside its folder.
#[test]
fn a_bundle_that_is_not_what_it_says_installs_nothing() {
    let folder = Folder::new("refused");
    let installer = installer(&folder.0);
    let refused = |archive: &Path, reason: &str| {
        let error = installer
            .install_file(archive, &mut |_| {})
            .expect_err("the bundle is refused");
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(left(&installer), Vec::<String>::new(), "{reason}");
    };

    let (changed, _) = archive(&folder.0, "changed.tar.gz", |manifest| {
        manifest.files[0].sha256 = "00".repeat(32);
    });
    refused(&changed, "is not the file the manifest names");

    let (extra, _) = archive(&folder.0, "extra.tar.gz", |manifest| {
        manifest.files.pop();
    });
    refused(&extra, "is not in the manifest");

    let (windows, _) = archive(&folder.0, "windows.tar.gz", |manifest| {
        manifest.platform = String::from("win32-x64");
    });
    refused(
        &windows,
        "the bundle is truST 9.9.9 for win32-x64, this is truST 9.9.9 on linux-x64",
    );

    let (format, _) = archive(&folder.0, "format.tar.gz", |manifest| {
        manifest.format = 2;
    });
    refused(&format, "has format 2, this release reads 1");

    let outside = folder.0.join("outside.tar.gz");
    {
        let file = std::fs::File::create(&outside).expect("the archive");
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            file,
            flate2::Compression::default(),
        ));
        let mut header = tar::Header::new_old();
        header.as_old_mut().name[..9].copy_from_slice(b"../escape");
        header.set_size(1);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        tar.append(&header, &b"x"[..]).expect("the entry");
        tar.into_inner()
            .and_then(flate2::write::GzEncoder::finish)
            .expect("the archive is written");
    }
    refused(&outside, "holds a path outside the bundle");
    assert!(!folder.0.join("escape").exists());
}

/// A server of `files` by their paths below `/`, for `requests` requests, at `http://<address>/`.
fn serve(files: Vec<(String, Vec<u8>)>, requests: usize) -> (String, std::thread::JoinHandle<()>) {
    let server = tiny_http::Server::http("127.0.0.1:0").expect("a server");
    let port = server.server_addr().to_ip().expect("an address").port();
    let handle = std::thread::spawn(move || {
        for _ in 0..requests {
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

/// Specification 44 §4.6: the bundle of `v<version>` is downloaded beside the release's
/// `SHA256SUMS`, whose lines name each asset with the folder the release job kept it in, installed
/// when its SHA-256 is the one the sums list, and refused when it is not or when the sums list no
/// bundle of the platform; a refused download leaves no partial file. Catches a download installed
/// unchecked, the sums of another file taken, a bundle the release lists under a folder not found,
/// and partial files left to fill the data folder.
#[test]
fn a_release_bundle_is_checked_against_the_release_sums() {
    let folder = Folder::new("download");
    let (archive, _) = archive(&folder.0, "bundle.tar.gz", |_| {});
    let bytes = std::fs::read(&archive).expect("the archive");
    let (sha256, length) = file_sha256(&archive).expect("its SHA-256");
    let name = archive_name("linux-x64");

    let wrong = Installer {
        toolchains: folder.0.join("wrong"),
        ..installer(&folder.0)
    };
    let (base, server) = serve(
        vec![
            (
                String::from("/v9.9.9/SHA256SUMS"),
                format!("{}  {name}\n", "11".repeat(32)).into_bytes(),
            ),
            (format!("/v9.9.9/{name}"), bytes.clone()),
        ],
        2,
    );
    let error = wrong
        .download(&base, &mut |_| {})
        .expect_err("another SHA-256 is refused");
    assert!(
        error.to_string().contains(&format!(
            "has the SHA-256 {sha256}, the release lists {}",
            "11".repeat(32)
        )),
        "{error}"
    );
    server.join().expect("the server");
    assert_eq!(left(&wrong), Vec::<String>::new());

    let unlisted = Installer {
        toolchains: folder.0.join("unlisted"),
        ..installer(&folder.0)
    };
    let (base, server) = serve(
        vec![(
            String::from("/v9.9.9/SHA256SUMS"),
            format!("{sha256}  trust-toolchain-win32-x64.tar.gz\n").into_bytes(),
        )],
        1,
    );
    let error = unlisted
        .download(&base, &mut |_| {})
        .expect_err("a release without the bundle is refused");
    assert!(
        error
            .to_string()
            .contains("the release v9.9.9 lists no trust-toolchain-linux-x64.tar.gz"),
        "{error}"
    );
    server.join().expect("the server");

    let installer = installer(&folder.0);
    let (base, server) = serve(
        vec![
            (
                String::from("/v9.9.9/SHA256SUMS"),
                format!(
                    "{}  runtime-artifacts/other.tar.gz\n{sha256}  toolchain-artifacts/{name}\n",
                    "22".repeat(32)
                )
                .into_bytes(),
            ),
            (format!("/v9.9.9/{name}"), bytes),
        ],
        2,
    );
    let mut events = Vec::new();
    let installed = installer
        .download(&base, &mut |event| events.push(event))
        .expect("the bundle downloads and installs");
    server.join().expect("the server");
    assert_eq!(installed, folder.0.join("toolchains/9.9.9"));
    assert_eq!(
        events.last(),
        Some(&Progress::Installed {
            folder: installed.clone()
        })
    );
    assert!(events.contains(&Progress::Download {
        bytes: length,
        total: Some(length)
    }));
    assert!(verify(&installed).is_ok());
    assert_eq!(left(&installer), ["9.9.9"]);
}

/// Specification 44 §4.6, `--carried`: what the extension runs when a project opens installs the
/// bundle beside the tools, and nothing for tools that carry none. Catches an opened project that
/// starts a download of about 200 MB, or that fails for a development checkout.
#[test]
fn an_opened_project_installs_only_the_bundle_that_the_tools_carry() {
    let folder = Folder::new("carried");
    let tools = folder.0.join("bin");
    std::fs::create_dir_all(&tools).expect("the tools' folder");
    let installer = installer(&folder.0);
    for beside in [None, Some(tools.as_path())] {
        let mut events = Vec::new();
        let installed = installer
            .install_carried(beside, &mut |event| events.push(event))
            .expect("nothing to do is no failure");
        assert_eq!((installed, events), (None, Vec::new()));
        assert!(!installer.toolchains.exists(), "nothing is written");
    }
    let name = archive_name("linux-x64");
    archive(&folder.0, &format!("bin/{name}"), |_| {});
    let installed = installer
        .install_carried(Some(&tools), &mut |_| {})
        .expect("the carried bundle installs");
    assert_eq!(installed, Some(folder.0.join("toolchains/9.9.9")));
}

/// Specification 44 §4.6: an install removes what a stopped one left, here one of the background
/// whose window was closed, and keeps the bundles of other versions. Catches 700 MB that stay in the
/// user's data folder for ever each time that happens.
#[test]
fn an_install_removes_what_a_stopped_one_left() {
    let folder = Folder::new("leftovers");
    let (archive, _) = archive(&folder.0, "bundle.tar.gz", |_| {});
    let installer = installer(&folder.0);
    let unfinished = installer.toolchains.join(".9.9.8.4711.new/bin");
    std::fs::create_dir_all(&unfinished).expect("an unfinished folder");
    std::fs::write(unfinished.join("rustc"), "half").expect("half a compiler");
    std::fs::write(
        installer
            .toolchains
            .join(".trust-toolchain-linux-x64.tar.gz.4711.part"),
        "half",
    )
    .expect("half a download");
    std::fs::create_dir_all(installer.toolchains.join("9.9.8/bin")).expect("another version");
    installer
        .install_file(&archive, &mut |_| {})
        .expect("the bundle installs");
    assert_eq!(left(&installer), ["9.9.8", "9.9.9"]);
}

/// Specification 44 §4.6: the VS Code extension carries its platform's bundle beside its tools, and
/// the install takes that file with no download; tools that carry none download the release's
/// bundle. Catches tools that download although they carry the bundle (no server answers the
/// first install), and tools that need the carried file to install at all.
#[test]
fn a_bundle_beside_the_tools_installs_without_a_download() {
    let folder = Folder::new("beside");
    let tools = folder.0.join("bin");
    std::fs::create_dir_all(&tools).expect("the tools' folder");
    let name = archive_name("linux-x64");
    let (archive, packed) = archive(&folder.0, &format!("bin/{name}"), |_| {});

    let carried = installer(&folder.0);
    let mut events = Vec::new();
    let installed = carried
        .install(Some(&tools), "http://127.0.0.1:9/", &mut |event| {
            events.push(event);
        })
        .expect("the carried bundle installs");
    assert_eq!(installed, folder.0.join("toolchains/9.9.9"));
    assert_eq!(events, told(&archive, &installed));
    assert_eq!(verify(&installed).expect("the bundle checks"), packed);

    let downloading = Installer {
        toolchains: folder.0.join("downloaded"),
        ..installer(&folder.0)
    };
    let (sha256, _) = file_sha256(&archive).expect("its SHA-256");
    let (base, server) = serve(
        vec![
            (
                String::from("/v9.9.9/SHA256SUMS"),
                format!("{sha256}  {name}\n").into_bytes(),
            ),
            (
                format!("/v9.9.9/{name}"),
                std::fs::read(&archive).expect("the archive"),
            ),
        ],
        2,
    );
    let downloaded = downloading
        .install(Some(&folder.0.join("no-bundle")), &base, &mut |_| {})
        .expect("tools without a bundle download it");
    server.join().expect("the server");
    assert_eq!(downloaded, folder.0.join("downloaded/9.9.9"));
}

#[test]
fn a_folder_with_the_sdk_gives_the_bundle_what_rust_pous_build_with() {
    // Specification 48 RU-74, RU-75: cargo from the compiler's own folder, the SDK's macro library,
    // and every file of `sdk/` and `vendor/`, each at its path in the bundle. Catches a part left
    // out, without which a computer without Rust cannot build a project with Rust POUs, and a file
    // named by its place on this computer instead of its path in the bundle. Without the macro
    // library the bundle is refused, naming it.
    let folder = Folder::new("rust-parts");
    let sysroot = folder.0.join("sysroot");
    let toolchain = folder.0.join("toolchain");
    let cargo = format!("bin/cargo{}", std::env::consts::EXE_SUFFIX);
    let macros = format!("macros/{MACRO_LIBRARY}");
    let mut wanted = vec![
        (cargo.clone(), sysroot.join(&cargo)),
        (macros.clone(), toolchain.join(&macros)),
    ];
    for path in [
        "sdk/trust-plc/Cargo.toml",
        "sdk/trust-plc/src/lib.rs",
        "vendor/build-scripts.toml",
        "vendor/libm/Cargo.toml",
    ] {
        wanted.push((path.to_string(), toolchain.join(path)));
    }
    for (path, source) in &wanted {
        std::fs::create_dir_all(source.parent().expect("a folder")).expect("the folder");
        std::fs::write(source, path).expect("the file");
    }
    let mut parts = rust_parts(&toolchain, &sysroot).expect("the parts");
    parts.sort();
    wanted.sort();
    assert_eq!(parts, wanted);
    std::fs::remove_file(toolchain.join(&macros)).expect("the macro library removed");
    let refused = rust_parts(&toolchain, &sysroot)
        .expect_err("a folder without the macro library is refused")
        .to_string();
    assert!(refused.contains(MACRO_LIBRARY), "{refused}");
}

/// Specification 11, 6.9.6: both requests of a release download offer the hybrid post-quantum key
/// exchange X25519MLKEM768 first, then X25519, secp256r1 and secp384r1. The download's first
/// request, that of the release's `SHA256SUMS`, and the request of the bundle's file, which comes
/// once the sums are read, each go to a listener that records its ClientHello. Catches either
/// request made with ureq's own TLS settings, which take rustls's ring provider in a process that
/// installed none, and so offer X25519, secp256r1 and secp384r1 only.
#[test]
fn a_release_download_offers_the_hybrid_post_quantum_key_exchange_first() {
    use crate::security::client_hello_recorder::{ClientHelloRecorder, OFFERED_GROUPS};

    let folder = Folder::new("post-quantum");
    let recorder = ClientHelloRecorder::start();
    installer(&folder.0)
        .download(&format!("https://{}/", recorder.address()), &mut |_| {})
        .expect_err("the listener answers nothing");
    assert_eq!(recorder.offered(), OFFERED_GROUPS, "the release's sums");

    let recorder = ClientHelloRecorder::start();
    super::install::fetch_file(
        &format!("https://{}/v9.9.9/bundle.tar.gz", recorder.address()),
        &folder.0.join("bundle.tar.gz"),
        &mut |_| {},
    )
    .expect_err("the listener answers nothing");
    assert_eq!(recorder.offered(), OFFERED_GROUPS, "the bundle's file");
}

/// Specification 44 §4.6 and specification 24: each computer that the release builds tools for
/// names its platform as the release's assets do, 32-bit ARM Linux `linux-armhf`, and any other
/// computer none. Wrong behaviour caught: the tools on 32-bit ARM Linux naming no platform, so
/// that they neither write linux-armhf's bundle nor install it ("the release builds no toolchain
/// for this computer's platform"), or naming one whose bundle another computer's compiler holds.
#[test]
fn each_computer_of_the_release_names_its_platform() {
    let computers = [
        ("linux", "x86_64", "linux-x64"),
        ("linux", "aarch64", "linux-arm64"),
        ("linux", "arm", "linux-armhf"),
        ("macos", "x86_64", "darwin-x64"),
        ("macos", "aarch64", "darwin-arm64"),
        ("windows", "x86_64", "win32-x64"),
    ];
    for (os, arch, platform) in computers {
        assert_eq!(
            platform_of(os, arch).map(|platform| platform.name),
            Some(platform),
            "{os} on {arch}"
        );
    }
    let others = [
        ("linux", "riscv64"),
        ("linux", "x86"),
        ("macos", "arm"),
        ("windows", "arm"),
        ("windows", "aarch64"),
    ];
    for (os, arch) in others {
        assert!(platform_of(os, arch).is_none(), "{os} on {arch}");
    }
}

/// Specification 44 §4.6: each platform's bundle carries the compiler of rustup's toolchain for
/// that platform's computers, which `rustc -vV` names as its host. Wrong behaviour caught: a
/// platform whose bundle accepts another computer's compiler, such as linux-armhf's taking the
/// x86-64 compiler of the linux-x64 runner that writes it, so that no ARMv7 computer can run it.
#[test]
fn each_platforms_bundle_carries_the_compiler_of_its_own_computers() {
    let hosts = [
        ("linux-x64", "x86_64-unknown-linux-gnu"),
        ("linux-arm64", "aarch64-unknown-linux-gnu"),
        ("linux-armhf", "armv7-unknown-linux-gnueabihf"),
        ("darwin-x64", "x86_64-apple-darwin"),
        ("darwin-arm64", "aarch64-apple-darwin"),
        ("win32-x64", "x86_64-pc-windows-msvc"),
    ];
    let found: Vec<(&str, &str)> = PLATFORMS
        .iter()
        .map(|platform| (platform.name, platform.compiler_host))
        .collect();
    assert_eq!(found, hosts);
}

/// Specification 44 §4.6: `trust-runtime toolchain bundle` refuses a folder whose compiler is one
/// for another platform's computers, naming both hosts, and writes no archive; with the compiler
/// of its own platform it goes on to the folder's parts. Wrong behaviour caught: linux-armhf's
/// bundle, written on a linux-x64 runner, packing the runner's own x86-64 compiler when the folder
/// links it instead of rustup's ARMv7 one, which installs and passes its manifest's check but
/// cannot run on an ARMv7 computer.
#[cfg(unix)]
#[test]
fn a_folder_with_another_computers_compiler_writes_no_bundle() {
    use std::os::unix::fs::PermissionsExt;

    let Some(this) = this_platform() else {
        return;
    };
    let other = if this.compiler_host == "armv7-unknown-linux-gnueabihf" {
        "x86_64-unknown-linux-gnu"
    } else {
        "armv7-unknown-linux-gnueabihf"
    };
    let folder = Folder::new("other-compiler");
    let rustc = folder.0.join("bin").join("rustc");
    let archive = folder.0.join("bundle.tar.gz");
    let write_rustc = |host: &str| {
        std::fs::create_dir_all(rustc.parent().expect("bin")).expect("bin");
        let sysroot = folder.0.join("sysroot");
        std::fs::write(
            &rustc,
            format!(
                "#!/bin/sh\nif [ \"$1\" = --print ]; then echo '{}'; else printf 'rustc 1.99.0\\n\
                 binary: rustc\\nhost: {host}\\nrelease: 1.99.0\\n'; fi\n",
                sysroot.display()
            ),
        )
        .expect("the compiler");
        std::fs::set_permissions(&rustc, std::fs::Permissions::from_mode(0o755))
            .expect("an executable compiler");
    };

    write_rustc(other);
    let refused = write_bundle(&folder.0, &archive).expect_err("another computer's compiler");
    assert_eq!(
        refused.to_string(),
        NativeError::Toolchain(format!(
            "{} is a compiler for {other}; the bundle of {} carries one for {}",
            rustc.display(),
            this.name,
            this.compiler_host
        ))
        .to_string()
    );
    assert!(!archive.exists(), "no archive is written");

    write_rustc(this.compiler_host);
    let next =
        write_bundle(&folder.0, &archive).expect_err("a folder without the compiler's parts");
    assert!(
        !next.to_string().contains("is a compiler for"),
        "its own platform's compiler passes the check: {next}"
    );
}
