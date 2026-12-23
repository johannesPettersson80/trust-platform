/// The OPC UA type of the values that a compiled program's variable of `shape` holds, as
/// [`map_iec_value`] gives it for a value; none for a type whose values no OPC UA point takes.
#[must_use]
pub fn map_iec_shape(
    shape: &trust_runtime_core::native::memory::TypeShape,
) -> Option<OpcUaDataType> {
    use trust_runtime_core::native::image::type_kind as kind;
    use trust_runtime_core::native::memory::TypeShape;
    let kind = match shape {
        TypeShape::Elementary(kind) | TypeShape::Subrange(kind) => *kind,
        TypeShape::Text { .. } | TypeShape::Enumeration { .. } => {
            return Some(OpcUaDataType::String)
        }
        _ => return None,
    };
    match kind {
        kind::BOOL => Some(OpcUaDataType::Boolean),
        kind::SINT | kind::INT => Some(OpcUaDataType::Int16),
        kind::USINT | kind::BYTE | kind::UINT | kind::WORD => Some(OpcUaDataType::UInt16),
        kind::DINT => Some(OpcUaDataType::Int32),
        kind::UDINT | kind::DWORD => Some(OpcUaDataType::UInt32),
        kind::LINT => Some(OpcUaDataType::Int64),
        kind::ULINT | kind::LWORD => Some(OpcUaDataType::UInt64),
        kind::REAL => Some(OpcUaDataType::Float),
        kind::LREAL => Some(OpcUaDataType::Double),
        kind::CHAR | kind::WCHAR => Some(OpcUaDataType::String),
        _ => None,
    }
}

/// Whether a client's point of the type `data_type` binds a variable of `shape`: the type is the one
/// that [`map_iec_shape`] gives, or the 8-bit one of an 8-bit variable.
fn point_fits_shape(
    data_type: OpcUaDataType,
    shape: &trust_runtime_core::native::memory::TypeShape,
) -> bool {
    use trust_runtime_core::native::image::type_kind as kind;
    use trust_runtime_core::native::memory::TypeShape;
    let own = match shape {
        TypeShape::Elementary(kind) | TypeShape::Subrange(kind) => Some(*kind),
        _ => None,
    };
    match data_type {
        OpcUaDataType::SByte => own == Some(kind::SINT),
        OpcUaDataType::Byte => own == Some(kind::USINT) || own == Some(kind::BYTE),
        _ => map_iec_shape(shape) == Some(data_type),
    }
}

#[must_use]
pub fn map_iec_value(value: &Value) -> Option<OpcUaValue> {
    match value {
        Value::Bool(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Boolean,
            value: OpcUaVariant::Boolean(*value),
        }),
        Value::Int(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Int16,
            value: OpcUaVariant::Int16(*value),
        }),
        Value::DInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Int32,
            value: OpcUaVariant::Int32(*value),
        }),
        Value::LInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Int64,
            value: OpcUaVariant::Int64(*value),
        }),
        Value::UInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt16,
            value: OpcUaVariant::UInt16(*value),
        }),
        Value::UDInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt32,
            value: OpcUaVariant::UInt32(*value),
        }),
        Value::ULInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt64,
            value: OpcUaVariant::UInt64(*value),
        }),
        Value::Real(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Float,
            value: OpcUaVariant::Float(*value),
        }),
        Value::LReal(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Double,
            value: OpcUaVariant::Double(*value),
        }),
        Value::String(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::String,
            value: OpcUaVariant::String(value.to_string()),
        }),
        Value::WString(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::String,
            value: OpcUaVariant::String(value.clone()),
        }),
        Value::Char(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::String,
            value: OpcUaVariant::String(char::from(*value).to_string()),
        }),
        Value::WChar(value) => char::from_u32(u32::from(*value)).map(|ch| OpcUaValue {
            data_type: OpcUaDataType::String,
            value: OpcUaVariant::String(ch.to_string()),
        }),
        Value::Enum(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::String,
            value: OpcUaVariant::String(value.variant_name().to_string()),
        }),
        Value::SInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::Int16,
            value: OpcUaVariant::Int16(i16::from(*value)),
        }),
        Value::USInt(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt16,
            value: OpcUaVariant::UInt16(u16::from(*value)),
        }),
        Value::Byte(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt16,
            value: OpcUaVariant::UInt16(u16::from(*value)),
        }),
        Value::Word(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt16,
            value: OpcUaVariant::UInt16(*value),
        }),
        Value::DWord(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt32,
            value: OpcUaVariant::UInt32(*value),
        }),
        Value::LWord(value) => Some(OpcUaValue {
            data_type: OpcUaDataType::UInt64,
            value: OpcUaVariant::UInt64(*value),
        }),
        _ => None,
    }
}

/// What a client sends to a node of `data_type` for `value`: as [`map_iec_value`], but an 8-bit
/// integer as the node's own type, since a server refuses a wider one.
#[must_use]
pub fn map_point_value(data_type: OpcUaDataType, value: &Value) -> Option<OpcUaValue> {
    let value = match (data_type, value) {
        (OpcUaDataType::SByte, Value::SInt(value)) => OpcUaVariant::SByte(*value),
        (OpcUaDataType::Byte, Value::USInt(value) | Value::Byte(value)) => {
            OpcUaVariant::Byte(*value)
        }
        _ => return map_iec_value(value),
    };
    Some(OpcUaValue { data_type, value })
}
