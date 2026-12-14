//! `trust-runtime ctl traffic` (specification 49 §8 item 3): the file a capture is saved to by
//! default, and the command line. The rows it prints are the client crate's
//! (`trust_runtime_client::traffic`), whose tests work them out by hand.

use std::path::PathBuf;

use clap::Parser as _;

use super::default_file;
use crate::cli::{Cli, Command, ControlAction};

/// Catches a capture saved under another name than a trace's form: `traffic-` and the UTC date and
/// time in the basic form of ISO 8601 (specification 49 §8 item 3, as specification 11 names a
/// trace's file); 1,797,156,942 s from 1970 is 2026-12-13T10:15:42Z: 20,800 days (56 years with 14
/// leap days, then 346 days of 2026) and 36,942 seconds.
#[test]
fn a_capture_is_saved_by_default_as_traffic_and_the_utc_time() {
    assert_eq!(
        default_file(1_797_156_942),
        PathBuf::from("traffic-20261213T101542Z.pcapng")
    );
}

/// Catches `--pcapng` that demands a file, or a file taken for the link: the flag stands alone,
/// for the default file, or with its file, before or after the link.
#[test]
fn pcapng_comes_with_its_file_or_alone() {
    let file = || Some(Some(PathBuf::from("scale.pcapng")));
    for (args, expected) in [
        (vec!["traffic", "tcp:Main.Client"], None),
        (vec!["traffic", "tcp:Main.Client", "--pcapng"], Some(None)),
        (
            vec!["traffic", "tcp:Main.Client", "--pcapng", "scale.pcapng"],
            file(),
        ),
        (
            vec!["traffic", "--pcapng", "scale.pcapng", "tcp:Main.Client"],
            file(),
        ),
    ] {
        let line = ["trust-runtime", "ctl"]
            .into_iter()
            .chain(args.iter().copied());
        let cli = Cli::try_parse_from(line).expect("ctl traffic");
        let Some(Command::Ctl {
            action: ControlAction::Traffic { link, pcapng },
            ..
        }) = cli.command
        else {
            panic!("expected ctl traffic: {args:?}");
        };
        assert_eq!(
            (link.as_str(), pcapng),
            ("tcp:Main.Client", expected),
            "{args:?}"
        );
    }
}
