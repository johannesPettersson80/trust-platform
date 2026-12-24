//! What follows the firmware (specification 34 TARGET-04), against a chip that a thread plays over TCP.
//! A chip serves nobody over its network without a control token (specification 34 TARGET-02).

use trust_test_support::fake_chip::{ChipState, FakeChip};

use super::*;

fn wishes(name: Option<&str>, wifi: Option<(&str, &str)>) -> Wishes {
    Wishes {
        name: name.map(str::to_owned),
        wifi: wifi.map(|(ssid, password)| (ssid.to_owned(), password.to_owned())),
    }
}

/// A chip keeps what nobody asked to change; another Wi-Fi network takes the old network's fixed
/// address and password with it. Catches a chip that joins the new network with an address of the old
/// one, where nobody reaches it, and a name that takes the network away.
#[test]
fn the_wishes_change_only_what_they_name() {
    let stored = json!({
        "device": { "name": "old" },
        "network": { "wifi": {
            "ssid": "Hall 3", "password_set": true, "address": "10.0.3.7/24", "country": "SE"
        } },
        "control": { "token_set": true },
        "time": { "server": "10.0.3.1" }
    });
    let mut renamed = stored.clone();
    renamed["device"]["name"] = json!("line-3");
    assert_eq!(wishes(Some("line-3"), None).on(stored.clone()), renamed);

    let moved = wishes(None, Some(("Hall 4", "a new password"))).on(stored.clone());
    assert_eq!(
        moved["network"]["wifi"],
        json!({ "ssid": "Hall 4", "password": "a new password" })
    );
    assert_eq!(
        (&moved["device"], &moved["time"]),
        (&stored["device"], &stored["time"])
    );

    let again = wishes(None, Some(("Hall 3", "the new password"))).on(stored);
    assert_eq!(
        again["network"]["wifi"],
        json!({
            "ssid": "Hall 3", "password": "the new password", "address": "10.0.3.7/24",
            "country": "SE"
        })
    );
}

/// What the chip would refuse is refused before it is written: a name with a space (a DNS label has
/// none) and a password of 7 characters (WPA has 8 to 63). Catches a chip that is written for a minute
/// and then says that its name is wrong.
#[test]
fn wrong_wishes_are_refused_before_the_chip_is_written() {
    let asked = |name: Option<&str>, wifi: Option<&str>, password: Option<&str>| {
        Wishes::ask(name.map(str::to_owned), wifi.map(str::to_owned), |_| {
            password.map(str::to_owned)
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
    };
    assert_eq!(
        asked(Some("line-3"), Some("Hall 3"), Some("12345678")),
        Ok(())
    );
    assert_eq!(
        asked(None, Some("Guests"), Some("")),
        Ok(()),
        "an open network"
    );
    let name = asked(Some("line 3"), None, None).expect_err("a space");
    assert!(name.starts_with("device.name"), "{name}");
    let password = asked(None, Some("Hall 3"), Some("1234567")).expect_err("seven characters");
    assert!(password.starts_with("network.wifi.password"), "{password}");
    assert!(!password.contains("1234567"), "{password}");
    assert_eq!(
        asked(None, Some("Hall 3"), None),
        Err("the password of the Wi-Fi network Hall 3 was not given".to_owned())
    );
}

/// A chip that nobody asked anything of is reached over the cable and gets no token. Catches a new
/// chip that asks for a token which nobody has seen.
#[test]
fn a_chip_without_wishes_is_left_as_it_is() {
    let chip = FakeChip::start(ChipState::default());
    let usb = chip.endpoint();
    let reached = start(&usb, &Wishes::default(), &Report::new(false)).expect("answers");
    assert_eq!(
        (reached.runtime.as_str(), reached.endpoint.as_str()),
        ("Controller", usb.as_str())
    );
    assert_eq!(reached.version.as_deref(), Some("0.48.0"));
    assert_eq!((reached.token, reached.note), (None, None));
    assert_eq!(chip.state().asked, ["status"]);
}

/// A chip with a Wi-Fi network gets a control token, because it serves nobody over the network without
/// one, and is reached there from then on. Catches a chip that joined the network and does not answer,
/// and a token that the user never learns.
#[test]
fn a_chip_on_wifi_gets_a_token_and_is_reached_over_its_network() {
    let chip = FakeChip::start(ChipState::default());
    let (ip, port) = chip.address.split_once(':').expect("an address and a port");
    chip.state().network = json!({
        "interface": "wifi", "link": "up", "address": format!("{ip}/24"),
        "control_port": port.parse::<u16>().expect("a port"), "error": null
    });
    let wanted = wishes(Some("line-3"), Some(("Hall 3", "secret words")));
    let reached = start(&chip.endpoint(), &wanted, &Report::new(false)).expect("answers");
    let token = reached.token.expect("a token");
    assert_eq!(reached.endpoint, chip.endpoint());
    assert_eq!(reached.note, None);
    assert_eq!(
        chip.state().settings,
        json!({
            "device": { "name": "line-3" },
            "network": { "wifi": { "ssid": "Hall 3", "password": "secret words" } },
            "control": { "token": token }
        })
    );
}

/// A chip that has a token keeps it, and only its owner can give it another name. Catches an install
/// that ends as a failure although truST is on the chip, and one that replaces a token which other
/// computers use.
#[test]
fn a_chip_keeps_the_token_that_it_had() {
    let chip = FakeChip::start(ChipState {
        settings: json!({ "control": { "token": "the-token-of-its-owner" } }),
        ..ChipState::default()
    });
    let usb = chip.endpoint();
    let reached = start(&usb, &wishes(Some("line-3"), None), &Report::new(false)).expect("ends");
    assert_eq!((reached.endpoint, reached.token), (usb, None));
    assert_eq!(
        reached.note.as_deref(),
        Some(
            "It asks for the control token that it had before. Its name and its network stay as \
             they were."
        )
    );
    assert!(chip.state().asked.is_empty());
}

/// A wrong Wi-Fi password is no failed install: truST is on the chip, and the cable still reaches it.
/// Catches an install that says it failed, after which the user writes the chip again.
#[test]
fn a_chip_that_does_not_join_its_network_stays_on_the_cable() {
    let chip = FakeChip::start(ChipState::default());
    let usb = chip.endpoint();
    let wanted = wishes(None, Some(("Hall 3", "wrong words")));
    let reached = start(&usb, &wanted, &Report::new(false)).expect("ends");
    assert_eq!(reached.endpoint, usb);
    assert!(reached.token.is_some(), "the token that it stored is told");
    let note = reached.note.expect("a note");
    assert!(
        note.starts_with(
            "It did not join the Wi-Fi network Hall 3, so it is connected over the USB cable."
        ),
        "{note}"
    );
}
