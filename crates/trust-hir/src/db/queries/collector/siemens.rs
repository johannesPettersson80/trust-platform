//! Data declarations for offline SCL sources (specification 53 §10).

use super::*;

impl SymbolCollector<'_> {
    pub(in crate::db::queries) fn scl() -> Self {
        Self {
            scl_external_source: true,
            ..Self::build(None)
        }
    }

    pub(super) fn collect_scl_data_block(&mut self, node: &SyntaxNode) {
        let Some((name, range)) = name_from_node(node) else {
            return;
        };
        let ty = if let Some(fields) = node.children().find(|n| n.kind() == SyntaxKind::VarBlock) {
            // Fields belong to this DB alone. They never enter the enclosing scope.
            self.collect_struct_type(&fields, name.clone())
        } else if let Some(reference) = node.children().find(|n| n.kind() == SyntaxKind::TypeRef) {
            let ty = self.resolve_type_from_ref(&reference);
            if !matches!(self.table.type_by_id(ty), Some(Type::FunctionBlock { .. })) {
                self.diagnostics.error(
                    DiagnosticCode::UndefinedType,
                    reference.text_range(),
                    "an instance DB requires a declared function block",
                );
                return;
            }
            ty
        } else {
            return;
        };
        self.declare_symbol(Symbol::new(
            SymbolId::UNKNOWN,
            name,
            SymbolKind::Variable {
                qualifier: VarQualifier::Global,
            },
            ty,
            range,
        ));
    }
}
