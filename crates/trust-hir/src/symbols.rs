//! Symbol table and symbol definitions.
//!
//! This module provides the symbol table that tracks all declarations
//! in a Structured Text program.

mod builtins;
mod constant_parts;
mod defs;
mod helpers;
mod layout;
mod references;
mod strings;
mod system_types;
mod table;

pub use builtins::{
    standard_library_block, STANDARD_FUNCTION_BLOCKS, STANDARD_FUNCTION_BLOCK_ALIASES,
    STANDARD_FUNCTION_BLOCK_EXTENSIONS,
};
pub(crate) use constant_parts::constant_part_refusal_by;
pub use defs::*;
pub use system_types::{system_type_name, EXCEPTION_CODES, EXCEPTION_CODE_TYPE};
pub(crate) use table::UniqueSymbolResolution;
pub use table::{EnumValueResolution, SymbolTable};
