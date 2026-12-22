//! A slot that a function of the layer has no rule for (specification 49 §14 item 3, "A slot that a
//! function cannot take"): the functions that do something by the kind of a slot note an internal
//! error that the program can read in the slot's `LastError` and `Refusals`, and the kinds that
//! have a rule, a listener included, note none.

use std::net::TcpListener;

use trust_runtime::value::Value;

use super::{calls, entry, err, free_port, Call, Plc, FIONREAD, LOOPBACK};

/// The program of these tests: it calls one function of the layer on slot 1 of a kind the test names.
const INTERNAL: &str = include_str!("internal.st");

/// A program that gives the layer two writes of slot 1's block, the first with a send that failed
/// on a connection that is still open, and then sends 4 bytes twice.
const FAILED_SEND: &str = r#"
USING Comm;

PROGRAM Main
VAR
    ran : BOOL;
    h : RTS_IEC_HANDLE;
    res : RTS_IEC_RESULT;
    text : ARRAY[0..3] OF BYTE;
    i : INT;
    gots : ARRAY[0..1] OF DINT;
    codes : ARRAY[0..1] OF UDINT;
END_VAR
    IF NOT ran THEN
        ran := TRUE;
        h := SysSockCreate(SOCKET_AF_INET, SOCKET_STREAM, 0, ADR(res));
        SysSocket.TakeStream(n := 1, connected := TRUE, received := 0, busy := FALSE,
            state := LinkState#Connected, result := Errors.ERR_SOCK_TIMEDOUT);
        SysSocket.TakeStream(n := 1, connected := TRUE, received := 0, busy := FALSE,
            state := LinkState#Connected, result := Errors.ERR_OK);
        FOR i := 0 TO 1 DO
            gots[i] := __XINT_TO_DINT(SysSockSend(h, ADR(text), 4, SOCKET_MSG_DONTWAIT, ADR(res)));
            codes[i] := res;
        END_FOR;
    END_IF;
END_PROGRAM
"#;

/// The functions of the layer that do something by the kind of the slot, by the number the test gives
/// `cmd` and by the name they give in their words.
#[derive(Clone, Copy, PartialEq)]
enum Function {
    Writes = 1,
    Invoke = 2,
    Intake = 3,
    ReadReady = 4,
    WriteReady = 5,
}

impl Function {
    const ALL: [Function; 5] = [
        Function::Writes,
        Function::Invoke,
        Function::Intake,
        Function::ReadReady,
        Function::WriteReady,
    ];

    fn name(self) -> &'static str {
        match self {
            Function::Writes => "Writes",
            Function::Invoke => "Invoke",
            Function::Intake => "Intake",
            Function::ReadReady => "ReadReady",
            Function::WriteReady => "WriteReady",
        }
    }
}

/// The kinds a slot has, by the number the test gives `kindNo`.
#[derive(Clone, Copy, PartialEq)]
enum SlotKind {
    Free = 0,
    Stream = 1,
    Datagram = 2,
    Listener = 3,
    Waiting = 4,
}

impl SlotKind {
    const ALL: [SlotKind; 5] = [
        SlotKind::Free,
        SlotKind::Stream,
        SlotKind::Datagram,
        SlotKind::Listener,
        SlotKind::Waiting,
    ];

    fn name(self) -> &'static str {
        match self {
            SlotKind::Free => "free",
            SlotKind::Stream => "stream",
            SlotKind::Datagram => "datagram",
            SlotKind::Listener => "listener",
            SlotKind::Waiting => "waiting",
        }
    }
}

/// Whether the specification gives `function` a rule for a slot of `kind` (§14 item 3). No function
/// has one for a free slot. `Writes`, `Invoke` and `Intake` work on a slot's block and have one for
/// every other kind: a stream, a datagram socket, a slot that waits for a client, and a listener,
/// which has no block of its own, so that there is nothing for them to do. `ReadReady` and
/// `WriteReady` answer for the sockets that a handle names, a stream, a datagram socket and a
/// listener, and have none for a slot that waits for a client, which no handle names.
fn has_a_rule(function: Function, kind: SlotKind) -> bool {
    let answers_for_a_handle = matches!(function, Function::ReadReady | Function::WriteReady);
    match kind {
        SlotKind::Free => false,
        SlotKind::Waiting => !answers_for_a_handle,
        SlotKind::Stream | SlotKind::Datagram | SlotKind::Listener => true,
    }
}

/// Whether `function` answers `TRUE` on a slot of `kind` after the program set slot 1 up: `Invoke`
/// and `Intake` do when they did their work, `Invoke` by calling the block and `Intake` by taking
/// a write (the program sets the count of writes taken to one more than the block has had). The
/// others answer `FALSE`: `Writes` through `wrote`, and the two readiness checks because nothing
/// is ready on a slot that nothing has happened to.
fn answers_true(function: Function, kind: SlotKind) -> bool {
    matches!(function, Function::Invoke | Function::Intake) && has_a_rule(function, kind)
}

/// The refusals the layer counts for `function` on a slot of `kind` without a rule: one, and two for
/// `Intake`, which asks `Writes` first, and so meets the free slot twice.
fn refusals(function: Function, kind: SlotKind) -> u32 {
    if function == Function::Intake && kind == SlotKind::Free {
        2
    } else {
        1
    }
}

/// Runs `function` once on slot 1 as a slot of `kind` and gives the program's answer: `wrote` for
/// `Writes` and `answer` for the others.
fn run(plc: &mut Plc, function: Function, kind: SlotKind) -> (u32, bool) {
    plc.set("kindNo", Value::Int(kind as i16));
    plc.set("cmd", Value::Int(function as i16));
    plc.scan_allowing_internal_errors();
    (plc.udint("wrote"), plc.bool("answer"))
}

/// Catches a function that meets a slot it has no rule for and goes on as if nothing were wrong, one
/// that notes an error for a kind it has a rule for, and a note that is lost or counted twice
/// (§14 item 3): each of the five functions is called once on slot 1 as a slot of each of the five
/// kinds, and the specification's rule says which pairs are wrong. A free slot is wrong for all five
/// functions, and a slot that waits for a client for `ReadReady` and `WriteReady` only, which work
/// on the sockets that the program holds. For a pair that is wrong the slot's `LastError` is
/// `internal error: <the function's name> met a slot of a kind it does not take` and `Refusals` is
/// 1 (`Intake` on a free slot asks `Writes` first, which meets it as well: 2, with the words of
/// `Intake`); for each other pair, a listener's included, `LastError` is empty and `Refusals` is 0.
/// `Writes` gives 0 for a free slot and for a listener, which have no block. The answer is `FALSE`
/// where the function did nothing, and for the readiness checks of every slot, where nothing is
/// ready; `Invoke` and `Intake` answer `TRUE` where they worked.
#[test]
fn a_function_notes_an_internal_error_for_a_slot_it_has_no_rule_for_and_for_no_other() {
    let mut plc = Plc::with_program(INTERNAL, &[], &[]);
    for function in Function::ALL {
        for kind in SlotKind::ALL {
            let what = format!("{} on a {} slot", function.name(), kind.name());
            let (wrote, answer) = run(&mut plc, function, kind);
            let words = plc.text("SysSocket.Info[1].LastError");
            let count = plc.udint("SysSocket.Info[1].Refusals");
            if has_a_rule(function, kind) {
                assert_eq!(words, "", "{what}: no words");
                assert_eq!(count, 0, "{what}: no refusal");
            } else {
                assert_eq!(
                    words,
                    format!(
                        "internal error: {} met a slot of a kind it does not take",
                        function.name()
                    ),
                    "{what}: the function's words"
                );
                assert_eq!(count, refusals(function, kind), "{what}: the refusals");
            }
            if matches!(kind, SlotKind::Free | SlotKind::Listener) {
                assert_eq!(wrote, 0, "{what}: a slot with no block of its own gives 0");
            }
            assert_eq!(
                answer,
                answers_true(function, kind),
                "{what}: the function's answer"
            );
        }
    }
}

/// Catches a layer that notes an internal error for a slot that a program's own calls bring to a
/// function: a listener on a slot whose old block was written (§14 item 3). The first socket
/// connects to the test's server and is closed. The second takes its slot, so that it is a stream
/// with the old block's count of writes taken, more than 0; it binds and listens, and is then a
/// listener, which has no block of its own and so no writes: the count of writes taken stays
/// above 0 until a call takes what the runtime wrote. `SysSockIoctl` with `SOCKET_FIONREAD` does
/// that, which for a listener is nothing: the count becomes 0 (what `Writes` gives for a listener),
/// the slot is still a listener, and no words and no refusal are left. `SysSockSelect` over the
/// listener asks `ReadReady` and `WriteReady`, and answers `ERR_SOCK_TIMEDOUT` (16#20A) with 0 handles
/// and an empty mask: a listener with no client waiting is not ready to read, and is never ready
/// for a send. A layer that treats a listener as impossible in any of the four functions leaves the
/// words `internal error` and a refusal in slot 1, and every scan of every test also fails on them.
#[test]
fn a_listener_on_a_slot_whose_block_was_written_before_is_no_internal_error() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("the test's server");
    let port = server.local_addr().expect("its address").port();
    let listen = free_port();
    let mut plc = Plc::new(&[entry(port)], &[listen.to_string()]);

    // The first socket connects, which the runtime writes its block for, and is closed.
    assert_eq!(plc.create(0, 1), (err::OK, 0));
    plc.non_blocking(0);
    plc.address(LOOPBACK, port);
    plc.call(Call::Connect);
    assert_eq!(plc.call_until_ready(Call::Connect).0, err::OK, "connected");
    assert_eq!(plc.call(Call::Close).0, err::OK);
    plc.idle(3);

    // The second takes the slot, and is bound and listens.
    assert_eq!(plc.create(1, 1), (err::OK, 0));
    assert_eq!(
        plc.word("SysSocket.Info[1].Kind"),
        ("Stream".to_string(), 1),
        "the second socket took slot 1"
    );
    plc.non_blocking(1);
    plc.address(0, listen);
    assert_eq!(plc.call(Call::Bind).0, err::OK);
    plc.set("backlog", Value::DInt(1));
    assert_eq!(plc.call(Call::Listen).0, err::OK);
    assert_eq!(
        plc.word("SysSocket.Info[1].Kind"),
        ("Listener".to_string(), 3)
    );
    assert_ne!(
        plc.udint("SysSocket.Info[1].Seen"),
        0,
        "the listener has the old block's count of writes taken"
    );

    plc.set("slot", Value::Int(1));
    plc.set("option", Value::DInt(FIONREAD));
    assert_eq!(plc.call(Call::Ioctl).0, err::OK, "SOCKET_FIONREAD");
    assert_eq!(plc.dint("value"), 0, "a listener holds no bytes");
    assert_eq!(
        plc.udint("SysSocket.Info[1].Seen"),
        0,
        "the count of writes taken is what Writes gives for a listener"
    );
    assert_eq!(
        calls::select(&mut plc, 1, 0),
        (err::TIMEDOUT, 0, 0),
        "no client waits, and a listener takes no send"
    );
    assert_eq!(
        plc.word("SysSocket.Info[1].Kind"),
        ("Listener".to_string(), 3)
    );
    assert_eq!(plc.text("SysSocket.Info[1].LastError"), "");
    assert_eq!(plc.udint("SysSocket.Info[1].Refusals"), 0);
}

/// Catches a failed send that no call answers, so that a program goes on as if its bytes had gone
/// (§14 items 2 and 11, D6): a block shows for one write that a send failed while its connection is
/// still open, as it does when the scan falls between the send's failure and the connection's end.
/// The next `SysSockSend` answers 0 with that failure, `ERR_SOCK_TIMEDOUT` (16#20A), and the one
/// after it is taken.
#[test]
fn a_send_that_failed_on_an_open_connection_is_answered_once() {
    let mut plc = Plc::with_program(FAILED_SEND, &[], &[]);
    plc.scan();
    let answers: [(u32, i32); 2] = std::array::from_fn(|index| {
        (
            plc.udint(&format!("Main.codes[{index}]")),
            plc.dint(&format!("Main.gots[{index}]")),
        )
    });
    assert_eq!(answers, [(err::TIMEDOUT, 0), (err::OK, 4)]);
}
