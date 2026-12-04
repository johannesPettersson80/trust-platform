//! `TYPE Derived EXTENDS Base : STRUCT … END_STRUCT` (CODESYS DUT inheritance, a vendor extension
//! every profile accepts; specification 02 §3.5.1): the structure holds the base's fields first,
//! then its own, so that `derived.a` reads the base's field and a copy to the base's type takes the
//! base's part. Bases are added after every file's types are lowered, so a base in another file or
//! declared after its derived type is found. A base's name is looked up as every type name is: a
//! one-part name names its nearest declaration (specification 04 §9, rule 5), a qualified name the
//! declaration of that name.

use std::collections::HashSet;

use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::{Type, TypeId};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::super::types::CompileError;
use super::super::util::{namespace_qualified_name, node_text};
use super::name_scopes::NameScopes;
use super::types::resolve_type_id;

/// A structure declared with `EXTENDS`: its name, its base's name as written, and the scopes around
/// its declaration, in which that name is looked up.
struct Extension {
    derived: SmolStr,
    base: SmolStr,
    scopes: NameScopes,
}

/// Gives each structure of `syntaxes` declared with `EXTENDS` its base's fields, ahead of its own.
pub(crate) fn add_struct_bases(
    syntaxes: &[SyntaxNode],
    registry: &mut TypeRegistry,
) -> Result<(), CompileError> {
    let mut extensions = Vec::new();
    for root in syntaxes {
        for declaration in root
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::TypeDecl)
        {
            let mut derived = None;
            for child in declaration.children() {
                match child.kind() {
                    SyntaxKind::Name => {
                        derived = Some(namespace_qualified_name(&declaration, &node_text(&child)));
                    }
                    SyntaxKind::ExtendsClause => {
                        // A base in a namespace may be written qualified, for example `Lib.Base`.
                        let base = child
                            .children()
                            .find(|node| {
                                matches!(node.kind(), SyntaxKind::Name | SyntaxKind::QualifiedName)
                            })
                            .map(|name| SmolStr::new(node_text(&name)));
                        if let (Some(derived), Some(base)) = (derived.clone(), base) {
                            extensions.push(Extension {
                                derived,
                                base,
                                scopes: NameScopes::around(&declaration),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut done = HashSet::new();
    for extension in &extensions {
        add_base(
            &extension.derived,
            &extensions,
            registry,
            &mut done,
            &mut Vec::new(),
        )?;
    }
    Ok(())
}

/// Adds the base's fields to `derived`, its own base's first.
fn add_base(
    derived: &SmolStr,
    extensions: &[Extension],
    registry: &mut TypeRegistry,
    done: &mut HashSet<SmolStr>,
    visiting: &mut Vec<SmolStr>,
) -> Result<(), CompileError> {
    if done.contains(derived) {
        return Ok(());
    }
    let Some(extension) = extensions
        .iter()
        .find(|extension| &extension.derived == derived)
    else {
        return Ok(());
    };
    let written = &extension.base;
    if visiting.contains(derived) {
        return Err(CompileError::new(format!(
            "structure {derived} extends itself through its bases"
        )));
    }
    let base = resolve_type_id(registry, written, &extension.scopes)?
        .ok_or_else(|| CompileError::new(format!("unknown base structure {written}")))?;
    let base_name = registry.type_name(base).unwrap_or_else(|| written.clone());
    visiting.push(derived.clone());
    add_base(&base_name, extensions, registry, done, visiting)?;
    visiting.pop();
    let base_fields = match registry.get(base) {
        Some(Type::Struct { fields, .. }) => fields.clone(),
        _ => {
            return Err(CompileError::new(format!(
                "the base {written} of structure {derived} is no structure"
            )))
        }
    };
    let id: TypeId = registry
        .lookup(derived)
        .ok_or_else(|| CompileError::new(format!("unknown structure {derived}")))?;
    if let Some(Type::Struct { name, fields }) = registry.get(id).cloned() {
        let mut all = base_fields;
        all.extend(fields);
        registry.replace(id, Type::Struct { name, fields: all });
    }
    done.insert(derived.clone());
    Ok(())
}
