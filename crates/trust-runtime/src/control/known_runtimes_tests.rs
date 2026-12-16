//! The lines of truST's known runtimes (specification 11, 6.8.0b, "Known runtimes").

use super::sum_in;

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
