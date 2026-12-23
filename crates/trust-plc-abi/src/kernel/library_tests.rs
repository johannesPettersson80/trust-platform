//! Specification 44 NX-25: what reaches the kernel of a call that library code makes. The library
//! here is a function of this process that calls the kernel's functions as a module does.

extern crate std;

use std::format;
use std::string::String;
use std::vec::Vec;

use super::{LibEntry, LibrarySink, LIBRARY_API};
use crate::library::{part, reason, result, Buffer, LibCx, NO_INSTANCE};
use crate::INTERFACE_VERSION;

/// Writes down each call, and answers with 100 plus the function's place in `LibApi`.
#[derive(Default)]
struct Notes {
    calls: Vec<String>,
}

impl LibrarySink for Notes {
    fn member(&mut self, instance: u32, name: Option<&[u8]>, out: Option<&mut u32>) -> u32 {
        self.calls
            .push(format!("member {instance} {name:?} {}", out.is_some()));
        if let Some(out) = out {
            *out = 7;
        }
        101
    }

    fn read(&mut self, instance: u32, member: u32, out: Option<&mut [u8]>) -> u32 {
        let len = out.as_ref().map(|out| out.len());
        self.calls.push(format!("read {instance} {member} {len:?}"));
        if let Some(out) = out {
            out.fill(9);
        }
        102
    }

    fn write(&mut self, instance: u32, member: u32, bytes: Option<&[u8]>) -> u32 {
        self.calls
            .push(format!("write {instance} {member} {bytes:?}"));
        103
    }

    fn buffer(&mut self, instance: u32, member: u32, out: Option<&mut Buffer>) -> u32 {
        self.calls
            .push(format!("buffer {instance} {member} {}", out.is_some()));
        if let Some(out) = out {
            *out = Buffer {
                instance: 6,
                member: 7,
                len: 12,
            };
        }
        104
    }

    fn buffer_read(&mut self, buffer: Option<Buffer>, offset: u32, out: Option<&mut [u8]>) -> u32 {
        let named = buffer.map(|buffer| (buffer.instance, buffer.member, buffer.len));
        let len = out.as_ref().map(|out| out.len());
        self.calls
            .push(format!("buffer_read {named:?} {offset} {len:?}"));
        if let Some(out) = out {
            out.fill(5);
        }
        105
    }

    fn buffer_write(&mut self, buffer: Option<Buffer>, offset: u32, bytes: Option<&[u8]>) -> u32 {
        let named = buffer.map(|buffer| (buffer.instance, buffer.member, buffer.len));
        self.calls
            .push(format!("buffer_write {named:?} {offset} {bytes:?}"));
        106
    }

    fn stage(&mut self, instance: u32, form: u32, record: Option<&[u8]>) -> u32 {
        self.calls
            .push(format!("stage {instance} {form} {record:?}"));
        107
    }

    fn continues(&mut self, instance: u32, out: Option<&mut u32>) -> u32 {
        self.calls
            .push(format!("continues {instance} {}", out.is_some()));
        if let Some(out) = out {
            *out = 8;
        }
        108
    }

    fn answer(&mut self, answer: Option<&[u8]>) -> u32 {
        self.calls.push(format!("answer {answer:?}"));
        109
    }
}

/// Defines a stand-in for an entry of library code, in the calling convention of `LibEntryFn`.
macro_rules! library_entry {
    ($name:ident($cx:ident) $body:block) => {
        #[cfg(target_arch = "x86_64")]
        #[allow(unsafe_code)]
        extern "sysv64" fn $name($cx: *mut LibCx) -> u32 $body
        #[cfg(not(target_arch = "x86_64"))]
        #[allow(unsafe_code)]
        extern "C" fn $name($cx: *mut LibCx) -> u32 $body
    };
}

library_entry!(calls_each_function(cx) {
    // SAFETY: the test's kernel calls with its own context, whose functions are `LIBRARY_API`.
    let api = unsafe { &*(*cx).api };
    let (mut number, mut bytes, mut buffer) = (0u32, [0u8; 3], Buffer::default());
    let answers = [
        (api.member)(cx, 1, c"Rx".as_ptr().cast(), 2, &raw mut number),
        (api.read)(cx, 2, 3, bytes.as_mut_ptr(), 3),
        (api.write)(cx, 4, 5, [6u8, 7].as_ptr(), 2),
        (api.buffer)(cx, 6, 7, &raw mut buffer),
    ];
    if answers != [101, 102, 103, 104] || number != 7 || bytes != [9; 3] {
        return 1;
    }
    let answers = [
        (api.buffer_read)(cx, &raw const buffer, 8, bytes.as_mut_ptr(), 2),
        (api.buffer_write)(cx, &raw const buffer, 9, [1u8].as_ptr(), 1),
        (api.stage)(cx, NO_INSTANCE, 2, [3u8; 4].as_ptr(), 4),
        (api.continues)(cx, 10, &raw mut number),
        (api.answer)(cx, [4u8].as_ptr(), 1),
    ];
    if answers != [105, 106, 107, 108, 109] || number != 8 || bytes != [5, 5, 9] {
        return 2;
    }
    0
});

/// Catches a function that hands its call on with an argument lost, swapped or of another place, that
/// loses the kernel's answer, or that writes where library code did not say.
#[test]
fn each_function_reaches_the_kernel_with_its_arguments_and_gives_its_answer() {
    let mut notes = Notes::default();
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    let code = LibEntry::from_fn(calls_each_function).call(&mut cx, &mut notes);
    assert_eq!(
        code, 0,
        "which answers were wrong: 1 the first four, 2 the rest"
    );
    assert_eq!(
        notes.calls,
        [
            "member 1 Some([82, 120]) true",
            "read 2 3 Some(3)",
            "write 4 5 Some([6, 7])",
            "buffer 6 7 true",
            "buffer_read Some((6, 7, 12)) 8 Some(2)",
            "buffer_write Some((6, 7, 12)) 9 Some([1])",
            "stage 4294967295 2 Some([3, 3, 3, 3])",
            "continues 10 true",
            "answer Some([4])",
        ]
    );
    assert!(
        cx.kernel.is_null(),
        "the kernel is behind the context only during the call"
    );
}

library_entry!(passes_null(cx) {
    use core::ptr::{null, null_mut};
    // SAFETY: as in `calls_each_function`.
    let api = unsafe { &*(*cx).api };
    (api.member)(cx, 1, null(), 2, null_mut());
    (api.read)(cx, 1, 2, null_mut(), 3);
    (api.write)(cx, 1, 2, null(), 3);
    (api.buffer)(cx, 1, 2, null_mut());
    (api.buffer_read)(cx, null(), 1, null_mut(), 3);
    (api.buffer_write)(cx, null(), 1, null(), 3);
    (api.stage)(cx, 1, 2, null(), 3);
    (api.continues)(cx, 1, null_mut());
    (api.answer)(cx, null(), 3);
    // A length of 0 needs no bytes.
    (api.member)(cx, 1, null(), 0, null_mut());
    (api.read)(cx, 1, 2, null_mut(), 0);
    (api.write)(cx, 1, 2, null(), 0);
    (api.stage)(cx, 1, 2, null(), 0)
});

/// NX-25: a null pointer is misuse, other than one with a length of 0, through which the kernel reads
/// and writes nothing. Catches a null pointer that the kernel follows, one that it takes for no
/// bytes, and an empty record that is refused.
#[test]
fn a_null_pointer_is_none_and_one_with_a_length_of_0_is_no_bytes() {
    let mut notes = Notes::default();
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    let code = LibEntry::from_fn(passes_null).call(&mut cx, &mut notes);
    assert_eq!(code, 107, "the answer of the last call");
    assert_eq!(
        notes.calls,
        [
            "member 1 None false",
            "read 1 2 None",
            "write 1 2 None",
            "buffer 1 2 false",
            "buffer_read None 1 None",
            "buffer_write None 1 None",
            "stage 1 2 None",
            "continues 1 false",
            "answer None",
            "member 1 Some([]) false",
            "read 1 2 Some(0)",
            "write 1 2 Some([])",
            "stage 1 2 Some([])",
        ]
    );
}

/// Catches a function that runs without a kernel's call, whose sink is then no longer there: a
/// context that library code kept past its call, or none.
#[test]
fn a_function_called_outside_an_entry_is_misuse() {
    let mut cx = LibCx::new(0, part::EXCHANGE, 0);
    let mut number = 5;
    assert_eq!(
        (LIBRARY_API.continues)(&raw mut cx, 0, &raw mut number),
        result::MISUSE
    );
    assert_eq!(
        (LIBRARY_API.continues)(core::ptr::null_mut(), 0, &raw mut number),
        result::MISUSE
    );
    assert_eq!(number, 5);
}

/// NX-25: the kernel fills the context "with `deadline_ns` at `i64::MAX`, `more` and `wake` at 0 and
/// `fault` at zero", `instance` is `0xFFFF_FFFF` outside Retire, `systems` is null where the part
/// gets none, and what is not given is empty. Catches a call that starts with what another left.
#[test]
fn a_context_starts_with_nothing_given_and_nothing_written() {
    let cx = LibCx::new(3, part::OPERATION, reason::FIRST | reason::WAKE);
    assert_eq!(cx.version, INTERFACE_VERSION);
    assert_eq!((cx.family, cx.part, cx.call), (3, 2, 0b1100));
    assert_eq!((cx.instance, cx.instances), (0xFFFF_FFFF, 0));
    assert_eq!((cx.now_ns, cx.logical_ns), (0, 0));
    assert_eq!((cx.state.len, cx.previous.len, cx.request.len), (0, 0, 0));
    assert!(!cx.state.base.is_null() && !cx.previous.base.is_null());
    assert_eq!(cx.previous_version, 0);
    assert_eq!((cx.deadline_ns, cx.more, cx.wake), (i64::MAX, 0, 0));
    assert!(cx.systems.is_null() && cx.system_count == 0);
    assert!(cx.kernel.is_null());
    assert_eq!(
        (cx.fault.code, cx.fault.stmt, cx.fault.detail),
        (0, 0, [0; 3])
    );
}
