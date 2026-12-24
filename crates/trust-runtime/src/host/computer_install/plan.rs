//! The commands that an install, an update and a removal run on a computer (specification 34
//! TARGET-11). Rust writes every script from validated names: a path in a script is a literal
//! that Rust checked, never one that the shell finds, and no script reads its input, so that the
//! password that `sudo` reads there is never taken for a command. Each runs under `sh -c`, so that
//! the signing-in user's own shell only starts it.

use super::files::{project_folder, PROJECTS, UNIT_FILE};
use super::target::{check_runtime_name, is_release_version, CONTROL_PORT, WEB_PORT};

/// Where the releases are unpacked, one folder for each version.
pub const RELEASES: &str = "/opt/trust/releases";

/// The command that every runtime runs: a link to the `trust-runtime` of the current release.
pub const LINK: &str = "/usr/local/bin/trust-runtime";

/// The folder in the signing-in user's home where the package and the project's files arrive,
/// made readable by that user alone and removed at the end.
#[must_use]
pub fn stage_folder(home: &str) -> String {
    format!("{}/.trust-install", home.trim_end_matches('/'))
}

/// The first project's `runtime.toml` in the stage folder; it holds the control token.
pub const STAGED_RUNTIME_TOML: &str = "runtime.toml";

/// The first project's `io.toml` in the stage folder.
pub const STAGED_IO_TOML: &str = "io.toml";

/// The unit in the stage folder.
pub const STAGED_UNIT: &str = "trust-runtime@.service";

/// `text` as one word of a POSIX shell, in single quotes.
#[must_use]
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// `script` run by `sh`, whatever the signing-in user's own shell is.
#[must_use]
pub fn posix(script: &str) -> String {
    format!("sh -c {}", shell_quote(script))
}

/// The command that makes the stage folder, readable by its user alone.
#[must_use]
pub fn prepare_stage_command(stage: &str) -> String {
    let stage = shell_quote(stage);
    posix(&format!(
        "umask 077 && mkdir -p {stage} && chmod 700 {stage}"
    ))
}

/// The command that writes its input into the file `path`, readable by its user alone.
#[must_use]
pub fn put_command(path: &str) -> String {
    posix(&format!("umask 077 && cat > {}", shell_quote(path)))
}

/// The command that prints the SHA-256 of the file `path`, as `sha256sum` does.
#[must_use]
pub fn sha256_command(path: &str) -> String {
    posix(&format!("sha256sum {}", shell_quote(path)))
}

/// The command that removes what the install put into the stage folder, `package` and the
/// project's files, and the folder when nothing else lies in it.
#[must_use]
pub fn clear_stage_command(stage: &str, package: &str) -> String {
    let mut script = String::from("rm -f --");
    for file in [package, STAGED_RUNTIME_TOML, STAGED_IO_TOML, STAGED_UNIT] {
        if !file.is_empty() && !file.contains('/') {
            script.push(' ');
            script.push_str(&shell_quote(&format!("{stage}/{file}")));
        }
    }
    script.push_str(&format!(
        "; rmdir {} 2>/dev/null || true",
        shell_quote(stage)
    ));
    posix(&script)
}

/// The command that adds the line on its input to the signing-in user's
/// `~/.ssh/authorized_keys`, unless the file holds `key`, the key's base64, already; none for a
/// `key` that is not base64.
#[must_use]
pub fn authorize_key_command(key: &str) -> Option<String> {
    let base64 = !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte));
    base64.then(|| {
        posix(&format!(
            "umask 077 && mkdir -p \"$HOME/.ssh\" && file=\"$HOME/.ssh/authorized_keys\" && \
             if [ -f \"$file\" ] && grep -qF '{key}' \"$file\"; then exit 0; fi && \
             if [ -s \"$file\" ] && [ -n \"$(tail -c 1 \"$file\")\" ]; then echo >> \"$file\"; fi && \
             cat >> \"$file\""
        ))
    })
}

/// What a computer holds of truST: the release folders, the release that the link points to,
/// each runtime with the port of its control endpoint, and the runtimes whose service runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    /// The folders of `/opt/trust/releases` named as a release, `0.46.0`. Other folders, such as
    /// those of an installation by hand, are no release of the install's.
    pub releases: Vec<String>,
    /// The release whose `trust-runtime` the link points to.
    pub current: Option<String>,
    /// Whether `/usr/local/bin/trust-runtime` is there and is not the link to a release: a
    /// `trust-runtime` that these tools did not install, such as one installed by hand, which the
    /// install and the update refuse to put a link over.
    pub installed_otherwise: bool,
    /// The runtimes, the folders of `/var/opt/trust` that hold a `runtime.toml`, each with the
    /// port of its `tls://` or `tcp://` control endpoint when it names one.
    pub runtimes: Vec<(String, Option<u16>)>,
    /// The runtimes whose service runs: an update stops and starts these and no other.
    pub active: Vec<String>,
    /// The runtimes, each with the port of its `[runtime.web] listen` when it names one.
    pub web: Vec<(String, Option<u16>)>,
}

/// The command, run as root, that prints the inventory: sections that start with `@`. It reads
/// and changes nothing else.
pub const INVENTORY_COMMAND: &str = "\
echo @releases
ls -1 /opt/trust/releases 2>/dev/null
echo @link
if [ -L /usr/local/bin/trust-runtime ]; then readlink /usr/local/bin/trust-runtime
elif [ -e /usr/local/bin/trust-runtime ]; then echo /usr/local/bin/trust-runtime; fi
echo @runtimes
for folder in /var/opt/trust/*/; do
  if [ -f \"${folder}runtime.toml\" ]; then
    name=${folder%/}; name=${name##*/}
    endpoint=$(grep -m1 -E '^[[:space:]]*endpoint[[:space:]]*=' \"${folder}runtime.toml\")
    echo \"$name $endpoint\"
  fi
done
echo @active
systemctl list-units --plain --no-legend --state=active 'trust-runtime@*' 2>/dev/null
echo @web
for folder in /var/opt/trust/*/; do
  if [ -f \"${folder}runtime.toml\" ]; then
    name=${folder%/}; name=${name##*/}
    listen=$(awk '/^[[:space:]]*\\[/ { web = ($0 ~ /^[[:space:]]*\\[runtime\\.web\\][[:space:]]*$/) }; web && /^[[:space:]]*listen[[:space:]]*=/ { print; exit }' \"${folder}runtime.toml\")
    echo \"$name $listen\"
  fi
done
echo @end
";

impl Inventory {
    /// Reads the output of [`INVENTORY_COMMAND`]. A name that is no release version or no
    /// runtime name is left out, so that no script names it.
    #[must_use]
    pub fn parse(output: &str) -> Self {
        let mut inventory = Self::default();
        let mut section = "";
        for line in output.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('@') {
                section = name;
                continue;
            }
            if line.is_empty() {
                continue;
            }
            match section {
                "releases" if is_release_version(line) => {
                    inventory.releases.push(line.to_string());
                }
                // The link's target, or the path itself for a file that is no link.
                "link" => {
                    inventory.current = line
                        .strip_prefix(RELEASES)
                        .and_then(|rest| rest.strip_prefix('/'))
                        .and_then(|rest| rest.strip_suffix("/trust-runtime"))
                        .filter(|version| is_release_version(version))
                        .map(str::to_string);
                    inventory.installed_otherwise = inventory.current.is_none();
                }
                "runtimes" => {
                    let (name, endpoint) = line.split_once(' ').unwrap_or((line, ""));
                    if check_runtime_name(name).is_ok() {
                        inventory
                            .runtimes
                            .push((name.to_string(), endpoint_port(endpoint)));
                    }
                }
                "web" => {
                    let (name, listen) = line.split_once(' ').unwrap_or((line, ""));
                    if check_runtime_name(name).is_ok() {
                        inventory.web.push((name.to_string(), listen_port(listen)));
                    }
                }
                "active" => {
                    // `trust-runtime@plc.service loaded active running truST runtime plc`
                    let unit = line.split_whitespace().next().unwrap_or("");
                    if let Some(name) = unit
                        .strip_prefix("trust-runtime@")
                        .and_then(|rest| rest.strip_suffix(".service"))
                        .filter(|name| check_runtime_name(name).is_ok())
                    {
                        inventory.active.push(name.to_string());
                    }
                }
                _ => {}
            }
        }
        inventory
            .releases
            .sort_by_key(|release| version_key(release));
        inventory
    }

    /// Whether a runtime of this name is installed.
    #[must_use]
    pub fn has_runtime(&self, name: &str) -> bool {
        self.runtimes.iter().any(|(runtime, _)| runtime == name)
    }

    /// The port of a new runtime's control endpoint: 9901 for the first runtime of the computer,
    /// otherwise the lowest port above it that no runtime names.
    #[must_use]
    pub fn next_port(&self) -> u16 {
        let taken: Vec<u16> = self.runtimes.iter().filter_map(|(_, port)| *port).collect();
        (CONTROL_PORT..=u16::MAX)
            .find(|port| !taken.contains(port))
            .unwrap_or(CONTROL_PORT)
    }

    /// The port of a new runtime's web interface: 8080 for the first runtime of the computer,
    /// otherwise the lowest port above it that no runtime names in its `[runtime.web] listen`. A
    /// runtime that names none listens on 8080, the default, so it takes 8080.
    #[must_use]
    pub fn next_web_port(&self) -> u16 {
        let taken: Vec<u16> = self
            .runtimes
            .iter()
            .map(|(runtime, _)| {
                self.web
                    .iter()
                    .find(|(name, _)| name == runtime)
                    .and_then(|(_, port)| *port)
                    .unwrap_or(WEB_PORT)
            })
            .collect();
        (WEB_PORT..=u16::MAX)
            .find(|port| !taken.contains(port))
            .unwrap_or(WEB_PORT)
    }
}

/// The port of a line `listen = "0.0.0.0:8080"`: the digits after the last colon.
fn listen_port(line: &str) -> Option<u16> {
    let value = line.split_once('=')?.1.trim().trim_matches(['"', '\'']);
    value.rsplit_once(':')?.1.parse().ok()
}

/// The port of a line `endpoint = "tls://0.0.0.0:9901"`: the digits after the last colon of a
/// `tls://` or `tcp://` endpoint.
fn endpoint_port(line: &str) -> Option<u16> {
    let value = line.split_once('=')?.1.trim().trim_matches(['"', '\'']);
    let rest = value
        .strip_prefix("tls://")
        .or_else(|| value.strip_prefix("tcp://"))?;
    rest.rsplit_once(':')?.1.parse().ok()
}

/// A release version's numbers for ordering: `0.46.0` before `0.100.0`.
fn version_key(version: &str) -> Vec<u64> {
    version
        .split(|character: char| !character.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// The script, run as root, that installs the release `version` from `package` in `stage` and
/// prepares the service. Unless the release is in place, it unpacks it into a new folder beside
/// the others, checks that its `trust-runtime --version` prints `trust-runtime <version>`, and
/// only then moves it into place; when it prints anything else, the script removes the new
/// folder, writes what it printed on its error output and exits with [`VERSION_STATUS`]. With
/// `link`, it points the link at the release: an install does, an update switches it with
/// [`switch_script`]. It makes the user `trust` with the groups of the serial ports and GPIO lines
/// where they exist, the projects' folder, and the unit. A release belongs to root, whoever packed
/// the package: `/opt/trust` and its releases' folder are made root's with mode `0755`, also where
/// they were made by hand, and the package is unpacked with `umask 022` and without its owners and
/// modes, so that no other user can change the runtime that the services run.
///
/// # Panics
///
/// A `version` that [`is_release_version`] refuses: the caller checks it first.
#[must_use]
pub fn install_software_script(version: &str, package: &str, stage: &str, link: bool) -> String {
    assert!(is_release_version(version), "a checked release version");
    let release = shell_quote(&format!("{RELEASES}/{version}"));
    let unpacking = shell_quote(&format!("{RELEASES}/.{version}.new"));
    let package = shell_quote(&format!("{stage}/{package}"));
    let unit = shell_quote(&format!("{stage}/{STAGED_UNIT}"));
    let expected = shell_quote(&format!("trust-runtime {version}"));
    let link = if link {
        format!("ln -sfn {release}/trust-runtime {LINK}\n")
    } else {
        String::new()
    };
    format!(
        "set -eu\n\
         umask 022\n\
         install -d -o root -g root -m 0755 /opt/trust {RELEASES}\n\
         if [ ! -x {release}/trust-runtime ]; then\n\
         \x20 rm -rf -- {unpacking}\n\
         \x20 mkdir -p {unpacking}\n\
         \x20 tar --no-same-owner --no-same-permissions -xzf {package} -C {unpacking}\n\
         \x20 printed=$({unpacking}/trust-runtime --version 2>&1 || true)\n\
         \x20 if [ \"$printed\" != {expected} ]; then\n\
         \x20   rm -rf -- {unpacking}\n\
         \x20   printf '%s\\n' \"$printed\" >&2\n\
         \x20   exit {VERSION_STATUS}\n\
         \x20 fi\n\
         \x20 mv -- {unpacking} {release}\n\
         fi\n\
         {link}\
         if ! getent passwd trust >/dev/null; then\n\
         \x20 useradd --system --user-group --home-dir {PROJECTS} --no-create-home \
         --shell \"$(command -v nologin || echo /bin/false)\" trust\n\
         fi\n\
         for group in dialout gpio; do\n\
         \x20 if getent group \"$group\" >/dev/null; then usermod -a -G \"$group\" trust; fi\n\
         done\n\
         install -d -o trust -g trust -m 0750 {PROJECTS}\n\
         install -m 0644 {unit} {UNIT_FILE}\n\
         systemctl daemon-reload\n"
    )
}

/// The exit status of [`install_software_script`] for a package that holds another version.
pub const VERSION_STATUS: u32 = 4;

/// The script, run as root, that writes the first project of `runtime` from the files in
/// `stage`, readable by the group `trust`, and refuses a runtime of that name that exists.
///
/// # Panics
///
/// A `runtime` that [`check_runtime_name`] refuses: the caller checks it first.
#[must_use]
pub fn create_project_script(runtime: &str, stage: &str) -> String {
    assert!(
        check_runtime_name(runtime).is_ok(),
        "a checked runtime name"
    );
    let project = shell_quote(&project_folder(runtime));
    let runtime_toml = shell_quote(&format!("{stage}/{STAGED_RUNTIME_TOML}"));
    let io_toml = shell_quote(&format!("{stage}/{STAGED_IO_TOML}"));
    format!(
        "set -eu\n\
         if [ -e {project} ]; then echo \"exists\"; exit 3; fi\n\
         install -d -o trust -g trust -m 0750 {project}\n\
         install -o trust -g trust -m 0640 {runtime_toml} {project}/runtime.toml\n\
         install -o trust -g trust -m 0640 {io_toml} {project}/io.toml\n"
    )
}

/// The exit status of [`create_project_script`] for a runtime of that name that exists.
pub const EXISTS_STATUS: u32 = 3;

/// The command, run as root, that makes the runtime's certificate as the user `trust` for the
/// computer's addresses (specification 11 §6.8.0b); its last line is the certificate's SHA-256.
#[must_use]
pub fn certificate_command(runtime: &str, addresses: &[std::net::IpAddr]) -> String {
    assert!(
        check_runtime_name(runtime).is_ok(),
        "a checked runtime name"
    );
    let mut command = format!(
        "runuser -u trust -- {LINK} tls generate --project {}",
        shell_quote(&project_folder(runtime))
    );
    for address in addresses {
        command.push_str(&format!(" --address {address}"));
    }
    command
}

/// The command, run as root, that starts the service of `runtime` now and at each boot.
#[must_use]
pub fn start_command(runtime: &str) -> String {
    assert!(
        check_runtime_name(runtime).is_ok(),
        "a checked runtime name"
    );
    format!("systemctl enable --now trust-runtime@{runtime}.service")
}

/// The command, run as root, that prints the last 20 lines of the journal of `runtime`'s service.
#[must_use]
pub fn journal_command(runtime: &str) -> String {
    assert!(
        check_runtime_name(runtime).is_ok(),
        "a checked runtime name"
    );
    format!("journalctl -u trust-runtime@{runtime}.service -n 20 --no-pager")
}

/// The command, run as root, that asks `runtime` for its `status` on the computer, as the user
/// `trust`, through its project's endpoint file (specification 11 §6.8.0a and §6.8.0b).
#[must_use]
pub fn local_status_command(runtime: &str) -> String {
    assert!(
        check_runtime_name(runtime).is_ok(),
        "a checked runtime name"
    );
    format!(
        "runuser -u trust -- {LINK} ctl --project {} status",
        shell_quote(&project_folder(runtime))
    )
}

/// The script, run as root, of an update's switch: it stops the services of `runtimes`, the
/// runtimes whose service runs, points the link at the release `to`, and starts those services
/// again. The same script with the releases swapped goes back.
#[must_use]
pub fn switch_script(to: &str, runtimes: &[String]) -> String {
    assert!(is_release_version(to), "a checked release version");
    let release = shell_quote(&format!("{RELEASES}/{to}"));
    let units: Vec<String> = runtimes
        .iter()
        .filter(|runtime| check_runtime_name(runtime).is_ok())
        .map(|runtime| format!("trust-runtime@{runtime}.service"))
        .collect();
    let units = units.join(" ");
    let mut script = String::from("set -eu\n");
    if !units.is_empty() {
        script.push_str(&format!("systemctl stop {units}\n"));
    }
    script.push_str(&format!("ln -sfn {release}/trust-runtime {LINK}\n"));
    if !units.is_empty() {
        script.push_str(&format!("systemctl start {units}\n"));
    }
    script
}

/// The script, run as root, that removes the releases older than the two newest that an update
/// keeps: the newest release and the one before it.
#[must_use]
pub fn prune_script(inventory: &Inventory, keep: &[&str]) -> String {
    let mut script = String::from("set -eu\n");
    for release in &inventory.releases {
        if !keep.contains(&release.as_str()) && is_release_version(release) {
            script.push_str(&format!(
                "rm -rf -- {}\n",
                shell_quote(&format!("{RELEASES}/{release}"))
            ));
        }
    }
    script
}

/// The script, run as root, of a removal: it stops and disables every runtime, removes the unit,
/// the install's releases and the link, and with `delete_projects` the projects, their retained
/// values and the user `trust`. Only paths that Rust checked are removed, and a `trust-runtime`
/// that the install did not put there stays.
#[must_use]
pub fn remove_script(inventory: &Inventory, delete_projects: bool) -> String {
    let mut script = String::from("set -eu\n");
    for (runtime, _) in &inventory.runtimes {
        if check_runtime_name(runtime).is_ok() {
            script.push_str(&format!(
                "systemctl disable --now trust-runtime@{runtime}.service || true\n"
            ));
            // One that ended with a fault would stay in systemd's list of failed units.
            script.push_str(&format!(
                "systemctl reset-failed trust-runtime@{runtime}.service 2>/dev/null || true\n"
            ));
        }
    }
    script.push_str(&format!("rm -f -- {UNIT_FILE}\nsystemctl daemon-reload\n"));
    if inventory.current.is_some() {
        script.push_str(&format!("if [ -L {LINK} ]; then rm -f -- {LINK}; fi\n"));
    }
    for release in &inventory.releases {
        if is_release_version(release) {
            script.push_str(&format!(
                "rm -rf -- {}\n",
                shell_quote(&format!("{RELEASES}/{release}"))
            ));
        }
    }
    script.push_str(&format!(
        "rmdir {RELEASES} /opt/trust 2>/dev/null || true\n"
    ));
    if delete_projects {
        script.push_str(&format!("rm -rf -- {PROJECTS}\n"));
        script.push_str("if getent passwd trust >/dev/null; then userdel trust; fi\n");
        script.push_str("if getent group trust >/dev/null; then groupdel trust; fi\n");
    }
    script
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
