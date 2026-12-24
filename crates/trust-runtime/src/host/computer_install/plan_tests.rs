//! Specification 34 TARGET-11: the scripts that an install, an update and a removal run on a
//! computer, with the paths, ports and steps the specification names.

use super::*;

const STAGE: &str = "/home/debian/.trust-install";

fn inventory(releases: &[&str], runtimes: &[(&str, Option<u16>)]) -> Inventory {
    Inventory {
        releases: releases.iter().map(|release| release.to_string()).collect(),
        current: releases.last().map(|release| release.to_string()),
        installed_otherwise: false,
        runtimes: runtimes
            .iter()
            .map(|(name, port)| (name.to_string(), *port))
            .collect(),
        active: runtimes.iter().map(|(name, _)| name.to_string()).collect(),
        web: Vec::new(),
    }
}

#[test]
fn the_inventory_reads_the_releases_the_link_and_each_runtimes_port() {
    // An installation by hand (install-on-target.md) keeps `releases/runtime` and
    // `releases/runtime-<version>`: they are no release of the install's, so no script may
    // remove them. Catches an inventory that takes every folder, or a port read from the wrong
    // place of the line.
    let output = "@releases\n0.46.0\n0.45.0\nruntime\nruntime-0.44.0\n\
                  @link\n/opt/trust/releases/0.46.0/trust-runtime\n\
                  @runtimes\nplc endpoint = \"tls://0.0.0.0:9901\"\n\
                  line2 endpoint='tls://0.0.0.0:9902'\nold \nbad;name x\n\
                  @active\ntrust-runtime@plc.service loaded active running truST runtime plc\n\
                  trust-runtime@bad;name.service loaded active running x\n\
                  @web\nplc listen = \"0.0.0.0:8080\"\nline2   listen='0.0.0.0:8085'\nold\n@end\n";
    let read = Inventory::parse(output);
    assert_eq!(read.releases, ["0.45.0", "0.46.0"]);
    assert_eq!(read.current.as_deref(), Some("0.46.0"));
    assert!(!read.installed_otherwise);
    assert_eq!(
        read.runtimes,
        [
            (String::from("plc"), Some(9901)),
            (String::from("line2"), Some(9902)),
            (String::from("old"), None),
        ]
    );
    assert!(read.has_runtime("plc"));
    assert!(!read.has_runtime("line3"));
    // An update stops and starts only the runtimes whose service runs.
    assert_eq!(read.active, ["plc"]);
    assert_eq!(
        read.web,
        [
            (String::from("plc"), Some(8080)),
            (String::from("line2"), Some(8085)),
            (String::from("old"), None),
        ]
    );
}

#[test]
fn the_inventory_reads_the_ports_of_a_runtime_that_listens_on_every_ipv6_address() {
    // TARGET-11, "Reaching the runtime": a runtime installed at an IPv6 address listens at
    // `tls://[::]:9901` and `[::]:8080`, and the next install on the computer counts those ports
    // as taken: 9902 and 8081. Catches a port read that stops at a colon of `[::]`, which would
    // give the next runtime 9901 and 8080 again, so that it could not start.
    let read = Inventory::parse(
        "@releases\n0.46.0\n@link\n/opt/trust/releases/0.46.0/trust-runtime\n\
         @runtimes\nplc endpoint = \"tls://[::]:9901\"\n@active\n\
         @web\nplc listen = \"[::]:8080\"\n@end\n",
    );
    assert_eq!(read.runtimes, [(String::from("plc"), Some(9901))]);
    assert_eq!(read.web, [(String::from("plc"), Some(8080))]);
    assert_eq!(read.next_port(), 9902);
    assert_eq!(read.next_web_port(), 8081);
}

#[test]
fn a_trust_runtime_that_is_no_link_to_a_release_was_installed_otherwise() {
    // TARGET-11, "The package": the link is `/usr/local/bin/trust-runtime` to a release's
    // `trust-runtime`; anything else there was not installed by these tools. The inventory prints
    // the link's target, or the path itself for a file that is no link (G553 lane F's board: a
    // binary copied there by hand beside `releases/runtime`). Catches an inventory that takes a
    // file there for no truST, so that the install puts its link over it.
    let read = |link: &str| {
        Inventory::parse(&format!(
            "@releases\nruntime\n@link\n{link}\n@runtimes\n@active\n@web\n@end\n"
        ))
    };
    for link in [
        "/usr/local/bin/trust-runtime",
        "/home/debian/trust-runtime",
        "/opt/trust/releases/runtime/trust-runtime",
        "trust-runtime-0.45.0",
    ] {
        let inventory = read(link);
        assert!(inventory.installed_otherwise, "{link}");
        assert_eq!(inventory.current, None, "{link}");
        assert!(inventory.releases.is_empty(), "{link}");
    }
    let tools = read("/opt/trust/releases/0.45.0/trust-runtime");
    assert!(!tools.installed_otherwise);
    assert_eq!(tools.current.as_deref(), Some("0.45.0"));
    // Nothing at the path: no truST, and nothing to refuse.
    let none = Inventory::parse("@releases\n@link\n@runtimes\n@active\n@web\n@end\n");
    assert!(!none.installed_otherwise);
    assert_eq!(none.current, None);
}

#[test]
fn a_new_runtimes_web_interface_takes_8080_first_then_the_lowest_port_no_runtime_names() {
    // TARGET-11, "Reaching the runtime": 8080 for the computer's first runtime, then the lowest
    // port above it that no runtime names in `[runtime.web] listen`; a runtime that names none
    // listens on 8080, the default. Catches two runtimes on one web port, the second of which
    // never starts (review of #1243).
    let with_web = |runtimes: &[(&str, Option<u16>)]| Inventory {
        runtimes: runtimes
            .iter()
            .map(|(name, _)| (name.to_string(), None))
            .collect(),
        web: runtimes
            .iter()
            .map(|(name, port)| (name.to_string(), *port))
            .collect(),
        ..Inventory::default()
    };
    assert_eq!(with_web(&[]).next_web_port(), 8080);
    assert_eq!(with_web(&[("plc", None)]).next_web_port(), 8081);
    assert_eq!(with_web(&[("plc", Some(8080))]).next_web_port(), 8081);
    assert_eq!(
        with_web(&[("plc", Some(8080)), ("line3", Some(8082))]).next_web_port(),
        8081
    );
    assert_eq!(with_web(&[("plc", Some(9000))]).next_web_port(), 8080);
    // A runtime of the inventory without a line of its own in `@web` listens on 8080 as well.
    let mut older = with_web(&[("plc", Some(8081))]);
    older.runtimes.push((String::from("line2"), None));
    assert_eq!(older.next_web_port(), 8082);
}

#[test]
fn a_new_runtime_takes_9901_first_then_the_lowest_port_no_runtime_names() {
    // TARGET-11, "Reaching the runtime": 9901 for the computer's first runtime, then the lowest
    // port above it that no runtime names. A runtime without a network endpoint names none.
    // Catches two runtimes on one port, the second of which could never start.
    assert_eq!(inventory(&[], &[]).next_port(), 9901);
    assert_eq!(inventory(&[], &[("old", None)]).next_port(), 9901);
    assert_eq!(inventory(&[], &[("plc", Some(9901))]).next_port(), 9902);
    assert_eq!(
        inventory(&[], &[("plc", Some(9901)), ("line3", Some(9903))]).next_port(),
        9902
    );
}

#[test]
fn the_software_script_unpacks_links_and_prepares_the_service() {
    // TARGET-11, "What is installed" and "The service": the release in
    // `/opt/trust/releases/<version>/`, `/usr/local/bin/trust-runtime` a link to its
    // `trust-runtime`, the system user `trust` in `dialout` and `gpio` where they exist, and the
    // unit. Catches a link to another folder or a release unpacked in place of a running one.
    let script = install_software_script("0.46.0", "trust-runtime-linux-armhf.tar.gz", STAGE, true);
    for expected in [
        "set -eu",
        "if [ ! -x '/opt/trust/releases/0.46.0'/trust-runtime ]; then",
        "  tar --no-same-owner --no-same-permissions -xzf \
         '/home/debian/.trust-install/trust-runtime-linux-armhf.tar.gz' -C \
         '/opt/trust/releases/.0.46.0.new'",
        "  mv -- '/opt/trust/releases/.0.46.0.new' '/opt/trust/releases/0.46.0'",
        "ln -sfn '/opt/trust/releases/0.46.0'/trust-runtime /usr/local/bin/trust-runtime",
        "for group in dialout gpio; do",
        "install -d -o trust -g trust -m 0750 /var/opt/trust",
        "install -m 0644 '/home/debian/.trust-install/trust-runtime@.service' \
         /etc/systemd/system/trust-runtime@.service",
        "systemctl daemon-reload",
    ] {
        assert!(
            script.lines().any(|line| line == expected),
            "the script lacks `{expected}`:\n{script}"
        );
    }
    assert!(script.contains("useradd --system --user-group --home-dir /var/opt/trust"));
}

#[test]
fn a_release_belongs_to_root_whoever_packed_the_package() {
    // TARGET-11, "What is installed": a release belongs to root. The release workflow packs the
    // package on its runner, whose uid another user can have on the computer, and a computer set
    // up by hand can have an `/opt/trust` of its user's (17 December 2026, checklist G767: on the
    // BeagleBone the release came out owned by uid 1000 and writable by its group). So the script
    // sets `umask 022` and makes `/opt/trust` and `/opt/trust/releases` root's, mode 0755, before
    // it unpacks, and it unpacks without the package's owners and modes, for an install and an
    // update alike. Catches a plain `tar -xzf`, which as root keeps the archive's owners and modes,
    // and folders of another owner left as they were.
    for link in [true, false] {
        let script =
            install_software_script("0.46.0", "trust-runtime-linux-armhf.tar.gz", STAGE, link);
        let lines: Vec<&str> = script.lines().collect();
        assert_eq!(
            lines[..3],
            [
                "set -eu",
                "umask 022",
                "install -d -o root -g root -m 0755 /opt/trust /opt/trust/releases",
            ],
            "{script}"
        );
        let unpacks: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| line.contains("tar "))
            .collect();
        assert_eq!(
            unpacks,
            ["  tar --no-same-owner --no-same-permissions -xzf \
                 '/home/debian/.trust-install/trust-runtime-linux-armhf.tar.gz' -C \
                 '/opt/trust/releases/.0.46.0.new'"],
            "{script}"
        );
    }
}

#[test]
fn a_release_is_put_in_place_only_when_it_prints_the_tools_version() {
    // TARGET-11: "before the release is put in place there, its `trust-runtime --version` must
    // print `trust-runtime <version>`"; the new folder is removed and the status tells the
    // install. An update leaves the link to its switch. Catches a package of another release
    // installed under this release's name, and an update that switches the link under running
    // runtimes.
    let script =
        install_software_script("0.46.0", "trust-runtime-linux-armhf.tar.gz", STAGE, false);
    let lines: Vec<&str> = script.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.contains("--version"))
        .expect("the version is checked");
    assert_eq!(
        lines[at..at + 7],
        [
            "  printed=$('/opt/trust/releases/.0.46.0.new'/trust-runtime --version 2>&1 || true)",
            "  if [ \"$printed\" != 'trust-runtime 0.46.0' ]; then",
            "    rm -rf -- '/opt/trust/releases/.0.46.0.new'",
            "    printf '%s\\n' \"$printed\" >&2",
            "    exit 4",
            "  fi",
            "  mv -- '/opt/trust/releases/.0.46.0.new' '/opt/trust/releases/0.46.0'",
        ]
    );
    assert_eq!(VERSION_STATUS, 4);
    assert!(!script.contains("ln -sfn"));
}

#[test]
#[should_panic(expected = "a checked release version")]
fn a_version_with_shell_words_never_reaches_a_script() {
    // A version is a literal in a root script; one with `;` would run a command of its own.
    let _ = install_software_script(
        "0.46.0; reboot",
        "trust-runtime-linux-x64.tar.gz",
        STAGE,
        true,
    );
}

#[test]
fn the_project_script_refuses_a_runtime_that_exists() {
    // TARGET-11: a name that a runtime of the computer has is refused; the project belongs to
    // `trust`, readable by the group `trust`. The status 3 tells the install which reason it is.
    let script = create_project_script("plc", STAGE);
    assert_eq!(
        script.lines().nth(1),
        Some("if [ -e '/var/opt/trust/plc' ]; then echo \"exists\"; exit 3; fi")
    );
    assert!(script
        .lines()
        .any(|line| line == "install -d -o trust -g trust -m 0750 '/var/opt/trust/plc'"));
    assert!(script.lines().any(|line| line
        == "install -o trust -g trust -m 0640 '/home/debian/.trust-install/runtime.toml' \
            '/var/opt/trust/plc'/runtime.toml"));
    assert_eq!(EXISTS_STATUS, 3);
}

#[test]
fn the_certificate_is_made_by_trust_for_the_computers_address() {
    // Specification 11 §6.8.0b: `trust-runtime tls generate --project <dir> --address <ip>`,
    // here run as the user `trust`, who owns the project.
    let address: std::net::IpAddr = "192.168.7.2".parse().unwrap();
    assert_eq!(
        certificate_command("plc", &[address]),
        "runuser -u trust -- /usr/local/bin/trust-runtime tls generate --project \
         '/var/opt/trust/plc' --address 192.168.7.2"
    );
    assert_eq!(
        start_command("plc"),
        "systemctl enable --now trust-runtime@plc.service"
    );
    assert_eq!(
        journal_command("plc"),
        "journalctl -u trust-runtime@plc.service -n 20 --no-pager"
    );
    assert_eq!(
        local_status_command("plc"),
        "runuser -u trust -- /usr/local/bin/trust-runtime ctl --project '/var/opt/trust/plc' status"
    );
}

#[test]
fn an_update_stops_every_runtime_switches_the_link_and_starts_them() {
    // TARGET-11, "Update": every runtime's service stops, the link points at the new release,
    // and the services start. Going back is the same switch to the previous release.
    let runtimes = [String::from("plc"), String::from("line2")];
    assert_eq!(
        switch_script("0.46.0", &runtimes),
        "set -eu\n\
         systemctl stop trust-runtime@plc.service trust-runtime@line2.service\n\
         ln -sfn '/opt/trust/releases/0.46.0'/trust-runtime /usr/local/bin/trust-runtime\n\
         systemctl start trust-runtime@plc.service trust-runtime@line2.service\n"
    );
}

#[test]
fn an_update_keeps_the_newest_release_and_the_one_before_it() {
    // TARGET-11: "The newest release and the one before it are kept."
    let read = inventory(&["0.44.0", "0.45.0", "0.46.0"], &[]);
    assert_eq!(
        prune_script(&read, &["0.46.0", "0.45.0"]),
        "set -eu\nrm -rf -- '/opt/trust/releases/0.44.0'\n"
    );
}

#[test]
fn a_removal_keeps_the_projects_unless_asked_and_removes_only_checked_paths() {
    // TARGET-11, "Removal": every runtime stopped and disabled, the unit, the releases and the
    // link removed; the projects, their retained values and the user `trust` stay unless the
    // user chooses to delete them. Every path removed is a literal that Rust checked.
    let read = inventory(&["0.45.0", "0.46.0"], &[("plc", Some(9901))]);
    let keep = remove_script(&read, false);
    // One that ended with a fault does not stay behind in the list of failed units.
    let stopped = "systemctl disable --now trust-runtime@plc.service || true\n\
                   systemctl reset-failed trust-runtime@plc.service 2>/dev/null || true\n";
    assert!(keep.contains(stopped), "{keep}");
    assert!(keep
        .lines()
        .any(|line| line == "rm -f -- /etc/systemd/system/trust-runtime@.service"));
    assert!(keep.lines().any(|line| {
        line
        == "if [ -L /usr/local/bin/trust-runtime ]; then rm -f -- /usr/local/bin/trust-runtime; fi"
    }));
    assert!(!keep.contains("/var/opt/trust"));
    assert!(!keep.contains("userdel"));
    let removed: Vec<&str> = keep
        .lines()
        .filter_map(|line| line.strip_prefix("rm -rf -- "))
        .collect();
    assert_eq!(
        removed,
        [
            "'/opt/trust/releases/0.45.0'",
            "'/opt/trust/releases/0.46.0'"
        ]
    );
    let delete = remove_script(&read, true);
    assert!(delete
        .lines()
        .any(|line| line == "rm -rf -- /var/opt/trust"));
    assert!(delete.contains("userdel trust"));
    // TARGET-11, "The package": the removal leaves a `trust-runtime` that the install did not put
    // there. Catches a removal that deletes a binary installed by hand.
    let otherwise = Inventory {
        current: None,
        installed_otherwise: true,
        ..inventory(&[], &[])
    };
    for delete_projects in [false, true] {
        let script = remove_script(&otherwise, delete_projects);
        assert!(!script.contains("/usr/local/bin/trust-runtime"), "{script}");
    }
}

#[test]
fn a_single_quote_is_one_shell_word() {
    assert_eq!(shell_quote("it's"), "'it'\\''s'");
    assert_eq!(stage_folder("/home/debian/"), STAGE);
}

#[cfg(target_os = "linux")]
#[test]
fn every_script_is_valid_shell() {
    // `sh -n` reads a script without running it. Catches a quoting mistake in a root script,
    // which would otherwise first show on a customer's computer.
    let read = inventory(&["0.45.0", "0.46.0"], &[("plc", Some(9901))]);
    let runtimes = [String::from("plc")];
    for script in [
        install_software_script("0.46.0", "trust-runtime-linux-x64.tar.gz", STAGE, true),
        create_project_script("plc", STAGE),
        switch_script("0.46.0", &runtimes),
        prune_script(&read, &["0.46.0"]),
        remove_script(&read, true),
        String::from(INVENTORY_COMMAND),
        String::from(super::super::facts::FACTS_COMMAND),
    ] {
        let status = std::process::Command::new("sh")
            .arg("-n")
            .arg("-c")
            .arg(&script)
            .status()
            .expect("sh runs");
        assert!(status.success(), "not valid shell:\n{script}");
    }
}

/// A new folder of the test's own under the temporary folder.
#[cfg(target_os = "linux")]
fn test_folder(name: &str) -> std::path::PathBuf {
    let folder = trust_test_support::unique_temp_path(&format!("trust-plan-{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Runs `command` as the signing-in user's shell would, with `home` and `input`.
#[cfg(target_os = "linux")]
fn run(command: &str, home: &std::path::Path, input: &[u8]) -> std::process::Output {
    use std::io::Write;
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .env("HOME", home)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sh runs");
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[cfg(target_os = "linux")]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(target_os = "linux")]
#[test]
fn the_stage_folder_is_private_holds_what_was_sent_and_is_cleared() {
    // TARGET-11, "What it never does": what the install sends lies in `.trust-install/`,
    // readable by the signing-in user alone, and is removed at the end. The sum is
    // `sha256sum`'s of the bytes sent: SHA-256 of `truST package for the tests`, worked out
    // with `sha256sum`. Catches a token readable by other users, and files left behind.
    let home = test_folder("stage");
    let stage = stage_folder(home.to_str().unwrap());
    let package = "trust-runtime-linux-x64.tar.gz";
    assert!(run(&prepare_stage_command(&stage), &home, b"")
        .status
        .success());
    let file = format!("{stage}/{package}");
    assert!(
        run(&put_command(&file), &home, b"truST package for the tests")
            .status
            .success()
    );
    let token = format!("{stage}/{STAGED_RUNTIME_TOML}");
    assert!(run(&put_command(&token), &home, b"auth_token = \"x\"")
        .status
        .success());
    assert_eq!(mode(std::path::Path::new(&stage)), 0o700);
    assert_eq!(mode(std::path::Path::new(&token)), 0o600);
    let sum = run(&sha256_command(&file), &home, b"");
    assert_eq!(
        String::from_utf8(sum.stdout)
            .unwrap()
            .split_whitespace()
            .next(),
        Some("50773f0fb5e4c5f11f194f14aad2dacac2c577343adc094e3f7d1939332c4a96")
    );
    assert!(run(&clear_stage_command(&stage, package), &home, b"")
        .status
        .success());
    assert!(!std::path::Path::new(&stage).exists());
    std::fs::remove_dir(&home).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn trusts_key_is_added_once_on_a_line_of_its_own() {
    // TARGET-11: truST's key in the user's `~/.ssh/authorized_keys`; a file that does not end
    // with a newline keeps its last key whole, and a second install adds no second line.
    let home = test_folder("keys");
    let ssh = home.join(".ssh");
    std::fs::create_dir(&ssh).unwrap();
    let file = ssh.join("authorized_keys");
    std::fs::write(&file, "ssh-ed25519 AAAAothers someone").unwrap();
    let key = "AAAAC3NzaC1lZDI1NTE5AAAAIEr+Gwqou2030t8VidC5KW6QwS/Nkf0W22cbovyVL8jH";
    let line = format!("ssh-ed25519 {key} truST workstation\n");
    let command = authorize_key_command(key).expect("a base64 key");
    for _ in 0..2 {
        assert!(run(&command, &home, line.as_bytes()).status.success());
    }
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("ssh-ed25519 AAAAothers someone\n{line}")
    );
    std::fs::remove_file(&file).unwrap();
    std::fs::remove_dir(&ssh).unwrap();
    // A user without `~/.ssh` gets one readable by that user alone.
    assert!(run(&command, &home, line.as_bytes()).status.success());
    assert_eq!(mode(&ssh), 0o700);
    assert_eq!(mode(&file), 0o600);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), line);
    std::fs::remove_file(&file).unwrap();
    std::fs::remove_dir(&ssh).unwrap();
    std::fs::remove_dir(&home).unwrap();
}

#[test]
fn a_key_that_is_not_base64_gets_no_command() {
    assert_eq!(authorize_key_command("AAAA' ; reboot ; '"), None);
    assert_eq!(authorize_key_command(""), None);
}
