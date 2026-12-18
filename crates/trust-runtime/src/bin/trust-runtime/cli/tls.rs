/// What `tls` does (specification 11 6.8.0b).
#[derive(Debug, Subcommand)]
pub enum TlsAction {
    /// Make a self-signed certificate and key for a runtime's `tls://` control endpoint: a new
    /// ECDSA P-256 key and a certificate valid for ten years from the day before it is made, for
    /// the computer's host name, `localhost` and the addresses of `--address`. The files go to
    /// `<project>/.trust-runtime/tls/` as `cert.pem` and `key.pem`, the key readable by its owner
    /// alone. The certificate's SHA-256 sum is printed on a line of its own: a client pins it with
    /// `ctl --cert-sha256`.
    Generate {
        /// Project folder directory.
        #[arg(long = "project", alias = "bundle")]
        project: PathBuf,
        /// An IP address that clients reach this computer at, as a name of the certificate; give it
        /// again for each address.
        #[arg(long = "address")]
        address: Vec<String>,
        /// Replace the certificate and key that exist.
        #[arg(long)]
        force: bool,
    },
}
