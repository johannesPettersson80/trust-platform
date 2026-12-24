//! A compiled program's variables as a computer's protocols bind to them by name (specification 44
//! §13.3): a client's point binds a global, an MQTT tag a program instance's variable by its full
//! name (specification 32 §5). Each is found through the symbol table, with the shape of the type
//! the binding is checked against, and whether it is retained. The program is the running one, or the
//! one that an online change would start (specification 11 §6.7.1).

use smol_str::SmolStr;
use trust_runtime_core::io_image::{IoEnumBinding, IoValueCodec, PreparedIoBinding};
use trust_runtime_core::native::change::kept_value;
use trust_runtime_core::native::image::{
    Image, SymbolRecord, NONE, SYMBOL_CONSTANT, SYMBOL_PROGRAM, SYMBOL_RETAINED,
};
use trust_runtime_core::native::live::{symbol_codec, symbol_enumeration};
use trust_runtime_core::native::memory::{type_name, type_shape, TypeShape};

use super::super::bound_global::point_bounds;
use super::{tags, CompiledRuntime};
use crate::io::IoAddress;
use crate::memory::IoArea;
use crate::value::Value;

/// A variable of a compiled program, as a protocol binds to it by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedVariable {
    /// The index of the variable's symbol.
    pub symbol: u32,
    /// The declared full name: a global's name, `Main.Speed` for a program instance's variable.
    pub name: SmolStr,
    /// The type's IEC name.
    pub type_name: SmolStr,
    /// The type's shape.
    pub shape: TypeShape,
    /// The bounds of a subrange or of an array's subrange elements, lower first.
    pub bounds: Option<(i64, i64)>,
    /// Whether the variable is retained.
    pub retained: bool,
    /// Whether the variable is a constant.
    pub constant: bool,
}

impl NamedVariable {
    /// Refuses the variable as one that a link fills when it is a constant, which takes no value.
    ///
    /// # Errors
    ///
    /// The reason, which names the variable.
    pub(crate) fn check_filled(&self) -> Result<(), String> {
        if self.constant {
            return Err(format!(
                "'{}' is a constant, which a link cannot fill",
                self.name
            ));
        }
        Ok(())
    }
}

/// A compiled program as the runtime's links bind its variables by name.
#[derive(Clone, Copy)]
pub struct ProgramNames<'a> {
    image: Image<'a>,
    /// The program's process-image bindings.
    bindings: &'a [PreparedIoBinding],
}

impl<'a> ProgramNames<'a> {
    /// The program of `image`, which binds its process image by `bindings`.
    pub(super) const fn new(image: Image<'a>, bindings: &'a [PreparedIoBinding]) -> Self {
        Self { image, bindings }
    }

    /// The global `name` names, as a protocol client binds a point to it; none for a name that
    /// names no global.
    #[must_use]
    pub fn global(&self, name: &str) -> Option<NamedVariable> {
        global(&self.image, name)
    }

    /// The program instance's variable `name`, `Instance.Variable`, names, as an MQTT tag binds
    /// to it; none for a name that names no program instance's own variable, and for a variable's
    /// name alone (specification 32 §5).
    #[must_use]
    pub fn program_variable(&self, name: &str) -> Option<NamedVariable> {
        program_variable(&self.image, name)
    }

    /// The full name, `Main.Green`, of the program instance's variable that `name` names, also by
    /// its name alone, `Green`, where exactly one program instance declares it: what the refusal
    /// of a tag that is a variable's name alone tells the user to write.
    pub(crate) fn program_variable_full_name(&self, name: &str) -> Option<SmolStr> {
        instance_variable(&self.image, name).map(|variable| variable.name)
    }

    /// The process-image addresses at which the program binds the variable whose symbol is
    /// `symbol`.
    #[must_use]
    pub fn bound_addresses(&self, symbol: u32) -> Vec<IoAddress> {
        self.bindings
            .iter()
            .filter(|binding| binding.symbol == symbol)
            .map(|binding| binding.address.clone())
            .collect()
    }

    /// The representation in a process image of the variable whose symbol is `symbol`, as the
    /// program's own bindings have it.
    #[must_use]
    pub fn io_codec(&self, symbol: u32) -> IoValueCodec {
        symbol_codec(&self.image, symbol)
    }

    /// The declared name and values of the enumeration that the variable whose symbol is `symbol`
    /// has as its type, or as its elements' type; none for any other variable.
    #[must_use]
    pub fn enumeration(&self, symbol: u32) -> Option<IoEnumBinding> {
        symbol_enumeration(&self.image, symbol)
    }

    /// The bytes of the program's own process image of `area`.
    #[must_use]
    pub fn process_image_bytes(&self, area: IoArea) -> usize {
        tags::image_bytes(&self.image, area)
    }

    /// `value` of the variable `old` of the program `running`, by its symbol, as this program's
    /// variable `new` takes it in an online change (specification 44 §12.2); none when the type of
    /// `new` does not hold it.
    pub(super) fn kept_value(
        &self,
        new: u32,
        running: &ProgramNames<'_>,
        old: u32,
        value: &Value,
    ) -> Option<Value> {
        let type_of = |image: &Image<'_>, symbol: u32| {
            let symbols = image.table::<SymbolRecord>().ok()?;
            Some(symbols.get(symbol)?.type_index)
        };
        let (old, new) = (type_of(&running.image, old)?, type_of(&self.image, new)?);
        kept_value(&running.image, old, &self.image, new, value).ok()?
    }
}

impl CompiledRuntime {
    /// The running program, as the runtime's links bind its variables by name.
    #[must_use]
    pub fn names(&self) -> ProgramNames<'_> {
        ProgramNames::new(self.image.image(), &self.bindings)
    }
}

/// The global of `image` that `name` names, compared without regard to case; none for a name that
/// names no global, a program instance's variable among them.
fn global(image: &Image<'_>, name: &str) -> Option<NamedVariable> {
    named(image, name, |parent| parent.is_none())
}

/// The variable of a program instance of `image` that `name`, `Instance.Variable`, names, compared
/// without regard to case; none for a name that names no program instance's own variable, and for
/// a variable's name alone, which a tag does not take (specification 32 §5).
fn program_variable(image: &Image<'_>, name: &str) -> Option<NamedVariable> {
    instance_variable(image, name).filter(|variable| variable.name.eq_ignore_ascii_case(name))
}

/// The variable of a program instance of `image` that `name` names as [`Image::find_variable`]
/// resolves it: by its full name, or by its name alone where exactly one program declares it.
fn instance_variable(image: &Image<'_>, name: &str) -> Option<NamedVariable> {
    named(image, name, |parent| {
        parent.is_some_and(|parent| parent.flags & SYMBOL_PROGRAM != 0)
    })
}

/// The variable `name` names whose parent `belongs` takes, none for a global.
fn named(
    image: &Image<'_>,
    name: &str,
    belongs: impl Fn(Option<&SymbolRecord>) -> bool,
) -> Option<NamedVariable> {
    let index = image.find_variable(name).ok()?;
    let symbols = image.table::<SymbolRecord>().ok()?;
    let symbol = symbols.get(index)?;
    let parent = if symbol.parent == NONE {
        None
    } else {
        Some(symbols.get(symbol.parent)?)
    };
    if symbol.flags & SYMBOL_PROGRAM != 0 || !belongs(parent.as_ref()) {
        return None;
    }
    Some(NamedVariable {
        symbol: index,
        name: SmolStr::new(image.string(symbol.display)?),
        type_name: type_name(image, symbol.type_index),
        shape: type_shape(image, symbol.type_index).ok()?,
        bounds: point_bounds(image, symbol.type_index).ok()?,
        retained: symbol.flags & SYMBOL_RETAINED != 0,
        constant: symbol.flags & SYMBOL_CONSTANT != 0,
    })
}
