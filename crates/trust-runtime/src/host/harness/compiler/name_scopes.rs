//! The scopes in which the runtime build looks up a type's one-part name (specification 04 §9, rule
//! 5; checklist G438): from the place that names it outward, each enclosing scope's own
//! declarations, then the namespaces its `USING` directives name. A namespace holds the
//! declarations under its own path, the global namespace those under no prefix, and a POU none. The
//! nearest declaration is the one the name names, as trust-hir's analysis finds it, and two
//! different types that one scope's directives bring in make the name ambiguous.

use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::TypeId;
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::super::types::CompileError;
use super::super::util::{node_text, using_directive_names};

/// One scope: the path under which it holds declarations, if it holds any, empty for the global
/// namespace, and the namespaces its `USING` directives name.
#[derive(Clone, Debug)]
struct NameScope {
    declares: Option<SmolStr>,
    using: Vec<SmolStr>,
}

/// The scopes a one-part type name is looked up in, the nearest first and the global namespace
/// last.
#[derive(Clone, Debug)]
pub(crate) struct NameScopes(Vec<NameScope>);

impl NameScopes {
    /// The scopes around `node`: those of the POUs and namespaces that enclose it, `node`'s own
    /// included, and the global namespace of its file. A namespace declared by a qualified name
    /// (`NAMESPACE Mid.Inner`) is a scope for each part, as the nested declarations it stands for
    /// are (IEC 61131-3 Ed.3 Table 65), its own directives in the innermost.
    pub(crate) fn around(node: &SyntaxNode) -> Self {
        let mut outermost_first = Vec::new();
        let mut path: Vec<SmolStr> = Vec::new();
        let ancestors: Vec<SyntaxNode> = node.ancestors().collect();
        for ancestor in ancestors.iter().rev() {
            let using: Vec<SmolStr> = ancestor
                .children()
                .filter(|child| child.kind() == SyntaxKind::UsingDirective)
                .flat_map(|directive| using_directive_names(&directive))
                .collect();
            if ancestor.parent().is_none() {
                outermost_first.push(NameScope {
                    declares: Some(SmolStr::default()),
                    using,
                });
            } else if ancestor.kind() == SyntaxKind::Namespace {
                let Some(name) = ancestor.children().find(|child| {
                    matches!(child.kind(), SyntaxKind::QualifiedName | SyntaxKind::Name)
                }) else {
                    continue;
                };
                let parts: Vec<SmolStr> = node_text(&name).split('.').map(SmolStr::new).collect();
                let last = parts.len().saturating_sub(1);
                for (index, part) in parts.into_iter().enumerate() {
                    path.push(part);
                    outermost_first.push(NameScope {
                        declares: Some(SmolStr::new(path.join("."))),
                        using: if index == last {
                            using.clone()
                        } else {
                            Vec::new()
                        },
                    });
                }
            } else if !using.is_empty() {
                outermost_first.push(NameScope {
                    declares: None,
                    using,
                });
            }
        }
        outermost_first.reverse();
        Self(outermost_first)
    }

    /// The global namespace alone, with the directives `using`: for a name that no declaration
    /// encloses, such as one a tool sends.
    pub(crate) fn global(using: &[SmolStr]) -> Self {
        Self(vec![NameScope {
            declares: Some(SmolStr::default()),
            using: using.to_vec(),
        }])
    }

    /// The type that the one-part name `name` names: in the nearest scope that declares one of the
    /// name or whose directives bring one in, the scope's own declaration before its directives'.
    /// A standard function block comes after every scope, as in trust-hir, where it is no
    /// declaration of the global namespace's file: a `USING` directive may bring in a block named
    /// like it (IEC 61131-3 Ed.3 §6.9.4, Example 1 and Table 66). `None` when no scope has one.
    ///
    /// # Errors
    ///
    /// When the directives of the nearest such scope bring in two different types of the name.
    pub(crate) fn resolve_type(
        &self,
        registry: &TypeRegistry,
        name: &str,
    ) -> Result<Option<TypeId>, CompileError> {
        let mut standard = None;
        for scope in &self.0 {
            match scope.declares.as_deref() {
                Some("") => {
                    if let Some(id) = registry.lookup(name) {
                        if is_standard_function_block(name) {
                            standard = Some(id);
                        } else {
                            return Ok(Some(id));
                        }
                    }
                }
                Some(path) => {
                    if let Some(id) = registry.lookup(&format!("{path}.{name}")) {
                        return Ok(Some(id));
                    }
                }
                None => {}
            }
            let mut brought_in = None;
            for namespace in &scope.using {
                let Some(id) = registry.lookup(&format!("{namespace}.{name}")) else {
                    continue;
                };
                if brought_in.is_some_and(|previous| previous != id) {
                    return Err(CompileError::new(format!(
                        "ambiguous type '{name}' across USING directives"
                    )));
                }
                brought_in = Some(id);
            }
            if brought_in.is_some() {
                return Ok(brought_in);
            }
        }
        Ok(standard)
    }
}

/// Whether `name` is a standard function block's (specification 08).
fn is_standard_function_block(name: &str) -> bool {
    trust_hir::symbols::STANDARD_FUNCTION_BLOCKS
        .iter()
        .any(|block| block.eq_ignore_ascii_case(name))
}
