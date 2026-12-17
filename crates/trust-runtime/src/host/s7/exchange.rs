//! What a connection asks of the CPU each cycle (specification 51 §5 and §10 item 6): its points as
//! items, a point longer than one PDU carries in parts, and the items grouped into requests that fit
//! the PDU size the CPU took. The bytes of the items are `trust-s7`'s; this module only decides what
//! goes in which request and gathers the answers by point.

use std::collections::BTreeMap;
use std::ops::Range;

use trust_s7::plan::{read_batch, read_part, write_batch, write_part};
use trust_s7::Item;

use super::config::{Access, S7Point};
use super::failure::Failure;
use super::session::ReadAnswer;

/// A piece of a point's value: its bytes from `offset` on, as many as `item` moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    /// The point, by its place in the connection's points.
    pub point: usize,
    /// The first byte of the point's value that the part holds.
    pub offset: usize,
    /// The item that reads or writes it.
    pub item: Item,
}

/// The parts of the points of one access, for a PDU size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The parts of the read points, in the points' order.
    pub reads: Vec<Part>,
    /// The items of `reads`, which the requests are counted over.
    pub read_items: Vec<Item>,
    /// The parts of the write points, in the points' order.
    pub writes: Vec<Part>,
}

impl Plan {
    /// The plan of `points` for a PDU of `pdu` bytes (§10 item 6): a read point of more bytes than
    /// one item of a read carries goes in parts of [`read_part`] bytes, a write point in parts of
    /// [`write_part`] bytes.
    pub(crate) fn new(points: &[S7Point], pdu: u16) -> Self {
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        for (index, point) in points.iter().enumerate() {
            match point.access {
                Access::Read => reads.extend(parts(index, point, read_part(pdu))),
                Access::Write => writes.extend(parts(index, point, write_part(pdu))),
            }
        }
        let read_items = reads.iter().map(|part| part.item).collect();
        Self {
            reads,
            read_items,
            writes,
        }
    }

    /// The requests that read every read point: the ranges of the parts that each fit one request.
    pub(crate) fn read_requests(&self, pdu: u16) -> Vec<Range<usize>> {
        batches(&self.read_items, |items| read_batch(pdu, items))
    }
}

/// The parts of `point`, the `index`th of the connection's, each of at most `part` bytes.
fn parts(index: usize, point: &S7Point, part: u16) -> impl Iterator<Item = Part> {
    let mut offset = 0;
    point
        .address
        .item(point.ty.size())
        .parts(part)
        .map(move |item| {
            let here = offset;
            offset += usize::from(item.length);
            Part {
                point: index,
                offset: here,
                item,
            }
        })
}

/// The requests that write `items`: the ranges that each fit one request of a PDU of `pdu` bytes.
pub(crate) fn write_requests(pdu: u16, items: &[Item]) -> Vec<Range<usize>> {
    batches(items, |items| write_batch(pdu, items))
}

/// The ranges of `items` that go in one request each, `fit` giving how many of the items it is
/// given, from the first, one request carries. A request carries at least one item, so that an
/// item that fits no request is sent alone and the CPU answers for it.
fn batches(items: &[Item], fit: impl Fn(&[Item]) -> usize) -> Vec<Range<usize>> {
    let mut requests = Vec::new();
    let mut start = 0;
    while start < items.len() {
        let end = (start + fit(&items[start..]).max(1)).min(items.len());
        requests.push(start..end);
        start = end;
    }
    requests
}

/// The answers of a cycle's reads gathered by point: each point's bytes, or why the CPU refused
/// it. A point of several parts is refused when one of its parts is.
#[derive(Debug, Default)]
pub(crate) struct Gathered {
    points: BTreeMap<usize, Result<Vec<u8>, Failure>>,
}

impl Gathered {
    /// Takes the answer to one request, whose items are `parts`: the answer of each item, or the
    /// failure of the whole request, which fails every point it carried.
    pub(crate) fn request(
        &mut self,
        points: &[S7Point],
        parts: &[Part],
        answer: Result<Vec<ReadAnswer>, Failure>,
    ) {
        let answers = match answer {
            Ok(answers) => answers,
            Err(failure) => {
                for part in parts {
                    self.points
                        .entry(part.point)
                        .and_modify(|entry| *entry = Err(failure.clone()))
                        .or_insert_with(|| Err(failure.clone()));
                }
                return;
            }
        };
        for (part, answer) in parts.iter().zip(answers) {
            let point = &points[part.point];
            let entry = self
                .points
                .entry(part.point)
                .or_insert_with(|| Ok(vec![0; usize::from(point.ty.size())]));
            match (entry, answer) {
                (Ok(bytes), Ok(part_bytes)) => {
                    let end = (part.offset + part_bytes.len()).min(bytes.len());
                    bytes[part.offset..end].copy_from_slice(&part_bytes[..end - part.offset]);
                }
                (entry @ Ok(_), Err(code)) => {
                    *entry = Err(Failure::item(
                        code,
                        &point.address.to_string(),
                        Some(point.var.as_str()),
                    ));
                }
                (Err(_), _) => {}
            }
        }
    }

    /// Each point's answer, by the point's place in the connection's points.
    pub(crate) fn into_points(self) -> BTreeMap<usize, Result<Vec<u8>, Failure>> {
        self.points
    }
}

#[cfg(test)]
mod tests;
