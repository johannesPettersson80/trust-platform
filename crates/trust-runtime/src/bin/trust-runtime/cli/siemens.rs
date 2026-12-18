#[derive(Debug, Subcommand)]
pub enum SiemensAction {
    /// Show declared tasks, calls and I/O without generating files or assessing a target.
    Plan {
        /// Project folder.
        #[arg(long)]
        project: PathBuf,
        /// Print the versioned application as JSON.
        #[arg(long)]
        json: bool,
    },
}
