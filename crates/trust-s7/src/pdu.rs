//! The S7 PDUs of the runtime's requests and of the CPU's answers (specification 51 §10 items 4 to
//! 6): setting up communication, reading and writing variables, and the S7 header with its error
//! class and code. A request is written as a whole packet, TPKT and COTP headers included, since
//! the runtime sends each PDU in one packet; an answer is read as the PDU that [`cotp::data`]
//! gives, the parts of a PDU sent in several packets joined.
//!
//! [`cotp::data`]: crate::cotp::data

use crate::address::Item;
use crate::cotp::{self, DATA_PACKET_HEADER};
use crate::plan::MAX_ITEMS;
use crate::Error;

/// S7's protocol identifier, the first byte of every PDU.
const PROTOCOL: u8 = 0x32;
/// The PDU type of a request.
const JOB: u8 = 0x01;
/// The PDU type of an answer without data.
const ACK: u8 = 0x02;
/// The PDU type of an answer with data.
const ACK_DATA: u8 = 0x03;
/// A request's header.
const REQUEST_HEADER: usize = 10;
/// An answer's header, its error class and code included.
const ANSWER_HEADER: usize = 12;
/// An item's address in a request.
const ITEM: usize = 12;
/// An item's header in the data of a read answer or a write request.
const DATA_ITEM_HEADER: usize = 4;

/// The function of setting up communication.
pub const SETUP: u8 = 0xF0;
/// The function of reading variables.
pub const READ: u8 = 0x04;
/// The function of writing variables.
pub const WRITE: u8 = 0x05;
/// An item's return code for success.
pub const SUCCESS: u8 = 0xFF;

/// Writes the request to set up communication with a PDU size of `pdu_size` into `out` (§10
/// item 5), numbered `reference`, and gives the packet's length.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] for an `out` shorter than the packet.
pub fn encode_setup(reference: u16, pdu_size: u16, out: &mut [u8]) -> Result<usize, Error> {
    const PARAMETERS: usize = 8;
    let length = cotp::encode_data_header(REQUEST_HEADER + PARAMETERS, out)?;
    let pdu = &mut out[DATA_PACKET_HEADER..length];
    request_header(pdu, reference, PARAMETERS, 0)?;
    let [high, low] = pdu_size.to_be_bytes();
    // The function, a reserved byte, and one request at a time each way.
    pdu[REQUEST_HEADER..].copy_from_slice(&[SETUP, 0x00, 0x00, 0x01, 0x00, 0x01, high, low]);
    Ok(length)
}

/// The PDU size that `pdu`, the CPU's answer to setting up communication numbered `reference`
/// with a size of `asked`, takes (§10 item 5).
///
/// # Errors
///
/// [`Error::Refused`] when the CPU refused it, [`Error::PduSize`] for a size larger than `asked`
/// or below 64, and an error that names what is wrong for any other answer.
pub fn decode_setup(pdu: &[u8], reference: u16, asked: u16) -> Result<u16, Error> {
    let (parameters, _) = answer(pdu, reference, SETUP)?;
    let size = parameters
        .get(6..8)
        .map(|size| u16::from_be_bytes([size[0], size[1]]))
        .ok_or(Error::TruncatedS7)?;
    if size > asked || size < 64 {
        return Err(Error::PduSize {
            asked,
            answered: size,
        });
    }
    Ok(size)
}

/// Writes the request to read `items`, numbered `reference`, into `out` (§10 item 6), and gives
/// the packet's length.
///
/// # Errors
///
/// [`Error::ItemCount`] for no item or more than [`MAX_ITEMS`], [`Error::BadItem`] for an item S7
/// cannot carry, and [`Error::BufferTooSmall`] for an `out` shorter than the packet.
pub fn encode_read(reference: u16, items: &[Item], out: &mut [u8]) -> Result<usize, Error> {
    let count = item_count(items.len())?;
    let parameters = 2 + ITEM * items.len();
    let length = cotp::encode_data_header(REQUEST_HEADER + parameters, out)?;
    let pdu = &mut out[DATA_PACKET_HEADER..length];
    request_header(pdu, reference, parameters, 0)?;
    pdu[REQUEST_HEADER] = READ;
    pdu[REQUEST_HEADER + 1] = count;
    encode_items(items.iter().copied(), &mut pdu[REQUEST_HEADER + 2..])?;
    Ok(length)
}

/// The answers to the items of the read request numbered `reference`, `items`, that `pdu`, the
/// CPU's answer, holds, in the items' order (§10 item 6).
///
/// # Errors
///
/// [`Error::Refused`] when the CPU refused the request as a whole, and an error that names what is
/// wrong for an answer that does not answer the request, an item whose bytes differ from what it
/// asked among them.
pub fn decode_read<'a>(
    pdu: &'a [u8],
    reference: u16,
    items: &[Item],
) -> Result<ReadAnswer<'a>, Error> {
    let (parameters, data) = answer(pdu, reference, READ)?;
    check_count(parameters, items.len())?;
    let answers = ReadAnswer {
        data,
        count: items.len(),
        index: 0,
        position: 0,
    };
    // Each item is read once here to check it, so that the answers that follow cannot fail.
    let mut check = answers.clone();
    for (index, item) in items.iter().enumerate() {
        if let Ok(bytes) = check.next_item()? {
            let expected = usize::from(item.length);
            if bytes.len() != expected {
                return Err(Error::WrongDataLength {
                    item: index,
                    expected,
                    got: bytes.len(),
                });
            }
        }
    }
    Ok(answers)
}

/// The answers of a read answer: each item's bytes, or its return code when the CPU refused it.
#[derive(Debug, Clone)]
pub struct ReadAnswer<'a> {
    data: &'a [u8],
    count: usize,
    index: usize,
    position: usize,
}

impl<'a> ReadAnswer<'a> {
    /// The next item's answer, and the error of an item that runs past the answer.
    fn next_item(&mut self) -> Result<Result<&'a [u8], u8>, Error> {
        let index = self.index;
        let header = self
            .data
            .get(self.position..self.position + DATA_ITEM_HEADER)
            .ok_or(Error::TruncatedItem(index))?;
        let (code, size) = (header[0], header[1]);
        let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
        let bytes = match size {
            // No data, as a refused item has; and reals and octet strings, counted as bytes.
            0x00 | 0x07 | 0x09 => length,
            // A bit, bytes, words and double words, and integers, counted in bits (§10 item 6).
            0x03..=0x05 => length.div_ceil(8),
            size => return Err(Error::UnknownTransportSize(size)),
        };
        let start = self.position + DATA_ITEM_HEADER;
        let data = self
            .data
            .get(start..start + bytes)
            .ok_or(Error::TruncatedItem(index))?;
        self.index += 1;
        // A fill byte follows an odd length, except after the last item.
        let fill = usize::from(bytes % 2 == 1 && self.index < self.count);
        self.position = start + bytes + fill;
        Ok(if code == SUCCESS { Ok(data) } else { Err(code) })
    }
}

impl<'a> Iterator for ReadAnswer<'a> {
    /// An item's bytes, or the return code with which the CPU refused it.
    type Item = Result<&'a [u8], u8>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        // The answer was checked when it was decoded.
        self.next_item().ok()
    }
}

/// Writes the request to write each item's bytes, `items`, numbered `reference`, into `out` (§10
/// item 6), and gives the packet's length. A bit's bytes are one byte, 0 or 1.
///
/// # Errors
///
/// [`Error::ItemCount`] for no item or more than [`MAX_ITEMS`], [`Error::BadItem`] for an item S7
/// cannot carry or whose bytes are not as many as it moves, and [`Error::BufferTooSmall`] for an
/// `out` shorter than the packet.
pub fn encode_write(
    reference: u16,
    items: &[(Item, &[u8])],
    out: &mut [u8],
) -> Result<usize, Error> {
    let count = item_count(items.len())?;
    let mut data = 0;
    for (index, (item, bytes)) in items.iter().enumerate() {
        if bytes.len() != usize::from(item.length) || bytes.len() > 8_191 {
            return Err(Error::BadItem);
        }
        data += DATA_ITEM_HEADER + bytes.len() + fill(bytes.len(), index, items.len());
    }
    let parameters = 2 + ITEM * items.len();
    let length = cotp::encode_data_header(REQUEST_HEADER + parameters + data, out)?;
    let pdu = &mut out[DATA_PACKET_HEADER..length];
    request_header(pdu, reference, parameters, data)?;
    pdu[REQUEST_HEADER] = WRITE;
    pdu[REQUEST_HEADER + 1] = count;
    encode_items(
        items.iter().map(|(item, _)| *item),
        &mut pdu[REQUEST_HEADER + 2..],
    )?;
    let mut position = REQUEST_HEADER + parameters;
    for (index, (item, bytes)) in items.iter().enumerate() {
        // A bit goes as transport size 03 with its length of 1 bit, bytes as 04 with their bits.
        let (size, bits) = if item.bit.is_some() {
            (0x03, 1)
        } else {
            (0x04, item.length * 8)
        };
        let [high, low] = bits.to_be_bytes();
        pdu[position..position + DATA_ITEM_HEADER].copy_from_slice(&[0x00, size, high, low]);
        position += DATA_ITEM_HEADER;
        pdu[position..position + bytes.len()].copy_from_slice(bytes);
        position += bytes.len();
        if fill(bytes.len(), index, items.len()) == 1 {
            pdu[position] = 0;
            position += 1;
        }
    }
    Ok(length)
}

/// The return codes of the items of the write request numbered `reference` that `pdu`, the CPU's
/// answer, holds, `count` of them in the items' order: success, or the code with which the CPU
/// refused an item (§10 item 6).
///
/// # Errors
///
/// [`Error::Refused`] when the CPU refused the request as a whole, and an error that names what is
/// wrong for an answer that does not answer the request.
pub fn decode_write(
    pdu: &[u8],
    reference: u16,
    count: usize,
) -> Result<impl Iterator<Item = Result<(), u8>> + '_, Error> {
    let (parameters, data) = answer(pdu, reference, WRITE)?;
    check_count(parameters, count)?;
    let codes = data.get(..count).ok_or(Error::TruncatedItem(data.len()))?;
    Ok(codes
        .iter()
        .map(|code| if *code == SUCCESS { Ok(()) } else { Err(*code) }))
}

/// The count of `count` items in a request: 1 to [`MAX_ITEMS`].
fn item_count(count: usize) -> Result<u8, Error> {
    u8::try_from(count)
        .ok()
        .filter(|count| (1..=MAX_ITEMS).contains(&usize::from(*count)))
        .ok_or(Error::ItemCount(count))
}

/// 1 when the item `index` of `count` with `length` bytes is followed by a fill byte: an odd
/// length, except the last item's.
fn fill(length: usize, index: usize, count: usize) -> usize {
    usize::from(length % 2 == 1 && index + 1 < count)
}

/// Writes the header of a request, `pdu`'s first bytes.
fn request_header(
    pdu: &mut [u8],
    reference: u16,
    parameters: usize,
    data: usize,
) -> Result<(), Error> {
    let too_long = |_| Error::BufferTooSmall {
        needed: usize::from(u16::MAX) + 1,
    };
    let [reference_high, reference_low] = reference.to_be_bytes();
    let [parameters_high, parameters_low] =
        u16::try_from(parameters).map_err(too_long)?.to_be_bytes();
    let [data_high, data_low] = u16::try_from(data).map_err(too_long)?.to_be_bytes();
    pdu[..REQUEST_HEADER].copy_from_slice(&[
        PROTOCOL,
        JOB,
        0x00,
        0x00,
        reference_high,
        reference_low,
        parameters_high,
        parameters_low,
        data_high,
        data_low,
    ]);
    Ok(())
}

/// Writes `items`' addresses one after the other into `out`.
fn encode_items(items: impl Iterator<Item = Item>, out: &mut [u8]) -> Result<(), Error> {
    let (places, _) = out.as_chunks_mut::<ITEM>();
    for (item, place) in items.zip(places) {
        item.encode(place)?;
    }
    Ok(())
}

/// The parameters and the data of `pdu`, the CPU's answer to the request of `function` numbered
/// `reference`, the parameters starting with the function.
fn answer(pdu: &[u8], reference: u16, function: u8) -> Result<(&[u8], &[u8]), Error> {
    match pdu.first() {
        Some(&PROTOCOL) => {}
        other => return Err(Error::NotS7(other.copied().unwrap_or(0))),
    }
    let header = pdu.get(..ANSWER_HEADER).ok_or(Error::TruncatedS7)?;
    if header[1] != ACK && header[1] != ACK_DATA {
        return Err(Error::UnexpectedType(header[1]));
    }
    let got = u16::from_be_bytes([header[4], header[5]]);
    if got != reference {
        return Err(Error::WrongReference {
            expected: reference,
            got,
        });
    }
    let (class, code) = (header[10], header[11]);
    if class != 0 || code != 0 {
        return Err(Error::Refused { class, code });
    }
    let parameters = usize::from(u16::from_be_bytes([header[6], header[7]]));
    let data = usize::from(u16::from_be_bytes([header[8], header[9]]));
    let end = ANSWER_HEADER + parameters + data;
    if end > pdu.len() || parameters == 0 {
        return Err(Error::TruncatedS7);
    }
    let (parameters, data) = pdu[ANSWER_HEADER..end].split_at(parameters);
    if parameters[0] != function {
        return Err(Error::WrongFunction {
            expected: function,
            got: parameters[0],
        });
    }
    Ok((parameters, data))
}

/// Checks that the answer's parameters, starting with the function, count `count` items.
fn check_count(parameters: &[u8], count: usize) -> Result<(), Error> {
    let got = usize::from(*parameters.get(1).ok_or(Error::TruncatedS7)?);
    if got != count {
        return Err(Error::WrongItemCount {
            expected: count,
            got,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
