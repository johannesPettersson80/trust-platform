//! The texts of the devices and systems at the other end of the connections, of the links and of
//! the mesh bus (specification 25 §5.7 and §5.13).

use trust_runtime::io::EthercatModuleKind;

use super::connections::counted;
use super::graph::COLUMN_TYPE;

/// What a system presents when no link reaches it.
pub const PRESENTS_EXTERNAL_SYSTEM: &str = "external system";
/// The name of a system without a name and without a link.
pub const EXTERNAL_SYSTEM: &str = "External system";

/// The remote end of an OPC UA client.
pub const OPCUA_SERVER: &str = "OPC UA server";
/// The remote end of an OPC UA server.
pub const OPCUA_CLIENT: &str = "OPC UA client";
/// The remote end of an ADS client.
pub const ADS_SERVER: &str = "ADS server";
/// The remote end of an ADS server.
pub const ADS_CLIENT: &str = "ADS client";

/// The counterpart of an MQTT client.
pub const COUNTERPART_BROKER: &str = "broker";
/// The counterpart of a server.
pub const COUNTERPART_CLIENT: &str = "client";
/// The counterpart of a client.
pub const COUNTERPART_SERVER: &str = "server";
/// The counterpart of a fieldbus master.
pub const COUNTERPART_SLAVES: &str = "devices";
/// The counterpart of a peer, an advertiser, or a link without a role.
pub const COUNTERPART_PEER: &str = "peer";

/// What a system presents: the protocol's product name and the counterpart's role, such as
/// `Modbus TCP server` or `MQTT broker`.
#[must_use]
pub fn presents(protocol: &str, role: &str) -> String {
    format!("{protocol} {role}")
}

/// What a device on a fieldbus without a model presents, such as `EtherCAT device`.
#[must_use]
pub fn bus_device(protocol: &str) -> String {
    format!("{protocol} device")
}

/// What a module of an `EtherCAT` bus is, with the name of its row: the coupler, or the channels of a
/// terminal, such as `8 digital inputs`.
#[must_use]
pub fn terminal(kind: EthercatModuleKind, channels: u16) -> (&'static str, String) {
    let signals = match kind {
        EthercatModuleKind::Coupler => return (COLUMN_TYPE, "Coupler".to_owned()),
        EthercatModuleKind::DigitalInput => "digital input",
        EthercatModuleKind::DigitalOutput => "digital output",
    };
    (ROW_CHANNELS, counted(channels.into(), signals))
}

/// The row of the runtimes that use a shared system.
pub const ROW_USED_BY: &str = "Used by";
/// The row of a device's model.
pub const ROW_MODEL: &str = "Model";
/// The row of a device's place on its bus, counted from 0.
pub const ROW_PLACE: &str = "Place";
/// The row of a device's channels.
pub const ROW_CHANNELS: &str = "Channels";
/// The row of the connection whose bus a device is on.
pub const ROW_BUS: &str = "Bus";

/// Another runtime of the mesh that has not shown itself.
pub const PEER_SILENT: &str = "The other runtime does not answer";
