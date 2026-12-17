use clap::Parser;
use trust_runtime::computer_install::events::{Event, Step};
use trust_runtime::computer_install::interaction::Interaction;
use trust_runtime::computer_install::target::SshTarget;

use super::{end_text, Operation, Terminal};
use crate::cli::{Cli, Command, ComputerAction, ComputerSshArgs};

const SUM: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

fn target() -> SshTarget {
    SshTarget::parse("debian@192.168.7.2").expect("a target")
}

fn terminal(operation: Operation) -> Terminal<Vec<u8>> {
    Terminal::new(Vec::new(), &target(), operation, String::from("0.46.0"))
}

fn lines(terminal: &Terminal<Vec<u8>>) -> Vec<String> {
    String::from_utf8(terminal.out.clone())
        .expect("text")
        .lines()
        .map(str::to_owned)
        .collect()
}

const INSTALL_STEPS: [Step; 8] = [
    Step::Connect,
    Step::SignIn,
    Step::Check,
    Step::Package,
    Step::Send,
    Step::Install,
    Step::Service,
    Step::Ready,
];

#[test]
fn the_terminal_shows_every_step_of_an_install_once_when_it_starts() {
    // TARGET-11, "Command line": "Each prints every step". Catches a step left out, a step shown
    // twice (once more when it is done), and words that name another computer, user, port or
    // release than the command's.
    let mut person = terminal(Operation::Install);
    for step in INSTALL_STEPS {
        person.report(&Event::Started(step));
        person.report(&Event::Done(step));
    }
    assert_eq!(
        lines(&person),
        [
            "Connecting to 192.168.7.2 on port 22...",
            "Signing in as debian...",
            "Checking 192.168.7.2...",
            "Getting the runtime package of truST 0.46.0...",
            "Sending the package to 192.168.7.2...",
            "Installing truST 0.46.0...",
            "Starting the runtime's service...",
            "Waiting for the runtime to answer...",
        ]
    );
}

#[test]
fn an_update_names_the_runtimes_that_switch_and_a_removal_its_one_step() {
    // TARGET-11, "Updating": every runtime of the computer switches to the release. Catches an
    // update worded as the install of one runtime.
    let mut person = terminal(Operation::Update);
    person.report(&Event::Started(Step::Service));
    person.report(&Event::Started(Step::Ready));
    let mut removal = terminal(Operation::Remove {
        delete_projects: false,
    });
    removal.report(&Event::Started(Step::Remove));
    assert_eq!(
        lines(&person),
        [
            "Switching the runtimes to truST 0.46.0...",
            "Waiting for the runtimes to answer...",
        ]
    );
    assert_eq!(lines(&removal), ["Removing truST from 192.168.7.2..."]);
}

#[test]
fn the_progress_is_shown_each_tenth_and_at_its_end() {
    // Catches a line for every chunk (thousands of lines for one package), and a progress that
    // never shows its end.
    let mut person = terminal(Operation::Install);
    person.report(&Event::Started(Step::Send));
    let mebibyte = 1 << 20;
    for bytes in [
        mebibyte / 2,
        mebibyte,
        mebibyte * 3 / 2,
        mebibyte * 2,
        mebibyte * 10,
    ] {
        person.report(&Event::Progress {
            step: Step::Send,
            bytes,
            total: Some(mebibyte * 10),
        });
    }
    // A download whose length is unknown: every 5 MB.
    person.report(&Event::Started(Step::Package));
    for bytes in [mebibyte * 4, mebibyte * 5, mebibyte * 6, mebibyte * 10] {
        person.report(&Event::Progress {
            step: Step::Package,
            bytes,
            total: None,
        });
    }
    assert_eq!(
        lines(&person),
        [
            "Sending the package to 192.168.7.2...",
            "  1.0 of 10.0 MB",
            "  2.0 of 10.0 MB",
            "  10.0 of 10.0 MB",
            "Getting the runtime package of truST 0.46.0...",
            "  5.0 MB",
            "  10.0 MB",
        ]
    );
}

#[test]
fn an_install_ends_with_the_endpoint_the_certificate_sum_and_the_token() {
    // TARGET-11, "Command line": "An install ends with the runtime's endpoint, its certificate's
    // SHA-256 sum and its token, which the command shows once". Catches any of the three left out,
    // and the token printed a second time in the example that follows it.
    let installed = Event::Installed {
        runtime: String::from("plc"),
        endpoint: String::from("tls://192.168.7.2:9901"),
        cert_sha256: String::from(SUM),
        token: String::from("t0ken-of-the-test"),
        version: String::from("0.46.0"),
    };
    let text = end_text(&installed, &target(), Operation::Install);
    assert_eq!(
        text,
        format!(
            "The runtime plc runs truST 0.46.0 on 192.168.7.2.\n  endpoint     \
             tls://192.168.7.2:9901\n  certificate  {SUM}\n  token        t0ken-of-the-test\n\
             The token is shown only now: keep it where you keep passwords. Reach the runtime \
             with\n  trust-runtime ctl --endpoint tls://192.168.7.2:9901 --token <token> status\n"
        )
    );
    assert_eq!(text.matches("t0ken-of-the-test").count(), 1);
}

#[test]
fn a_removal_says_whether_the_projects_stay() {
    // TARGET-11, "Removal": the projects and retained values stay unless the user chose to delete
    // them. Catches a message that says they stay when they were deleted, or the reverse.
    let keep = end_text(
        &Event::Removed,
        &target(),
        Operation::Remove {
            delete_projects: false,
        },
    );
    let delete = end_text(
        &Event::Removed,
        &target(),
        Operation::Remove {
            delete_projects: true,
        },
    );
    assert!(keep.contains("stay in /var/opt/trust"), "{keep}");
    assert_eq!(
        delete,
        "truST is removed from 192.168.7.2, with the projects and their retained values.\n"
    );
    assert_eq!(
        end_text(
            &Event::Updated {
                version: String::from("0.46.0")
            },
            &target(),
            Operation::Update
        ),
        "192.168.7.2 runs truST 0.46.0.\n"
    );
}

#[test]
fn the_command_line_names_the_runtime_plc_when_no_name_is_given() {
    // TARGET-11, "The service": the runtime's name is `plc` when none is given. Catches another
    // default, and options that the command line does not reach.
    let parsed = Cli::try_parse_from([
        "trust-runtime",
        "computer",
        "install",
        "--ssh",
        "debian@192.168.7.2",
    ])
    .expect("the command line");
    let Some(Command::Computer {
        action:
            ComputerAction::Install {
                ssh: ComputerSshArgs { ssh, key, json },
                name,
                from,
            },
    }) = parsed.command
    else {
        panic!("not an install: {:?}", parsed.command);
    };
    assert_eq!(
        (ssh.as_str(), key, json, name.as_str(), from),
        ("debian@192.168.7.2", None, false, "plc", None)
    );
    let parsed = Cli::try_parse_from([
        "trust-runtime",
        "computer",
        "remove",
        "--ssh",
        "debian@192.168.7.2:2222",
        "--key",
        "/home/user/.ssh/plc_ed25519",
        "--delete-projects",
        "--json",
    ])
    .expect("the command line");
    let Some(Command::Computer {
        action:
            ComputerAction::Remove {
                ssh: ComputerSshArgs { key, json, .. },
                delete_projects,
            },
    }) = parsed.command
    else {
        panic!("not a removal: {:?}", parsed.command);
    };
    assert_eq!(
        (key, json, delete_projects),
        (
            Some(std::path::PathBuf::from("/home/user/.ssh/plc_ed25519")),
            true,
            true
        )
    );
}
