//! Specification 49 §14 item 6: each expected value is a row of the table there, worked out by
//! hand from CODESYS's `Errors` list. Each test names the wrong behaviour it catches.

use super::*;
use alloc::string::String;

/// Catches a cause answered with another code than the table gives it: a refused connection
/// reported as a timeout, or a peer's close as a failure of the network, so that a program's
/// `IF Result = Errors.ERR_SOCK_CONNREFUSED` or `ERR_SOCK_CLOSED` never matches.
#[test]
fn each_cause_has_the_code_the_table_gives() {
    let table = [
        (Cause::None, 0x0),
        (Cause::NotAllowed, 0x39),
        (Cause::CannotResolve, 0x20B),
        (Cause::Refused, 0x209),
        (Cause::NoAnswer, 0x20A),
        (Cause::Unreachable, 0x20C),
        (Cause::ClosedByPeer, 0x211),
        (Cause::ConnectionLost, 0x211),
        (Cause::PeerSilent, 0x20A),
        (Cause::PortInUse, 0x207),
        (Cause::PortDenied, 0x39),
        (Cause::SendBusy, 0x206),
        (Cause::NotConnected, 0x20E),
        (Cause::TxLengthTooLarge, 0x205),
        (Cause::DatagramTooLarge, 0x210),
        (Cause::Aborted, 0x211),
        (Cause::NoBuffer, 0x205),
        (Cause::NoFreeSocket, 0x205),
        (Cause::NoNetwork, 0x201),
        (Cause::Other, 0x1),
    ];
    assert_eq!(
        table.len(),
        20,
        "the table has a row for each of the 20 values of §7"
    );
    for (cause, expected) in table {
        assert_eq!(of_cause(cause), expected, "{cause:?}");
    }
}

/// Catches a constant of the module that differs from CODESYS's list (`CmpErrors2 Interfaces`),
/// which a program that compares a result with its own `Errors.ERR_...` would never match.
#[test]
fn each_code_has_the_value_of_codesys_list() {
    let table = [
        (code::OK, 0x0),
        (code::FAILED, 0x1),
        (code::PARAMETER, 0x2),
        (code::NOT_SUPPORTED, 0x18),
        (code::SECURITY_CHECKS_FAILED, 0x39),
        (code::SOCK_NOTINITIALIZED, 0x201),
        (code::SOCK_NOTSOCKET, 0x202),
        (code::SOCK_AFUNSUPPORTED, 0x203),
        (code::SOCK_PROTOUNSUPPORTED, 0x204),
        (code::SOCK_NOBUFFER, 0x205),
        (code::SOCK_WOULDBLOCK, 0x206),
        (code::SOCK_ADDRINUSE, 0x207),
        (code::SOCK_CONNREFUSED, 0x209),
        (code::SOCK_TIMEDOUT, 0x20A),
        (code::SOCK_HOSTNOTFOUND, 0x20B),
        (code::SOCK_HOSTUNREACHABLE, 0x20C),
        (code::SOCK_ISCONNECTED, 0x20D),
        (code::SOCK_NOTCONNECTED, 0x20E),
        (code::SOCK_MSGSIZE, 0x210),
        (code::SOCK_CLOSED, 0x211),
    ];
    for (found, expected) in table {
        assert_eq!(found, expected, "{expected:#X}");
    }
}

/// Catches a block that shows no error answering by anything but its state: a connected one is
/// `ERR_OK`, one that still connects `ERR_SOCK_WOULDBLOCK` (so that a program polls again), one
/// that is switched off `ERR_SOCK_NOTCONNECTED`, and a failed attempt that gives no error, which
/// no block does, `ERR_FAILED`.
#[test]
fn a_block_without_an_error_answers_by_its_state() {
    let table = [
        (LinkState::Connected, 0x0),
        (LinkState::Connecting, 0x206),
        (LinkState::Disabled, 0x20E),
        (LinkState::Failed, 0x1),
    ];
    for (state, expected) in table {
        assert_eq!(status(false, Cause::None, state), expected, "{state:?}");
    }
}

/// Catches an error that the state hides. A server whose client left shows `Connecting`, as it
/// listens again, with the end's error (§5 item 2), and a block switched off keeps its last
/// failure (§14 item 7): each is answered with the error's code, so that a program that polls
/// `SysSockRecv` learns that the peer closed (`ERR_SOCK_CLOSED`) and not that it must wait.
#[test]
fn an_error_outranks_the_state() {
    for state in [
        LinkState::Connected,
        LinkState::Connecting,
        LinkState::Disabled,
        LinkState::Failed,
    ] {
        assert_eq!(status(true, Cause::ClosedByPeer, state), 0x211, "{state:?}");
        assert_eq!(status(true, Cause::Refused, state), 0x209, "{state:?}");
    }
}

/// Catches a result read from another output than the write's own: the result of `outputs` is
/// that of its `error`, its `error_id` and its `state`, and nothing else in it, `connected` and
/// `received` among them, changes it.
#[test]
fn the_result_of_a_write_is_read_from_its_error_and_state() {
    let outputs = Outputs {
        connected: true,
        received: 7,
        busy: true,
        done: true,
        error: true,
        error_id: Cause::NotAllowed,
        last_error: String::from("not allowed"),
        state: LinkState::Connected,
        client: None,
    };
    assert_eq!(
        result(&outputs),
        0x39,
        "a refused send of a connected block"
    );
    let calm = Outputs {
        error: false,
        error_id: Cause::None,
        ..outputs
    };
    assert_eq!(result(&calm), 0x0, "the same block, its send done");
}
