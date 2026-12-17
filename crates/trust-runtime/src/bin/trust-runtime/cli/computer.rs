
/// What `computer` does: install, update and remove truST on a Linux computer over SSH
/// (specification 34 TARGET-11).
#[derive(Debug, Subcommand)]
pub enum ComputerAction {
    /// Install a truST runtime on a Linux computer over SSH: the package of this release, a
    /// service that starts at boot, and the runtime's first project with a tls:// control endpoint.
    /// Prints the runtime's endpoint, certificate sum and token at the end, the token only once.
    Install {
        #[command(flatten)]
        ssh: ComputerSshArgs,
        /// The runtime's name: 1 to 32 ASCII letters, digits and underscores, beginning with a
        /// letter. It names the service instance, the project folder and the resource.
        #[arg(long, default_value = trust_runtime::computer_install::target::DEFAULT_RUNTIME)]
        name: String,
        /// The runtime package to send, `trust-runtime-<platform>.tar.gz` of this release with
        /// the release's SHA256SUMS beside it, for a computer without the internet. Without it the
        /// package is downloaded.
        #[arg(long, value_name = "PACKAGE")]
        from: Option<PathBuf>,
    },
    /// Update truST on a Linux computer over SSH to this release: every runtime of the computer
    /// switches to it and starts again, and goes back to the previous release when it does not.
    Update {
        #[command(flatten)]
        ssh: ComputerSshArgs,
        /// The runtime package to send, as for `install`.
        #[arg(long, value_name = "PACKAGE")]
        from: Option<PathBuf>,
    },
    /// Remove truST from a Linux computer over SSH: its runtimes' services and its releases. The
    /// projects and their retained values stay unless `--delete-projects` is given.
    Remove {
        #[command(flatten)]
        ssh: ComputerSshArgs,
        /// Also delete the runtimes' projects and retained values in /var/opt/trust.
        #[arg(long)]
        delete_projects: bool,
    },
}

/// The options that every `computer` action takes.
#[derive(Debug, Args)]
pub struct ComputerSshArgs {
    /// The user who signs in and the computer, with the SSH port when it is not 22.
    #[arg(long, value_name = "USER@COMPUTER[:PORT]")]
    pub ssh: String,
    /// A private key file to sign in with, tried before truST's own key and the SSH agent's keys.
    #[arg(long, value_name = "FILE")]
    pub key: Option<PathBuf>,
    /// Write each step as a JSON line on the output and read each answer as a JSON line on the
    /// input, as VS Code does.
    #[arg(long)]
    pub json: bool,
}
