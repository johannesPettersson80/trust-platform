//! What reaches the kernel's sink of a write that a module shares (specification 44 §7.7, §8.2). The
//! module here is an entry point of this process, which stores a value and calls `share` as the
//! generated code does.

extern crate std;

use core::cell::Cell;
use std::vec::Vec;

use super::{call_with_sink, CallSink, Entry};
use crate::kernel::WITHOUT_DEBUGGER;
use crate::module::run;
use crate::{plain_struct, Cx, AREA_GLOBALS};

plain_struct! {
    /// A `WORD` at 0, a `DINT` at 4 and four bytes at 8.
    struct Globals {
        pub status: Cell<u16>,
        pub count: Cell<i32>,
        pub bytes: [Cell<u8>; 4],
    }
}

/// Stores into `count`, into the third byte of `bytes`, into the whole of `bytes` and into a variable
/// of the call, and shares each.
fn body(cx: *mut Cx) -> u32 {
    run(cx, |cx, areas| {
        let globals: &Globals = areas.view(cx, AREA_GLOBALS)?;
        globals.count.set(5);
        areas.share(cx, &globals.count);
        globals.bytes[2].set(7);
        areas.share(cx, &globals.bytes[2]);
        areas.share(cx, &globals.bytes);
        let own = Cell::new(1u16);
        areas.share(cx, &own);
        Ok(())
    })
}

#[cfg(target_arch = "x86_64")]
extern "sysv64" fn writes(cx: *mut Cx) -> u32 {
    body(cx)
}
#[cfg(not(target_arch = "x86_64"))]
extern "C" fn writes(cx: *mut Cx) -> u32 {
    body(cx)
}

/// Writes down the place of each write that it is given.
#[derive(Default)]
struct Notes {
    shared: Vec<(u8, u32, u32)>,
    stops: u32,
}

impl CallSink for Notes {
    fn stop(&mut self, _cx: &mut Cx, _stmt: u32) -> u32 {
        self.stops += 1;
        0
    }

    fn share(&mut self, _cx: &Cx, area: u8, offset: u32, length: u32) {
        self.shared.push((area, offset, length));
    }
}

/// A write reaches the sink of its call with the area, the offset and the bytes of what was
/// written, worked out by hand from the layout of `Globals`: `count` is 4 bytes at 4 of area 4, the
/// third of `bytes` 1 byte at 10, all of `bytes` 4 at 8. A call's own variable, which lies in no area,
/// reaches it not at all, and no share is a stop. Catches an offset within the variable in place
/// of the area's, the length of the whole variable for a part of it, a number of a call's own
/// variable taken for an offset, and a share that the debugger sees as a stopped statement.
#[test]
fn a_write_reaches_the_kernels_share_with_its_place() {
    let mut words = [0u64; 2];
    let mut cx = Cx::new(&WITHOUT_DEBUGGER);
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 16);
    let mut notes = Notes::default();
    let code = call_with_sink(Entry::from_fn(writes), &mut cx, &mut notes);
    assert_eq!(code, 0);
    assert_eq!(notes.shared, [(4, 4, 4), (4, 10, 1), (4, 8, 4)]);
    assert_eq!(notes.stops, 0);
}

/// A kernel that gave the call no sink, and a context without a kernel's functions, share nothing: the
/// writes stand and the call goes on to its end. Catches a call through a null pointer, and a write
/// that ends the scan because nobody takes it.
#[test]
fn a_call_that_shares_with_nobody_goes_on() {
    let mut words = [0u64; 2];
    let mut cx = Cx::new(&WITHOUT_DEBUGGER);
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 16);
    assert_eq!(Entry::from_fn(writes).call(&mut cx), 0);
    assert_eq!(words[0].to_ne_bytes()[4..], 5i32.to_ne_bytes());
    assert_eq!(words[1].to_ne_bytes()[..4], [0, 0, 7, 0]);
    let mut words = [0u64; 2];
    cx.set_area(AREA_GLOBALS, words.as_mut_ptr().cast(), 16);
    cx.api = core::ptr::null();
    assert_eq!(Entry::from_fn(writes).call(&mut cx), 0);
    assert_eq!(words[1].to_ne_bytes()[..4], [0, 0, 7, 0]);
}
