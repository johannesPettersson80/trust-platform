//! Specification 34 TARGET-11: the steps of an install, an update and a removal, run against a
//! computer of the tests' own (`flow_fake.rs`). Expected values are TARGET-11's words and the
//! scripts' first lines as `plan.rs` writes them.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use super::*;
use crate::computer_install::known_hosts::{self, HostKey};
use crate::computer_install::remote::Credential;

#[path = "flow_fake.rs"]
mod fake;

use fake::{
    facts, failed, ok, Computer, FakeConnector, FakeTools, Person, CERT_SHA256, OWN_KEY,
    PACKAGE_BYTES,
};

fn key(last: u8) -> HostKey {
    HostKey {
        algorithm: String::from("ssh-ed25519"),
        blob: vec![
            0, 0, 0, 11, b's', b's', b'h', b'-', b'e', b'd', b'2', b'5', b'5', b'1', b'9', last,
        ],
    }
}

fn target() -> SshTarget {
    SshTarget::parse("debian@192.168.7.2").unwrap()
}

/// A connector to `computer` that accepts the password `temppwd` and nothing else.
fn connector(computer: Computer) -> FakeConnector {
    FakeConnector {
        key: key(1),
        accepts: vec![Credential::Password(String::from("temppwd"))],
        computer: Rc::new(RefCell::new(computer)),
        sign_ins: Vec::new(),
    }
}

/// A person who confirms the host key and gives the password `temppwd` once.
fn person() -> Person {
    Person {
        confirms: true,
        passwords: VecDeque::from([String::from("temppwd")]),
        ..Person::default()
    }
}

/// The steps that started, in order.
fn started(person: &Person) -> Vec<Step> {
    person
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Started(step) => Some(*step),
            _ => None,
        })
        .collect()
}

#[test]
fn an_install_runs_its_steps_in_order_and_ends_with_the_runtimes_endpoint_and_token() {
    // TARGET-11 from end to end on a BeagleBone: the host key confirmed and kept, the password
    // asked for once and used for `sudo` too, the package sent and checked, the software, the
    // project with its token and port 9901, the certificate made there, the service started, the
    // runtime answering, truST's key added for the next sign-in, and the stage folder cleared.
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    let mut person = person();
    let installed = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap();
    assert_eq!(
        installed,
        Event::Installed {
            runtime: String::from("plc"),
            endpoint: String::from("tls://192.168.7.2:9901"),
            cert_sha256: String::from(CERT_SHA256),
            token: String::from("t0ken-of-the-test"),
            version: String::from("0.46.0"),
        }
    );
    assert_eq!(
        started(&person),
        [
            Step::Connect,
            Step::SignIn,
            Step::Check,
            Step::Package,
            Step::Send,
            Step::Install,
            Step::Service,
            Step::Ready
        ]
    );
    assert_eq!(person.events.last(), Some(&installed));
    assert_eq!(person.asked_for_passwords, 1);
    // The runtime's certificate is recorded in truST's known runtimes (specification 11 §6.8.0b),
    // once, for the endpoint the tools reach it at.
    assert_eq!(
        tools.trusted,
        [(
            String::from("tls://192.168.7.2:9901"),
            String::from(CERT_SHA256)
        )]
    );
    let known = known_hosts::read(&tools.known_hosts()).unwrap();
    assert_eq!(
        known_hosts::trust(&known, "192.168.7.2", &key(1)),
        known_hosts::Trust::Known
    );

    let computer = connector.computer.borrow();
    assert_eq!(
        computer.script_heads(),
        [
            String::from("echo @releases"),
            String::from("install -d -o root -g root -m 0755 /opt/trust /opt/trust/releases"),
            String::from("if [ -e '/var/opt/trust/plc' ]; then echo \"exists\"; exit 3; fi"),
            String::from(
                "runuser -u trust -- /usr/local/bin/trust-runtime tls generate --project \
                 '/var/opt/trust/plc' --address 192.168.7.2"
            ),
            String::from("systemctl enable --now trust-runtime@plc.service"),
        ]
    );
    assert!(computer
        .root_scripts
        .iter()
        .all(|(way, _)| way == "sudo -S"));
    // A first install points the link at its release.
    assert!(computer.root_scripts[1].1.contains(
        "ln -sfn '/opt/trust/releases/0.46.0'/trust-runtime /usr/local/bin/trust-runtime"
    ));
    let stage = "/home/debian/.trust-install";
    assert_eq!(
        computer.files[&format!("{stage}/trust-runtime-linux-armhf.tar.gz")],
        PACKAGE_BYTES
    );
    assert_eq!(
        computer.files[&format!("{stage}/trust-runtime@.service")],
        crate::computer_install::files::UNIT.as_bytes()
    );
    let runtime_toml =
        String::from_utf8(computer.files[&format!("{stage}/runtime.toml")].clone()).unwrap();
    assert!(runtime_toml.contains("endpoint = \"tls://0.0.0.0:9901\""));
    assert!(runtime_toml.contains("auth_token = \"t0ken-of-the-test\""));
    // truST's key, added after the sign-in with the password, with this computer's name.
    let authorized: Vec<&Vec<u8>> = computer
        .inputs
        .iter()
        .filter(|(command, _)| command.contains("authorized_keys"))
        .map(|(_, input)| input)
        .collect();
    assert_eq!(
        authorized,
        [&format!("{OWN_KEY} truST workstation\n").into_bytes()]
    );
    // The password reached `sudo` on its input, never a command line.
    assert!(computer
        .commands
        .iter()
        .all(|command| !command.contains("temppwd")));
    assert_eq!(
        computer
            .commands
            .last()
            .map(|command| command.contains("rm -f --")),
        Some(true),
        "the stage folder is cleared last"
    );
}

#[test]
fn an_install_at_an_ipv6_address_listens_on_every_ipv6_address() {
    // TARGET-11, "Reaching the runtime": the computer named by `[2001:db8::5]` gets a runtime that
    // listens at `tls://[::]:9901` and `[::]:8080`, its certificate names that address, and the
    // tools reach it at `tls://[2001:db8::5]:9901`. Catches the IPv4 listener `tls://0.0.0.0:9901`
    // there, which the tools' readiness check never reaches, so that the install failed after it
    // had enabled the service (review of #1247).
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    let mut person = person();
    let target = SshTarget::parse("debian@[2001:db8::5]").unwrap();
    let installed = install(&mut connector, &mut tools, &mut person, &target, "plc").unwrap();
    let Event::Installed { endpoint, .. } = &installed else {
        panic!("an install ends Installed: {installed:?}");
    };
    assert_eq!(endpoint, "tls://[2001:db8::5]:9901");
    assert_eq!(
        tools.trusted,
        [(
            String::from("tls://[2001:db8::5]:9901"),
            String::from(CERT_SHA256)
        )]
    );
    let computer = connector.computer.borrow();
    assert!(computer.script_heads().contains(&String::from(
        "runuser -u trust -- /usr/local/bin/trust-runtime tls generate --project \
         '/var/opt/trust/plc' --address 2001:db8::5"
    )));
    let runtime_toml = String::from_utf8(
        computer.files[&String::from("/home/debian/.trust-install/runtime.toml")].clone(),
    )
    .unwrap();
    assert!(
        runtime_toml.contains("endpoint = \"tls://[::]:9901\""),
        "{runtime_toml}"
    );
    assert!(
        runtime_toml.contains("listen = \"[::]:8080\""),
        "{runtime_toml}"
    );
}
#[test]
fn nothing_is_written_before_the_check_passes() {
    // TARGET-11: "Before it writes anything, the install reads ..." A CPU with 16 double
    // registers is refused at `check` with its reason, and the computer holds nothing new.
    let mut computer = Computer::beaglebone();
    computer.facts = facts(
        "armv7l",
        "Features\t: half thumb fastmult vfp edsp neon vfpv3 tls vfpd16",
    );
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let mut person = person();
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Check,
            error: String::from(
                "This computer's processor has 16 double-precision registers, and truST needs 32 \
                 (VFPv3-D32). Use a computer with a newer processor."
            ),
        }
    );
    assert_eq!(
        person.events.last(),
        Some(&Event::Failed {
            step: Step::Check,
            error: failure.error.clone(),
        })
    );
    assert!(!connector.computer.borrow().wrote_anything());
}

#[test]
fn a_changed_host_key_is_refused_before_anything_is_sent() {
    // TARGET-11: "A later connection whose key differs is refused, never accepted silently."
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    known_hosts::add(&tools.known_hosts(), "192.168.7.2", &key(2)).unwrap();
    let mut person = person();
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(failure.step, Step::Connect);
    assert_eq!(
        failure.error,
        known_hosts::changed_message("192.168.7.2", &key(1), &key(2), &tools.known_hosts())
    );
    assert!(connector.sign_ins.is_empty());
    assert_eq!(person.asked_for_passwords, 0);
}

#[test]
fn a_host_key_that_is_not_confirmed_ends_the_operation_and_is_not_kept() {
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    let mut person = Person::default();
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Connect,
            error: String::from(
                "truST did not sign in, because the key of 192.168.7.2 was not confirmed."
            ),
        }
    );
    assert!(connector.sign_ins.is_empty());
    assert_eq!(known_hosts::read(&tools.known_hosts()), Ok(String::new()));
}

#[test]
fn a_key_signs_in_without_a_password_and_adds_no_key() {
    // TARGET-11: the keys come first; the password is asked for only when no key works, and
    // truST's key is added only after a sign-in with the password. `sudo` without a password
    // runs every root script with `sudo -n`.
    let mut computer = Computer::beaglebone();
    computer.sudo_without_password = true;
    let mut connector = connector(computer);
    let own = Credential::KeyFile(std::path::PathBuf::from("/data/trust/ssh/id_ed25519"));
    connector.accepts.push(own.clone());
    let mut tools = FakeTools::new();
    tools.keys = vec![own.clone()];
    let mut person = person();
    install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap();
    assert_eq!(person.asked_for_passwords, 0);
    assert_eq!(connector.sign_ins, [vec![own]]);
    let computer = connector.computer.borrow();
    assert!(computer.root_scripts.iter().all(|(way, _)| way == "sudo"));
    assert!(computer
        .commands
        .iter()
        .all(|command| !command.contains("authorized_keys")));
}

#[test]
fn a_password_that_is_refused_or_not_given_ends_the_sign_in() {
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    let mut person = Person {
        confirms: true,
        passwords: VecDeque::from([String::from("wrong")]),
        ..Person::default()
    };
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::SignIn,
            error: String::from(
                "192.168.7.2 did not take the password of debian. Check the user name and the \
                 password."
            ),
        }
    );
    let mut person = Person {
        confirms: true,
        ..Person::default()
    };
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(
        failure.error,
        "No password was given for debian on 192.168.7.2. Nothing was changed there."
    );
}

#[test]
fn a_user_whom_sudo_refuses_is_refused_at_the_check() {
    // TARGET-11, "Root rights", word for word; nothing is written.
    let mut computer = Computer::beaglebone();
    computer.sudo_password = None;
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let mut person = person();
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Check,
            error: String::from(
                "debian may not install software on 192.168.7.2. Sign in as a user who may use \
                 sudo, or as root."
            ),
        }
    );
    assert!(!connector.computer.borrow().wrote_anything());
}

#[test]
fn a_windows_computer_is_refused_with_what_to_do_instead() {
    // TARGET-11: a Windows computer whose SSH server knows no `uname` says so by `cmd /c ver`.
    // Catches the shell's complaint about `sh` as the reason, which helps nobody.
    let mut computer = Computer::beaglebone();
    computer.windows = true;
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let mut person = person();
    let failure = install(&mut connector, &mut tools, &mut person, &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Check,
            error: String::from(
                "This is a Windows computer, and truST can install itself from here only on \
                 Linux. Install truST on that computer itself and start your runtime there. Then \
                 add it here by its address."
            ),
        }
    );
    assert!(!connector.computer.borrow().wrote_anything());
}

#[test]
fn a_taken_name_and_another_release_are_refused_before_anything_is_written() {
    // TARGET-11, "The service": a name that a runtime of the computer has is refused, and a
    // further runtime needs the computer to run the tools' release.
    let mut computer = Computer::beaglebone();
    computer.inventory = String::from(
        "@releases\n0.46.0\n@link\n/opt/trust/releases/0.46.0/trust-runtime\n@runtimes\n\
         plc endpoint = \"tls://0.0.0.0:9901\"\n@active\n@end\n",
    );
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let failure = install(&mut connector, &mut tools, &mut person(), &target(), "plc").unwrap_err();
    assert_eq!(
        failure.error,
        "192.168.7.2 has a runtime called plc already. Choose another name, or add that one by its \
         address."
    );
    connector.computer.borrow_mut().inventory = String::from(
        "@releases\n0.45.0\n@link\n/opt/trust/releases/0.45.0/trust-runtime\n@runtimes\n\
         plc endpoint = \"tls://0.0.0.0:9901\"\n@active\nplc\n@end\n",
    );
    let failure = install(
        &mut connector,
        &mut tools,
        &mut person(),
        &target(),
        "line2",
    )
    .unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Check,
            error: String::from(
                "192.168.7.2 has truST 0.45.0, and this is truST 0.46.0. Update truST there first."
            ),
        }
    );
    assert!(!connector.computer.borrow().wrote_anything());
}

#[test]
fn a_trust_runtime_installed_by_hand_is_refused_before_anything_is_written() {
    // TARGET-11, "The package": a computer whose /usr/local/bin/trust-runtime is no link to a
    // release, as on G553 lane F's board (the binary copied there by hand, with
    // /opt/trust/releases/runtime), is refused at the check by the install and by the update,
    // and the removal leaves the file. Catches an install that puts its link over the binary, so
    // that the board's own service runs another release at its next start.
    let mut computer = Computer::beaglebone();
    computer.inventory = String::from(
        "@releases\nruntime\n@link\n/usr/local/bin/trust-runtime\n@runtimes\n@active\n@web\n\
         @end\n",
    );
    let refusal = Failure {
        step: Step::Check,
        error: String::from(
            "192.168.7.2 has a truST that was installed by hand (/usr/local/bin/trust-runtime). \
             Stop its service and remove it, then try again.",
        ),
    };
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let mut person = person();
    assert_eq!(
        install(&mut connector, &mut tools, &mut person, &target(), "plc"),
        Err(refusal.clone())
    );
    assert_eq!(started(&person), [Step::Connect, Step::SignIn, Step::Check]);
    assert_eq!(
        update(&mut connector, &mut tools, &mut self::person(), &target()),
        Err(refusal)
    );
    assert!(!connector.computer.borrow().wrote_anything());
    assert_eq!(
        remove(
            &mut connector,
            &mut tools,
            &mut self::person(),
            &target(),
            false
        ),
        Ok(Event::Removed)
    );
    let computer = connector.computer.borrow();
    let script = &computer.root_scripts.last().unwrap().1;
    assert!(!script.contains("/usr/local/bin/trust-runtime"), "{script}");
}

#[test]
fn a_further_runtime_takes_the_lowest_free_port_above_9901() {
    let mut computer = Computer::beaglebone();
    computer.inventory = String::from(
        "@releases\n0.46.0\n@link\n/opt/trust/releases/0.46.0/trust-runtime\n@runtimes\n\
         plc endpoint = \"tls://0.0.0.0:9901\"\n@active\ntrust-runtime@plc.service loaded active \
         running truST runtime plc\n@end\n",
    );
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let Event::Installed { endpoint, .. } = install(
        &mut connector,
        &mut tools,
        &mut person(),
        &target(),
        "line2",
    )
    .unwrap() else {
        panic!("an install ends with `installed`");
    };
    assert_eq!(endpoint, "tls://192.168.7.2:9902");
    let computer = connector.computer.borrow();
    let runtime_toml =
        String::from_utf8(computer.files["/home/debian/.trust-install/runtime.toml"].clone())
            .unwrap();
    assert!(runtime_toml.contains("endpoint = \"tls://0.0.0.0:9902\""));
    // `plc` names no web listener, so it listens on 8080, the default, and the second runtime
    // takes 8081 (review of #1243: both on 8080, the second runtime never started).
    assert!(runtime_toml.contains("listen = \"0.0.0.0:8081\""));
}

#[test]
fn a_package_that_arrives_changed_is_never_unpacked() {
    // TARGET-11: the sum is checked again on the computer, and a sum that differs stops the
    // install before anything is unpacked, in TARGET-11's words, with the stage folder cleared.
    let mut computer = Computer::beaglebone();
    computer.corrupts = true;
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let failure = install(&mut connector, &mut tools, &mut person(), &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Send,
            error: String::from(
                "The package trust-runtime-linux-armhf.tar.gz is not the one of the release: its \
                 SHA-256 is 1613ba692e199cf9e584794e56943f5857f7d95d346848bfe68ace0701a34fcf, and \
                 the release lists \
                 50773f0fb5e4c5f11f194f14aad2dacac2c577343adc094e3f7d1939332c4a96. Try again."
            ),
        }
    );
    let computer = connector.computer.borrow();
    assert_eq!(computer.script_heads(), [String::from("echo @releases")]);
    assert!(computer.commands.last().unwrap().contains("rm -f --"));
}

#[test]
fn a_package_of_another_version_is_not_put_in_place() {
    let mut computer = Computer::beaglebone();
    computer.answers.push((
        "tar --no-same-owner --no-same-permissions -xzf",
        VecDeque::from([failed(4, "trust-runtime 0.45.0\n")]),
    ));
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let failure = install(&mut connector, &mut tools, &mut person(), &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Install,
            error: String::from(
                "The package trust-runtime-linux-armhf.tar.gz holds trust-runtime 0.45.0, not \
                 truST 0.46.0."
            ),
        }
    );
}

#[test]
fn a_runtime_that_does_not_start_is_reported_with_its_journal_after_30_seconds() {
    // TARGET-11, "Ready": at most 30 seconds, asked once a second: 31 questions at 0 to 30 s.
    let mut computer = Computer::beaglebone();
    computer
        .answers
        .push(("ctl --project", VecDeque::from([failed(1, "no answer")])));
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    tools.answers_at = None;
    let failure = install(&mut connector, &mut tools, &mut person(), &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Ready,
            error: String::from(
                "truST is installed on 192.168.7.2, but the runtime plc did not start. Its log \
                 ends:\nfirst line\nlast line"
            ),
        }
    );
    assert_eq!(tools.questions, 31);
    assert_eq!(tools.clock, Duration::from_secs(30));
}

#[test]
fn a_runtime_that_answers_only_on_its_computer_is_reported_as_blocked() {
    // TARGET-11: the install changes no firewall; it names the port that does not answer.
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    tools.answers_at = None;
    let failure = install(&mut connector, &mut tools, &mut person(), &target(), "plc").unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Ready,
            error: String::from(
                "truST runs on 192.168.7.2, but port 9901 does not answer. A firewall there may \
                 block it: open the port, then add the runtime by its address."
            ),
        }
    );
    // Catches a certificate recorded for a runtime that never answered.
    assert!(tools.trusted.is_empty());
}

/// A computer that runs truST 0.45.0 with the runtime `plc` running and `line2` stopped, and the
/// releases 0.44.0 and 0.45.0.
fn on_0_45() -> Computer {
    let mut computer = Computer::beaglebone();
    computer.inventory = String::from(
        "@releases\n0.44.0\n0.45.0\n@link\n/opt/trust/releases/0.45.0/trust-runtime\n@runtimes\n\
         plc endpoint = \"tls://0.0.0.0:9901\"\nline2 endpoint = \"tls://0.0.0.0:9902\"\n\
         @active\ntrust-runtime@plc.service loaded active running truST runtime plc\n@end\n",
    );
    computer
}

#[test]
fn an_update_switches_the_running_runtimes_and_keeps_two_releases() {
    // TARGET-11, "Update": the release unpacked beside the running one, the running services
    // stopped, the link switched and the services started, each runtime answering on its
    // computer, then the newest release and the one before it kept. The stopped runtime stays
    // stopped.
    let mut connector = connector(on_0_45());
    let mut tools = FakeTools::new();
    let mut person = person();
    let updated = update(&mut connector, &mut tools, &mut person, &target()).unwrap();
    assert_eq!(
        updated,
        Event::Updated {
            version: String::from("0.46.0"),
            previous: Some(String::from("0.45.0")),
        }
    );
    let computer = connector.computer.borrow();
    let scripts: Vec<&str> = computer
        .root_scripts
        .iter()
        .map(|(_, script)| script.as_str())
        .collect();
    assert_eq!(scripts.len(), 5, "{scripts:#?}");
    assert!(
        !scripts[1].contains("ln -sfn"),
        "the software script leaves the link"
    );
    assert_eq!(
        scripts[2],
        "set -eu\nsystemctl stop trust-runtime@plc.service\nln -sfn \
         '/opt/trust/releases/0.46.0'/trust-runtime /usr/local/bin/trust-runtime\nsystemctl start \
         trust-runtime@plc.service\n"
    );
    assert_eq!(
        scripts[3],
        "runuser -u trust -- /usr/local/bin/trust-runtime ctl --project '/var/opt/trust/plc' status"
    );
    assert_eq!(
        scripts[4],
        "set -eu\nrm -rf -- '/opt/trust/releases/0.44.0'\n"
    );
    assert!(computer
        .commands
        .iter()
        .all(|command| !command.contains("line2")));
}

#[test]
fn an_update_whose_runtime_does_not_answer_goes_back_to_the_previous_release() {
    // TARGET-11: the computer's counterpart of a chip's two firmware slots.
    let mut computer = on_0_45();
    computer
        .answers
        .push(("ctl --project", VecDeque::from([failed(1, "no answer")])));
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let failure = update(&mut connector, &mut tools, &mut person(), &target()).unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Ready,
            error: String::from(
                "The runtime plc did not start with truST 0.46.0, so 192.168.7.2 runs truST 0.45.0 \
                 again. The log of plc ends:\nfirst line\nlast line"
            ),
        }
    );
    let computer = connector.computer.borrow();
    let back = &computer.root_scripts.last().unwrap().1;
    assert!(back.contains("ln -sfn '/opt/trust/releases/0.45.0'/trust-runtime"));
    assert!(back.contains("systemctl start trust-runtime@plc.service"));
    // Nothing is pruned: the release that runs again and the ones beside it stay. Only the
    // folder that a release is unpacked into, `.<version>.new`, is ever removed on the way.
    assert!(computer
        .root_scripts
        .iter()
        .all(|(_, script)| !script.contains("rm -rf -- '/opt/trust/releases/0")));
}

#[test]
fn an_update_whose_switch_fails_goes_back_to_the_previous_release() {
    // TARGET-11, "Update": a switch that fails, here a service that `systemctl` does not start,
    // goes back as a runtime that does not answer does. Catches an update that ends at the failed
    // switch and leaves `plc` stopped on the new release (review of #1243).
    let mut computer = on_0_45();
    computer.answers.push((
        "systemctl start",
        VecDeque::from([
            failed(1, "Job for trust-runtime@plc.service failed."),
            ok(""),
        ]),
    ));
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let failure = update(&mut connector, &mut tools, &mut person(), &target()).unwrap_err();
    assert_eq!(
        failure,
        Failure {
            step: Step::Service,
            error: String::from(
                "A step failed on 192.168.7.2 (switch): Job for trust-runtime@plc.service failed.\n\
                 The update did not work, so 192.168.7.2 runs truST 0.45.0 again."
            ),
        }
    );
    let computer = connector.computer.borrow();
    let back = &computer.root_scripts.last().unwrap().1;
    assert!(back.contains("ln -sfn '/opt/trust/releases/0.45.0'/trust-runtime"));
    assert!(back.contains("systemctl start trust-runtime@plc.service"));
}

#[test]
fn a_computer_on_the_tools_release_is_left_as_it_is() {
    // No runtime is stopped for an update that changes nothing.
    let mut computer = Computer::beaglebone();
    computer.inventory = String::from(
        "@releases\n0.46.0\n@link\n/opt/trust/releases/0.46.0/trust-runtime\n@runtimes\n\
         plc endpoint = \"tls://0.0.0.0:9901\"\n@active\ntrust-runtime@plc.service loaded active \
         running truST runtime plc\n@end\n",
    );
    let mut connector = connector(computer);
    let mut tools = FakeTools::new();
    let mut person = person();
    assert_eq!(
        update(&mut connector, &mut tools, &mut person, &target()),
        Ok(Event::Updated {
            version: String::from("0.46.0"),
            previous: None,
        })
    );
    assert_eq!(started(&person), [Step::Connect, Step::SignIn, Step::Check]);
    assert!(!connector.computer.borrow().wrote_anything());
}

#[test]
fn a_removal_keeps_the_projects_unless_asked_to_delete_them() {
    // TARGET-11, "Removal", with the steps `connect`, `sign_in` and `remove`.
    let mut connector = connector(on_0_45());
    let mut tools = FakeTools::new();
    let mut person = person();
    assert_eq!(
        remove(&mut connector, &mut tools, &mut person, &target(), false),
        Ok(Event::Removed)
    );
    assert_eq!(
        started(&person),
        [Step::Connect, Step::SignIn, Step::Remove]
    );
    // The computer's runtimes leave truST's known runtimes with it (specification 11 §6.8.0b).
    assert_eq!(tools.forgotten, ["192.168.7.2"]);
    {
        let computer = connector.computer.borrow();
        let script = &computer.root_scripts.last().unwrap().1;
        assert!(script.contains("systemctl disable --now trust-runtime@line2.service || true"));
        assert!(!script.contains("/var/opt/trust"));
    }
    // A removal adds no key, so the second one signs in with the password again.
    let mut again = self::person();
    remove(&mut connector, &mut tools, &mut again, &target(), true).unwrap();
    let computer = connector.computer.borrow();
    assert!(computer
        .root_scripts
        .last()
        .unwrap()
        .1
        .contains("rm -rf -- /var/opt/trust\n"));
}

#[test]
fn a_runtime_name_is_checked_before_connecting() {
    let mut connector = connector(Computer::beaglebone());
    let mut tools = FakeTools::new();
    let failure = install(
        &mut connector,
        &mut tools,
        &mut person(),
        &target(),
        "line-2",
    )
    .unwrap_err();
    assert_eq!(failure.step, Step::Check);
    assert!(failure.error.ends_with("`line-2` does not fit."));
    assert!(connector.computer.borrow().commands.is_empty());
    let _ = ok("");
}

#[test]
fn an_ipv6_computer_is_reached_in_brackets() {
    let target = SshTarget::parse("debian@[fe80::1]").unwrap();
    assert_eq!(control_endpoint(&target, 9901), "tls://[fe80::1]:9901");
    let named = SshTarget::parse("pi@plc.local").unwrap();
    assert_eq!(control_endpoint(&named, 9902), "tls://plc.local:9902");
}
