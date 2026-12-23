//! `trust-runtime firmware install`: the first install of truST's firmware on a chip on USB, through
//! the chip's own boot loader (specification 34 TARGET-04). A chip that runs truST is updated over its
//! control connection instead (`trust-runtime ctl firmware`).
//!
//! A release carries the firmware folder of each such chip beside its programs, with the boot loader,
//! the partition table and the firmware image. The command writes each where the chip file's layout
//! puts it, through the ROM's download mode, and erases the boot loader's selection so that the chip
//! boots the first firmware slot. The program store, the checkpoints and the device settings are left
//! as they are, so a chip keeps its program, its retained values and its settings across a new
//! install; `--reset-settings` also erases the device settings, the way back to a chip whose control
//! token is lost.
//!
//! Then the command waits until the chip answers, and gives it the name and the Wi-Fi network that
//! the user chose ([`setup`]).

#[path = "firmware/setup.rs"]
mod setup;

use std::cell::Cell;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, bail, Context};
use dialoguer::{theme::ColorfulTheme, Password};
use espflash::connection::{Connection, Port, ResetAfterOperation, ResetBeforeOperation};
use espflash::flasher::Flasher;
use espflash::image_format::Segment;
use espflash::target::{Chip, ProgressCallbacks};
use serde_json::{json, Value};
use serialport::{SerialPortInfo, SerialPortType, UsbPortInfo};
use trust_chips::{firmware_beside, Catalog, ChipFile, FIRMWARE_FILES};
use trust_runtime::computer_install::events::Answer;

use crate::cli::FirmwareAction;
use setup::{Reached, Wishes};

/// Runs `trust-runtime firmware`.
pub fn run_firmware(action: FirmwareAction) -> anyhow::Result<()> {
    match action {
        FirmwareAction::Install {
            chip,
            port,
            name,
            wifi,
            folder,
            reset_settings,
            json,
        } => {
            let report = Report::new(json);
            let installed =
                Wishes::ask(name, wifi, |ssid| report.password(ssid)).and_then(|wishes| {
                    let port = install(&chip, port, folder, reset_settings, &report)?;
                    let reached = setup::start(&format!("serial://{port}"), &wishes, &report)?;
                    Ok((port, reached))
                });
            match &installed {
                Ok((port, reached)) => report.end(&chip, port, reached),
                // The error output says it too.
                Err(error) => report.failed(&format!("{error:#}")),
            }
            installed.map(|_| ())
        }
    }
}

/// How the command says what it does: as text for a person, or with `--json` a line of JSON for each
/// step, in the form of `trust-runtime computer install --json` (specification 34 TARGET-11).
struct Report {
    json: bool,
    /// The step that runs, which a failure names.
    step: Cell<&'static str>,
}

/// The first step: the firmware is written.
const INSTALL: &str = "install";

impl Report {
    fn new(json: bool) -> Self {
        Self {
            json,
            step: Cell::new(INSTALL),
        }
    }

    /// The step `name`, which starts now.
    fn step(&self, name: &'static str, text: &str) {
        self.step.set(name);
        self.line(
            text,
            &json!({"step": name, "state": "started", "text": text}),
        );
    }

    /// The bytes of the firmware that the chip holds so far.
    fn written(&self, bytes: usize, total: usize) {
        if self.json {
            Self::json_line(&json!({"step": INSTALL, "bytes": bytes, "total": total}));
        }
    }

    /// Asks for the password of the Wi-Fi network `ssid`; `None` when nobody answers.
    fn password(&self, ssid: &str) -> Option<String> {
        let text = format!("The password of the Wi-Fi network {ssid}");
        if self.json {
            Self::json_line(&json!({"ask": "password", "text": text}));
            let mut line = String::new();
            io::stdin().read_line(&mut line).ok()?;
            return match Answer::parse(&line) {
                Some(Answer::Password(password)) => Some(password),
                _ => None,
            };
        }
        if !(io::stdin().is_terminal() && io::stderr().is_terminal()) {
            return None;
        }
        Password::with_theme(&ColorfulTheme::default())
            .with_prompt(text)
            .allow_empty_password(true)
            .interact()
            .ok()
    }

    /// The end of an install that succeeded.
    fn end(&self, chip: &str, port: &str, reached: &Reached) {
        let Reached {
            runtime,
            endpoint,
            token,
            version,
            note,
        } = reached;
        let mut text = format!("truST runs on the {chip} at {port}.");
        if let Some(note) = note {
            text = format!("{text} {note}");
        }
        if self.json {
            Self::json_line(&json!({
                "result": "installed",
                "chip": chip,
                "port": port,
                "usb": format!("serial://{port}"),
                "runtime": runtime,
                "endpoint": endpoint,
                "token": token,
                "version": version,
                "note": note,
                "text": text,
            }));
            return;
        }
        outln!("{text}\n  endpoint  {endpoint}");
        if let Some(token) = token {
            outln!(
                "  token     {token}\nThe token is shown only now: keep it where you keep passwords."
            );
        }
    }

    fn failed(&self, error: &str) {
        if self.json {
            let step = self.step.get();
            Self::json_line(&json!({"result": "failed", "step": step, "error": error}));
        }
    }

    fn line(&self, text: &str, value: &Value) {
        if self.json {
            Self::json_line(value);
        } else {
            outln!("{text}");
        }
    }

    /// A panel reads the lines through a pipe while the chip is written, so each leaves at once.
    fn json_line(value: &Value) {
        outln!("{value}");
        let _ = crate::output::flush();
    }
}

/// One file of the folder and where the chip's flash holds it.
#[derive(Debug, PartialEq, Eq)]
struct Part {
    name: &'static str,
    address: u32,
    bytes: Vec<u8>,
}

/// The files of `folder` with their flash addresses from the chip file: the boot loader and the
/// firmware begin with the ESP image magic 0xE9 and the partition table with its magic 0xAA 0x50.
fn parts(file: &ChipFile, folder: &Path) -> anyhow::Result<Vec<Part>> {
    let layout = &file.layout;
    let address = |name: &str| match name {
        "bootloader.bin" => layout.bootloader.map(|region| region.start),
        "partitions.bin" => layout.partition_table.map(|region| region.start),
        _ => Some(layout.firmware.start),
    };
    FIRMWARE_FILES
        .iter()
        .map(|&name| {
            let path = folder.join(name);
            let bytes = std::fs::read(&path)
                .with_context(|| format!("the firmware folder has no {}", path.display()))?;
            let magic: &[u8] = if name == "partitions.bin" {
                &[0xAA, 0x50]
            } else {
                &[0xE9]
            };
            if !bytes.starts_with(magic) {
                bail!("{} is not a {} file of the chip", path.display(), name);
            }
            let address = address(name).ok_or_else(|| {
                anyhow!("the chip file of {} places no {name}", file.identity.name)
            })?;
            Ok(Part {
                name,
                address,
                bytes,
            })
        })
        .collect()
}

/// The serial port of the one chip on USB with the identity of `file`'s boot loader.
fn find_port(ports: &[SerialPortInfo], file: &ChipFile) -> anyhow::Result<(String, UsbPortInfo)> {
    let numbers = file.identity.usb_bootloader;
    let (vid, pid, model) = (numbers.vid, numbers.pid, &file.identity.model);
    let mut found = ports.iter().filter_map(|port| match &port.port_type {
        SerialPortType::UsbPort(usb) if usb.vid == vid && usb.pid == pid => {
            Some((port.port_name.clone(), usb.clone()))
        }
        _ => None,
    });
    let first = found.next().ok_or_else(|| {
        anyhow!(
            "no {model} is connected to this computer. Connect it with a USB cable that carries \
             data, then try again"
        )
    })?;
    if let Some(second) = found.next() {
        bail!(
            "two chips are connected that can be an {model}, at {} and at {}: choose one with --port",
            first.0,
            second.0
        );
    }
    Ok(first)
}

/// The folder that the user named, else the one that came with this truST.
fn firmware_folder(folder: Option<PathBuf>, file: &ChipFile) -> anyhow::Result<PathBuf> {
    folder
        .or_else(|| {
            let program = std::env::current_exe().ok()?;
            firmware_beside(&program, &file.identity.name)
        })
        .ok_or_else(|| {
            anyhow!(
                "this truST came without the firmware of the {}: name its folder",
                file.identity.model
            )
        })
}

/// Why the serial port `name` did not open, with what helps against the two usual reasons.
fn not_opened(name: &str, error: &serialport::Error) -> anyhow::Error {
    let reason = error.to_string();
    if matches!(
        error.kind(),
        serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied)
    ) || reason.to_lowercase().contains("permission denied")
    {
        return if cfg!(target_os = "linux") {
            anyhow!(
                "this computer does not let you use {name}. Allow it with `sudo usermod -aG dialout \
                 $USER`, then sign in to the computer again"
            )
        } else {
            anyhow!("another program uses {name}, or you may not use it: close that program first")
        };
    }
    if reason.to_lowercase().contains("busy") {
        return anyhow!("another program uses {name}: close it first");
    }
    anyhow!("{name} could not be opened: {reason}")
}

/// Installs the firmware in `folder`, or the one that came with this truST, on the chip `chip` on
/// USB, and erases its device settings and its pairings when `reset_settings` asks for it. Answers
/// the port of the chip.
fn install(
    chip: &str,
    port: Option<String>,
    folder: Option<PathBuf>,
    reset_settings: bool,
    report: &Report,
) -> anyhow::Result<String> {
    let catalog = Catalog::embedded().map_err(|error| anyhow!("the chip files: {error}"))?;
    let file = catalog
        .chip(chip)
        .ok_or_else(|| anyhow!("truST has no chip file of {chip}"))?;
    let parts = parts(file, &firmware_folder(folder, file)?)?;
    let select = file
        .layout
        .firmware_select
        .ok_or_else(|| anyhow!("the chip file of {chip} names no firmware selection"))?;
    let settings = if reset_settings {
        let device = |region: Option<trust_chips::Region>| {
            region.ok_or_else(|| anyhow!("the chip file of {chip} names no device settings"))
        };
        // The pairings are credentials too (specification 11 §6.9.6): a chip whose control token
        // is lost may have lost a pairing token with it.
        let mut regions = vec![device(file.layout.device_a)?, device(file.layout.device_b)?];
        regions.extend(file.layout.pairing_a);
        regions.extend(file.layout.pairing_b);
        regions
    } else {
        Vec::new()
    };
    let ports = serialport::available_ports().context("list the serial ports")?;
    let (name, info) = match port {
        Some(name) => {
            // A stable name such as /dev/serial/by-id/... is a link to the port the list names.
            let real = std::fs::canonicalize(&name)
                .map_or_else(|_| name.clone(), |path| path.display().to_string());
            let info = ports
                .iter()
                .find(|port| port.port_name == name || port.port_name == real)
                .and_then(|port| match &port.port_type {
                    SerialPortType::UsbPort(info) => Some(info.clone()),
                    _ => None,
                })
                .ok_or_else(|| anyhow!("{name} is not a USB serial port of a chip"))?;
            (name, info)
        }
        None => find_port(&ports, file)?,
    };
    let target = match chip {
        "esp32c6" => Chip::Esp32c6,
        other => bail!("truST cannot install firmware on {other} through its boot loader yet"),
    };
    let model = &file.identity.model;
    report.step(
        INSTALL,
        &format!("Installing truST on the {model} at {name}"),
    );
    let serial = opened(&name).map_err(|error| not_opened(&name, &error))?;
    let connection = Connection::new(
        serial,
        info,
        ResetAfterOperation::HardReset,
        ResetBeforeOperation::DefaultReset,
        115_200,
    );
    let mut flasher =
        Flasher::connect(connection, true, true, false, Some(target), None).map_err(|error| {
            anyhow!(
                "the {model} at {name} did not answer. Hold its BOOT button, press RESET, let go \
                 of BOOT, then try again. ({error})"
            )
        })?;
    let segments: Vec<Segment<'_>> = parts
        .iter()
        .map(|part| Segment::new(part.address, &part.bytes))
        .collect();
    flasher
        .erase_region(select.start, select.kib * 1024)
        .map_err(|error| anyhow!("erase the firmware selection: {error}"))?;
    for region in &settings {
        flasher
            .erase_region(region.start, region.kib * 1024)
            .map_err(|error| anyhow!("erase the device settings: {error}"))?;
    }
    if !settings.is_empty() {
        report.step(
            INSTALL,
            "The chip forgot its settings, its token and its pairings",
        );
    }
    flasher
        .write_bins_to_flash(&segments, &mut Progress::new(&parts, report))
        .map_err(|error| anyhow!("write the firmware: {error}"))?;
    flasher
        .connection()
        .reset()
        .map_err(|error| anyhow!("reset the chip: {error}"))?;
    Ok(name)
}

/// Opens the serial port `name`. The canvas may ask the chip's runtime something at this moment, which
/// is over within a second or two.
fn opened(name: &str) -> serialport::Result<Port> {
    let open = || {
        serialport::new(name, 115_200)
            .timeout(Duration::from_secs(3))
            .open_native()
    };
    for _ in 0..10 {
        match open() {
            Err(error) if error.to_string().to_lowercase().contains("busy") => {
                thread::sleep(Duration::from_millis(300));
            }
            settled => return settled,
        }
    }
    open()
}

/// The progress of a write: a line for each part, and with `--json` the bytes of all of them.
/// espflash counts a part in compressed blocks, so a block stands for its share of the part's own
/// length.
struct Progress<'a> {
    parts: &'a [Part],
    report: &'a Report,
    /// The bytes of the parts that are written.
    done: usize,
    /// The part being written: its length and its blocks.
    part: (usize, usize),
}

impl<'a> Progress<'a> {
    fn new(parts: &'a [Part], report: &'a Report) -> Self {
        Self {
            parts,
            report,
            done: 0,
            part: (0, 0),
        }
    }

    fn total(&self) -> usize {
        self.parts.iter().map(|part| part.bytes.len()).sum()
    }

    /// The bytes that the chip holds once `current` blocks of the part are written.
    fn bytes(&self, current: usize) -> usize {
        let (length, blocks) = self.part;
        self.done + length * current.min(blocks) / blocks.max(1)
    }
}

impl ProgressCallbacks for Progress<'_> {
    fn init(&mut self, addr: u32, blocks: usize) {
        let part = self.parts.iter().find(|part| part.address == addr);
        self.part = (part.map_or(0, |part| part.bytes.len()), blocks);
        if self.report.json {
            return;
        }
        match part {
            Some(part) => outln!(
                "writing {} ({} bytes) at 0x{addr:x}",
                part.name,
                part.bytes.len()
            ),
            None => outln!("writing at 0x{addr:x}"),
        }
    }

    fn update(&mut self, current: usize) {
        self.report.written(self.bytes(current), self.total());
    }

    fn verifying(&mut self) {}

    /// A part that the chip holds already is left as it is, and ends without a beginning.
    fn finish(&mut self, _skipped: bool) {
        self.done += self.part.0;
        self.part = (0, 0);
        self.report.written(self.done, self.total());
    }
}

#[cfg(test)]
#[path = "firmware/tests.rs"]
mod tests;
