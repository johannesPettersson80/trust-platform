//! What the HMI cannot write (specification 39, §7 item 6): a constant, a function block's output,
//! and a property the HMI can only read. The walk over a block's chain is written once
//! ([`block_member_write_block`]), over [`DeclaringBlock`], which both the program's compiled
//! declarations and the language server's declarations of edited sources give, so that the editor's
//! live checks and the runtime's checks answer alike.

use trust_hir::symbols::ParamDirection;

use super::super::member_paths::find_ignoring_case as find;
use crate::program_model::{
    property_setter_method_name, FunctionBlockBase, MethodDef, Param, PropertyAlias, VarDef,
};
use crate::runtime::RuntimeMetadata;

/// Why a global cannot be written, if it cannot: it is a constant. The variable picker uses the
/// same rule for the roots of its tree (§7.1).
pub(crate) fn global_write_block(metadata: &RuntimeMetadata, name: &str) -> Option<String> {
    metadata
        .global_is_constant(name)
        .then(|| "is a constant".to_string())
}

/// The answer to a write of a property that the HMI can only read (§7 item 6): one without a SET,
/// or whose SET, the one a write of it reaches, does more than assign the variable its GET
/// returns or is declared by a block nearer the instance than its GET.
pub(crate) const ONLY_READ_PROPERTY: &str = "is a property the HMI can only read";

/// Why a member of an instance cannot be written from outside it, if it cannot (§7 item 6): it is
/// a constant of a program, or what [`block_member_write_block`] answers for a function block or a
/// class. `type_name` is the instance's own type, or the part of it that holds the member's
/// variable. The variable picker uses the same rule (§7.1).
pub(crate) fn member_write_block(
    metadata: &RuntimeMetadata,
    type_name: &str,
    member: &str,
) -> Option<String> {
    if let Some(program) = find(metadata.program_templates(), type_name) {
        return program
            .vars
            .iter()
            .any(|var| var.constant && var.name.eq_ignore_ascii_case(member))
            .then(|| "is a constant".to_string());
    }
    block_member_write_block(
        &|name: &str| Declares::of(metadata, name),
        type_name,
        member,
    )
}

/// A function block or class as the write rule reads it: what it declares itself, and the block
/// it extends.
pub trait DeclaringBlock {
    /// Its name, as an answer names it (`is an output of Valve`).
    fn name(&self) -> &str;
    /// What it declares itself as `member`, if it declares it.
    fn declared(&self, member: &str) -> Option<Declared>;
    /// Whether it declares a SET of the property `property`.
    fn declares_set(&self, property: &str) -> bool;
    /// The name of the block it extends.
    fn base(&self) -> Option<&str>;
}

/// What a function block or class declares as a member, as the write rule reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declared {
    /// A parameter, in its direction.
    Parameter(ParamDirection),
    /// A variable.
    Variable {
        /// Whether it is a constant.
        constant: bool,
    },
    /// A method of the member's name, a property's GET among them, with the alias that the
    /// property is when it is one (specification 44 §5.8).
    Method(Option<PropertyAlias>),
}

/// Why the member `member` of an instance of the function block or class `type_name` cannot be
/// written from outside it, if it cannot (§7 item 6): it is an output of the block or of a block it
/// extends, a constant, or a property the HMI can only read. `block_of` gives each block of the
/// chain by its name. The chain is searched nearest first, as a call reaches a member, so that a
/// property's GET and its SET are those that a call of the property reaches; a property is written
/// as the variable it is an alias of.
pub fn block_member_write_block<B: DeclaringBlock>(
    block_of: &impl Fn(&str) -> Option<B>,
    type_name: &str,
    member: &str,
) -> Option<String> {
    // Whether a block nearer the instance than the one searched declares the property's SET.
    let mut set_nearer = false;
    let mut owner = type_name.to_string();
    // Inheritance chains are short; the bound only guards against a malformed cycle.
    for _ in 0..32 {
        let level = block_of(&owner)?;
        match level.declared(member) {
            Some(Declared::Parameter(direction)) => {
                return (direction == ParamDirection::Out)
                    .then(|| format!("is an output of {}", level.name()));
            }
            Some(Declared::Variable { constant }) => {
                return constant.then(|| "is a constant".to_string());
            }
            Some(Declared::Method(alias)) => {
                // A property is written as the variable it is an alias of (specification 44 §5.8).
                let alias = alias?;
                return if alias.writable && !set_nearer {
                    block_member_write_block(block_of, &owner, &alias.member)
                } else {
                    Some(ONLY_READ_PROPERTY.to_string())
                };
            }
            None => {}
        }
        set_nearer |= level.declares_set(member);
        owner = level.base()?.to_string();
    }
    None
}

/// What a function block or class of the compiled declarations declares, as the write rule reads
/// it.
struct Declares<'m> {
    name: &'m str,
    params: &'m [Param],
    vars: &'m [VarDef],
    methods: &'m [MethodDef],
    aliases: &'m [PropertyAlias],
    base: Option<&'m str>,
}

impl<'m> Declares<'m> {
    fn of(metadata: &'m RuntimeMetadata, type_name: &str) -> Option<Self> {
        if let Some(block) = find(metadata.function_blocks(), type_name) {
            return Some(Self {
                name: &block.name,
                params: &block.params,
                vars: &block.vars,
                methods: &block.methods,
                aliases: &block.property_aliases,
                base: block.base.as_ref().map(|base| match base {
                    FunctionBlockBase::FunctionBlock(base) | FunctionBlockBase::Class(base) => {
                        base.as_str()
                    }
                }),
            });
        }
        let class = find(metadata.classes(), type_name)?;
        Some(Self {
            name: &class.name,
            params: &[],
            vars: &class.vars,
            methods: &class.methods,
            aliases: &class.property_aliases,
            base: class.base.as_deref(),
        })
    }

    /// Whether it declares a method `name`, a property's GET named as the property among them.
    fn declares(&self, name: &str) -> bool {
        self.methods
            .iter()
            .any(|method| method.name.eq_ignore_ascii_case(name))
    }
}

impl DeclaringBlock for Declares<'_> {
    fn name(&self) -> &str {
        self.name
    }

    fn declared(&self, member: &str) -> Option<Declared> {
        let named = |name: &str| name.eq_ignore_ascii_case(member);
        if let Some(param) = self.params.iter().find(|param| named(&param.name)) {
            return Some(Declared::Parameter(param.direction));
        }
        if let Some(var) = self.vars.iter().find(|var| named(&var.name)) {
            return Some(Declared::Variable {
                constant: var.constant,
            });
        }
        self.declares(member).then(|| {
            Declared::Method(
                self.aliases
                    .iter()
                    .find(|alias| named(&alias.name))
                    .cloned(),
            )
        })
    }

    fn declares_set(&self, property: &str) -> bool {
        self.declares(&property_setter_method_name(&property.into()))
    }

    fn base(&self) -> Option<&str> {
        self.base
    }
}
