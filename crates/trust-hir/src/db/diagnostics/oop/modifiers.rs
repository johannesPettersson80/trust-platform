use super::super::super::*;
use super::MethodOwner;

pub(super) fn check_class_modifiers(
    symbols: &SymbolTable,
    class_symbol: &Symbol,
    owner: MethodOwner,
    class_range: TextRange,
    declared_methods: &[SymbolId],
    diagnostics: &mut DiagnosticBuilder,
) {
    if class_symbol.modifiers.is_final && class_symbol.modifiers.is_abstract {
        diagnostics.error(
            DiagnosticCode::InvalidOperation,
            class_range,
            format!("{} cannot be FINAL and ABSTRACT", owner.label()),
        );
    }

    let has_abstract_method = declared_methods.iter().any(|id| {
        symbols
            .get(*id)
            .map(|sym| sym.modifiers.is_abstract)
            .unwrap_or(false)
    });

    // A class only (IEC 61131-3 Ed.3 §6.6.5.8.2): an ABSTRACT block may implement every method, to
    // be a base that is not instantiated, as §6.6.7.5 leaves its features to the implementer
    // (specification 04).
    if owner == MethodOwner::Class && class_symbol.modifiers.is_abstract && !has_abstract_method {
        diagnostics.error(
            DiagnosticCode::InvalidOperation,
            class_range,
            "abstract class must declare at least one abstract method",
        );
    }

    for method_id in declared_methods.iter().copied() {
        let Some(method_sym) = symbols.get(method_id) else {
            continue;
        };
        if method_sym.modifiers.is_abstract && !class_symbol.modifiers.is_abstract {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                format!("abstract method requires an ABSTRACT {}", owner.label()),
            );
        }
        if method_sym.modifiers.is_abstract && method_sym.modifiers.is_override {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                "ABSTRACT cannot be combined with OVERRIDE",
            );
        }
        if method_sym.modifiers.is_abstract && method_sym.modifiers.is_final {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                "ABSTRACT cannot be combined with FINAL",
            );
        }
    }
}
