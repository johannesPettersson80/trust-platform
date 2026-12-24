//! The tools' side of an install on this computer (specification 34 TARGET-11): truST's data
//! folder with its own key, its known hosts and its known runtimes, the package of this release,
//! and the runtime's answer over its pinned `tls://` endpoint.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use trust_runtime_client::{known_runtimes, ControlClient, ControlEndpoint};

use super::facts::Platform;
use super::flow::Tools;
use super::known_hosts;
use super::package::{self, Package};
use super::remote::Credential;
use super::ssh;
use crate::control::endpoint::generate_control_token;
use crate::native::bundle::{data_folder, RELEASES, TRUST_VERSION};

/// How long the tools wait for one `status` answer of the runtime, its connection included. The
/// install asks once a second until its own limit, `READY_WITHIN`.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// The tools of this computer, in truST's data folder.
pub struct SystemTools {
    data_folder: PathBuf,
    key: Option<PathBuf>,
    from: Option<PathBuf>,
    started: Instant,
    warnings: Vec<String>,
}

impl SystemTools {
    /// The tools in the user's data folder, with the key file of `--key` and the package file of
    /// `--from`.
    ///
    /// # Errors
    ///
    /// The user has no data folder: no `HOME` (`LOCALAPPDATA` on Windows).
    pub fn new(key: Option<PathBuf>, from: Option<PathBuf>) -> Result<Self, String> {
        let folder = data_folder()
            .ok_or_else(|| String::from("This computer has no folder for your data."))?;
        Ok(Self::in_folder(folder, key, from))
    }

    /// The tools in `data_folder`.
    #[must_use]
    pub fn in_folder(data_folder: PathBuf, key: Option<PathBuf>, from: Option<PathBuf>) -> Self {
        Self {
            data_folder,
            key,
            from,
            started: Instant::now(),
            warnings: Vec::new(),
        }
    }

    /// What the tools could not do without failing the operation, each in words, from the oldest:
    /// a known runtimes file that could not be written.
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    fn known_runtimes_file(&self) -> PathBuf {
        self.data_folder.join(known_runtimes::FILE)
    }
}

impl Tools for SystemTools {
    fn version(&self) -> String {
        String::from(TRUST_VERSION)
    }

    fn known_hosts(&self) -> PathBuf {
        known_hosts::known_hosts_file(&self.data_folder)
    }

    fn keys(&mut self) -> Vec<Credential> {
        sign_in_keys(self.key.as_deref(), &ssh::own_key_file(&self.data_folder))
    }

    fn own_public_key(&mut self) -> Result<String, String> {
        ssh::own_key(&self.data_folder).map(|key| key.public)
    }

    fn this_computer(&self) -> String {
        crate::control::fleet_handlers::host::host_name()
    }

    fn package(
        &mut self,
        platform: Platform,
        computer: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Package, String> {
        let version = self.version();
        match &self.from {
            Some(file) => package::from_file(file, platform, computer, &version),
            None => package::download(&self.data_folder, RELEASES, &version, platform, progress),
        }
    }

    fn token(&mut self) -> Result<String, String> {
        generate_control_token().map_err(|error| error.to_string())
    }

    fn answers(&mut self, endpoint: &str, cert_sha256: &str, token: &str) -> bool {
        let Some(endpoint) = ControlEndpoint::parse(endpoint) else {
            return false;
        };
        ControlClient::connect_pinned(&endpoint, Some(token), ANSWER_WITHIN, cert_sha256)
            .and_then(|mut client| client.request("status", None))
            .is_ok()
    }

    fn trust_runtime(&mut self, endpoint: &str, cert_sha256: &str) {
        let file = self.known_runtimes_file();
        if let Err(error) = known_runtimes::record(&file, endpoint, cert_sha256) {
            self.warnings.push(format!(
                "truST could not write {} ({error}). The first connection to {endpoint} asks \
                 whether you trust its certificate; its SHA-256 is {cert_sha256}.",
                file.display()
            ));
        }
    }

    fn forget_computer(&mut self, computer: &str) {
        let file = self.known_runtimes_file();
        if let Err(error) = known_runtimes::forget_computer(&file, computer) {
            self.warnings.push(format!(
                "truST could not write {} ({error}). Remove the lines of {computer} from it.",
                file.display()
            ));
        }
    }

    fn now(&mut self) -> Duration {
        self.started.elapsed()
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// The keys that sign in before a password is asked for, in this order (specification 34
/// TARGET-11, "Signing in"): the file of `--key`, truST's own key `own_key` when it exists, and
/// the keys of the user's SSH agent.
fn sign_in_keys(key: Option<&Path>, own_key: &Path) -> Vec<Credential> {
    key.map(Path::to_path_buf)
        .into_iter()
        .chain(own_key.is_file().then(|| own_key.to_path_buf()))
        .map(Credential::KeyFile)
        .chain([Credential::Agent])
        .collect()
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
