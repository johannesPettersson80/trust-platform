//! Reference types in the symbol table, each named with its spelling (specification 02 §4.1).

use crate::types::{ReferenceSpelling, Type, TypeId};

use super::table::SymbolTable;

impl SymbolTable {
    /// The type of a reference to `target` spelled `spelling`: `REF_TO T` and `REFERENCE TO T`
    /// are two types, each named as it is spelled.
    pub fn register_reference_type(
        &mut self,
        target: TypeId,
        spelling: ReferenceSpelling,
    ) -> TypeId {
        let target_name = self.type_name(target).unwrap_or_else(|| "?".into());
        self.register_type(
            format!("{} {target_name}", spelling.keywords()),
            Type::Reference { target, spelling },
        )
    }

    /// Whether `left` and `right` are one type: the same type, or a reference to one target type in
    /// its two spellings, `REF_TO T` and `REFERENCE TO T` (specification 02 §4.1). Aliases are not
    /// resolved.
    #[must_use]
    pub fn same_type(&self, left: TypeId, right: TypeId) -> bool {
        left == right
            || matches!(
                (self.type_by_id(left), self.type_by_id(right)),
                (Some(Type::Reference { target: l, .. }), Some(Type::Reference { target: r, .. }))
                    if l == r
            )
    }
}
