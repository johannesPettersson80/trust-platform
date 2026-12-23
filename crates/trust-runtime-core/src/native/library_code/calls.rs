//! The kernel's functions for library code (specification 44 NX-25, NX-26 and NX-28): each checks
//! that the part may call it, then its arguments in their order, and does what it says. The first
//! wrong call ends the part's call with a fault, and no later one does anything.

use trust_plc_abi::kernel::LibrarySink;
use trust_plc_abi::library::{exchange, form, lifecycle, part, result, Buffer, NO_INSTANCE};
use trust_plc_abi::FaultCode;

use super::area::Queue;
use super::{Invocation, LibraryFault, Program};
use crate::error::RuntimeError;
use crate::fault::Misuse;
use crate::native::image::{
    type_kind, FamilyRecord, Image, InstanceRecord, MemberDetail, TypeRecord, SYMBOL_CONSTANT,
    SYMBOL_INPUT, SYMBOL_IN_OUT,
};
use crate::native::memory::ProgramMemory;
use crate::native::values::{u32_at, Types};
use crate::sockets::buffer::{self, OutOfReach, IN_OUT_SIZE};
use crate::trace::ChangeRef;

/// The functions of [`LibApi`](trust_plc_abi::library::LibApi), each by its place there, from 1.
#[derive(Clone, Copy)]
enum Function {
    Member = 1,
    Read,
    Write,
    Buffer,
    BufferRead,
    BufferWrite,
    Stage,
    Continues,
    Answer,
}

/// The first wrong argument of a call: its place after the context, from 1, or 0 when the part may
/// not call the function; and the argument's value when it is a number.
struct Wrong {
    argument: u32,
    value: i64,
}

fn wrong(argument: u32, value: u32) -> Wrong {
    Wrong {
        argument,
        value: i64::from(value),
    }
}

/// A null pointer.
fn null(argument: u32) -> Wrong {
    wrong(argument, 0)
}

fn wrong_length(argument: u32, bytes: &[u8]) -> Wrong {
    Wrong {
        argument,
        value: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
    }
}

/// What a part's calls of the kernel's functions work with, and its first misuse.
pub(super) struct Calls<'a, 'p> {
    invocation: Invocation,
    family: FamilyRecord,
    program: Option<Program<'p>>,
    queue: Queue<'a>,
    continues: &'a [[u8; 4]],
    pub(super) misuse: Option<LibraryFault>,
}

/// A member of an instance, and where it lies.
struct Member {
    /// Its instance's path, a string of the pool.
    path: u32,
    detail: MemberDetail,
    area: u8,
    offset: u32,
    size: u32,
    /// Whether it is an in-out member `ARRAY[*] OF BYTE`.
    buffer: bool,
}

impl<'a, 'p> Calls<'a, 'p> {
    pub(super) fn new(
        invocation: Invocation,
        family: FamilyRecord,
        program: Option<Program<'p>>,
        queue: Queue<'a>,
        continues: &'a [[u8; 4]],
    ) -> Self {
        Self {
            invocation,
            family,
            program,
            queue,
            continues,
            misuse: None,
        }
    }

    /// Whether this is the exchange's call that only renumbers the new program's state (NX-26).
    fn renumbers(&self) -> bool {
        self.invocation.part == part::EXCHANGE && self.invocation.call & exchange::RENUMBER != 0
    }

    /// Whether the part may call `function` (NX-25's table, and NX-26 for the call that renumbers).
    fn may_call(&self, function: Function) -> bool {
        let Invocation { part, call, .. } = self.invocation;
        let exchanges = part == part::EXCHANGE;
        match function {
            Function::Stage => {
                exchanges
                    || part == part::LIFECYCLE
                        && matches!(call, lifecycle::STOP | lifecycle::RETIRE)
            }
            Function::Continues => {
                exchanges || part == part::LIFECYCLE && call == lifecycle::CONVERT
            }
            Function::Answer => false,
            _ => exchanges && !self.renumbers(),
        }
    }

    /// Answers a call of `function` that names `instance`, if it names one, with what `does` gives.
    fn answer_with(
        &mut self,
        function: Function,
        instance: Option<u32>,
        does: impl FnOnce(&mut Self) -> Result<u32, Wrong>,
    ) -> u32 {
        if self.misuse.is_some() {
            return result::MISUSE;
        }
        let answer = if self.may_call(function) {
            does(self)
        } else {
            Err(wrong(0, 0))
        };
        answer.unwrap_or_else(|wrong| {
            self.misuse = Some(LibraryFault {
                instance: instance.filter(|&number| number < self.family.instances),
                code: FaultCode::ModuleInternal as u32,
                error: RuntimeError::LibraryMisuse(Misuse {
                    function: function as u32,
                    argument: wrong.argument,
                    value: wrong.value,
                }),
            });
            result::MISUSE
        })
    }

    /// The program that the exchange works on, which the kernel gives every exchange but the one that
    /// only renumbers.
    fn program(&mut self) -> Result<&mut Program<'p>, Wrong> {
        self.program.as_mut().ok_or(wrong(0, 0))
    }

    /// The member `number`, argument 2, of the instance `instance`, argument 1. One of the compiler's
    /// own, which `member` does not find, is none.
    fn found(&mut self, instance: u32, number: u32) -> Result<Member, Wrong> {
        let family = self.family;
        let image = self.program()?.memory.image();
        let (instance, types, own) = instance_of(&family, &image, instance)?;
        let member = || {
            let place = usize::try_from(number).ok()?;
            let detail = types.members(&own).ok()?.nth(place)?;
            if types.is_compilers(&detail) {
                return None;
            }
            Some(Member {
                path: instance.path,
                area: u8::try_from(instance.area).ok()?,
                offset: instance.offset.checked_add(detail.offset)?,
                size: types.find(detail.type_index)?.size,
                buffer: detail.flags & u32::from(SYMBOL_IN_OUT) != 0
                    && takes_bytes(&types, detail.type_index),
                detail,
            })
        };
        member().ok_or(wrong(2, number))
    }

    /// The variable that the in-out member `member` names, when its reference passes the checks of a
    /// dereference (NX-26).
    fn named(&self, member: &Member) -> Result<buffer::Buffer, OutOfReach> {
        let Some(Program { memory, .. }) = &self.program else {
            return Err(OutOfReach::OutsideArea);
        };
        let mut bytes = [0; IN_OUT_SIZE];
        if !memory.read_area(member.area, member.offset as usize, &mut bytes) {
            return Err(OutOfReach::OutsideArea);
        }
        let image = memory.image();
        buffer::buffer(&bytes, |found| {
            let end = found.offset.checked_add(found.len);
            end.zip(image.area_length(found.area))
                .is_some_and(|(end, length)| end as u64 <= length)
        })
    }

    /// The variable that `buffer`, argument 1, names, when `offset`, argument 2, is not past its end.
    /// Its reference is checked again.
    fn checked(&mut self, buffer: Option<Buffer>, offset: u32) -> Result<buffer::Buffer, Wrong> {
        let buffer = buffer.ok_or(null(1))?;
        let named = self
            .found(buffer.instance, buffer.member)
            .ok()
            .filter(|member| member.buffer)
            .and_then(|member| self.named(&member).ok())
            .filter(|named| u32::try_from(named.len) == Ok(buffer.len))
            .ok_or(wrong(1, buffer.member))?;
        if offset > buffer.len {
            return Err(wrong(2, offset));
        }
        Ok(named)
    }
}

impl LibrarySink for Calls<'_, '_> {
    fn member(&mut self, instance: u32, name: Option<&[u8]>, out: Option<&mut u32>) -> u32 {
        self.answer_with(Function::Member, Some(instance), |calls| {
            let family = calls.family;
            let image = calls.program()?.memory.image();
            let (_, types, own) = instance_of(&family, &image, instance)?;
            let name = name.ok_or(null(2))?;
            let out = out.ok_or(null(4))?;
            let members = types.members(&own).map_err(|_| wrong(1, instance))?;
            let is_named = |member: &MemberDetail| {
                let known = types.find_string(member.name);
                known.is_some_and(|known| known.as_bytes().eq_ignore_ascii_case(name))
                    && !types.is_compilers(member)
            };
            let Some((number, _)) = (0..).zip(members).find(|(_, member)| is_named(member)) else {
                return Ok(result::NONE);
            };
            *out = number;
            Ok(result::DONE)
        })
    }

    fn read(&mut self, instance: u32, member: u32, out: Option<&mut [u8]>) -> u32 {
        self.answer_with(Function::Read, Some(instance), |calls| {
            let found = calls.found(instance, member)?;
            let out = out.ok_or(null(3))?;
            if out.len() != found.size as usize {
                return Err(wrong_length(4, out));
            }
            let memory = &calls.program()?.memory;
            if !memory.read_area(found.area, found.offset as usize, out) {
                return Err(wrong(2, member));
            }
            Ok(result::DONE)
        })
    }

    fn write(&mut self, instance: u32, member: u32, bytes: Option<&[u8]>) -> u32 {
        self.answer_with(Function::Write, Some(instance), |calls| {
            let found = calls.found(instance, member)?;
            let refused = SYMBOL_INPUT | SYMBOL_IN_OUT | SYMBOL_CONSTANT;
            if found.detail.flags & u32::from(refused) != 0 {
                return Err(wrong(2, member));
            }
            let bytes = bytes.ok_or(null(3))?;
            if bytes.len() != found.size as usize {
                return Err(wrong_length(4, bytes));
            }
            let Program {
                memory,
                names,
                hooks,
            } = calls.program()?;
            let offset = found.offset as usize;
            let changes = hooks.records_changes() && !holds(*memory, found.area, offset, bytes);
            if !memory.write_area(found.area, offset, bytes) {
                return Err(wrong(2, member));
            }
            // A `TIME` that the member's address cannot hold (§5.6): the memory has given the member
            // the address's own value again.
            let held = memory.hold_bound_bytes(found.area, found.offset, found.size);
            if changes && held.is_ok() {
                let MemberDetail {
                    name, type_index, ..
                } = found.detail;
                names.member(&memory.image(), found.path, name, type_index);
                hooks.on_library_change(&ChangeRef::VariableWrite {
                    path: &names.path,
                    type_name: &names.type_name,
                    value: bytes,
                });
            }
            Ok(result::DONE)
        })
    }

    fn buffer(&mut self, instance: u32, member: u32, out: Option<&mut Buffer>) -> u32 {
        self.answer_with(Function::Buffer, Some(instance), |calls| {
            let found = calls.found(instance, member)?;
            if !found.buffer {
                return Err(wrong(2, member));
            }
            let out = out.ok_or(null(3))?;
            let named = match calls.named(&found) {
                Ok(named) => named,
                Err(OutOfReach::Null) => return Ok(result::BUFFER_NULL),
                Err(OutOfReach::NotAVariable) => return Ok(result::BUFFER_NO_VARIABLE),
                Err(OutOfReach::AreaKeepsNothing) => return Ok(result::BUFFER_NOT_KEPT),
                Err(OutOfReach::OtherProgram) => return Ok(result::BUFFER_GENERATION),
                Err(OutOfReach::OutsideArea) => return Ok(result::BUFFER_OUTSIDE),
            };
            let len = u32::try_from(named.len).map_err(|_| wrong(2, member))?;
            *out = Buffer {
                instance,
                member,
                len,
            };
            Ok(result::DONE)
        })
    }

    fn buffer_read(&mut self, buffer: Option<Buffer>, offset: u32, out: Option<&mut [u8]>) -> u32 {
        self.answer_with(
            Function::BufferRead,
            buffer.map(|of| of.instance),
            |calls| {
                let from = calls.checked(buffer, offset)?;
                let out = out.ok_or(null(3))?;
                let offset = offset as usize;
                let memory = &calls.program()?.memory;
                if out.len() > from.len - offset
                    || !memory.read_area(from.area, from.offset + offset, out)
                {
                    return Err(wrong_length(4, out));
                }
                Ok(result::DONE)
            },
        )
    }

    fn buffer_write(&mut self, buffer: Option<Buffer>, offset: u32, bytes: Option<&[u8]>) -> u32 {
        self.answer_with(
            Function::BufferWrite,
            buffer.map(|of| of.instance),
            |calls| {
                let to = calls.checked(buffer, offset)?;
                let bytes = bytes.ok_or(null(3))?;
                let Program {
                    memory,
                    names,
                    hooks,
                } = calls.program()?;
                let start = to.offset + offset as usize;
                if bytes.len() > to.len - offset as usize
                    || !memory.write_area(to.area, start, bytes)
                    || memory
                        .hold_bound_bytes(to.area, start as u32, bytes.len() as u32)
                        .is_err()
                {
                    return Err(wrong_length(4, bytes));
                }
                if hooks.records_changes() && !bytes.is_empty() && names.array(&memory.image(), &to)
                {
                    hooks.on_library_change(&ChangeRef::PartWrite {
                        path: &names.path,
                        type_name: &names.type_name,
                        offset,
                        bytes,
                    });
                }
                Ok(result::DONE)
            },
        )
    }

    fn stage(&mut self, instance: u32, form: u32, record: Option<&[u8]>) -> u32 {
        let named = (instance != NO_INSTANCE).then_some(instance);
        self.answer_with(Function::Stage, named, |calls| {
            if named.is_some_and(|number| number >= calls.family.instances) {
                return Err(wrong(1, instance));
            }
            let closes = form == form::CLOSE_HANDLE;
            let known = (form::LINK_STATE..=form::CLOSE_HANDLE).contains(&form);
            if !known || closes != calls.renumbers() {
                return Err(wrong(2, form));
            }
            let record = record.ok_or(null(3))?;
            let of_its_form = !closes || record.len() == size_of::<u32>();
            if !of_its_form || !calls.queue.stage(instance, form, record) {
                return Err(wrong_length(4, record));
            }
            Ok(result::DONE)
        })
    }

    fn continues(&mut self, instance: u32, out: Option<&mut u32>) -> u32 {
        self.answer_with(Function::Continues, Some(instance), |calls| {
            let from = calls
                .continues
                .get(instance as usize)
                .map(|from| u32::from_ne_bytes(*from))
                .ok_or(wrong(1, instance))?;
            let out = out.ok_or(null(2))?;
            if from == NO_INSTANCE {
                return Ok(result::NONE);
            }
            *out = from;
            Ok(result::DONE)
        })
    }

    fn answer(&mut self, _answer: Option<&[u8]>) -> u32 {
        self.answer_with(Function::Answer, None, |_| Err(wrong(0, 0)))
    }
}

/// Whether `bytes` already stand at `offset` of the area `area`.
fn holds(memory: &dyn ProgramMemory, area: u8, offset: usize, bytes: &[u8]) -> bool {
    let mut held = [0; 64];
    let places = (offset..).step_by(held.len());
    places.zip(bytes.chunks(held.len())).all(|(place, part)| {
        let held = &mut held[..part.len()];
        memory.read_area(area, place, held) && held == part
    })
}

/// The instance `number` of `family`, argument 1, with its own type.
fn instance_of<'i>(
    family: &FamilyRecord,
    image: &Image<'i>,
    number: u32,
) -> Result<(InstanceRecord, Types<'i>, TypeRecord), Wrong> {
    let instance = || {
        let index = family.first_instance.checked_add(number)?;
        let instance = image.table::<InstanceRecord>().ok()?.get(index)?;
        let types = Types::of(image).ok()?;
        let (_, own) = types.resolved(instance.type_index)?;
        Some((instance, types, own))
    };
    (number < family.instances)
        .then(instance)
        .flatten()
        .ok_or(wrong(1, number))
}

/// Whether an in-out member of the type `type_index` takes any array of bytes: `ARRAY[*] OF BYTE`.
fn takes_bytes(types: &Types<'_>, type_index: u32) -> bool {
    let array = || {
        let (_, reference) = types.resolved(type_index)?;
        let target = types.find_detail(&reference, 0, 1, 4)?;
        let (_, array) = types.resolved(u32_at(target, 0))?;
        let (element, dimensions) = types.find_array(&array)?;
        let open = array.kind == type_kind::ARRAY && dimensions.eq([(0, i64::MAX)]);
        let (_, element) = types.resolved(element)?;
        Some(open && element.kind == type_kind::BYTE)
    };
    array().unwrap_or(false)
}
