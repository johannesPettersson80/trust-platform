#[derive(Debug, Subcommand)]
pub enum SiemensAction {
    /// Preview declared calls, I/O and scheduling against an optional inventory. Writes no files.
    Plan {
        /// Project folder.
        #[arg(long)]
        project: PathBuf,
        /// Read proposed or observed scheduling properties from this JSON file.
        #[arg(long)]
        target: Option<PathBuf>,
        /// Print the versioned application as JSON.
        #[arg(long)]
        json: bool,
    },
}
