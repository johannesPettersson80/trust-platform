/// What `firmware` does (specification 34 TARGET-04).
#[derive(Debug, Subcommand)]
pub enum FirmwareAction {
    /// Install truST's firmware on a chip on USB through the chip's own boot loader: the first
    /// install, which needs no truST on the chip. Later updates go over the control connection
    /// (`trust-runtime ctl firmware`).
    Install {
        /// The chip: `esp32c6`.
        #[arg(long, value_parser = ["esp32c6"])]
        chip: String,
        /// The chip's USB serial port; found by the chip's USB identity when it is the only one.
        #[arg(long)]
        port: Option<String>,
        /// What the chip is called in its network: up to 32 letters, digits and hyphens.
        #[arg(long)]
        name: Option<String>,
        /// The Wi-Fi network that the chip joins. The password is asked for; it stays empty for an
        /// open network. The chip gets a control token with it, which every later connection needs.
        #[arg(long, value_name = "SSID")]
        wifi: Option<String>,
        /// A firmware folder for this chip, with `bootloader.bin`, `partitions.bin` and
        /// `firmware.bin`. Without it, the firmware that came with this truST is installed.
        folder: Option<PathBuf>,
        /// Also erase the chip's device settings, `device.toml`, and its pairings, so that it boots
        /// without a control token, without pairing tokens and without a network: the way back to a
        /// chip whose control token is lost. It needs the chip on USB, as every first install does.
        #[arg(long)]
        reset_settings: bool,
        /// Report each step as a line of JSON.
        #[arg(long)]
        json: bool,
    },
}
