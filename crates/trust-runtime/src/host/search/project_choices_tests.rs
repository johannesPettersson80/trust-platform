//! The computers that a project keeps on its canvas (specification 25 §5.2).

use std::fs;
use std::path::PathBuf;

use super::{check_settings, computers, load, path, save, save_computers, Computer, Memory};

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
