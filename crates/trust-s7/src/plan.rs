//! How many items one request carries within the PDU size (specification 51 §10 item 6): at most
//! 20 items, with the request and its answer each within the PDU size. A range longer than one
//! item carries goes in parts of at most [`read_part`] or [`write_part`] bytes
//! ([`crate::Item::parts`]); the driver fills each request with as many items as fit, in order.

use crate::address::Item;

/// The most items one request carries.
pub const MAX_ITEMS: usize = 20;

/// A request's header, its function and its count of items.
const REQUEST_FIXED: usize = 12;
/// An answer's header, its function and its count of items.
const ANSWER_FIXED: usize = 14;
/// An item's address in a request.
const ITEM: usize = 12;
/// An item's header before its bytes.
const DATA_ITEM_HEADER: usize = 4;

/// The most bytes one item of a read carries in a PDU of `pdu` bytes: the PDU less the answer's
/// header, function and count, and the item's header, `PDU − 18`.
#[must_use]
pub const fn read_part(pdu: u16) -> u16 {
    pdu.saturating_sub(18)
}

/// The most bytes one item of a write carries in a PDU of `pdu` bytes: the PDU less the request's
/// header, function and count, the item's address and its data header, `PDU − 28`.
#[must_use]
pub const fn write_part(pdu: u16) -> u16 {
    pdu.saturating_sub(28)
}

/// How many of `items`, from the first, one read request carries in a PDU of `pdu` bytes: the
/// request's 12 bytes for each item and the answer's 4 bytes and data for each, with a fill byte
/// after an odd item that another follows, at most [`MAX_ITEMS`]. 0 when the first item does not
/// fit alone, which a range of at most [`read_part`] bytes always does.
#[must_use]
pub fn read_batch(pdu: u16, items: &[Item]) -> usize {
    let pdu = usize::from(pdu);
    let mut answer = ANSWER_FIXED;
    let mut odd = false;
    for (count, item) in items.iter().take(MAX_ITEMS).enumerate() {
        let length = usize::from(item.length);
        let request = REQUEST_FIXED + ITEM * (count + 1);
        let next = answer + usize::from(odd) + DATA_ITEM_HEADER + length;
        if request > pdu || next > pdu {
            return count;
        }
        answer = next;
        odd = length % 2 == 1;
    }
    items.len().min(MAX_ITEMS)
}

/// How many of `items`, from the first, one write request carries in a PDU of `pdu` bytes: each
/// item's 12 bytes of address, its 4 bytes of data header and its bytes, with a fill byte after an
/// odd item that another follows, and the answer's code for each, at most [`MAX_ITEMS`]. 0 when
/// the first item does not fit alone, which a range of at most [`write_part`] bytes always does.
#[must_use]
pub fn write_batch(pdu: u16, items: &[Item]) -> usize {
    let pdu = usize::from(pdu);
    let mut request = REQUEST_FIXED;
    let mut odd = false;
    for (count, item) in items.iter().take(MAX_ITEMS).enumerate() {
        let length = usize::from(item.length);
        let next = request + usize::from(odd) + ITEM + DATA_ITEM_HEADER + length;
        if next > pdu || ANSWER_FIXED + count + 1 > pdu {
            return count;
        }
        request = next;
        odd = length % 2 == 1;
    }
    items.len().min(MAX_ITEMS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::Area;

    fn bytes(length: u16) -> Item {
        Item::bytes(Area::DataBlock(1), 0, length)
    }

    /// The parts of §10 item 6 for the PDU sizes the CPUs answer: 240 gives 222 and 212, 480
    /// gives 462 and 452, 960 gives 942 and 932. A part one byte larger would make the CPU refuse
    /// the request with error 0x8500.
    #[test]
    fn the_largest_parts_leave_room_for_the_headers() {
        assert_eq!((read_part(240), write_part(240)), (222, 212));
        assert_eq!((read_part(480), write_part(480)), (462, 452));
        assert_eq!((read_part(960), write_part(960)), (942, 932));
        // An item of the largest part fits alone, one byte more does not.
        assert_eq!(read_batch(240, &[bytes(222)]), 1);
        assert_eq!(read_batch(240, &[bytes(223)]), 0);
        assert_eq!(write_batch(240, &[bytes(212)]), 1);
        assert_eq!(write_batch(240, &[bytes(213)]), 0);
    }

    /// Twenty-five words in a PDU of 960: the answer would hold 14 + 25 × 6 = 164 bytes and the
    /// request 12 + 25 × 12 = 312, both within 960, but a request carries at most 20 items.
    #[test]
    fn a_request_carries_at_most_20_items() {
        assert_eq!(read_batch(960, &[bytes(2); 25]), 20);
        assert_eq!(write_batch(960, &[bytes(2); 25]), 20);
        assert_eq!(read_batch(960, &[bytes(2); 7]), 7);
    }

    /// In a PDU of 240 the request's addresses limit a read to 19 items: 12 + 19 × 12 = 240, and a
    /// twentieth would make 252.
    #[test]
    fn a_read_request_of_one_byte_items_ends_at_the_pdu_size() {
        assert_eq!(read_batch(240, &[bytes(1); 25]), 19);
    }

    /// Answers of 100-byte items in a PDU of 240: 14 + 104 = 118, then 222, then 326 is too
    /// much, so two items. With odd items of 101 bytes the fill byte counts: 14 + 105 = 119, then
    /// 119 + 1 + 105 = 225, so two again. Items of 108 bytes give 14 + 112 = 126 and 126 + 112 =
    /// 238, two; items of 109 bytes give 127 and 127 + 1 + 113 = 241, one. A planner that forgot
    /// the fill byte would put two items of 109 bytes in one request and the CPU would refuse it.
    #[test]
    fn a_read_counts_the_fill_bytes_of_odd_items() {
        assert_eq!(read_batch(240, &[bytes(100); 3]), 2);
        assert_eq!(read_batch(240, &[bytes(101); 3]), 2);
        assert_eq!(read_batch(240, &[bytes(108); 3]), 2);
        assert_eq!(read_batch(240, &[bytes(109); 3]), 1);
    }

    /// Writes of 50 bytes in a PDU of 240: each item takes 12 + 4 + 50 = 66 bytes of the request,
    /// so 12 + 3 × 66 = 210 fits and a fourth, 276, does not. With 51 bytes the fill counts:
    /// 12 + 67 + 1 + 67 + 1 + 67 = 215, and a fourth would make 283.
    #[test]
    fn a_write_counts_addresses_data_and_fill_bytes() {
        assert_eq!(write_batch(240, &[bytes(50); 5]), 3);
        assert_eq!(write_batch(240, &[bytes(51); 5]), 3);
        assert_eq!(write_batch(240, &[]), 0);
        assert_eq!(read_batch(240, &[]), 0);
    }
}
