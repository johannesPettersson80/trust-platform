use super::*;
use std::string::ToString;

fn address(text: &str) -> Address {
    text.parse().unwrap_or_else(|why| panic!("{text}: {why}"))
}

/// Each area and width as specification 51 §4 item 3's table writes it. A parser that read the
/// width letter as part of the area, or a bit as a byte, would give another area or width.
#[test]
fn the_table_of_addresses_reads_as_siemens_writes_it() {
    let cases = [
        ("DB10.DBX4.3", Area::DataBlock(10), 4, Width::Bit(3)),
        ("DB10.DBB4", Area::DataBlock(10), 4, Width::Byte),
        ("DB10.DBW4", Area::DataBlock(10), 4, Width::Word),
        ("DB10.DBD4", Area::DataBlock(10), 4, Width::DoubleWord),
        ("M10.3", Area::Flags, 10, Width::Bit(3)),
        ("MB10", Area::Flags, 10, Width::Byte),
        ("MW20", Area::Flags, 20, Width::Word),
        ("MD24", Area::Flags, 24, Width::DoubleWord),
        ("I0.7", Area::Inputs, 0, Width::Bit(7)),
        ("IB1", Area::Inputs, 1, Width::Byte),
        ("IW2", Area::Inputs, 2, Width::Word),
        ("ID8", Area::Inputs, 8, Width::DoubleWord),
        ("Q4.0", Area::Outputs, 4, Width::Bit(0)),
        ("QB4", Area::Outputs, 4, Width::Byte),
        ("QW6", Area::Outputs, 6, Width::Word),
        ("QD8", Area::Outputs, 8, Width::DoubleWord),
        (
            "DB65535.DBB65535",
            Area::DataBlock(65_535),
            65_535,
            Width::Byte,
        ),
    ];
    for (text, area, byte, width) in cases {
        assert_eq!(address(text), Address { area, byte, width }, "{text}");
    }
}

/// TIA Portal shows `%DB10.DBX4.3` and `%MW20`, a German engineer writes `E0.1` and `AW4`, and
/// either may type in lower case: each names the same data.
#[test]
fn percent_german_mnemonics_and_lower_case_name_the_same_data() {
    assert_eq!(address("%DB10.DBX4.3"), address("DB10.DBX4.3"));
    assert_eq!(address("%MW20"), address("MW20"));
    assert_eq!(address("db10.dbd4"), address("DB10.DBD4"));
    assert_eq!(address("E0.1"), address("I0.1"));
    assert_eq!(address("EB2"), address("IB2"));
    assert_eq!(address("AW4"), address("QW4"));
    assert_eq!(address("AD8"), address("QD8"));
    assert_eq!(address("  m10.3 "), address("M10.3"));
}

/// The canonical form of §7 item 3: upper case, English mnemonics, no `%`. A writer that kept the
/// user's spelling would give two texts for one address in the events.
#[test]
fn an_address_is_written_in_its_canonical_form() {
    for (text, canonical) in [
        ("%db10.dbx4.3", "DB10.DBX4.3"),
        ("db10.dbd4", "DB10.DBD4"),
        ("e0.1", "I0.1"),
        ("aw4", "QW4"),
        ("%mb7", "MB7"),
        ("DB1.DBW0", "DB1.DBW0"),
    ] {
        assert_eq!(address(text).to_string(), canonical, "{text}");
    }
}

/// Each mistake gets the words that say what to write. A parser that took `DB0`, `DB10.DBX4`,
/// `M10`, `MB10.1` or `DB10DBB4` would read another place than the one meant, or none.
#[test]
fn a_mistyped_address_is_refused_with_its_reason() {
    let cases = [
        ("", Invalid::Empty),
        ("%", Invalid::Empty),
        ("X10", Invalid::NoArea),
        ("T5", Invalid::NoArea),
        ("DB0.DBB0", Invalid::BlockNumber),
        ("DB65536.DBB0", Invalid::BlockNumber),
        ("DB10DBB4", Invalid::NoBlockWidth),
        ("DB10.DBZ4", Invalid::NoBlockWidth),
        ("DB10.DB4", Invalid::NoBlockWidth),
        ("DB10.DBB65536", Invalid::ByteNumber),
        ("DB10.DBB", Invalid::ByteNumber),
        ("MBx", Invalid::ByteNumber),
        ("DB10.DBX4", Invalid::Bit),
        ("DB10.DBX4.8", Invalid::Bit),
        ("M10", Invalid::Bit),
        ("M10.3x", Invalid::Bit),
        ("MB10.1", Invalid::Trailing),
        ("DB10.DBW4x", Invalid::Trailing),
    ];
    for (text, why) in cases {
        assert_eq!(text.parse::<Address>(), Err(why), "{text}");
    }
}

/// The item of §10 item 7's read of `DB10.DBD4`: transport size 02 for bytes, 4 bytes, data
/// block 10, area 84 and the address 4 × 8 = 32 bits. A bit, `M10.3`, is transport size 01 with a
/// count of 1 at 10 × 8 + 3 = 83 bits.
#[test]
fn an_item_is_written_as_the_specification_works_it_out() {
    let mut out = [0; 12];
    address("DB10.DBD4").item(4).encode(&mut out).unwrap();
    assert_eq!(
        out,
        [0x12, 0x0A, 0x10, 0x02, 0x00, 0x04, 0x00, 0x0A, 0x84, 0x00, 0x00, 0x20]
    );
    address("M10.3").item(1).encode(&mut out).unwrap();
    assert_eq!(
        out,
        [0x12, 0x0A, 0x10, 0x01, 0x00, 0x01, 0x00, 0x00, 0x83, 0x00, 0x00, 0x53]
    );
    address("QB300").item(2).encode(&mut out).unwrap();
    assert_eq!(
        out,
        [0x12, 0x0A, 0x10, 0x02, 0x00, 0x02, 0x00, 0x00, 0x82, 0x00, 0x09, 0x60]
    );
}

/// An item whose address passes the three bytes of the field, or that moves no byte, cannot be
/// written: the address would wrap to another byte.
#[test]
fn an_item_beyond_three_address_bytes_or_of_no_byte_is_refused() {
    let mut out = [0; 12];
    assert_eq!(
        Item::bytes(Area::Flags, 2_097_152, 1).encode(&mut out),
        Err(Error::BadItem)
    );
    assert_eq!(
        Item::bytes(Area::Flags, 0, 0).encode(&mut out),
        Err(Error::BadItem)
    );
    Item::bytes(Area::Flags, 2_097_151, 1)
        .encode(&mut out)
        .unwrap();
    assert_eq!(&out[9..], &[0xFF, 0xFF, 0xF8]);
}

/// A range of 500 bytes in parts of 222, the read part of a PDU of 240 (§10 item 6): 222, 222
/// and 56 bytes, at bytes 0, 222 and 444. Parts that overlapped or left a gap would give wrong
/// bytes at the joins.
#[test]
fn a_long_range_goes_in_consecutive_parts() {
    let block = Area::DataBlock(3);
    let parts: [Option<Item>; 4] = {
        let mut parts = Item::bytes(block, 100, 500).parts(222);
        [parts.next(), parts.next(), parts.next(), parts.next()]
    };
    assert_eq!(
        parts,
        [
            Some(Item::bytes(block, 100, 222)),
            Some(Item::bytes(block, 322, 222)),
            Some(Item::bytes(block, 544, 56)),
            None
        ]
    );
    let bit = Item::bit(block, 4, 2);
    let mut parts = bit.parts(1);
    assert_eq!((parts.next(), parts.next()), (Some(bit), None));
    assert_eq!(Item::bytes(block, 0, 10).parts(0).next(), None);
}
