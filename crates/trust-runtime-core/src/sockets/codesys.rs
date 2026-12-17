//! What a socket block's state and latest error mean as a result of CODESYS's `SysSocket`
//! library (specification 49 §14 items 2 and 6). The SysSocket layer's blocks carry two outputs
//! beyond the Comm library's, `SockResult` and `SockWrites`, which the runtime writes with each
//! write of the block's outputs. This module is where `SockResult` comes from, so that every
//! runtime gives a block the same result (§10 item 3). A compiled program calls nothing in the
//! runtime (specification 34 LOAD-06), so a Structured Text function cannot ask for it.

use super::cause::Cause;
use super::client::{LinkState, Outputs};

/// The values of the result codes of CODESYS's `Errors` list (CmpErrors2 Interfaces) that the
/// layer answers.
pub mod code {
    /// `ERR_OK`.
    pub const OK: u32 = 0x0;
    /// `ERR_FAILED`.
    pub const FAILED: u32 = 0x1;
    /// `ERR_PARAMETER`.
    pub const PARAMETER: u32 = 0x2;
    /// `ERR_NOT_SUPPORTED`.
    pub const NOT_SUPPORTED: u32 = 0x18;
    /// `ERR_SECURITY_CHECKS_FAILED`.
    pub const SECURITY_CHECKS_FAILED: u32 = 0x39;
    /// `ERR_SOCK_NOTINITIALIZED`.
    pub const SOCK_NOTINITIALIZED: u32 = 0x201;
    /// `ERR_SOCK_NOTSOCKET`.
    pub const SOCK_NOTSOCKET: u32 = 0x202;
    /// `ERR_SOCK_AFUNSUPPORTED`.
    pub const SOCK_AFUNSUPPORTED: u32 = 0x203;
    /// `ERR_SOCK_PROTOUNSUPPORTED`.
    pub const SOCK_PROTOUNSUPPORTED: u32 = 0x204;
    /// `ERR_SOCK_NOBUFFER`.
    pub const SOCK_NOBUFFER: u32 = 0x205;
    /// `ERR_SOCK_WOULDBLOCK`.
    pub const SOCK_WOULDBLOCK: u32 = 0x206;
    /// `ERR_SOCK_ADDRINUSE`.
    pub const SOCK_ADDRINUSE: u32 = 0x207;
    /// `ERR_SOCK_CONNREFUSED`.
    pub const SOCK_CONNREFUSED: u32 = 0x209;
    /// `ERR_SOCK_TIMEDOUT`.
    pub const SOCK_TIMEDOUT: u32 = 0x20A;
    /// `ERR_SOCK_HOSTNOTFOUND`.
    pub const SOCK_HOSTNOTFOUND: u32 = 0x20B;
    /// `ERR_SOCK_HOSTUNREACHABLE`.
    pub const SOCK_HOSTUNREACHABLE: u32 = 0x20C;
    /// `ERR_SOCK_ISCONNECTED`.
    pub const SOCK_ISCONNECTED: u32 = 0x20D;
    /// `ERR_SOCK_NOTCONNECTED`.
    pub const SOCK_NOTCONNECTED: u32 = 0x20E;
    /// `ERR_SOCK_MSGSIZE`.
    pub const SOCK_MSGSIZE: u32 = 0x210;
    /// `ERR_SOCK_CLOSED`.
    pub const SOCK_CLOSED: u32 = 0x211;
}

/// The result code a cause gives (§14 item 6, the table): the nearest code of CODESYS's list.
#[must_use]
pub const fn of_cause(cause: Cause) -> u32 {
    match cause {
        Cause::None => code::OK,
        // CODESYS has no code for a refusal by a list of what a program may reach; its code for a
        // failed security check is the nearest (D11), and `PortDenied` is a refusal of the same kind.
        Cause::NotAllowed | Cause::PortDenied => code::SECURITY_CHECKS_FAILED,
        Cause::CannotResolve => code::SOCK_HOSTNOTFOUND,
        Cause::Refused => code::SOCK_CONNREFUSED,
        Cause::NoAnswer | Cause::PeerSilent => code::SOCK_TIMEDOUT,
        Cause::Unreachable => code::SOCK_HOSTUNREACHABLE,
        Cause::ClosedByPeer | Cause::ConnectionLost | Cause::Aborted => code::SOCK_CLOSED,
        Cause::PortInUse => code::SOCK_ADDRINUSE,
        Cause::SendBusy => code::SOCK_WOULDBLOCK,
        Cause::NotConnected => code::SOCK_NOTCONNECTED,
        Cause::TxLengthTooLarge | Cause::NoBuffer | Cause::NoFreeSocket => code::SOCK_NOBUFFER,
        Cause::DatagramTooLarge => code::SOCK_MSGSIZE,
        Cause::NoNetwork => code::SOCK_NOTINITIALIZED,
        Cause::Other => code::FAILED,
    }
}

/// The result a block shows, from its `Error`, its `ErrorID` and its `State` (§14 item 6): the
/// code of the error while `error` is set, whatever the state; otherwise `ERR_OK` for a block
/// that is connected, `ERR_SOCK_WOULDBLOCK` for one that resolves, connects, listens without a
/// client or opens, and `ERR_SOCK_NOTCONNECTED` for one that is switched off.
#[must_use]
pub const fn status(error: bool, cause: Cause, state: LinkState) -> u32 {
    if error {
        return of_cause(cause);
    }
    match state {
        LinkState::Connected => code::OK,
        LinkState::Connecting => code::SOCK_WOULDBLOCK,
        LinkState::Disabled => code::SOCK_NOTCONNECTED,
        // A failed attempt shows its error; one that shows none is a failure all the same.
        LinkState::Failed => code::FAILED,
    }
}

/// The result of the write `outputs` (§14 item 2): what `SockResult` is set to.
#[must_use]
pub const fn result(outputs: &Outputs) -> u32 {
    status(outputs.error, outputs.error_id, outputs.state)
}

#[cfg(test)]
mod tests;
