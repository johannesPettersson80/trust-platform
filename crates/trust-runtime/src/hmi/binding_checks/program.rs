//! The program an HMI's bindings are checked against (specification 39, §7 item 6, §16.2 item 2):
//! what a binding's path names in it, whether that can be written from outside the program, an
//! enumeration's values, and whether an instance takes a method command. [`Program`] answers them
//! from a program's compiled declarations.

use std::borrow::Cow;

use smol_str::SmolStr;

use super::{global_write_block, member_write_block};
use crate::hmi::commands::capability::MethodCommand;
use crate::hmi::commands::capability_checks;
use crate::hmi::member_paths::{resolve_member_with, MemberPath};
use crate::hmi::write_value::enumeration_values;
use crate::memory::VariableStorage;
use crate::runtime::RuntimeMetadata;
use crate::value::Value;

/// What a path names in a program.
#[derive(Debug, Clone, PartialEq)]
pub enum Named<'a> {
    /// A variable, a member or an element that holds a value, with the value: the kinds of value
    /// a property takes are matched against it (specification 39, §7 item 6). Borrowed where the
    /// program holds it, so that a large array is not copied to be checked.
    Value(Cow<'a, Value>),
    /// A function block, class or program instance, by the name of its type.
    Instance(SmolStr),
}

/// The program an HMI's bindings are checked against.
pub trait CheckedProgram {
    /// What `path` names; `None` where it names nothing.
    fn named(&self, path: &MemberPath) -> Option<Named<'_>>;

    /// Why what `path` names cannot be written from outside the program, if it cannot: it is a
    /// constant, or an output of a function block or of a block it extends (specification 39, §7
    /// item 6). `None` also where the path names nothing.
    fn write_block(&self, path: &MemberPath) -> Option<String>;

    /// The names and numbers of the values of the enumeration `type_name`; `None` for a type
    /// that is no enumeration.
    fn enumeration_values(&self, type_name: &str) -> Option<Vec<(SmolStr, i64)>>;

    /// Whether an instance of the function block or class `block` takes `command`
    /// (specification 39, §21.2 item 2), and why not.
    ///
    /// # Errors
    ///
    /// The reason the instance does not take the command.
    fn check_command(&self, block: &str, command: &MethodCommand) -> Result<(), String>;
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
    fn named(&self, path: &MemberPath) -> Option<Named<'_>> {
        match resolve_member_with(path, self.storage, |_, _| {})? {
            Value::Instance(id) => self
                .storage
                .get_instance(*id)
                .map(|instance| Named::Instance(instance.type_name.clone())),
            value => Some(Named::Value(Cow::Borrowed(value))),
        }
    }

    fn write_block(&self, path: &MemberPath) -> Option<String> {
        let mut block = global_write_block(self.metadata, &path.root);
        resolve_member_with(path, self.storage, |type_name, member| {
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

    fn check_command(&self, block: &str, command: &MethodCommand) -> Result<(), String> {
        capability_checks::check(self.metadata, block, command)
    }
}
