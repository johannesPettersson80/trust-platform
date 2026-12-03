//! The program that runs, as the HMI's checks read it (specification 39, §16.2 item 2): by the
//! symbol and type tables of its image (specification 44 §5.7, §5.8), through which the runtime
//! reads and writes the program's values for the HMI (specification 44 §8.8, §13.3) and checks a
//! method command (§21.2 item 2). Its source files are never read: after the installation of an
//! image built elsewhere they need not be the running program's sources, and an image need not
//! hold its sources (specification 44 §5.3). Nothing of the program's memory is read either: what
//! the checks read of a value follows from its type.

use std::sync::Arc;

use smol_str::SmolStr;
use trust_runtime_core::collections::OrderedMap;
use trust_runtime_core::native::image::{type_kind, Image, TypeRecord};
use trust_runtime_core::native::memory::{layout, type_name, type_shape, Layout, TypeShape};

use super::program::NOT_AN_INSTANCE;
use super::{CheckedProgram, Held, Named};
use crate::hmi::commands::capability::MethodCommand;
use crate::hmi::commands::program_checks;
use crate::hmi::commands::write::{enumeration_values, write_block};
use crate::hmi::member_paths::MemberPath;
use crate::value::{
    ArrayValue, DateTimeValue, DateValue, Duration, EnumValue, LDateTimeValue, LDateValue,
    LTimeOfDayValue, StructValue, TimeOfDayValue, Value,
};

/// The program that runs, by its image.
pub struct RunningProgram<'a> {
    image: Image<'a>,
}

impl<'a> RunningProgram<'a> {
    /// The program whose image is `image`.
    pub fn new(image: Image<'a>) -> Self {
        Self { image }
    }
}

impl CheckedProgram for RunningProgram<'_> {
    fn named(&self, path: &MemberPath) -> Option<Named> {
        let at = program_checks::locate(&self.image, path)?;
        match layout(&self.image, at.type_index).ok()? {
            Layout::Instance(_) => Some(Named::Instance(type_name(&self.image, at.type_index))),
            Layout::Value | Layout::Instances { .. } => {
                held(&self.image, at.type_index).map(Named::Value)
            }
        }
    }

    fn write_block(&self, path: &MemberPath) -> Option<String> {
        write_block(&self.image, path)
    }

    /// By the enumeration's name, as the image's own lookup of an enumeration's value finds it
    /// (`memory::enum_value`).
    fn enumeration_values(&self, name: &str) -> Option<Vec<(SmolStr, i64)>> {
        let count = self.image.table::<TypeRecord>().ok()?.len();
        (0..count).find_map(|index| {
            type_name(&self.image, index)
                .eq_ignore_ascii_case(name)
                .then(|| enumeration_values(&self.image, index, name))
                .flatten()
        })
    }

    fn check_command(&self, instance: &MemberPath, command: &MethodCommand) -> Result<(), String> {
        let at = program_checks::locate(&self.image, instance)
            .filter(|at| matches!(layout(&self.image, at.type_index), Ok(Layout::Instance(_))))
            .ok_or(NOT_AN_INSTANCE)?;
        program_checks::check_command(&self.image, at.type_index, command)
            .map_err(|refused| refused.reason)
    }
}

/// What the checks read of a value of type `type_index`, from the type alone: a value of the
/// variant the program's declarations hold for the type, holding nothing of the program's, so that
/// the runtime decides a binding as the editor does (§16.4 item 2). As in the declarations, a union
/// is a structure of its variants, and an interface's variable holds no value. `None` for a type
/// the image does not describe.
fn held(image: &Image<'_>, type_index: u32) -> Option<Held> {
    let value = match type_shape(image, type_index).ok()? {
        TypeShape::Elementary(kind) | TypeShape::Subrange(kind) => elementary(kind)?,
        TypeShape::Text { wide: false, .. } => Value::String(SmolStr::default()),
        TypeShape::Text { wide: true, .. } => Value::WString(String::new()),
        TypeShape::Enumeration { name, .. } => Value::Enum(Box::new(
            EnumValue::from_canonical_parts(name, SmolStr::default(), 0),
        )),
        TypeShape::Array { .. } => Value::Array(Box::new(ArrayValue::from_canonical_parts(
            Vec::new(),
            Vec::new(),
        ))),
        TypeShape::Other => match image.table::<TypeRecord>().ok()?.get(type_index)?.kind {
            type_kind::STRUCT | type_kind::UNION => {
                Value::Struct(Arc::new(StructValue::from_canonical_parts(
                    type_name(image, type_index),
                    OrderedMap::default(),
                )))
            }
            type_kind::REFERENCE | type_kind::POINTER => Value::Reference(None),
            type_kind::INTERFACE => Value::Null,
            _ => return None,
        },
    };
    Some(Held::of(&value))
}

/// A value of the elementary type `kind` (specification 44 §5.8), of the variant the runtime reads
/// it as.
fn elementary(kind: u32) -> Option<Value> {
    use type_kind as k;
    Some(match kind {
        k::BOOL => Value::Bool(false),
        k::SINT => Value::SInt(0),
        k::INT => Value::Int(0),
        k::DINT => Value::DInt(0),
        k::LINT => Value::LInt(0),
        k::USINT => Value::USInt(0),
        k::UINT => Value::UInt(0),
        k::UDINT => Value::UDInt(0),
        k::ULINT => Value::ULInt(0),
        k::REAL => Value::Real(0.0),
        k::LREAL => Value::LReal(0.0),
        k::BYTE => Value::Byte(0),
        k::WORD => Value::Word(0),
        k::DWORD => Value::DWord(0),
        k::LWORD => Value::LWord(0),
        k::TIME => Value::Time(Duration::ZERO),
        k::LTIME => Value::LTime(Duration::ZERO),
        k::DATE => Value::Date(DateValue::new(0)),
        k::LDATE => Value::LDate(LDateValue::new(0)),
        k::TOD => Value::Tod(TimeOfDayValue::new(0)),
        k::LTOD => Value::LTod(LTimeOfDayValue::new(0)),
        k::DT => Value::Dt(DateTimeValue::new(0)),
        k::LDT => Value::Ldt(LDateTimeValue::new(0)),
        k::CHAR => Value::Char(0),
        k::WCHAR => Value::WChar(0),
        _ => return None,
    })
}
