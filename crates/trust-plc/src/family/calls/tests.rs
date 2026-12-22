//! Specification 48 RU-93 to RU-96 and specification 44 NX-25 to NX-29: what library code asks of its
//! context reaches the kernel with the numbers of these sections, and each call of the kernel reaches
//! its method. The kernel here writes down each call and answers a read with 1, 2, 3 and so on.

use trust_plc_abi::kernel::LibrarySink;
use trust_plc_abi::library::{part, result, Buffer, ConstArea, LibCx, NO_INSTANCE};
use trust_plc_abi::module::library::{run, Call};
use trust_plc_abi::{Area, FaultRecord};

use super::entries;
use super::*;
use crate::family::{queued, Converts, Family, Records, RecordsMut};
use crate::{Str, Time};

/// A family of two kinds.
struct Sockets;

impl Sockets {
    const CLIENT: u64 = 1 << 0;
    const SERVER: u64 = 1 << 1;
}

/// The members of the kind `Client`, in this order.
struct Client;

impl Client {
    const ENABLE: In<Sockets, bool> = In::__numbered(Sockets::CLIENT, 0);
    const HOST: In<Sockets, Str<3>> = In::__numbered(Sockets::CLIENT, 1);
    const DELAY: Out<Sockets, Time> = Out::__numbered(Sockets::CLIENT, 2);
    const RX: Buf<Sockets> = Buf::__numbered(Sockets::CLIENT, 3);
    const RESULT: Optional<Out<Sockets, u32>> = Optional::__numbered(Sockets::CLIENT, 4);
}

/// The member of the kind `Server`.
struct Server;

impl Server {
    const PORT: In<Sockets, u16> = In::__numbered(Sockets::SERVER, 0);
}

/// The kinds of the instances: a client, a server, and a client of another type.
const KINDS: [u32; 3] = [0, 1, 0];

/// The members' numbers in the types of these instances; the first client's type has no `RESULT`.
const MEMBERS: Members = Members {
    rows: &[0, 5, 6],
    numbers: &[2, 5, 7, 9, NO_MEMBER, 4, 3, 6, 8, 10, 20],
};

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
}

impl LibrarySink for Notes {
    fn read(&mut self, instance: u32, member: u32, out: Option<&mut [u8]>) -> u32 {
        let out = out.unwrap();
        (1..).zip(out.iter_mut()).for_each(|(n, byte)| *byte = n);
        self.note(format!("read {instance} {member} {}", out.len()))
    }

    fn write(&mut self, instance: u32, member: u32, bytes: Option<&[u8]>) -> u32 {
        self.note(format!("write {instance} {member} {:?}", bytes.unwrap()))
    }

    fn buffer(&mut self, instance: u32, member: u32, out: Option<&mut Buffer>) -> u32 {
        let len = 12;
        *out.unwrap() = Buffer {
            instance,
            member,
            len,
        };
        self.note(format!("buffer {instance} {member}"))
    }

    fn buffer_read(&mut self, buffer: Option<Buffer>, offset: u32, out: Option<&mut [u8]>) -> u32 {
        let (member, len) = (buffer.unwrap().member, out.unwrap().len());
        self.note(format!("buffer_read {member} {offset} {len}"))
    }

    fn buffer_write(&mut self, buffer: Option<Buffer>, offset: u32, bytes: Option<&[u8]>) -> u32 {
        let (member, bytes) = (buffer.unwrap().member, bytes.unwrap());
        self.note(format!("buffer_write {member} {offset} {bytes:?}"))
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

/// A call as the kernel makes it, for `kinds.len()` instances with a record of a `u32` each.
struct Scene<'a> {
    cx: LibCx,
    kinds: &'a [u32],
    notes: Notes,
}

impl<'a> Scene<'a> {
    fn new(part: u32, call: u32, kinds: &'a [u32]) -> Self {
        Self {
            cx: LibCx::new(0, part, call),
            kinds,
            notes: Notes::default(),
        }
    }

    /// Runs `entry` with the state block `block`, the shared `u32` in front, and gives its answer.
    fn enter(&mut self, block: &mut [u32], entry: impl FnOnce(*mut LibCx) -> u32) -> u32 {
        self.cx.state = Area {
            base: block.as_mut_ptr().cast(),
            len: u32::try_from(size_of_val(block)).unwrap(),
        };
        self.cx.kinds = self.kinds.as_ptr();
        self.cx.instances = u32::try_from(self.kinds.len()).unwrap();
        let mut sink: &mut dyn LibrarySink = &mut self.notes;
        self.cx.kernel = (&raw mut sink).cast();
        entry(&raw mut self.cx)
    }

    /// Runs `body` as a family's method, and gives what it returned.
    fn run<T>(&mut self, body: impl for<'c> FnOnce(Call<'c, u32, u32>) -> T) -> T {
        let mut block = vec![0; self.kinds.len() + 1];
        let mut returned = None;
        self.enter(&mut block, |cx| {
            run(cx, |call| {
                returned = Some(body(call));
                Ok(())
            })
        });
        returned.expect("the kernel's call reaches the body")
    }
}

/// Runs `body` as the exchange of the three instances of [`KINDS`].
fn exchange<T>(scene: &mut Scene<'_>, body: impl FnOnce(&mut Exchange<'_, Sockets>) -> T) -> T {
    scene.run(|call| body(&mut Exchange::new(call.facts, call.kernel, MEMBERS)))
}

fn numbered(id: usize, cx: &Exchange<'_, Sockets>) -> Id {
    cx.instances().nth(id).unwrap()
}

/// NX-25: a member's number is its place in the instance's own type, so two clients of different types
/// have other numbers, and a server's member stands in its own row. A `BOOL` takes 1 byte, a
/// `STRING[3]` 6 (its length, 3 bytes and one that pads it), a `TIME` 8, a `UINT` 2. An `Out` is read
/// too. Catches a block that is read through another type's numbers.
#[test]
fn a_member_has_the_number_of_the_instances_own_type() {
    let mut scene = Scene::new(part::EXCHANGE, 0, &KINDS);
    exchange(&mut scene, |cx| {
        for id in cx.instances() {
            if cx.kind(id) == Sockets::CLIENT {
                assert!(cx.read(id, Client::ENABLE)?);
                assert_eq!(cx.read(id, Client::HOST)?.len(), 3);
                cx.write(id, Client::DELAY, Time::from_nanos(5))?;
                cx.read(id, Client::DELAY)?;
                cx.buffer(id, Client::RX)?.unwrap();
            } else {
                assert_eq!(cx.kind(id), Sockets::SERVER);
                let port = cx.read(id, Server::PORT)?;
                assert_eq!(port, u16::from_ne_bytes([1, 2]));
            }
        }
        Ok::<_, Fault>(())
    })
    .unwrap();
    let five = 5_i64.to_ne_bytes();
    assert_eq!(
        scene.notes.calls,
        [
            "read 0 2 1",
            "read 0 5 6",
            &format!("write 0 7 {five:?}"),
            "read 0 7 8",
            "buffer 0 9",
            "read 1 4 2",
            "read 2 3 1",
            "read 2 6 6",
            &format!("write 2 8 {five:?}"),
            "read 2 8 8",
            "buffer 2 10",
        ]
    );
}

/// RU-93, RU-95: only a type derived from a kind has an optional member, and `member` tells which
/// instances have it, without a call of the kernel. Catches a result that is written to a block
/// without that output.
#[test]
fn an_optional_member_is_found_only_where_the_type_has_it() {
    let mut scene = Scene::new(part::EXCHANGE, 0, &KINDS);
    exchange(&mut scene, |cx| {
        let (without, with) = (numbered(0, cx), numbered(2, cx));
        assert!(cx.member(without, Client::RESULT).is_none());
        let result = cx.member(with, Client::RESULT).unwrap();
        cx.write(with, result, 7)
    })
    .unwrap();
    let seven = 7_u32.to_ne_bytes();
    assert_eq!(scene.notes.calls, [format!("write 2 20 {seven:?}")]);
}

/// RU-95: a member of another kind than the instance's has no number, `0xFFFF_FFFF`, so the kernel finds
/// the misuse. The server's row begins where a client's member 0 would be read, so a lookup without the
/// kinds would take `Port` for `Enable`. Catches a server that is served as a client.
#[test]
fn a_member_of_another_kind_reaches_no_member() {
    let mut scene = Scene::new(part::EXCHANGE, 0, &KINDS);
    scene.notes.answer = result::MISUSE;
    exchange(&mut scene, |cx| {
        let server = numbered(1, cx);
        assert!(cx.read(server, Client::ENABLE).is_err());
        assert!(cx.member(server, Client::RESULT).is_none());
    });
    assert_eq!(scene.notes.calls, ["read 1 4294967295 1"]);
}

/// NX-24, RU-95: the instances come in their order, whatever their kinds, each kind as its bit up to
/// the 64th, and a number that a record kept gives its instance back unless none has it.
#[test]
fn a_context_gives_the_instances_and_their_kinds() {
    let mut scene = Scene::new(part::OPERATION, 0, &[63, 0, 1]);
    scene.cx.now_ns = 12;
    scene.run(|call| {
        let cx = Operation::<Sockets>::new(call.facts, call.kernel);
        assert_eq!(cx.instances().len(), 3);
        let kinds: Vec<u64> = cx.instances().map(|id| cx.kind(id)).collect();
        assert_eq!(kinds, [0x8000_0000_0000_0000, 1, 2]);
        assert_eq!(cx.instance(2), cx.instances().last());
        assert_eq!(cx.instance(3), None);
        assert_eq!(cx.now_ns(), 12);
    });
}

/// NX-26: bit 0 marks the first exchange since the program started, bit 1 the first since an online
/// change, and the exchange alone knows its cycle's logical time. Catches a block that takes the
/// requests of a stopped program for new ones, or loses those that an online change carried on.
#[test]
fn an_exchange_knows_whether_it_is_the_first() {
    for (call, first) in [(0, (false, false)), (1, (true, false)), (2, (false, true))] {
        let mut scene = Scene::new(part::EXCHANGE, call, &KINDS);
        scene.cx.logical_ns = 34;
        exchange(&mut scene, |cx| {
            assert_eq!((cx.first_since_start(), cx.first_since_change()), first);
            assert_eq!(cx.logical_ns(), 34);
        });
    }
}

/// NX-27: the six reasons are bits 0 to 5, and several can hold for one call.
#[test]
fn an_operation_knows_why_it_is_called() {
    let reasons = [
        Reason::Ready,
        Reason::Time,
        Reason::Wake,
        Reason::First,
        Reason::Policy,
        Reason::More,
    ];
    for call in [
        0b00_0001, 0b00_0010, 0b00_0100, 0b00_1000, 0b01_0000, 0b10_0101,
    ] {
        let mut scene = Scene::new(part::OPERATION, call, &KINDS);
        scene.run(|call| {
            let bits = call.facts.call;
            let cx = Operation::<Sockets>::new(call.facts, call.kernel);
            for (bit, reason) in reasons.into_iter().enumerate() {
                assert_eq!(cx.called_for(reason), bits >> bit & 1 == 1, "{reason:?}");
            }
        });
    }
}

/// NX-27: the operation leaves its next time, `i64::MAX` for none, or that it has work left; the
/// exchange leaves that it gave the operation work. Catches one that is taken for the other, so that a
/// connection waits for a time that never comes.
#[test]
fn a_call_asks_for_the_operations_next_call() {
    let left = |scene: &Scene<'_>| (scene.cx.deadline_ns, scene.cx.more, scene.cx.wake);
    let mut scene = Scene::new(part::OPERATION, 0, &KINDS);
    scene.run(|call| Operation::<Sockets>::new(call.facts, call.kernel).run_at(30));
    assert_eq!(left(&scene), (30, 0, 0));
    let mut scene = Scene::new(part::OPERATION, 0, &KINDS);
    scene.run(|call| Operation::<Sockets>::new(call.facts, call.kernel).more());
    assert_eq!(left(&scene), (i64::MAX, 1, 0));
    let mut scene = Scene::new(part::EXCHANGE, 0, &KINDS);
    scene.run(|call| Exchange::<Sockets>::new(call.facts, call.kernel, MEMBERS).wake());
    assert_eq!(left(&scene), (i64::MAX, 0, 1));
}

/// NX-28: a record's form is 1 for a link's state, 2 for an event and 3 for a link's removal, of an
/// instance or, with `0xFFFF_FFFF`, of the family. A handle to close is form 4, its number in 4 bytes,
/// and the family's. Bytes go to a buffer from their offset.
#[test]
fn records_handles_and_bytes_reach_the_kernel() {
    let mut scene = Scene::new(part::EXCHANGE, 0, &KINDS);
    exchange(&mut scene, |cx| {
        let id = numbered(2, cx);
        cx.stage(Some(id), Form::LinkState, &[1])?;
        cx.stage(None, Form::Event, &[2, 3])?;
        cx.stage(Some(id), Form::LinkRemoval, &[])?;
        let buffer = cx.buffer(id, Client::RX)?.unwrap();
        assert_eq!(buffer.len(), 12);
        cx.buffer_read(&buffer, 4, &mut [0; 3])?;
        cx.buffer_write(&buffer, 5, &[6, 7])?;
        assert_eq!(cx.continues(id)?, Some(8));
        Ok::<_, Fault>(())
    })
    .unwrap();
    scene.run(|call| {
        let mut cx = Renumber::<Sockets>::new(call.facts, call.kernel);
        cx.close(Handle(u32::from_ne_bytes([9, 8, 7, 6]))).unwrap();
    });
    assert_eq!(
        scene.notes.calls,
        [
            "stage 2 1 [1]",
            "stage 4294967295 2 [2, 3]",
            "stage 2 3 []",
            "buffer 2 10",
            "buffer_read 10 4 3",
            "buffer_write 10 5 [6, 7]",
            "continues 2",
            "stage 4294967295 4 [9, 8, 7, 6]",
        ]
    );
}

/// NX-29: Convert reads the running program's block as the types of its version: a shared record of 8
/// bytes at 8 and an instance's 4 bytes, each rounded up to 8, so two instances take 24 bytes and
/// instance 1 lies at 16. A block of 20 bytes is not of these types: the fault names the version, 3,
/// and the bytes. Catches a conversion that reads the old records as the new ones.
#[test]
fn a_conversion_reads_the_records_of_the_running_version() {
    let words = [5_u64, 6, 7];
    let mut scene = Scene::new(part::LIFECYCLE, 3, &KINDS);
    let mut previous = |len| {
        scene.cx.previous = ConstArea {
            base: words.as_ptr().cast(),
            len,
        };
        scene.cx.previous_version = 3;
        let found = scene.run(|call| {
            let mut cx = Convert::<Sockets>::new(call.facts, call.kernel);
            assert_eq!(cx.previous_version(), 3);
            let records = cx.previous::<u64, u32>()?;
            let record = |number| records.record(number).copied().map(u32::to_ne_bytes);
            Ok::<_, Fault>((*records.shared(), record(1), record(2)))
        });
        (found, scene.cx.fault.detail)
    };
    let seven = 7_u64.to_ne_bytes().first_chunk::<4>().copied();
    assert_eq!(previous(24).0, Ok((5, seven, None)));
    let (found, detail) = previous(20);
    assert_eq!(found, Err(Fault::new(FaultCode::ModuleInternal)));
    assert_eq!(detail, [3, 20, 0]);
}

/// Each of its methods ends with a fault that says which one ran, the program's kinds and what it
/// found in the shared record; those that may write count that up before.
struct Told;

fn told(records: &mut RecordsMut<'_, Told>, method: i64, kinds: u64) -> [i64; 3] {
    *records.shared_mut() += 1;
    [method, kinds.cast_signed(), i64::from(*records.shared())]
}

impl Family for Told {
    type Shared = u32;
    type Instance = u32;

    fn exchange<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault> {
        Err(cx.fault(FaultCode::RustFault, None, told(records, 1, KINDS)))
    }

    fn renumber<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Renumber<'_, Self>,
    ) -> Result<(), Fault> {
        Err(cx.fault(FaultCode::RustFault, None, told(records, 2, KINDS)))
    }

    fn operation<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Operation<'_, Self>,
    ) -> Result<(), Fault> {
        Err(cx.fault(FaultCode::RustFault, None, told(records, 3, KINDS)))
    }

    fn stop<const KINDS: u64>(
        records: &Records<'_, Self>,
        cx: &mut Stop<'_, Self>,
    ) -> Result<(), Fault> {
        let detail = [4, KINDS.cast_signed(), i64::from(*records.shared())];
        Err(cx.fault(FaultCode::RustFault, None, detail))
    }

    fn retire<const KINDS: u64>(
        records: &Records<'_, Self>,
        cx: &mut Retire<'_, Self>,
    ) -> Result<(), Fault> {
        let retired = cx.retired();
        let detail = [5, KINDS.cast_signed(), i64::from(*records.record(retired))];
        Err(cx.fault(FaultCode::RustFault, Some(retired), detail))
    }
}

impl ConvertsFrom for Told {}

impl Converts for Told {
    fn convert<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Convert<'_, Self>,
    ) -> Result<(), Fault> {
        Err(cx.fault(FaultCode::RustFault, None, told(records, 6, KINDS)))
    }
}

/// NX-25, NX-26, NX-29: bit 2 of the exchange's call renumbers, and the lifecycle's transition is 1 to
/// stop, 2 to retire the instance that the call names and 3 to convert, which only the lifecycle of a
/// family that converts knows. Each reaches its method with the family's records and the program's
/// kinds; a transition that no method has, and a Retire without an instance, is a fault and calls none.
/// Catches an online change that runs a cycle's exchange on records which it has not renumbered yet.
#[test]
fn each_call_of_the_kernel_reaches_its_method() {
    let ran = |scene: &mut Scene<'_>, entry: fn(*mut LibCx) -> u32| {
        let mut block = [40, 50, 60];
        let code = scene.enter(&mut block, entry);
        assert_eq!(code, scene.cx.fault.code);
        (scene.cx.fault, block[0])
    };
    let kinds = [0, 1];
    let record = |code, stmt, detail| FaultRecord { code, stmt, detail };
    let none = NO_INSTANCE;

    let exchange: fn(*mut LibCx) -> u32 = |cx| entries::exchange::<Told, 5>(cx, MEMBERS);
    for (call, method) in [(0, 1), (1, 1), (2, 1), (4, 2)] {
        let mut scene = Scene::new(part::EXCHANGE, call, &kinds);
        let expected = record(20, none, [method, 5, 41]);
        assert_eq!(ran(&mut scene, exchange), (expected, 41), "{call}");
    }
    let mut scene = Scene::new(part::OPERATION, 8, &kinds);
    let expected = record(20, none, [3, 6, 41]);
    let operation = entries::operation::<Told, 6>;
    assert_eq!(ran(&mut scene, operation), (expected, 41));

    let lifecycle: fn(*mut LibCx) -> u32 = entries::lifecycle::<Told, 7>;
    let converting: fn(*mut LibCx) -> u32 = entries::converting_lifecycle::<Told, 7>;
    let faulty = |call| record(16, none, [call, 0, 0]);
    for (call, instance, expected) in [
        (1, none, record(20, none, [4, 7, 40])),
        (2, 1, record(20, 1, [5, 7, 60])),
        (2, none, faulty(2)),
        (4, none, faulty(4)),
    ] {
        for entry in [lifecycle, converting] {
            let mut scene = Scene::new(part::LIFECYCLE, call, &kinds);
            scene.cx.instance = instance;
            assert_eq!(ran(&mut scene, entry), (expected, 40), "{call}");
        }
    }
    let convert = |entry| ran(&mut Scene::new(part::LIFECYCLE, 3, &kinds), entry);
    assert_eq!(convert(lifecycle), (faulty(3), 40));
    assert_eq!(convert(converting), (record(20, none, [6, 7, 41]), 41));
}

/// NX-28, RU-96: a record takes its length rounded up to 8 and 8 more, so a handle to close, 4 bytes,
/// takes 16.
#[test]
fn a_staged_record_takes_its_length_and_eight_bytes() {
    let lengths = [0, 1, 4, 8, 9, 200, u32::MAX];
    let bytes = [8, 16, 16, 16, 24, 208, 0x1_0000_0008];
    assert_eq!(lengths.map(queued), bytes);
}

/// RU-94: the image says the bytes of the shared record, those of one instance's record and the alignment
/// of both, the larger of the two. Catches the two sizes exchanged, and an alignment of the instance's
/// record alone, at which the shared one could not lie.
#[test]
fn the_build_learns_the_sizes_of_a_family_s_records() {
    assert_eq!(entries::records::<Told>(), [4, 4, 4]);
    assert_eq!(entries::records::<Wide>(), [8, 14, 8]);
}

/// A family whose record of one instance is longer than the shared one, which is aligned to more.
struct Wide;

impl Family for Wide {
    type Shared = u64;
    type Instance = [u16; 7];

    fn exchange<const KINDS: u64>(
        _: &mut RecordsMut<'_, Self>,
        _: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn renumber<const KINDS: u64>(
        _: &mut RecordsMut<'_, Self>,
        _: &mut Renumber<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn operation<const KINDS: u64>(
        _: &mut RecordsMut<'_, Self>,
        _: &mut Operation<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn stop<const KINDS: u64>(_: &Records<'_, Self>, _: &mut Stop<'_, Self>) -> Result<(), Fault> {
        Ok(())
    }

    fn retire<const KINDS: u64>(
        _: &Records<'_, Self>,
        _: &mut Retire<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }
}
