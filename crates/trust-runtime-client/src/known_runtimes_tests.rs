//! The lines of truST's known runtimes (specification 11, 6.8.0b, "Known runtimes").

use super::{forget_computer, record, sum_in, with_runtime, without_computer};

const PLC: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const LINE2: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

#[test]
fn the_endpoints_line_gives_its_sum() {
    // Catches a reader that takes the first line of the file, or another endpoint's line.
    let text = format!("tls://192.168.7.2:9901 {PLC}\ntls://192.168.7.2:9902 {LINE2}\n");
    assert_eq!(
        sum_in(&text, "tls://192.168.7.2:9902").as_deref(),
        Some(LINE2)
    );
    assert_eq!(
        sum_in(&text, "tls://192.168.7.2:9901").as_deref(),
        Some(PLC)
    );
    assert_eq!(sum_in(&text, "tls://192.168.7.3:9901"), None);
    assert_eq!(sum_in(&text, "tls://192.168.7.2:99"), None);
}

#[test]
fn endpoint_and_sum_are_compared_in_lower_case_and_the_sum_is_given_so() {
    // Catches a host compared with its case, as `PLC.local` against `plc.local`, and a sum given
    // in upper case, which the pinned client compares without case but prints as it is given.
    let text = format!("tls://PLC.local:9901 {}\n", PLC.to_uppercase());
    assert_eq!(
        sum_in(&text, " tls://plc.LOCAL:9901 ").as_deref(),
        Some(PLC)
    );
}

#[test]
fn the_last_line_of_an_endpoint_wins() {
    // Catches the first of two lines of one endpoint taken, so that a line added by hand at the
    // end would not replace an older one.
    let text = format!("tls://[fe80::1]:9901 {PLC}\ntls://[fe80::1]:9901 {LINE2}\n");
    assert_eq!(
        sum_in(&text, "tls://[fe80::1]:9901").as_deref(),
        Some(LINE2)
    );
}

#[test]
fn comments_empty_lines_and_lines_of_another_shape_are_passed_over() {
    // Catches a comment, a line without a sum, a sum of 63 digits or with a letter that is no
    // hexadecimal digit, a line with a third word and an endpoint of another scheme taken as a
    // pin.
    let short = &PLC[..63];
    let not_hex = format!("{}g", &PLC[..63]);
    let text = format!(
        "# tls://192.168.7.2:9901 {PLC}\n\n   \ntls://192.168.7.2:9901\n\
         tls://192.168.7.2:9901 {short}\ntls://192.168.7.2:9901 {not_hex}\n\
         tls://192.168.7.2:9901 {PLC} extra\ntcp://192.168.7.2:9901 {PLC}\n"
    );
    assert_eq!(sum_in(&text, "tls://192.168.7.2:9901"), None);
    assert_eq!(sum_in(&text, "tcp://192.168.7.2:9901"), None);
    assert_eq!(sum_in("", "tls://192.168.7.2:9901"), None);
}

#[test]
fn recording_a_runtime_replaces_its_line_in_place_and_keeps_every_other_line() {
    // Catches a second line for a reinstalled runtime (the older sum would stay in the file), a
    // line moved to the end, a comment or another runtime's line lost, and a sum kept in upper
    // case.
    let text = format!(
        "# truST\ntls://192.168.7.2:9901 {PLC}\ntls://192.168.7.2:9902 {LINE2}\n\
         tls://192.168.7.2:9901 {PLC}\n"
    );
    assert_eq!(
        with_runtime(&text, "tls://192.168.7.2:9901", &LINE2.to_uppercase()),
        format!("# truST\ntls://192.168.7.2:9901 {LINE2}\ntls://192.168.7.2:9902 {LINE2}\n")
    );
    assert_eq!(
        with_runtime("# truST", "tls://192.168.7.3:9901", PLC),
        format!("# truST\ntls://192.168.7.3:9901 {PLC}\n")
    );
    assert_eq!(
        with_runtime("", "tls://192.168.7.3:9901", PLC),
        format!("tls://192.168.7.3:9901 {PLC}\n")
    );
}

#[test]
fn forgetting_a_computer_deletes_the_lines_of_its_runtimes_only() {
    // Catches a host compared as a prefix (`192.168.7.2` taking `192.168.7.20`), a port taken for
    // the host, an IPv6 address compared with its brackets, a host compared with its case, and a
    // comment deleted.
    let text = format!(
        "# tls://192.168.7.2:9901 {PLC}\ntls://192.168.7.2:9901 {PLC}\ntls://192.168.7.2:9902 {LINE2}\n\
         tls://192.168.7.20:9901 {PLC}\ntls://[FE80::1]:9901 {PLC}\ntls://PLC.local:9901 {LINE2}\n"
    );
    assert_eq!(
        without_computer(&text, "192.168.7.2"),
        format!(
            "# tls://192.168.7.2:9901 {PLC}\ntls://192.168.7.20:9901 {PLC}\n\
             tls://[FE80::1]:9901 {PLC}\ntls://PLC.local:9901 {LINE2}\n"
        )
    );
    assert_eq!(
        without_computer(&text, "fe80::1"),
        without_computer(&text, "[fe80::1]")
    );
    assert!(!without_computer(&text, "fe80::1").contains("[FE80::1]"));
    assert!(!without_computer(&text, "plc.LOCAL").contains("PLC.local"));
}

#[test]
fn the_file_is_made_with_its_folder_and_written_whole() {
    // Catches a record that fails where truST's data folder has no `tls` folder yet, a file left
    // half written beside the real one, and a removal that makes a file where there was none.
    let folder = trust_test_support::unique_temp_path(&format!(
        "trust-runtime-known-runtimes-{}",
        std::process::id()
    ));
    let file = folder.join("tls/known_runtimes");
    forget_computer(&file, "192.168.7.2").expect("forget on a missing file");
    assert!(!file.exists(), "a removal made the file");

    record(&file, "tls://192.168.7.2:9901", PLC).expect("record the first runtime");
    record(&file, "tls://192.168.7.2:9902", LINE2).expect("record the second runtime");
    assert_eq!(
        std::fs::read_to_string(&file).expect("read the file"),
        format!("tls://192.168.7.2:9901 {PLC}\ntls://192.168.7.2:9902 {LINE2}\n")
    );
    let names: Vec<_> = std::fs::read_dir(folder.join("tls"))
        .expect("list the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(names, ["known_runtimes"], "a temporary file was left");

    forget_computer(&file, "192.168.7.2").expect("forget the computer");
    assert_eq!(std::fs::read_to_string(&file).expect("read the file"), "");
    std::fs::remove_dir_all(&folder).ok();
}
