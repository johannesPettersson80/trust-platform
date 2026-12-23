//! The I/O snapshot's view of an image (specification 44 §13.3): each binding is the address the
//! parser makes of its text, with its variable's wire type and declared name.

use crate::io_address::IoAddress;
use crate::native::image::{Image, Target};
use crate::native::program::tests::image;
use crate::native::variables::tests as variables;
use crate::stdlib::conversions::ConversionType;
use crate::value::Value;

/// The test image binds `MAIN.OUT`, a `USINT`, to `%QX0.1`. The binding equals the address parsed
/// from `%QX0.1`, so a force or a snapshot names it as a client does, and it decodes as a `USINT`.
/// Catches an address that prints as `%QX1` or never matches a client's force.
#[test]
fn a_binding_is_the_parsed_address_with_its_variables_type_and_name() {
    let bytes = image(0, 100, 64, Target::X86_64);
    let image = Image::parse(&bytes).expect("the image parses");
    let (bindings, names) = super::io_bindings(&image).expect("the bindings read");
    assert_eq!(bindings.len(), 1);
    assert_eq!(
        bindings[0].address,
        IoAddress::parse("%QX0.1").expect("the address parses")
    );
    assert_eq!(bindings[0].codec.wire_type, Some(ConversionType::USInt));
    assert_eq!(names, [Some("MAIN.OUT".into())]);
}

/// Specification 44 §5.8: a subrange's detail holds the kind of its base type, and its value is
/// stored as one of the base type. In the test image `Level` is `INT (-5..20)` and `Tank` an alias
/// of it; the word 16#FFFD in the process image is then the `INT` -3, for both. Catches the kind
/// taken for an index into the type table (`INT` is kind 3, and type 3 of the image is a function
/// block), which gave a subrange's variable the representation of another type: an MQTT tag on it
/// stopped the PLC, and the I/O view showed -3 as the word 65533.
#[test]
fn a_subranges_value_is_represented_as_one_of_its_base_type() {
    let bytes = variables::image();
    let image = Image::parse(&bytes).expect("the image parses");
    for subrange in [variables::LEVEL, variables::TANK] {
        let codec = super::type_codec(&image, subrange);
        assert_eq!(codec.wire_type, Some(ConversionType::Int));
        assert_eq!(codec.decode(Value::Word(0xFFFD)), Ok(Value::Int(-3)));
    }
}
