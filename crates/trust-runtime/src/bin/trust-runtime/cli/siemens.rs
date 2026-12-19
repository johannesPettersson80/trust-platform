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
    /// Check external SCL function, organization and data blocks together, offline.
    Check {
        /// UTF-8 external source files.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Print diagnostic locations as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Write an unqualified SCL draft for manual review.
    Export {
        /// Project folder with runtime.toml.
        #[arg(long)]
        project: PathBuf,
        /// New directory outside the project.
        #[arg(long)]
        out: PathBuf,
        /// Explicitly request an offline draft. No TIA validation is implied.
        #[arg(long, required = true)]
        draft: bool,
        /// Print an export summary as JSON.
        #[arg(long)]
        json: bool,
    },
}
