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
