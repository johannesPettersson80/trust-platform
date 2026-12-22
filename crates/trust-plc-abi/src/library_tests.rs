//! Specification 44 NX-25 to NX-29: the layout and the numbers of library code's interface, which a
//! module and a kernel must agree on byte for byte.

use core::mem::{align_of, offset_of, size_of};

use crate::library::{
    exchange, form, lifecycle, part, reason, result, Buffer, ConstArea, LibApi, LibCx, LibEntryFn,
    System, NO_INSTANCE,
};

/// The offset of each field of `LibCx`, in NX-25's order.
fn context_offsets() -> [(&'static str, usize); 21] {
    [
        ("version", offset_of!(LibCx, version)),
        ("family", offset_of!(LibCx, family)),
        ("part", offset_of!(LibCx, part)),
        ("call", offset_of!(LibCx, call)),
        ("instance", offset_of!(LibCx, instance)),
        ("instances", offset_of!(LibCx, instances)),
        ("kinds", offset_of!(LibCx, kinds)),
        ("now_ns", offset_of!(LibCx, now_ns)),
        ("logical_ns", offset_of!(LibCx, logical_ns)),
        ("state", offset_of!(LibCx, state)),
        ("previous", offset_of!(LibCx, previous)),
        ("previous_version", offset_of!(LibCx, previous_version)),
        ("request", offset_of!(LibCx, request)),
        ("deadline_ns", offset_of!(LibCx, deadline_ns)),
        ("more", offset_of!(LibCx, more)),
        ("wake", offset_of!(LibCx, wake)),
        ("api", offset_of!(LibCx, api)),
        ("systems", offset_of!(LibCx, systems)),
        ("system_count", offset_of!(LibCx, system_count)),
        ("kernel", offset_of!(LibCx, kernel)),
        ("fault", offset_of!(LibCx, fault)),
    ]
}

/// The offset of each slot of `LibApi`, in NX-25's order.
fn api_offsets() -> [(&'static str, usize); 9] {
    [
        ("member", offset_of!(LibApi, member)),
        ("read", offset_of!(LibApi, read)),
        ("write", offset_of!(LibApi, write)),
        ("buffer", offset_of!(LibApi, buffer)),
        ("buffer_read", offset_of!(LibApi, buffer_read)),
        ("buffer_write", offset_of!(LibApi, buffer_write)),
        ("stage", offset_of!(LibApi, stage)),
        ("continues", offset_of!(LibApi, continues)),
        ("answer", offset_of!(LibApi, answer)),
    ]
}

/// The offsets of `System`'s and `ConstArea`'s fields, in NX-25's order.
fn record_offsets() -> [(&'static str, usize); 5] {
    [
        ("System::id", offset_of!(System, id)),
        ("System::version", offset_of!(System, version)),
        ("System::table", offset_of!(System, table)),
        ("ConstArea::base", offset_of!(ConstArea, base)),
        ("ConstArea::len", offset_of!(ConstArea, len)),
    ]
}

fn assert_offsets<const N: usize>(actual: [(&'static str, usize); N], expected: [usize; N]) {
    for ((field, actual), expected) in actual.into_iter().zip(expected) {
        assert_eq!(actual, expected, "{field}");
    }
}

/// NX-25 declares `LibCx`, `LibApi`, `System` and `ConstArea` as `#[repr(C)]` records in this order.
/// A field moved, dropped or added in the wrong place shifts every later offset: a module would read
/// the kernel's `deadline_ns` where it expects its state, or call `stage` through the slot of
/// `write`, whose type is the same. The offsets are worked out by hand from NX-25's declaration with
/// C's rules for a 64-bit target: pointers of 8 bytes, `i64` aligned to 8, `Area` and `ConstArea` a
/// pointer and a `u32`, 16 bytes, and the fault record 32 bytes aligned to 8.
#[cfg(target_pointer_width = "64")]
#[test]
fn the_records_have_nx25s_layout_on_64_bit_targets() {
    assert_offsets(
        context_offsets(),
        [
            0, 4, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80, 88, 104, 112, 116, 120, 128, 136, 144, 152,
        ],
    );
    assert_offsets(api_offsets(), [0, 8, 16, 24, 32, 40, 48, 56, 64]);
    assert_offsets(record_offsets(), [0, 4, 8, 0, 8]);
    assert_eq!(size_of::<LibCx>(), 184);
    assert_eq!(align_of::<LibCx>(), 8);
    assert_eq!(size_of::<ConstArea>(), 16);
    assert_eq!(size_of::<System>(), 16, "two u32 and a pointer");
    assert_eq!(size_of::<LibApi>(), 72, "nine functions of 8 bytes");
}

/// The same declarations on the 32-bit targets of specification 44 §4.4 (Linux on 32-bit Arm, the
/// chips' Arm and RISC-V cores, WebAssembly), where a pointer has 4 bytes and an `i64` is still
/// aligned to 8: `kinds` ends at 28, so `now_ns` starts at 32, `request` ends at 76, so
/// `deadline_ns` starts at 80, and the fault record, aligned to 8, starts at 112. CI runs it on an
/// emulated Arm computer, after a merge to `main`.
#[cfg(target_pointer_width = "32")]
#[test]
fn the_records_have_nx25s_layout_on_32_bit_targets() {
    assert_offsets(
        context_offsets(),
        [
            0, 4, 8, 12, 16, 20, 24, 32, 40, 48, 56, 64, 68, 80, 88, 92, 96, 100, 104, 108, 112,
        ],
    );
    assert_offsets(api_offsets(), [0, 4, 8, 12, 16, 20, 24, 28, 32]);
    assert_offsets(record_offsets(), [0, 4, 8, 0, 4]);
    assert_eq!(size_of::<LibCx>(), 144);
    assert_eq!(align_of::<LibCx>(), 8);
    assert_eq!(size_of::<ConstArea>(), 8);
    assert_eq!(size_of::<System>(), 12, "two u32 and a pointer");
    assert_eq!(size_of::<LibApi>(), 36, "nine functions of 4 bytes");
}

/// NX-25's signatures, written from its declaration: a slot or an entry that lost an argument,
/// gained one, or turned a pointer's direction fails to compile here. Two `u32` arguments that
/// changed places keep their type; the slots' documentation names the order.
#[test]
fn the_functions_have_nx25s_signatures() {
    fn slots(api: &LibApi, entry: LibEntryFn) {
        let _: abi_fn!(*mut LibCx, u32, *const u8, u32, *mut u32 => u32) = api.member;
        let _: abi_fn!(*mut LibCx, u32, u32, *mut u8, u32 => u32) = api.read;
        let _: abi_fn!(*mut LibCx, u32, u32, *const u8, u32 => u32) = api.write;
        let _: abi_fn!(*mut LibCx, u32, u32, *mut Buffer => u32) = api.buffer;
        let _: abi_fn!(*mut LibCx, *const Buffer, u32, *mut u8, u32 => u32) = api.buffer_read;
        let _: abi_fn!(*mut LibCx, *const Buffer, u32, *const u8, u32 => u32) = api.buffer_write;
        let _: abi_fn!(*mut LibCx, u32, u32, *const u8, u32 => u32) = api.stage;
        let _: abi_fn!(*mut LibCx, u32, *mut u32 => u32) = api.continues;
        let _: abi_fn!(*mut LibCx, *const u8, u32 => u32) = api.answer;
        let _: abi_fn!(*mut LibCx => u32) = entry;
    }
    let _ = slots;
}

/// A `Buffer` is three `u32` on every target (NX-25), so a module and a kernel pass it by pointer
/// without converting it.
#[test]
fn a_buffer_is_its_instance_its_member_and_its_length() {
    assert_eq!(offset_of!(Buffer, instance), 0);
    assert_eq!(offset_of!(Buffer, member), 4);
    assert_eq!(offset_of!(Buffer, len), 8);
    assert_eq!(size_of::<Buffer>(), 12);
}

/// The numbers of NX-25 to NX-29 are part of the interface: a kernel and a module of version 11
/// that read one of them differently would call the wrong part, misread a reason, stage a record of
/// the wrong form or take misuse for a result. Each expected value is the specification's.
#[test]
fn the_numbers_are_those_of_nx25_to_nx29() {
    assert_eq!(
        [
            part::EXCHANGE,
            part::OPERATION,
            part::LIFECYCLE,
            part::DIAGNOSIS
        ],
        [1, 2, 3, 4],
        "NX-25: 1 the exchange, 2 the operation, 3 the lifecycle; 4 is kept"
    );
    assert_eq!(
        [
            exchange::FIRST_SINCE_START,
            exchange::FIRST_SINCE_CHANGE,
            exchange::RENUMBER
        ],
        [1, 2, 4],
        "NX-26: bits 0, 1 and 2"
    );
    assert_eq!(
        [
            reason::READY,
            reason::DEADLINE,
            reason::WAKE,
            reason::FIRST,
            reason::POLICY,
            reason::MORE
        ],
        [1, 2, 4, 8, 16, 32],
        "NX-27: bits 0 to 5"
    );
    assert_eq!(
        [lifecycle::STOP, lifecycle::RETIRE, lifecycle::CONVERT],
        [1, 2, 3],
        "NX-29: by number in its list"
    );
    assert_eq!(
        [
            form::LINK_STATE,
            form::EVENT,
            form::LINK_REMOVAL,
            form::CLOSE_HANDLE
        ],
        [1, 2, 3, 4],
        "NX-28 and NX-26"
    );
    assert_eq!([result::DONE, result::NOT_YET, result::NONE], [0, 1, 2]);
    assert_eq!(
        [
            result::BUFFER_NULL,
            result::BUFFER_NO_VARIABLE,
            result::BUFFER_GENERATION,
            result::BUFFER_NOT_KEPT,
            result::BUFFER_OUTSIDE
        ],
        [8, 9, 10, 11, 12],
        "NX-26: the checks of `buffer`, in their order"
    );
    assert_eq!(result::FIRST_CAUSE, 256);
    assert_eq!(result::MISUSE, 0xFFFF_FFFF);
    assert_eq!(NO_INSTANCE, 0xFFFF_FFFF);
}
