//! Specification 44 NX-23, NX-25 and NX-32 and specification 48 RU-94: what an entry of library code
//! is given of the kernel's call, and what its own calls hand to the kernel. The kernel here writes
//! down each call that reaches it through [`LIBRARY_API`](crate::kernel::LIBRARY_API), as a module's
//! calls do.

extern crate std;

use core::cell::Cell;
use std::string::String;
use std::vec::Vec;
use std::{format, vec};

use super::{run, BufferError, Call, Id, Previous, Records};
use crate::kernel::LibrarySink;
use crate::library::{form, part, reason, result, Buffer, ConstArea, Handle, LibCx, NO_INSTANCE};
use crate::{Area, Fault, FaultCode, FaultRecord, State, Str, INTERFACE_VERSION};

/// 12 bytes at an alignment of 4.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shared {
    listeners: u32,
    port: u16,
    open: [u8; 2],
    last: u32,
}

// SAFETY: integers and an array of them, without a gap.
#[allow(unsafe_code)]
unsafe impl State for Shared {}

/// 16 bytes at an alignment of 8.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Socket {
    since: i64,
    state: [u8; 2],
    port: u16,
    handle: Handle,
}

// SAFETY: as for `Shared`.
#[allow(unsafe_code)]
unsafe impl State for Socket {}

/// Writes down each call and gives `answer`; what it writes for library code is 1, 2, 3 and so on.
#[derive(Default)]
struct Notes {
    calls: Vec<String>,
    answer: u32,
}

impl Notes {
    fn note(&mut self, call: String) -> u32 {
        self.calls.push(call);
        self.answer
    }

    fn fill(&self, out: &mut [u8]) {
        if self.answer == result::DONE {
            (1..).zip(out).for_each(|(value, byte)| *byte = value);
        }
    }
}

impl LibrarySink for Notes {
    fn read(&mut self, instance: u32, member: u32, out: Option<&mut [u8]>) -> u32 {
        let out = out.unwrap();
        // Miri refuses a byte without a value here, such as one between two fields.
        assert!(out.iter().all(|byte| *byte == 0), "{out:?}");
        self.fill(out);
        self.note(format!("read {instance} {member} {}", out.len()))
    }

    fn write(&mut self, instance: u32, member: u32, bytes: Option<&[u8]>) -> u32 {
        self.note(format!("write {instance} {member} {:?}", bytes.unwrap()))
    }

    fn buffer(&mut self, instance: u32, member: u32, out: Option<&mut Buffer>) -> u32 {
        *out.unwrap() = Buffer {
            instance,
            member,
            len: 12,
        };
        self.note(format!("buffer {instance} {member}"))
    }

    fn buffer_read(&mut self, buffer: Option<Buffer>, offset: u32, out: Option<&mut [u8]>) -> u32 {
        let (buffer, out) = (buffer.unwrap(), out.unwrap());
        self.fill(out);
        self.note(format!(
            "buffer_read {} {} {offset} {}",
            buffer.instance,
            buffer.member,
            out.len()
        ))
    }

    fn buffer_write(&mut self, buffer: Option<Buffer>, offset: u32, bytes: Option<&[u8]>) -> u32 {
        let buffer = buffer.unwrap();
        self.note(format!(
            "buffer_write {} {} {offset} {:?}",
            buffer.instance,
            buffer.member,
            bytes.unwrap()
        ))
    }

    fn stage(&mut self, instance: u32, form: u32, record: Option<&[u8]>) -> u32 {
        self.note(format!("stage {instance} {form} {:?}", record.unwrap()))
    }

    fn continues(&mut self, instance: u32, out: Option<&mut u32>) -> u32 {
        *out.unwrap() = 8;
        self.note(format!("continues {instance}"))
    }

    fn answer(&mut self, _: Option<&[u8]>) -> u32 {
        unreachable!("no part calls it")
    }
}

/// Runs `body` as the kernel runs an entry: with `cx`, the state block that begins `start` bytes into
/// `block` and takes `len`, the instances' kinds and `notes` behind the kernel's functions.
fn entered<S: State, I: State>(
    cx: &mut LibCx,
    (block, start, len): (&mut [u64], usize, u32),
    kinds: &[u32],
    notes: &mut Notes,
    body: impl for<'c> FnOnce(Call<'c, S, I>) -> Result<(), Fault>,
) -> u32 {
    let bytes = block.as_mut_ptr().cast::<u8>();
    cx.state = Area {
        base: bytes.wrapping_add(start),
        len,
    };
    cx.kinds = kinds.as_ptr();
    cx.instances = u32::try_from(kinds.len()).unwrap();
    let mut sink: &mut dyn LibrarySink = notes;
    cx.kernel = (&raw mut sink).cast();
    run(cx, body)
}

/// Runs `body` on two sockets, whose state block takes 16 + 2 × 16 = 48 bytes, and gives the code that
/// the entry returned and what it left in its context.
fn with_two_sockets(
    notes: &mut Notes,
    body: impl for<'c> FnOnce(Call<'c, Shared, Socket>) -> Result<(), Fault>,
) -> (u32, LibCx) {
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    let mut block = [0; 6];
    let code = entered(&mut cx, (&mut block, 0, 48), &[0, 0], notes, body);
    (code, cx)
}

/// Every byte of `block` that is not 0, with its place.
fn written(block: &[u64]) -> Vec<(usize, u8)> {
    let bytes = block.iter().flat_map(|word| word.to_ne_bytes());
    bytes.enumerate().filter(|&(_, byte)| byte != 0).collect()
}

/// NX-23: the shared record's bytes `S` and an instance's `R` are each rounded up to the larger of the
/// two alignments, and the record of instance `i` begins at `S + i × R`. 12 bytes at 4 and 16 at 8:
/// `S` 16 and `R` 16, so `last` of the shared record, 8 bytes into it, lies at 8, and `port` of
/// instance 2, 10 bytes into its record, at 16 + 2 × 16 + 10 = 58. Then 8 bytes at 8 and 6 at 2: `S` 8
/// and `R` 8, so the last 2 bytes of instance 1 lie at 8 + 8 + 4 = 20. Then no shared record: 4 bytes
/// each, instance 1 at 4. Catches a family that writes its records where the kernel keeps other ones:
/// packed without the rounding, or rounded each to its own alignment.
#[test]
fn each_record_lies_where_the_kernel_keeps_it() {
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    let mut notes = Notes::default();
    let mut block = [0; 8];
    let code = entered::<Shared, Socket>(
        &mut cx,
        (&mut block, 0, 64),
        &[0; 3],
        &mut notes,
        |mut call| {
            call.records.shared_mut().last = u32::from_ne_bytes([1, 0, 0, 2]);
            call.records.record_mut(Id(2)).port = u16::from_ne_bytes([3, 4]);
            assert_eq!(call.records.shared().last, u32::from_ne_bytes([1, 0, 0, 2]));
            assert_eq!(call.records.record(Id(2)).port, u16::from_ne_bytes([3, 4]));
            assert_eq!(*call.records.record(Id(1)), Socket::default());
            Ok(())
        },
    );
    assert_eq!(code, 0);
    assert_eq!(written(&block), [(8, 1), (11, 2), (58, 3), (59, 4)]);

    let mut block = [0; 3];
    let code = entered::<u64, [u16; 3]>(
        &mut cx,
        (&mut block, 0, 24),
        &[0; 2],
        &mut notes,
        |mut call| {
            call.records.record_mut(Id(1))[2] = u16::from_ne_bytes([5, 6]);
            Ok(())
        },
    );
    assert_eq!((code, written(&block)), (0, vec![(20, 5), (21, 6)]));

    let mut block = [0; 1];
    let code = entered::<(), [u8; 4]>(
        &mut cx,
        (&mut block, 0, 8),
        &[0; 2],
        &mut notes,
        |mut call| {
            *call.records.record_mut(Id(1)) = [7, 0, 0, 8];
            Ok(())
        },
    );
    assert_eq!((code, written(&block)), (0, vec![(4, 7), (7, 8)]));
}

/// An entry runs its body only on a state block of its own records: 16 bytes and 16 for each
/// instance, from an address that is a multiple of 8. Catches library code that works past its block,
/// or on records that lie across those of another build of it.
#[test]
fn a_block_that_is_not_one_of_these_records_is_refused() {
    let refused = |start: usize, len: u32, instances: usize| {
        let mut cx = LibCx::new(0, part::EXCHANGE, 0);
        let kinds = vec![0; instances];
        let code = entered::<Shared, Socket>(
            &mut cx,
            (&mut [0; 16], start, len),
            &kinds,
            &mut Notes::default(),
            |_| unreachable!("the body runs on a block of {len} bytes"),
        );
        assert_eq!(code, FaultCode::ModuleInternal as u32, "{len}");
        (cx.fault.stmt, cx.fault.detail)
    };
    // The block of two instances for three, 8 bytes too many, a wrong place, no instance, and less
    // than the shared record.
    for (start, len, instances) in [(0, 48, 3), (0, 72, 3), (4, 64, 3), (0, 16, 0), (0, 8, 1)] {
        assert_eq!(
            refused(start, len, instances),
            (
                NO_INSTANCE,
                [i64::from(len), i64::try_from(instances).unwrap(), 0]
            )
        );
    }
    // Records without bytes: the kernel keeps nothing for an instance.
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    let mut block = [0; 1];
    let code = entered::<u64, ()>(
        &mut cx,
        (&mut block, 0, 8),
        &[0; 3],
        &mut Notes::default(),
        |mut call| {
            *call.records.record_mut(Id(2)) = ();
            *call.records.shared_mut() = 1;
            Ok(())
        },
    );
    assert_eq!((code, block), (0, [1]));
}

/// NX-23 for the running program's block, which Convert receives as bytes: 48 bytes hold the shared
/// record and two instances', whatever the new program has. A number that no instance has gives no
/// record, and an instance of another call a record of the block, never memory past it.
#[test]
fn the_running_programs_block_gives_its_own_records() {
    // Words, so that the block lies at a multiple of 8; instance 1 begins at 16 + 16 = 32.
    let words = [0u64, 0, 0, 0, 7, 0];
    let block = words.as_bytes();
    let records = Records::<Shared, Socket>::of(block).unwrap();
    assert_eq!(*records.shared(), Shared::default());
    assert_eq!(
        (records.record(Id(0)).since, records.record(Id(1)).since),
        (0, 7)
    );
    assert_eq!(records.record(Id(u32::MAX)).since, 7);
    let previous = Previous::<Shared, Socket>::of(block).unwrap();
    assert_eq!(*previous.shared(), Shared::default());
    assert_eq!(previous.record(1).map(|socket| socket.since), Some(7));
    assert_eq!(previous.record(2), None);
    for len in [0, 15, 16, 40] {
        assert!(
            Records::<Shared, Socket>::of(&block[..len]).is_none(),
            "{len}"
        );
    }
    assert!(Records::<Shared, Socket>::of(&block[4..36]).is_none());
}

/// §8.3: an entry runs on a kernel of its own interface version only, and says both. Catches a
/// library that reads another release's context as its own.
#[test]
fn another_interface_version_is_refused() {
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    cx.version = INTERFACE_VERSION + 1;
    let code = entered::<(), u64>(
        &mut cx,
        (&mut [0], 0, 8),
        &[0],
        &mut Notes::default(),
        |_| unreachable!("the body runs on another interface"),
    );
    assert_eq!(code, 16);
    let version = i64::from(INTERFACE_VERSION);
    assert_eq!(
        (cx.fault.stmt, cx.fault.detail),
        (NO_INSTANCE, [version + 1, version, 0])
    );
    let nowhere = run::<(), u64>(core::ptr::null_mut(), |_| unreachable!("no context"));
    assert_eq!(nowhere, 16);
}

/// NX-25: what the kernel says about a call reaches the body, each fact in its own place.
#[test]
fn the_body_knows_what_the_kernel_says() {
    let previous = [9u8, 8, 7];
    let mut cx = LibCx::new(0, part::OPERATION, reason::WAKE | reason::MORE);
    cx.instance = 1;
    (cx.now_ns, cx.logical_ns) = (12, 34);
    cx.previous = ConstArea {
        base: previous.as_ptr(),
        len: 3,
    };
    cx.previous_version = 5;
    let kinds = [2, 0, 1];
    let mut seen = false;
    let code = entered::<(), u64>(
        &mut cx,
        (&mut [0; 3], 0, 24),
        &kinds,
        &mut Notes::default(),
        |call| {
            let facts = call.facts;
            assert_eq!((facts.call, facts.retired), (0b10_0100, Some(Id(1))));
            let instances: Vec<Id> = facts.instances().collect();
            assert_eq!(instances, [Id(0), Id(1), Id(2)]);
            assert_eq!(
                instances
                    .iter()
                    .map(|&id| facts.kind(id))
                    .collect::<Vec<_>>(),
                [2, 0, 1]
            );
            assert_eq!((facts.instance(2), facts.instance(3)), (Some(Id(2)), None));
            assert_eq!((facts.now_ns, facts.logical_ns), (12, 34));
            assert_eq!(
                (facts.previous, facts.previous_version),
                (&[9, 8, 7][..], 5)
            );
            seen = true;
            Ok(())
        },
    );
    assert_eq!((code, seen), (0, true));
}

/// NX-25: the running program's block is empty outside Convert, and an empty one may lie nowhere. It
/// is a block of records without bytes, whatever their alignment, and each of any number of
/// instances has the one there is. Catches a slice at no address, which Rust does not allow, one at an
/// odd address, and an instance without a record.
#[test]
fn an_empty_block_may_lie_nowhere() {
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    cx.previous = ConstArea {
        base: core::ptr::null(),
        len: 0,
    };
    let code = entered::<(), u64>(
        &mut cx,
        (&mut [0], 0, 8),
        &[0],
        &mut Notes::default(),
        |call| {
            assert_eq!(call.facts.previous, []);
            let previous = Previous::<[u64; 0], ()>::of(call.facts.previous).unwrap();
            assert_eq!(
                (previous.record(0), previous.record(3)),
                (Some(&()), Some(&()))
            );
            Ok(())
        },
    );
    assert_eq!(code, 0);
}

/// NX-25: the kernel is lent bytes for a member that all hold a value, also the one of a `STRING[3]`
/// that belongs to no field; its text begins with the length, here 1, 2 as the kernel wrote them.
/// Catches, under Miri, a byte that a move of the area left without a value.
#[test]
fn a_member_is_read_into_bytes_that_hold_a_value() {
    let mut notes = Notes::default();
    let (code, _) = with_two_sockets(&mut notes, |mut call| {
        let length = call.kernel.read(Id(0), 3, |text: &Str<3>| text.len.get())?;
        assert_eq!(length, u16::from_ne_bytes([1, 2]));
        Ok(())
    });
    assert_eq!((code, notes.calls), (0, vec![String::from("read 0 3 6")]));
}

/// NX-25: each call reaches the kernel with its arguments, and its answer reaches the caller. A
/// `UINT` takes 2 bytes. A `STRING[3]` takes its length, 3 bytes of text and one that belongs to no
/// field, which is 0 like the text's own rest: `ab` is 2, 0, `a`, `b`, 0, 0. Catches an argument lost
/// or swapped, a length in elements, and a byte that changes with every write of the same text.
#[test]
fn each_call_reaches_the_kernel_with_its_arguments() {
    let mut notes = Notes::default();
    let (code, _) = with_two_sockets(&mut notes, |mut call| {
        let kernel = &mut call.kernel;
        let port = kernel.read(Id(1), 2, Cell::<u16>::get)?;
        assert_eq!(port, u16::from_ne_bytes([1, 2]));
        kernel.write(Id(1), 3, |text: &Str<3>| {
            text.len.set(2);
            text.data[0].set(b'a');
            text.data[1].set(b'b');
        })?;
        let buffer = kernel.buffer(Id(0), 4)?.unwrap();
        assert_eq!((buffer.instance, buffer.member, buffer.len), (0, 4, 12));
        let mut out = [0; 3];
        kernel.buffer_read(&buffer, 5, &mut out)?;
        assert_eq!(out, [1, 2, 3]);
        // The bytes of a record, without a copy.
        call.records.record_mut(Id(1)).state = [6, 7];
        let record = call.records.record(Id(1));
        kernel.buffer_write(&buffer, 6, &record.state)?;
        kernel.stage(Some(Id(1)), form::EVENT, record.state.as_bytes())?;
        kernel.stage(None, form::LINK_STATE, &[])?;
        assert_eq!(kernel.continues(Id(1))?, Some(8));
        Ok(())
    });
    assert_eq!(code, 0);
    assert_eq!(
        notes.calls,
        [
            "read 1 2 2",
            "write 1 3 [2, 0, 97, 98, 0, 0]",
            "buffer 0 4",
            "buffer_read 0 4 5 3",
            "buffer_write 0 4 6 [6, 7]",
            "stage 1 2 [6, 7]",
            "stage 4294967295 1 []",
            "continues 1",
        ]
    );
}

/// NX-25: 2 says that an instance continues none, and 8 to 12 which check of a buffer's reference
/// failed. None of them is an error of the library. Catches a block with a wrong buffer that ends the
/// whole program.
#[test]
fn an_answer_that_is_no_misuse_is_no_error() {
    let mut notes = Notes {
        answer: result::NONE,
        ..Notes::default()
    };
    with_two_sockets(&mut notes, |mut call| {
        assert_eq!(call.kernel.continues(Id(0)), Ok(None));
        Ok(())
    });
    let checks = [
        (8, BufferError::Null),
        (9, BufferError::NoVariable),
        (10, BufferError::OtherGeneration),
        (11, BufferError::NotKept),
        (12, BufferError::OutsideArea),
    ];
    for (answer, error) in checks {
        notes.answer = answer;
        with_two_sockets(&mut notes, |mut call| {
            assert_eq!(call.kernel.buffer(Id(0), 4), Ok(Err(error)));
            Ok(())
        });
    }
}

/// NX-25, NX-32: a call that is misuse is an error of every function, and nothing of its answer is
/// used; the entry then returns `ModuleInternal`, 16, unless its body goes on. Catches library code
/// that works on with a value that the kernel never gave.
#[test]
fn a_misuse_is_an_error() {
    let mut notes = Notes {
        answer: result::MISUSE,
        ..Notes::default()
    };
    let (code, _) = with_two_sockets(&mut notes, |mut call| {
        let kernel = &mut call.kernel;
        let buffer = Buffer::default();
        let refused = [
            kernel.read(Id(0), 9, |_: &Cell<u8>| unreachable!("no member was read")),
            kernel.write(Id(0), 9, |_: &Cell<u8>| ()),
            kernel.buffer(Id(0), 9).map(|_| ()),
            kernel.buffer_read(&buffer, 0, &mut [0]),
            kernel.buffer_write(&buffer, 0, &[0]),
            kernel.stage(None, 9, &[]),
            kernel.continues(Id(9)).map(|_| ()),
        ];
        assert_eq!(refused, [Err(Fault::new(FaultCode::ModuleInternal)); 7]);
        refused[0]
    });
    assert_eq!((code, notes.calls.len()), (16, 7));
}

/// NX-25: the operation writes when it must run next, `i64::MAX` for none, and that it has work left,
/// the exchange that it gave the operation work. Of several times that one call names, for several
/// sockets, the earliest holds. Catches a socket whose time-out is late because another one asked
/// after it.
#[test]
fn a_call_leaves_the_kernel_the_earliest_time_and_its_work() {
    let mut notes = Notes::default();
    let (_, cx) = with_two_sockets(&mut notes, |mut call| {
        call.kernel.run_at(50);
        call.kernel.run_at(30);
        call.kernel.run_at(40);
        Ok(())
    });
    assert_eq!((cx.deadline_ns, cx.more, cx.wake), (30, 0, 0));
    let (_, cx) = with_two_sockets(&mut notes, |mut call| {
        call.kernel.more();
        Ok(())
    });
    assert_eq!((cx.deadline_ns, cx.more, cx.wake), (i64::MAX, 1, 0));
    let (_, cx) = with_two_sockets(&mut notes, |mut call| {
        call.kernel.wake();
        Ok(())
    });
    assert_eq!((cx.deadline_ns, cx.more, cx.wake), (i64::MAX, 0, 1));
}

/// NX-32: an entry that ends with a fault returns its code and leaves the code, the instance that the
/// fault concerns, `0xFFFF_FFFF` for none, and three numbers of detail. A fault that has no record of
/// its own concerns no instance, also when the body made one of another fault before. Catches a
/// report that names an instance which has nothing to do with the fault.
#[test]
fn a_fault_leaves_its_code_its_instance_and_its_numbers() {
    let mut notes = Notes::default();
    let record = |code, stmt, detail| FaultRecord { code, stmt, detail };
    let (code, cx) = with_two_sockets(&mut notes, |mut call| {
        Err(call
            .kernel
            .fault(FaultCode::RustFault, Some(Id(1)), [7, 8, 9]))
    });
    assert_eq!((code, cx.fault), (20, record(20, 1, [7, 8, 9])));
    let (code, cx) = with_two_sockets(&mut notes, |mut call| {
        Err(call.kernel.fault(FaultCode::Overflow, None, [0; 3]))
    });
    assert_eq!((code, cx.fault), (3, record(3, 0xFFFF_FFFF, [0; 3])));
    let (code, cx) = with_two_sockets(&mut notes, |mut call| {
        let _ = call
            .kernel
            .fault(FaultCode::Overflow, Some(Id(1)), [7, 8, 9]);
        Err(Fault::new(FaultCode::RustFault))
    });
    assert_eq!((code, cx.fault), (20, record(20, 0xFFFF_FFFF, [0; 3])));
}

/// RU-94: a zeroed record holds no handle, and a record's bytes are those of its fields.
#[test]
fn a_record_is_its_bytes() {
    let socket = Socket {
        since: i64::from_ne_bytes([1, 2, 3, 4, 5, 6, 7, 8]),
        state: [9, 10],
        port: u16::from_ne_bytes([11, 12]),
        handle: Handle(u32::from_ne_bytes([13, 14, 15, 16])),
    };
    let expected: Vec<u8> = (1..=16).collect();
    assert_eq!(socket.as_bytes(), expected);
    assert_eq!(Socket::default().handle, Handle::NONE);
    assert_eq!(Handle::NONE.as_bytes(), [0; 4]);
    assert_eq!(().as_bytes(), []);
}
