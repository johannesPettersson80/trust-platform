//! The Logix tag services over a session (specification 50 §2 items 6 and 7): reading and writing
//! a tag with the fragmented services when the data do not fit one packet, and reading many tags
//! in one `Multiple_Service_Packet`.

use std::time::Instant;

use trust_enip::cause::Cause;
use trust_enip::cip::{service, Parts, Reply};
use trust_enip::logix::{self, DataType};
use trust_enip::path;
use trust_enip::status::general;
use trust_enip::Writer;

use super::config::check_tag;
use super::failure::{of_codec, Failure};
use super::session::Session;

/// The most bytes of CIP data in a request or a reply: every Logix controller takes this much in
/// an unconnected message (§2 item 6).
pub const MAX_CIP_BYTES: usize = 480;
/// The most a read of one tag collects, so that a controller that never ends its parts is
/// stopped.
const MAX_TAG_BYTES: usize = 1 << 20;

/// A tag's type and bytes, as a read gives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagData {
    /// The controller's type.
    pub ty: DataType,
    /// The bytes of the elements.
    pub bytes: Vec<u8>,
}

impl Session {
    /// Reads `elements` elements of `tag`: with `Read Tag`, and with `Read Tag Fragmented` for the
    /// rest when the reply is a part (§6 item 3).
    ///
    /// # Errors
    ///
    /// A malformed name (`BadTag`), the controller's refusal worded by its status, and the
    /// failures of the connection.
    pub fn read_tag(
        &mut self,
        deadline: Instant,
        tag: &str,
        elements: u16,
    ) -> Result<TagData, Failure> {
        check_name(tag)?;
        let bytes = self.exchange(deadline, |w| logix::read_tag(w, tag, elements))?;
        let reply = self.reply(&bytes, tag, service::READ_TAG)?;
        let (ty, first) = logix::read_data(&reply)
            .map_err(|error| of_codec(&error, &self.target().host, self.target().port))?;
        let partial = reply.status == general::PARTIAL_TRANSFER;
        self.read_parts(deadline, tag, elements, (ty, first.to_vec()), partial)
    }

    /// Reads `elements` elements of `tag` with `Read Tag Fragmented` from the first byte: a tag
    /// whose reply is known not to fit one packet (§5 item 4).
    ///
    /// # Errors
    ///
    /// As [`Self::read_tag`].
    pub fn read_large(
        &mut self,
        deadline: Instant,
        tag: &str,
        elements: u16,
    ) -> Result<TagData, Failure> {
        check_name(tag)?;
        let bytes = self.exchange(deadline, |w| {
            logix::read_tag_fragmented(w, tag, elements, 0)
        })?;
        let reply = self.reply(&bytes, tag, service::READ_TAG_FRAGMENTED)?;
        let (ty, first) = logix::read_data(&reply)
            .map_err(|error| of_codec(&error, &self.target().host, self.target().port))?;
        let partial = reply.status == general::PARTIAL_TRANSFER;
        self.read_parts(deadline, tag, elements, (ty, first.to_vec()), partial)
    }

    /// The rest of a read whose reply was a part: `Read Tag Fragmented` from the byte after the
    /// bytes collected, until a reply is the last part.
    fn read_parts(
        &mut self,
        deadline: Instant,
        tag: &str,
        elements: u16,
        (ty, mut collected): (DataType, Vec<u8>),
        mut partial: bool,
    ) -> Result<TagData, Failure> {
        while partial {
            if collected.len() > MAX_TAG_BYTES {
                return Err(Failure::bad_reply(
                    &self.target().host,
                    self.target().port,
                    &"it keeps sending parts of the tag",
                ));
            }
            let offset = u32::try_from(collected.len()).unwrap_or(u32::MAX);
            let bytes = self.exchange(deadline, |w| {
                logix::read_tag_fragmented(w, tag, elements, offset)
            })?;
            let reply = self.reply(&bytes, tag, service::READ_TAG_FRAGMENTED)?;
            let (_, part) = logix::read_data(&reply)
                .map_err(|error| of_codec(&error, &self.target().host, self.target().port))?;
            if part.is_empty() {
                return Err(Failure::bad_reply(
                    &self.target().host,
                    self.target().port,
                    &"a part of the tag has no bytes",
                ));
            }
            collected.extend_from_slice(part);
            partial = reply.status == general::PARTIAL_TRANSFER;
        }
        Ok(TagData {
            ty,
            bytes: collected,
        })
    }

    /// Writes `elements` elements of type `ty` to `tag`, their `data`, `element` bytes each: with
    /// `Write Tag` when the request fits 480 bytes of CIP data, and otherwise in parts of whole
    /// elements with `Write Tag Fragmented` (§2 item 6).
    ///
    /// # Errors
    ///
    /// A malformed name, the controller's refusal worded by its status, and the failures of the
    /// connection.
    pub fn write_tag(
        &mut self,
        deadline: Instant,
        tag: &str,
        ty: DataType,
        (elements, element): (u16, usize),
        data: &[u8],
    ) -> Result<(), Failure> {
        check_name(tag)?;
        let overhead = request_overhead(tag, ty, false);
        if overhead + data.len() <= MAX_CIP_BYTES {
            let bytes =
                self.exchange(deadline, |w| logix::write_tag(w, tag, ty, elements, data))?;
            self.reply(&bytes, tag, service::WRITE_TAG)?;
            return Ok(());
        }
        let room = MAX_CIP_BYTES.saturating_sub(request_overhead(tag, ty, true));
        let part = (room / element.max(1) * element.max(1)).max(element.max(1));
        let mut offset = 0usize;
        while offset < data.len() {
            let end = (offset + part).min(data.len());
            let chunk = &data[offset..end];
            let at = u32::try_from(offset).unwrap_or(u32::MAX);
            let bytes = self.exchange(deadline, |w| {
                logix::write_tag_fragmented(w, tag, ty, elements, at, chunk)
            })?;
            self.reply(&bytes, tag, service::WRITE_TAG_FRAGMENTED)?;
            offset = end;
        }
        Ok(())
    }

    /// Reads each of `reads`, a tag and its number of elements, in one `Multiple_Service_Packet`.
    /// The caller keeps the request and the expected reply within 480 bytes (§5 item 4). Each
    /// read has its own answer: one that failed does not fail the others.
    ///
    /// # Errors
    ///
    /// A failure of the whole packet: the route, the connection, a reply that does not read.
    pub fn read_many(
        &mut self,
        deadline: Instant,
        reads: &[(&str, u16)],
    ) -> Result<Vec<Result<TagData, Failure>>, Failure> {
        for (tag, _) in reads {
            check_name(tag)?;
        }
        let count = u16::try_from(reads.len()).unwrap_or(u16::MAX);
        let bytes = self.exchange(deadline, |w| {
            trust_enip::cip::multiple_service(w, count, |index, w| {
                let (tag, elements) = reads[index];
                logix::read_tag(w, tag, elements)
            })
        })?;
        let (host, port, slot) = {
            let target = self.target();
            (target.host.clone(), target.port, target.slot)
        };
        let reply = Reply::parse(&bytes).map_err(|error| of_codec(&error, &host, port))?;
        let packet_failed =
            reply.status != general::SUCCESS && reply.status != general::EMBEDDED_SERVICE_ERROR;
        if packet_failed || reply.service != (service::MULTIPLE_SERVICE_PACKET | service::REPLY) {
            let tag = reads.first().map_or("", |(tag, _)| *tag);
            return Err(Failure::of_reply(&reply, tag, &host, slot));
        }
        let parts = Parts::parse(reply.data).map_err(|error| of_codec(&error, &host, port))?;
        if parts.len() != reads.len() {
            return Err(Failure::bad_reply(
                &host,
                port,
                &format!("it answers {} of {} reads", parts.len(), reads.len()),
            ));
        }
        let mut answers = Vec::with_capacity(reads.len());
        for (index, (tag, _)) in reads.iter().enumerate() {
            let part = parts.get(index).unwrap_or_default();
            answers.push(one_answer(part, tag, &host, port, slot));
        }
        Ok(answers)
    }

    /// The reply in `bytes` to the request of `service` for `tag`: a success or a partial
    /// transfer, or the failure its status is.
    fn reply<'a>(&self, bytes: &'a [u8], tag: &str, request: u8) -> Result<Reply<'a>, Failure> {
        let target = self.target();
        let reply =
            Reply::parse(bytes).map_err(|error| of_codec(&error, &target.host, target.port))?;
        if reply.status != general::SUCCESS && reply.status != general::PARTIAL_TRANSFER {
            return Err(Failure::of_reply(&reply, tag, &target.host, target.slot));
        }
        if reply.service != (request | service::REPLY) {
            return Err(Failure::bad_reply(
                &target.host,
                target.port,
                &format!(
                    "the reply is service 16#{:02X}, the request was 16#{request:02X}",
                    reply.service
                ),
            ));
        }
        Ok(reply)
    }
}

/// One read's answer in a `Multiple_Service_Packet`.
fn one_answer(part: &[u8], tag: &str, host: &str, port: u16, slot: u8) -> Result<TagData, Failure> {
    let reply = Reply::parse(part).map_err(|error| of_codec(&error, host, port))?;
    if reply.status != general::SUCCESS {
        return Err(Failure::of_reply(&reply, tag, host, slot));
    }
    let (ty, data) = logix::read_data(&reply).map_err(|error| of_codec(&error, host, port))?;
    Ok(TagData {
        ty,
        bytes: data.to_vec(),
    })
}

/// A tag's name checked before anything is sent (§4 item 1).
fn check_name(tag: &str) -> Result<(), Failure> {
    check_tag(tag).map_err(|why| Failure::bad_tag(tag, &why))
}

/// The bytes of a write's request without its data: the service, the path, the type, the number
/// of elements and, for the fragmented service, the offset.
fn request_overhead(tag: &str, ty: DataType, fragmented: bool) -> usize {
    let mut scratch = [0u8; 600];
    let mut w = Writer::new(&mut scratch);
    let _ = path::write_tag(&mut w, tag);
    let path = w.len();
    let ty = match ty {
        DataType::Atomic(_) => 2,
        DataType::Structure(_) => 4,
    };
    2 + path + ty + 2 + if fragmented { 4 } else { 0 }
}

/// Whether `cause` is one a point's failure shows without ending its connection: the controller
/// answered, and the rest of its points are fine (§5 item 5).
#[must_use]
pub fn is_point_failure(cause: Cause) -> bool {
    matches!(
        cause,
        Cause::TagNotFound
            | Cause::TypeMismatch
            | Cause::OutOfRange
            | Cause::AccessDenied
            | Cause::CipError
            | Cause::BadTag
            | Cause::NoRoom
    )
}
