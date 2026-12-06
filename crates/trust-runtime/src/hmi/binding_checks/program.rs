//! The program an HMI's bindings are checked against (specification 39, §7 item 6, §16.2 item 2):
//! what a binding's path names in it, whether that can be written from outside the program, an
//! enumeration's values, and whether an instance takes a method command. [`Program`] answers them
//! from a program's compiled declarations.

use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::TypeId;

use super::{global_write_block, member_write_block};
use crate::debug::dap::value_type_name;
use crate::hmi::catalogue::ValueKind;
use crate::hmi::commands::capability::MethodCommand;
use crate::hmi::commands::capability_checks;
use crate::hmi::member_paths::{resolve_member_with, MemberPath};
use crate::hmi::write_value::enumeration_values;
use crate::memory::VariableStorage;
use crate::runtime::RuntimeMetadata;
use crate::value::{default_value_for_type_id, DateTimeProfile, Value};

/// What a path names in a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// A variable, a member or an element that holds a value.
    Value(Held),
    /// A function block, class or program instance, by the name of its type.
    Instance(SmolStr),
}

/// What the checks read of a value: the kinds of value it is (specification 39, §7 item 6), the
/// name of its type in a message, and the enumeration it is a value of. Each follows from the
/// value's type, so nothing of the value itself is kept: an array's elements are not copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    kinds: Vec<ValueKind>,
    type_name: String,
    enumeration: Option<SmolStr>,
}

impl Held {
    /// What the checks read of `value`.
    pub fn of(value: &Value) -> Self {
        Self {
            kinds: ValueKind::kinds_of(value),
            type_name: value_type_name(value).unwrap_or_else(|| "a value".to_string()),
            enumeration: match value {
                Value::Enum(value) => Some(value.type_name().clone()),
                _ => None,
            },
        }
    }

    /// What the checks read of a variable of the declared type `type_id`, its kinds and the
    /// runtime's name of its type, from the type's default value. The editor's declarations, which
    /// hold types but no values, name a type by it in a refusal (§7 item 6). `None` for a function
    /// block or class, whose variables are instances, and for a type without a value of its own.
    pub fn of_type(type_id: TypeId, registry: &TypeRegistry) -> Option<Self> {
        default_value_for_type_id(type_id, registry, &DateTimeProfile::default())
            .ok()
            .map(|value| Self::of(&value))
    }

    /// Whether it is a value of `kind`.
    pub fn is(&self, kind: ValueKind) -> bool {
        self.kinds.contains(&kind)
    }

    /// Its type as a message names it: `INT`, a structure's or an enumeration's name, `ARRAY`.
    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    /// The name of the enumeration it is a value of; `None` for a value of another type.
    pub fn enumeration(&self) -> Option<&str> {
        self.enumeration.as_deref()
    }
}

/// Why a method command is refused whose instance path names no function block or class
/// instance.
pub(super) const NOT_AN_INSTANCE: &str = "command target is not a PLC instance";

/// The program an HMI's bindings are checked against.
pub trait CheckedProgram {
    /// What `path` names; `None` where it names nothing.
    fn named(&self, path: &MemberPath) -> Option<Named>;

    /// Why what `path` names cannot be written from outside the program, if it cannot: it is a
    /// constant, an output of a function block or of a block it extends, or a property the HMI can
    /// only read (specification 39, §7 item 6). `None` also where the path names nothing.
    fn write_block(&self, path: &MemberPath) -> Option<String>;

    /// The names and numbers of the values of the enumeration `type_name`; `None` for a type
    /// that is no enumeration.
    fn enumeration_values(&self, type_name: &str) -> Option<Vec<(SmolStr, i64)>>;

    /// Whether the function block or class instance at `instance` takes `command`
    /// (specification 39, §21.2 item 2), and why not.
    ///
    /// # Errors
    ///
    /// `command target is not a PLC instance` when `instance` names no such instance, else the
    /// reason the instance does not take the command.
    fn check_command(&self, instance: &MemberPath, command: &MethodCommand) -> Result<(), String>;
}

/// A program's compiled declarations: what it declares and its variables.
#[derive(Clone, Copy)]
pub struct Program<'a> {
    /// What the program declares.
    pub metadata: &'a RuntimeMetadata,
    /// Its variables.
    pub storage: &'a VariableStorage,
}

impl CheckedProgram for Program<'_> {
    fn named(&self, path: &MemberPath) -> Option<Named> {
        match resolve_member_with(path, self.metadata, self.storage, |_, _| {})? {
            Value::Instance(id) => {
                // A program instance that a configuration names is of its program's type, not
                // of its own name, which its storage holds (IEC 61131-3 §6.8.1, Table 62
                // feature 6a), as `member_paths::path_steps` reads it.
                let program = path
                    .segments
                    .is_empty()
                    .then(|| self.metadata.program_type(&path.root))
                    .flatten();
                match program {
                    Some(program) => Some(Named::Instance(program.clone())),
                    None => self
                        .storage
                        .get_instance(*id)
                        .map(|instance| Named::Instance(instance.type_name.clone())),
                }
            }
            value => Some(Named::Value(Held::of(value))),
        }
    }

    fn write_block(&self, path: &MemberPath) -> Option<String> {
        let mut block = global_write_block(self.metadata, &path.root);
        resolve_member_with(path, self.metadata, self.storage, |type_name, member| {
            if block.is_none() {
                block = member_write_block(self.metadata, type_name, member);
            }
        })?;
        block
    }

    fn enumeration_values(&self, type_name: &str) -> Option<Vec<(SmolStr, i64)>> {
        let registry = self.metadata.registry();
        registry
            .lookup(type_name)
            .and_then(|id| enumeration_values(registry, id))
            .map(<[_]>::to_vec)
    }

    fn check_command(&self, instance: &MemberPath, command: &MethodCommand) -> Result<(), String> {
        let Some(Named::Instance(block)) = self.named(instance) else {
            return Err(NOT_AN_INSTANCE.into());
        };
        capability_checks::check(self.metadata, &block, command)
    }
}
