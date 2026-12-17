//! The USB network of a board (specification 11, "Computers"), read from a fake `/sys` and `/run`
//! that a test builds in a folder of its own: the board's name and serial number, its address (the
//! other host of a `/30` or `/31`), the USB networks that are no board's link (an adapter on a
//! larger network, an interface without an IPv4 address; the `/run` holds the DHCP lease that the
//! source must not use), and a network interface that is no USB network. The fake tree needs
//! symbolic links, so these tests run on the operating systems that have them. Each expected value
//! is a literal worked out from the specification.

use std::sync::mpsc;

use super::tests::{ip, run_source};
use super::*;
use crate::search::merge::Devices;
use crate::search::{FoundDevice, SourceProgress, SourceState};

/// This computer's address `address` on the interface `interface`.
fn host_address(interface: &str, address: &str, prefix_len: u8) -> HostAddress {
    HostAddress {
        interface: interface.to_owned(),
        address: ip(address),
        prefix_len,
    }
}

/// A fake `/sys` and `/run` in a folder of this test's own, which the source reads as it reads the
/// real ones (the root path that it is given). The folder is removed when the test is done.
struct FakeRoot {
    folder: std::path::PathBuf,
}

impl FakeRoot {
    fn new(name: &str) -> Self {
        let folder = trust_test_support::unique_temp_path(name);
        std::fs::create_dir_all(&folder).expect("create the fake root");
        Self { folder }
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.folder.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder for the file"))
            .expect("create the folders of the file");
        std::fs::write(path, text).expect("write the file");
    }

    /// A symbolic link `link` to `target`, both below the fake root.
    fn link(&self, target: &str, link: &str) {
        let link = self.folder.join(link);
        std::fs::create_dir_all(link.parent().expect("a folder for the link"))
            .expect("create the folders of the link");
        std::os::unix::fs::symlink(self.folder.join(target), link).expect("create the link");
    }

    /// The USB device `location` of the USB tree, with the strings that the operating system
    /// keeps of it (`product`, `manufacturer`, `serial`).
    fn usb_device(&self, location: &str, strings: &[(&str, &str)]) {
        let device = format!("sys/devices/pci0000:00/0000:00:14.0/usb1/{location}");
        self.write(&format!("{device}/idVendor"), "1d6b\n");
        for (name, value) in strings {
            self.write(&format!("{device}/{name}"), &format!("{value}\n"));
        }
    }

    /// The network interface `name` with index `index`, whose `device` is interface `number` of
    /// the USB device `location`, as Linux lays it out. The index names the DHCP lease of the
    /// interface (`run/systemd/netif/leases/<index>`), which the source never reads.
    fn usb_interface(&self, name: &str, index: u32, location: &str, number: u8) {
        let usb_interface =
            format!("sys/devices/pci0000:00/0000:00:14.0/usb1/{location}/{location}:1.{number}");
        let net = format!("{usb_interface}/net/{name}");
        self.write(&format!("{net}/ifindex"), &format!("{index}\n"));
        self.link(&usb_interface, &format!("{net}/device"));
        self.link(&net, &format!("sys/class/net/{name}"));
    }

    /// The network interface `name` of a PCI card.
    fn pci_interface(&self, name: &str, index: u32) {
        let card = "sys/devices/pci0000:00/0000:00:1f.6";
        let net = format!("{card}/net/{name}");
        self.write(&format!("{card}/vendor"), "0x8086\n");
        self.write(&format!("{net}/ifindex"), &format!("{index}\n"));
        self.link(card, &format!("{net}/device"));
        self.link(&net, &format!("sys/class/net/{name}"));
    }

    /// A `BeagleBone` Black on USB device `1-2`, with its RNDIS network `usb0` (index 7).
    fn beaglebone(&self) {
        self.usb_device(
            "1-2",
            &[
                ("product", "BeagleBone Black"),
                ("manufacturer", "BeagleBoard.org"),
                ("serial", "1234BBBK00A5"),
            ],
        );
        self.usb_interface("usb0", 7, "1-2", 0);
    }
}

impl Drop for FakeRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Runs a search on a computer whose `/sys` and `/run` are `root` and whose interface addresses are
/// `host`, and asserts that it asks no board, finds nothing and warns of nothing.
fn assert_no_board_is_found(root: &FakeRoot, host: Vec<HostAddress>) {
    let folder = root.folder.clone();
    let (send_asks, received_asks) = mpsc::channel();
    let status = run_source(move |sink| {
        let asks = board_asks(&folder, move || host);
        send_asks
            .send(asks.clone())
            .expect("hand over the asks of the boards");
        ask_all(&asks, sink);
    });
    assert_eq!(
        received_asks.recv().expect("the asks of the boards"),
        Vec::<Ask>::new(),
        "no board is asked"
    );
    assert_eq!(
        status.sources,
        vec![SourceProgress {
            id: SourceId::Computer,
            state: SourceState::Found,
            count: Some(0),
            reason: None,
            warnings: Vec::new(),
        }],
        "the source ends with no result and no warning"
    );
    assert_eq!(status.devices, Vec::<FoundDevice>::new());
    assert_eq!(status.warnings, Vec::<String>::new());
}

#[test]
fn usb_network_of_a_30_gives_the_other_host() {
    // Specification 11, "Computers": a board's address is the other host address of the
    // interface's network when that network holds two hosts. A /30 holds .1 and .2 of its four
    // addresses (.0 is the network, .3 the broadcast), so this computer's 192.168.7.1/30 has the
    // board at 192.168.7.2, and 192.168.7.2/30 has it at 192.168.7.1. The board is named by its
    // USB product and carries the USB serial number. Catches this computer's own address taken for
    // the board's, and a board without its name or its serial number.
    let root = FakeRoot::new("computer-usb-30");
    root.beaglebone();
    let found = boards(&root.folder, || {
        vec![host_address("usb0", "192.168.7.1", 30)]
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].address, IpAddr::V4(ip("192.168.7.2")));
    assert_eq!(found[0].name, "BeagleBone Black");
    assert_eq!(found[0].via, ComputerVia::UsbNetwork);
    assert_eq!(found[0].port, 22);
    let usb = found[0].usb.as_ref().expect("the board's USB network");
    assert_eq!(usb.serial.as_deref(), Some("1234BBBK00A5"));
    assert_eq!(usb.interface, "usb0");

    let other_end = boards(&root.folder, || {
        vec![host_address("usb0", "192.168.7.2", 30)]
    });
    assert_eq!(other_end[0].address, IpAddr::V4(ip("192.168.7.1")));
}

#[test]
fn usb_network_of_a_31_gives_the_other_address() {
    // Specification 11, "Computers" and RFC 3021: a /31 holds two host addresses and no network or
    // broadcast address, so this computer's 192.168.7.0/31 has the board at 192.168.7.1, and
    // 192.168.7.1/31 has it at 192.168.7.0. Catches a /31 whose first address is taken for a
    // network address.
    let root = FakeRoot::new("computer-usb-31");
    root.beaglebone();
    let found = boards(&root.folder, || {
        vec![host_address("usb0", "192.168.7.0", 31)]
    });
    assert_eq!(found[0].address, IpAddr::V4(ip("192.168.7.1")));
    let other_end = boards(&root.folder, || {
        vec![host_address("usb0", "192.168.7.1", 31)]
    });
    assert_eq!(other_end[0].address, IpAddr::V4(ip("192.168.7.0")));
}

#[test]
fn a_network_of_more_than_two_hosts_has_no_other_host() {
    // Specification 11, "Computers": the other host address is taken only where the network holds
    // at most two host addresses (a /30 or a /31). A /24 or a /29 holds more, so none of its
    // addresses is the board's; this computer's address as the network or broadcast address of a
    // /30 is no host address, and a /32 has no other address. Catches a guess in a larger network.
    assert_eq!(other_host(ip("192.168.7.1"), 24), None);
    assert_eq!(other_host(ip("192.168.7.1"), 29), None);
    assert_eq!(other_host(ip("192.168.7.0"), 30), None);
    assert_eq!(other_host(ip("192.168.7.3"), 30), None);
    assert_eq!(other_host(ip("192.168.7.1"), 32), None);
}

#[test]
fn a_usb_adapter_on_a_larger_network_is_no_board() {
    // Specification 11, "Computers", USB network: an interface counts only when its network is a
    // /30 or a /31. A USB Ethernet adapter on an office network (192.168.6.1/24, whose DHCP server
    // 192.168.6.2 systemd-networkd recorded in the lease of the adapter's interface, index 7) is no
    // board's link: no find, no warning, and nothing is asked at the router or anywhere else.
    // Catches the DHCP server taken for the board, which listed the router and probed its port 22
    // (the rule that the specification removed), and a warning for the adapter.
    let root = FakeRoot::new("computer-usb-larger-network");
    root.beaglebone();
    root.write(
        "run/systemd/netif/leases/7",
        "# This is private data. Do not parse.\nADDRESS=192.168.6.1\nNETMASK=255.255.255.0\n\
         ROUTER=192.168.6.254\nSERVER_ADDRESS=192.168.6.2\nT1=1800\nT2=3150\nLIFETIME=3600\n",
    );
    assert_no_board_is_found(&root, vec![host_address("usb0", "192.168.6.1", 24)]);
}

#[test]
fn a_usb_network_without_an_address_reports_nothing() {
    // Specification 11, "Computers", USB network: an interface without an IPv4 address is no
    // board's link: no find, no warning that asks the user to enter an address, and nothing is
    // asked. The only address this computer has is another interface's (eno1, 192.168.1.1/30),
    // whose other host 192.168.1.2 is not the board's. Catches a board listed without an address, a
    // warning for it, and another interface's address taken for the board's.
    let root = FakeRoot::new("computer-usb-no-address");
    root.beaglebone();
    assert_no_board_is_found(&root, vec![host_address("eno1", "192.168.1.1", 30)]);
}

#[test]
fn a_network_interface_that_is_not_usb_is_no_board() {
    // Specification 11, "Computers": the source reads the network interfaces whose device is a
    // USB device. A PCI card's interface (eno1, with the /30 address that would give a board) is no
    // board, and a virtual interface without a device (lo) is none either; only the USB interface
    // usb0 is. A computer without `/sys/class/net` has no board and no error. Catches every
    // interface being taken for a board.
    let root = FakeRoot::new("computer-not-usb");
    root.beaglebone();
    root.pci_interface("eno1", 2);
    root.write("sys/devices/virtual/net/lo/ifindex", "1\n");
    root.link("sys/devices/virtual/net/lo", "sys/class/net/lo");
    let found = boards(&root.folder, || {
        vec![
            host_address("eno1", "192.168.1.1", 30),
            host_address("usb0", "192.168.7.1", 30),
        ]
    });
    let interfaces: Vec<&str> = found
        .iter()
        .filter_map(|board| board.usb.as_ref())
        .map(|usb| usb.interface.as_str())
        .collect();
    assert_eq!(interfaces, ["usb0"]);

    let none = FakeRoot::new("computer-no-sysfs");
    let nothing = boards(&none.folder, || {
        panic!("this computer's addresses are not read without a USB network")
    });
    assert_eq!(
        nothing,
        Vec::<Computer>::new(),
        "no /sys is no board and no error"
    );
}

#[test]
fn a_board_is_named_by_its_product_then_its_maker() {
    // The specification names the board by the product and maker that the operating system holds
    // for its USB device and is silent on a missing product; the choice made is the product, else
    // the maker, else `USB network device`, so that a change is deliberate. Catches an empty name.
    let root = FakeRoot::new("computer-usb-names");
    root.usb_device("1-2", &[("manufacturer", "BeagleBoard.org")]);
    root.usb_interface("usb0", 7, "1-2", 0);
    root.usb_device("1-3", &[]);
    root.usb_interface("usb1", 8, "1-3", 0);
    let names: Vec<String> = boards(&root.folder, || {
        vec![
            host_address("usb0", "192.168.7.1", 30),
            host_address("usb1", "192.168.6.1", 30),
        ]
    })
    .into_iter()
    .map(|board| board.name)
    .collect();
    assert_eq!(names, ["BeagleBoard.org", "USB network device"]);
}

#[test]
fn a_usb_location_is_written_as_the_usb_source_writes_it() {
    // The USB source writes a device's bus and port chain as `001-1.4` (bus number to three
    // digits), where sysfs names the same device `1-1.4`; a board without a serial number is one
    // device with its USB listing only when both write the same. Catches a location that never
    // matches the USB source's, and a name that is not a USB device's being altered.
    assert_eq!(usb_location("1-2"), "001-2");
    assert_eq!(usb_location("1-1.4"), "001-1.4");
    assert_eq!(usb_location("12-3.1.2"), "012-3.1.2");
    assert_eq!(usb_location("usb1"), "usb1");
}

#[test]
fn two_usb_networks_of_one_board_are_one_device() {
    // Specification 11, "Computers" and "Devices": a `BeagleBone` gives two USB networks (RNDIS
    // and CDC Ethernet) of one USB device, and its finds carry the board's USB serial number, so
    // the two are one device with both addresses; a board with another serial number is another
    // device. Catches one device for each network, and every board merged into one.
    let root = FakeRoot::new("computer-usb-two-networks");
    root.beaglebone();
    root.usb_interface("usb1", 8, "1-2", 2);
    root.usb_device(
        "1-3",
        &[("product", "BeagleBone Blue"), ("serial", "OTHERBOARD99")],
    );
    root.usb_interface("usb2", 9, "1-3", 0);
    let found = boards(&root.folder, || {
        vec![
            host_address("usb0", "192.168.7.1", 30),
            host_address("usb1", "192.168.6.1", 30),
            host_address("usb2", "192.168.5.1", 30),
        ]
    });
    assert_eq!(found.len(), 3);
    let mut listed = Devices::default();
    for board in &found {
        listed.add(board.find(None, 1_000));
    }
    let (devices, merged) = listed.snapshot(None);
    assert_eq!(merged, Vec::<crate::search::MergedDevice>::new());
    assert_eq!(devices.len(), 2, "two boards, three networks");
    let black = devices
        .iter()
        .find(|device| device.usb_serials == ["1234BBBK00A5"])
        .expect("the board with the first serial number as one device");
    assert_eq!(black.addresses, ["192.168.6.2", "192.168.7.2"]);
    assert_eq!(black.finds.len(), 2, "one result for each network");
}

#[test]
fn a_board_without_a_serial_number_is_one_device_by_its_usb_port() {
    // Specification 11, "Devices": a USB device without a serial number is identified by its bus
    // and port. A board without one that gives two networks is still one device, named by the USB
    // source's `usb-port:001-3` form of its bus and port. Catches a board that is one device for
    // each of its networks.
    let root = FakeRoot::new("computer-usb-no-serial");
    root.usb_device("1-3", &[("product", "Gadget")]);
    root.usb_interface("usb0", 7, "1-3", 0);
    root.usb_interface("usb1", 8, "1-3", 2);
    let found = boards(&root.folder, || {
        vec![
            host_address("usb0", "192.168.7.1", 30),
            host_address("usb1", "192.168.6.1", 30),
        ]
    });
    assert_eq!(
        found[0].device_keys(),
        vec![
            DeviceKey::Address("192.168.7.2".to_owned()),
            DeviceKey::Local("usb-port:001-3".to_owned())
        ]
    );
    let mut listed = Devices::default();
    for board in &found {
        listed.add(board.find(None, 1_000));
    }
    assert_eq!(listed.snapshot(None).0.len(), 1);
}
