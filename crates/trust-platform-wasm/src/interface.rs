//! What the numbers of the host interface mean (specification 44 NX-19, version 1): the storage
//! areas, a request's client, the resource state, the cause of a boot and the instance's identity.
//! The interface's functions are in `abi`.

use core::net::{Ipv4Addr, Ipv6Addr};

use smol_str::SmolStr;
use trust_runtime_core::ports::PeerClass;
use trust_runtime_core::retain::checkpoint::FlashGeometry;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_services::capabilities::{LastReset, ResetCauseName};

/// The interface's version, which `trust_interface_version` returns.
pub const INTERFACE_VERSION: u32 = 1;

/// The `status` name of the platform (specification 44 NX-17).
pub const PLATFORM: &str = "wasm";

/// The bytes of a settings or pairing sector, and of the erase unit of every area.
pub const SECTOR_BYTES: u32 = 4_096;

/// The bytes the storage programs at a time: every write is whole units of it.
pub const PROGRAM_UNIT_BYTES: u32 = 4;

/// The first of the two program slots, areas 0 and 1.
pub const PROGRAM_AREAS: u32 = 0;
/// The first of the two checkpoint slots, areas 2 and 3.
pub const CHECKPOINT_AREAS: u32 = 2;
/// The first of the two sectors of the device settings, areas 4 and 5.
pub const SETTINGS_AREAS: u32 = 4;
/// The first of the two sectors of the pairings, areas 6 and 7.
pub const PAIRING_AREAS: u32 = 6;

/// The bytes the host fills with a request's client: a tag, an address of 16 bytes and a port.
pub const PEER_BYTES: usize = 19;

/// The client of a request, from the bytes the host filled: tag 0 a local client, tag 4 or 6 a
/// network client over IPv4 or IPv6 at the address that follows (an IPv4 address in its first four
/// bytes) and the big-endian port of the last two bytes. `None` for a tag the interface does not
/// define, whose request the instance drops.
#[must_use]
pub fn peer(bytes: &[u8; PEER_BYTES]) -> Option<PeerClass> {
    let port = u16::from_be_bytes([bytes[17], bytes[18]]);
    match bytes[0] {
        0 => Some(PeerClass::Local),
        4 => {
            let address = Ipv4Addr::new(bytes[1], bytes[2], bytes[3], bytes[4]);
            Some(PeerClass::Network((address, port).into()))
        }
        6 => {
            let mut octets = [0; 16];
            octets.copy_from_slice(&bytes[1..17]);
            Some(PeerClass::Network((Ipv6Addr::from(octets), port).into()))
        }
        _ => None,
    }
}

/// The code `trust_resource_state` returns for `state`: 1 stopped, 2 running, 3 paused, 4 faulted.
/// A resource that has not started scans nothing, so it counts as stopped.
#[must_use]
pub const fn state_code(state: ResourceState) -> u32 {
    match state {
        ResourceState::Boot | ResourceState::Ready | ResourceState::Stopped => 1,
        ResourceState::Running => 2,
        ResourceState::Paused => 3,
        ResourceState::Faulted => 4,
    }
}

/// The reset that `status` and `capabilities` report after a boot whose host gave `cause` and the
/// boot count `boot`: 0 `power_on`, 1 `panic`, 2 `watchdog`, 3 `requested`. `None` for a code the
/// interface does not define, which `trust_boot` refuses.
#[must_use]
pub fn last_reset(cause: u32, boot: u32) -> Option<LastReset> {
    let cause = match cause {
        0 => ResetCauseName::PowerOn,
        1 => ResetCauseName::Panic,
        2 => ResetCauseName::Watchdog,
        3 => ResetCauseName::Requested,
        _ => return None,
    };
    Some(LastReset {
        cause,
        text: SmolStr::default(),
        boot_count: boot,
    })
}

/// The geometry of each of two `what` slots of `bytes` bytes: written in 4-byte units and erased in
/// units of 4,096 bytes.
///
/// # Errors
///
/// The reason `trust_boot` gives for slots that are not whole erase units, or too small to hold a
/// record.
pub fn slot_geometry(what: &str, bytes: u32) -> Result<FlashGeometry, String> {
    FlashGeometry::new(PROGRAM_UNIT_BYTES, SECTOR_BYTES, bytes).map_err(|_| {
        format!(
            "{what} slots of {bytes} bytes: a slot is whole units of {SECTOR_BYTES} bytes and holds \
             at least one record"
        )
    })
}

/// The identity of the instance whose host named it `id`, which `status` and discovery report:
/// `wasm-` and `id` in 16 hexadecimal digits.
#[must_use]
pub fn runtime_id(id: u64) -> SmolStr {
    smol_str::format_smolstr!("{PLATFORM}-{id:016x}")
}

#[cfg(test)]
mod tests;
