//! Which part of a firmware the code of each crate, module and library is (specification 52 RC-60).
use anyhow::{ensure, Result};
use trust_chips::{Component, Part};

/// The sections that the layout sets aside: the stack, the program's code, the heap and the retained data.
const MEMORY: [&str; 4] = [
    ".stack",
    ".trust_code",
    ".dram2_uninit",
    ".rtc_fast.persistent",
];

/// The variable of a firmware that is its heap, among the others in RAM.
const HEAP: &str = "HEAP_MEMORY";

/// Whether the layout sets aside what a piece of the section `section` takes, whose first name of its own is
/// `symbol`.
pub(super) fn is_set_aside(section: &str, symbol: Option<&str>) -> bool {
    MEMORY.contains(&section)
        || symbol.is_some_and(|symbol| symbol.split("::").any(|name| name == HEAP))
}

/// Rust's own library: a function of it that is written for another crate's type counts for that crate.
const RUST: [&str; 5] = ["core", "alloc", "std", "compiler_builtins", "__rustc"];

/// The C libraries of the ESP32's radio.
const RADIO_LIBRARIES: [&str; 9] = [
    "core",
    "espnow",
    "mesh",
    "net80211",
    "phy",
    "pp",
    "printf",
    "regulatory",
    "wpa_supplicant",
];

/// How the functions begin that the radio's libraries call by C names: its driver's, and those of the tasks
/// and queues that run for the radio alone.
const RADIO_FUNCTIONS: [&str; 3] = ["__ESP_RADIO_", "__esp_radio_", "esp_rtos_"];

/// The functions into which the compiler moves code that several others have in common.
const OUTLINED: &str = "OUTLINED_FUNCTION_";

const ENGINE: Part = Part::Component(Component::Engine);
const CONTROL: Part = Part::Component(Component::Control);
const DEBUG: Part = Part::Component(Component::Debug);
const DEPLOY: Part = Part::Component(Component::Deploy);
const GPIO: Part = Part::Component(Component::Gpio);
const LIVE_VALUES: Part = Part::Component(Component::LiveValues);
const TRACES: Part = Part::Component(Component::Traces);

/// The part of each crate and module; of several entries that fit, the longest counts. A crate of others
/// that stands nowhere here is `shared`. The services have no entry as a whole, so that each new module of
/// them gets its own.
const PARTS: &[(&str, Part)] = &[
    ("trust_plc_abi", ENGINE),
    ("trust_runtime_core", ENGINE),
    ("trust_runtime_core::debug", DEBUG),
    ("trust_runtime_core::deployment", DEPLOY),
    ("trust_runtime_core::sockets", Part::Drivers),
    ("trust_runtime_core::trace", TRACES),
    // The services that every runtime shares.
    (
        "trust_runtime_services::access",
        Part::Component(Component::Access),
    ),
    ("trust_runtime_services::capabilities", CONTROL),
    ("trust_runtime_services::chip", Part::Platform),
    ("trust_runtime_services::choices", CONTROL),
    ("trust_runtime_services::clock", CONTROL),
    ("trust_runtime_services::cycle_step", ENGINE),
    ("trust_runtime_services::debug", DEBUG),
    ("trust_runtime_services::device_settings", CONTROL),
    ("trust_runtime_services::dispatch", CONTROL),
    ("trust_runtime_services::events", CONTROL),
    ("trust_runtime_services::firmware", DEPLOY),
    ("trust_runtime_services::flash_record", CONTROL),
    (
        "trust_runtime_services::identify",
        Part::Component(Component::Identify),
    ),
    ("trust_runtime_services::installation", DEPLOY),
    ("trust_runtime_services::io_drivers", Part::Drivers),
    (
        "trust_runtime_services::io_drivers::analog",
        Part::Component(Component::Analog),
    ),
    (
        "trust_runtime_services::io_drivers::counter",
        Part::Component(Component::Counter),
    ),
    (
        "trust_runtime_services::io_drivers::pwm",
        Part::Component(Component::Pwm),
    ),
    ("trust_runtime_services::link", CONTROL),
    ("trust_runtime_services::live_values", LIVE_VALUES),
    ("trust_runtime_services::loading", DEPLOY),
    ("trust_runtime_services::method_call", CONTROL),
    ("trust_runtime_services::metrics", CONTROL),
    ("trust_runtime_services::ports", CONTROL),
    ("trust_runtime_services::project_clients", DEPLOY),
    ("trust_runtime_services::protocol", CONTROL),
    ("trust_runtime_services::resource", CONTROL),
    ("trust_runtime_services::runner", ENGINE),
    ("trust_runtime_services::runner::debug_port", DEBUG),
    ("trust_runtime_services::runner::debugger", DEBUG),
    ("trust_runtime_services::runner::install", DEPLOY),
    ("trust_runtime_services::runner::live", LIVE_VALUES),
    ("trust_runtime_services::runner::online_change", DEPLOY),
    ("trust_runtime_services::runner::reload", DEPLOY),
    ("trust_runtime_services::runner::trace", TRACES),
    ("trust_runtime_services::service_heartbeat", CONTROL),
    ("trust_runtime_services::settings", CONTROL),
    // A chip simulates nothing: this is what its runner asks for its speed.
    ("trust_runtime_services::simulation", ENGINE),
    ("trust_runtime_services::sockets", Part::Drivers),
    ("trust_runtime_services::status", CONTROL),
    ("trust_runtime_services::trace", TRACES),
    ("trust_runtime_services::transfer", DEPLOY),
    ("trust_runtime_services::variables", LIVE_VALUES),
    ("trust_runtime_services::variables_write", LIVE_VALUES),
    ("trust_modbus", Part::Drivers),
    // The adapters and the firmwares.
    ("trust_platform_memory", Part::Platform),
    ("trust_platform_net", Part::Network),
    ("trust_platform_stm32", Part::Platform),
    ("trust_platform_stm32::pins", GPIO),
    ("trust_platform_stm32u5", Part::Platform),
    ("trust_platform_stm32u5::gpio", GPIO),
    ("trust_stm32u5a9", Part::Platform),
    ("trust_platform_esp32", Part::Platform),
    ("trust_platform_esp32::compiled_loader", DEPLOY),
    ("trust_platform_esp32::drivers", Part::Drivers),
    (
        "trust_platform_esp32::drivers::analog",
        Part::Component(Component::Analog),
    ),
    (
        "trust_platform_esp32::drivers::counter",
        Part::Component(Component::Counter),
    ),
    (
        "trust_platform_esp32::drivers::pwm",
        Part::Component(Component::Pwm),
    ),
    ("trust_platform_esp32::firmware_flash", DEPLOY),
    ("trust_platform_esp32::firmware_slots", DEPLOY),
    ("trust_platform_esp32::hardware::wifi", Part::Network),
    ("trust_platform_esp32::process_io", GPIO),
    ("trust_platform_esp32::program_flash", DEPLOY),
    ("trust_esp32c6", Part::Platform),
    // The libraries that drive the chips.
    ("bitfield", Part::Platform),
    ("cortex_m", Part::Platform),
    ("cortex_m_rt", Part::Platform),
    ("critical_section", Part::Platform),
    ("embassy_sync", Part::Platform),
    ("embedded_alloc", Part::Platform),
    ("esp_hal", Part::Platform),
    ("esp_rom_sys", Part::Platform),
    ("esp_storage", Part::Platform),
    ("esp_sync", Part::Platform),
    ("linked_list_allocator", Part::Platform),
    ("riscv", Part::Platform),
    ("riscv_pac", Part::Platform),
    ("riscv_rt", Part::Platform),
    ("synopsys_usb_otg", Part::Platform),
    ("usb_device", Part::Platform),
    // The radio and the network, with the hash that Wi-Fi's key is made with.
    ("esp_phy", Part::Network),
    ("esp_radio", Part::Network),
    ("esp_radio_rtos_driver", Part::Network),
    ("esp_rtos", Part::Network),
    ("esp_wifi_sys_esp32c6", Part::Network),
    ("hmac", Part::Network),
    ("sha1", Part::Network),
    ("smoltcp", Part::Network),
];

/// The part of a piece of the linker's map from `object`, whose first name of its own is `symbol`.
///
/// # Errors
///
/// A module of truST's and a C library that no part has.
pub(super) fn part_of(object: &str, symbol: Option<&str>) -> Result<Part> {
    let archive = object
        .split_once('(')
        .map(|(path, _)| path.rsplit(['/', '\\']).next().unwrap_or(path));
    let library = |kind| {
        let name = archive.and_then(|archive| archive.strip_suffix(kind))?;
        Some(name.strip_prefix("lib").unwrap_or(name))
    };
    if let Some(library) = library(".a") {
        ensure!(
            RADIO_LIBRARIES.contains(&library),
            "the library {library} is in the firmware and belongs to no part of its size report: assign \
             it in xtask/src/portability/sizes/parts.rs"
        );
        return Ok(Part::Network);
    }
    let Some(symbol) = symbol.filter(|symbol| !symbol.starts_with(OUTLINED)) else {
        return Ok(Part::Unnamed);
    };
    let mut paths = paths(symbol).peekable();
    if paths.peek().is_none() && !symbol.contains("::") {
        // A name of the C kind, of a crate that is linked as it is or of the firmware's start.
        if RADIO_FUNCTIONS
            .iter()
            .any(|start| symbol.starts_with(start))
        {
            return Ok(Part::Network);
        }
        let krate = library(".rlib").and_then(|name| name.split('-').next());
        return krate.map_or(Ok(Part::Platform), assigned);
    }
    paths
        .find(|path| !RUST.iter().any(|krate| begins(path, krate)))
        .map_or(Ok(Part::Shared), assigned)
}

/// The paths in a symbol's name that begin with a crate: `<a::B as core::fmt::Debug>::fmt` has `a::B` and
/// `core::fmt::Debug`.
fn paths(symbol: &str) -> impl Iterator<Item = &str> {
    symbol
        .split(|sign: char| !(sign.is_ascii_alphanumeric() || sign == '_' || sign == ':'))
        .filter(|path| {
            path.contains("::")
                && path.starts_with(|sign: char| sign.is_ascii_lowercase() || sign == '_')
        })
}

/// Whether `path` is `start` or lies in it.
fn begins(path: &str, start: &str) -> bool {
    path.strip_prefix(start)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

/// The part of the crate or path `path`.
fn assigned(path: &str) -> Result<Part> {
    let entry = PARTS
        .iter()
        .filter(|(start, _)| begins(path, start))
        .max_by_key(|(start, _)| start.len());
    if let Some((_, part)) = entry {
        return Ok(*part);
    }
    ensure!(
        !path.starts_with("trust_"),
        "`{path}` is in the firmware and belongs to no part of its size report: assign its module in \
         xtask/src/portability/sizes/parts.rs"
    );
    Ok(Part::Shared)
}
