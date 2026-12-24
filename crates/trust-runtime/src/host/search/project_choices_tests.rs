//! The computers that a project keeps on its canvas (specification 25 §5.2), and the runtimes elsewhere that
//! it is for (§5.6).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::json;

use super::{
    check_settings, computers, device_checksum, load, path, remember_runtime, runtimes, save,
    save_computers, Computer, Delivered, Elsewhere, Memory,
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = trust_test_support::unique_temp_path(&format!("choices-{name}"));
        fs::create_dir_all(folder.join(".trust-runtime")).expect("a project folder");
        Self(folder)
    }

    fn text(&self) -> String {
        fs::read_to_string(path(&self.0)).expect("the project's devices.toml")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn named(address: &str, name: &str) -> Computer {
    Computer {
        name: name.to_owned(),
        ..Computer::at(address).expect("a computer's address")
    }
}

/// One computer has one spelling, however it is typed. Catches a computer that is on the canvas
/// twice, and a user name that is kept as part of an address.
#[test]
fn an_address_is_written_one_way() {
    for (typed, kept, host) in [
        (" 192.168.1.30 ", "192.168.1.30", "192.168.1.30"),
        ("pi@192.168.1.30:22", "192.168.1.30", "192.168.1.30"),
        (
            "RaspberryPi.local",
            "raspberrypi.local",
            "raspberrypi.local",
        ),
        ("192.168.1.30:2222", "192.168.1.30:2222", "192.168.1.30"),
        (
            "builder.example:2222",
            "builder.example:2222",
            "builder.example",
        ),
        ("fe80::1", "fe80::1", "fe80::1"),
        ("[fe80::1]:2222", "[fe80::1]:2222", "fe80::1"),
    ] {
        let computer = Computer::at(typed).expect(typed);
        assert_eq!((computer.address.as_str(), computer.host()), (kept, host));
        assert_eq!(Computer::at(kept).expect(kept), computer, "read back");
    }
    for typed in [
        "",
        "  ",
        "two words",
        "tls://192.168.1.30:9901",
        "10.0.0.1:0",
    ] {
        let refused = Computer::at(typed).expect_err(typed);
        assert!(refused.starts_with("Enter a host name or an IP address"));
    }
}

/// Catches a computer that is not recognised because it announces itself with `.local`, and one
/// address taken for another that only begins like it.
#[test]
fn a_computer_is_known_by_its_name_and_its_address() {
    let pi = named("raspberrypi.local", "");
    assert!(pi.is_at("raspberrypi") && pi.is_at("RASPBERRYPI.local."));
    assert!(!pi.is_at("raspberrypi2") && !pi.is_at(""));
    let line = named("192.168.1.3:2222", "Line");
    assert!(line.is_at("192.168.1.3"));
    assert!(!line.is_at("192.168.1.30") && !line.is_at("line"));
    // Two computers behind one address, each with its own SSH port, stay two.
    assert!(line.is_same(&named("192.168.1.3:2222", "")));
    assert!(!line.is_same(&named("192.168.1.3", "")));
    assert!(pi.is_same(&named("raspberrypi", "")));
    assert!(named("[fe80::1]:2222", "").is_same(&named("[fe80::1]:2222", "a")));
    assert!(!named("[fe80::1]:2222", "").is_same(&named("fe80::1", "")));
}

/// Adding and removing a computer changes only the list of computers. Catches lost comments, lost
/// search choices, and a file that changes although nothing did.
#[test]
fn computers_are_kept_beside_the_search_choices() {
    let folder = Folder::new("beside");
    let project = &folder.0;
    assert_eq!(computers(project), Ok(Vec::new()));
    let written = "# What we ignore\n[discover]\nprotocols = [\"usb\"] # only USB\n";
    fs::write(path(project), written).expect("the choices");

    let pi = named("192.168.1.30", "Filling line");
    let builder = Computer {
        runtimes: vec!["tls://127.0.0.1:19901".to_owned()],
        ..named("builder.example", "")
    };
    save_computers(project, &[pi.clone(), builder.clone()]).expect("saved");
    assert_eq!(computers(project), Ok(vec![pi.clone(), builder.clone()]));
    assert!(folder.text().starts_with(written), "{}", folder.text());

    let memory = Memory {
        ignored: ["dev:10.0.0.9".to_owned()].into(),
        ..load(project).expect("the choices")
    };
    save(project, &memory).expect("saved");
    assert_eq!(load(project), Ok(memory));
    assert_eq!(computers(project), Ok(vec![pi, builder.clone()]));

    let before = folder.text();
    save_computers(project, &computers(project).expect("the computers")).expect("nothing to do");
    assert_eq!(folder.text(), before);
    save_computers(project, std::slice::from_ref(&builder)).expect("saved");
    assert_eq!(computers(project), Ok(vec![builder]));
    save_computers(project, &[]).expect("saved");
    assert_eq!(computers(project), Ok(Vec::new()));
    assert!(!folder.text().contains("computers"), "{}", folder.text());
    assert!(folder.text().contains("# only USB"), "{}", folder.text());
}

/// Catches a hand-written list with one computer twice, or with an address that is none.
#[test]
fn a_list_of_computers_is_checked() {
    assert_eq!(
        check_settings("[[computers]]\naddress = \"10.0.0.7\"\n"),
        Ok(())
    );
    let twice = "[[computers]]\naddress = \"10.0.0.7\"\n[[computers]]\naddress = \"10.0.0.7:22\"\n";
    assert_eq!(
        check_settings(twice),
        Err("The computer 10.0.0.7 is listed twice.".to_owned())
    );
    assert!(check_settings("[[computers]]\naddress = \"\"\n").is_err());
    let folder = Folder::new("checked");
    let same = [named("10.0.0.7", "a"), named("10.0.0.7", "b")];
    assert!(save_computers(&folder.0, &same).is_err());
    assert!(!path(&folder.0).exists(), "nothing is written");
}

/// Specification 25 §5.6. Catches what another version of truST or the user wrote for a computer and that a
/// new name for it, or for another one, throws away.
#[test]
fn a_computer_keeps_what_this_version_does_not_know() {
    let folder = Folder::new("unknown");
    let project = folder.0.as_path();
    let file = path(project);
    fs::create_dir_all(file.parent().expect("a folder")).expect("its folder");
    let before = "# the hall\n[[computers]]\naddress = \"192.0.2.7\"\nname = \"Press\"\ncolour = \"blue\"\n\n\
        [[computers]]\naddress = \"192.0.2.8\"\n";
    fs::write(&file, before).expect("the file");
    let mut own = computers(project).expect("the computers");
    own[0].name = "Press line 2".to_owned();
    save_computers(project, &own).expect("saved");
    assert_eq!(folder.text(), before.replace("Press", "Press line 2"));
}

/// The SHA-256 of two programs.
const FIRST: &str = "2a6cc7a8b38746a8bd74934d5d2fd81c970684684d5ba7a6048129874059bbc2";
const SECOND: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn elsewhere(address: &str, resource: &str, program: &str) -> Elsewhere {
    Elsewhere {
        address: address.to_owned(),
        resource: resource.to_owned(),
        program: program.to_owned(),
        devices: Vec::new(),
    }
}

/// Specification 25 §5.6. A runtime is remembered from the first device or the first program that it gets,
/// once, with what it got last. A change that it has in its memory only keeps the program that a start after
/// a stop runs, and an Online Change brings no devices. Wrong behaviour caught: one runtime listed twice, a
/// program that was replaced since, one that is forgotten with a change in memory, devices that are forgotten
/// with an Online Change or stay after a Download without them, and a file that loses its comments, its other
/// tables or what this version does not know.
#[test]
fn a_project_remembers_what_each_runtime_got_last() {
    const PACKING: &str = "tls://192.168.1.30:9901";
    let folder = Folder::new("runtimes");
    let project = folder.0.as_path();
    assert_eq!(runtimes(project), Ok(Vec::new()));
    remember_runtime(project, " tls://192.168.1.30:9901 ", None).expect("remembered");
    assert_eq!(
        folder.text(),
        format!("[[runtimes]]\naddress = \"{PACKING}\"\n")
    );

    let before = "# the hall\n[discover]\nprotocols = [\"usb\"] # only USB\n\n[[computers]]\naddress = \
                  \"192.168.1.30\"\n\n[[runtimes]]\naddress = \"tls://192.168.1.30:9901\"\ncolour = \"blue\"\n";
    fs::write(path(project), before).expect("the file");
    let got = |program: Option<&'static str>| Delivered {
        resource: "Main",
        program,
        devices: None,
    };
    remember_runtime(project, PACKING, Some(got(Some(FIRST)))).expect("remembered");
    remember_runtime(project, "serial:///dev/ttyACM0", Some(got(Some(FIRST)))).expect("remembered");
    let chip = elsewhere("serial:///dev/ttyACM0", "Main", FIRST);
    assert_eq!(
        runtimes(project),
        Ok(vec![elsewhere(PACKING, "Main", FIRST), chip.clone()])
    );
    assert!(folder.text().starts_with(before), "{}", folder.text());

    let known = folder.text();
    remember_runtime(project, PACKING, None).expect("a device");
    remember_runtime(project, PACKING, Some(got(None))).expect("a change in memory");
    assert_eq!(folder.text(), known);
    let devices = ["c1".to_owned(), "c2".to_owned()];
    let renamed = Delivered {
        resource: "Line",
        program: Some(SECOND),
        devices: Some(&devices),
    };
    remember_runtime(project, PACKING, Some(renamed)).expect("the next program");
    let with_devices = |program: &str| Elsewhere {
        devices: devices.to_vec(),
        ..elsewhere(PACKING, "Line", program)
    };
    assert_eq!(
        runtimes(project),
        Ok(vec![with_devices(SECOND), chip.clone()])
    );
    let changed_online = Delivered {
        program: Some(FIRST),
        devices: None,
        ..renamed
    };
    remember_runtime(project, PACKING, Some(changed_online)).expect("an online change");
    assert_eq!(
        runtimes(project),
        Ok(vec![with_devices(FIRST), chip.clone()])
    );
    let without_devices = Delivered {
        devices: Some(&[]),
        ..renamed
    };
    remember_runtime(project, PACKING, Some(without_devices)).expect("a download without devices");
    assert_eq!(
        runtimes(project),
        Ok(vec![elsewhere(PACKING, "Line", SECOND), chip])
    );
    assert!(!folder.text().contains("devices"), "{}", folder.text());
}

/// Wrong behaviour caught: two transfers that end together, or one that ends while the user names a computer,
/// where the project forgets a runtime because each wrote what the other had not read.
#[test]
fn what_is_remembered_at_once_all_stays() {
    const MANY: u16 = 8;
    let folder = Folder::new("runtimes-at-once");
    let together = std::sync::Barrier::new(usize::from(MANY));
    std::thread::scope(|scope| {
        for port in 9901..9901 + MANY {
            let (project, together) = (folder.0.as_path(), &together);
            scope.spawn(move || {
                together.wait();
                remember_runtime(project, &format!("tls://192.168.1.30:{port}"), None)
                    .expect("remembered");
            });
        }
    });
    let known = runtimes(&folder.0).expect("the file");
    let addresses: BTreeSet<String> = known.into_iter().map(|known| known.address).collect();
    assert_eq!(addresses.len(), usize::from(MANY), "{addresses:?}");
}

/// Specification 25 §5.6: what the project remembers of a device is the SHA-256 of what tells it apart, worked
/// out here with another tool. Wrong behaviour caught: a checksum that another version of truST works out
/// differently, or that follows the order in which a file lists its settings, so that every device on a chip
/// reads as changed; and a device that was changed or turned off and still counts as the one that came along.
#[test]
fn a_device_has_the_checksum_of_what_it_is() {
    let settings = json!({ "address": "10.0.0.9:502", "unit_id": 1 });
    let checksum = device_checksum("modbus_tcp", false, Some(&settings));
    assert_eq!(
        checksum,
        "a5dda82de0e0151e466863864a0c7cf2bda842f60a6435c70806fb2a9f333560"
    );
    let reordered = json!({ "unit_id": 1, "address": "10.0.0.9:502" });
    let same = device_checksum("modbus_tcp", false, Some(&reordered));
    assert_eq!(same, checksum);
    let elsewhere = json!({ "address": "10.0.0.8:502", "unit_id": 1 });
    for other in [
        device_checksum("modbus_tcp", true, Some(&settings)),
        device_checksum("modbus_rtu", false, Some(&settings)),
        device_checksum("modbus_tcp", false, Some(&elsewhere)),
        device_checksum("modbus_tcp", false, None),
    ] {
        assert_ne!(other, checksum);
    }
}

/// Wrong behaviour caught: a note that no runtime has, a hand-written list with one runtime twice or with an
/// address that is none, and a file that is made for an address that is refused.
#[test]
fn a_list_of_runtimes_is_checked() {
    const REFUSED: &str = "Enter the address of the runtime, such as tcp://192.168.1.30:9901.";
    let folder = Folder::new("checked-runtimes");
    for wrong in ["", "192.168.1.30", "http://192.168.1.30:9901"] {
        let refused = remember_runtime(&folder.0, wrong, None);
        assert_eq!(refused, Err(REFUSED.to_owned()), "{wrong}");
        let listed = format!("[[runtimes]]\naddress = \"{wrong}\"\n");
        assert_eq!(check_settings(&listed), Err(REFUSED.to_owned()), "{wrong}");
    }
    assert!(!path(&folder.0).exists(), "nothing is written");
    let one = "[[runtimes]]\naddress = \"tcp://192.168.1.30:9901\"\n";
    assert_eq!(check_settings(one), Ok(()));
    assert_eq!(
        check_settings(&one.repeat(2)),
        Err("The runtime tcp://192.168.1.30:9901 is listed twice.".to_owned())
    );
}
