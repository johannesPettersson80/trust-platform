use super::super::super::queries::*;
use super::super::super::*;
use super::super::context::{method_signature_from_table, method_signatures_match_with_table};
use super::MethodOwner;
use crate::diagnostics::Diagnostic;

pub(super) fn check_method_overrides(
    symbols: &SymbolTable,
    class_symbol: &Symbol,
    owner: MethodOwner,
    class_range: TextRange,
    declared_methods: &[SymbolId],
    inherited_methods: &FxHashMap<SmolStr, SymbolId>,
    diagnostics: &mut DiagnosticBuilder,
) {
    // Under the CODESYS profile a block's method overrides its base's by its name alone, as
    // CODESYS has no OVERRIDE keyword (docs/IEC_DEVIATIONS.md DEV-064); every other rule holds.
    let keyword_required = owner == MethodOwner::Class || !symbols.dialect().is_codesys();
    for method_id in declared_methods.iter().copied() {
        let Some(method_sym) = symbols.get(method_id) else {
            continue;
        };
        let key = normalize_member_name(method_sym.name.as_str());
        let base_method_id = inherited_methods.get(&key).copied();
        let overrides_by_name = !keyword_required
            && base_method_id.is_some()
            && !runs_besides_base(method_sym.name.as_str());

        if method_sym.modifiers.is_override || overrides_by_name {
            let Some(base_method_id) = base_method_id else {
                diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    method_sym.range,
                    format!(
                        "method '{}' marked OVERRIDE but no base method found",
                        method_sym.name
                    ),
                );
                continue;
            };
            let Some(base_method) = symbols.get(base_method_id) else {
                continue;
            };
            if base_method.modifiers.is_final {
                diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    method_sym.range,
                    format!(
                        "method '{}' cannot override FINAL base method",
                        method_sym.name
                    ),
                );
            }
            let expected = method_signature_from_table(symbols, base_method_id);
            let actual = method_signature_from_table(symbols, method_id);
            if let (Some(expected), Some(actual)) = (expected, actual) {
                if !method_signatures_match_with_table(symbols, &expected, &actual) {
                    diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        method_sym.range,
                        format!("method '{}' does not match base signature", method_sym.name),
                    );
                }
                if method_sym.visibility != base_method.visibility {
                    let mut diagnostic = Diagnostic::error(
                        DiagnosticCode::InvalidOperation,
                        method_sym.range,
                        format!(
                            "method '{}' must use the same access specifier as base method",
                            method_sym.name
                        ),
                    );
                    let expected = super::visibility_label(base_method.visibility);
                    diagnostic = diagnostic.with_related(
                        method_sym.range,
                        format!(
                            "Hint: change access specifier to {expected} to match the base method."
                        ),
                    );
                    diagnostics.add(diagnostic);
                }
            }
        } else if keyword_required && base_method_id.is_some() {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                format!(
                    "method '{}' overrides a base method and must use OVERRIDE",
                    method_sym.name
                ),
            );
        }
    }

    if !class_symbol.modifiers.is_abstract {
        for (key, base_method_id) in inherited_methods.iter() {
            let Some(base_method) = symbols.get(*base_method_id) else {
                continue;
            };
            if !base_method.modifiers.is_abstract {
                continue;
            }
            let has_impl = declared_methods.iter().copied().find(|method_id| {
                symbols
                    .get(*method_id)
                    .map(|method_sym| {
                        normalize_member_name(method_sym.name.as_str()) == *key
                            && !method_sym.modifiers.is_abstract
                    })
                    .unwrap_or(false)
            });
            if has_impl.is_none() {
                diagnostics.error(
                    DiagnosticCode::InterfaceConformance,
                    class_range,
                    format!(
                        "{} '{}' must implement abstract method '{}'",
                        owner.label(),
                        class_symbol.name,
                        base_method.name
                    ),
                );
            }
        }
    }
}

/// Whether CODESYS calls a method of this name for each part of an instance, its base part's
/// too, so that a derived block's method runs besides its base's, not in its place
/// (specification 10 §4.8): `FB_init` and `FB_exit` override nothing, and a derived `FB_init`
/// may add inputs to its base's. `FB_reinit` is not one of them: a call reaches the nearest
/// declaration, as a call of any method does.
fn runs_besides_base(name: &str) -> bool {
    name.eq_ignore_ascii_case("FB_init") || name.eq_ignore_ascii_case("FB_exit")
}
