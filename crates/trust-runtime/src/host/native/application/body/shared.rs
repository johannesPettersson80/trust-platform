//! Resolve a program's shared DINT through the declaring file's symbol.
//! Imported symbols have local IDs in each analysis. Only their origins
//! identify one declaration across files (specification 53 §4.3).

use super::{ident_of, operator, span, Context, Front, Source, SyntaxNode, TypeId, K};
use crate::program_model::Expr;
use crate::value::Value;
use trust_hir::symbols::{SymbolOrigin, VarQualifier};
use trust_hir::SymbolKind;
use trust_tia::body::SharedDint;

pub(in crate::native::application) struct Global {
    origin: SymbolOrigin,
    pub(in crate::native::application) declaration: SharedDint,
}

pub(in crate::native::application) fn declarations(front: &Front) -> Vec<Global> {
    let mut globals = Vec::new();
    for source in &front.sources {
        let declarations = source
            .root
            .children()
            .filter(|section| {
                section.kind() == K::VarBlock && operator(section) == Some(K::KwVarGlobal)
            })
            .flat_map(|section| section.children())
            .filter(|node| node.kind() == K::VarDecl);
        for decl in declarations {
            let names = decl.children().filter(|child| child.kind() == K::Name);
            globals.extend(names.filter_map(|name| declaration(front, source, &decl, &name)));
        }
    }
    globals
}

fn declaration(
    front: &Front,
    source: &Source,
    decl: &SyntaxNode,
    name: &SyntaxNode,
) -> Option<Global> {
    let symbols = &source.analysis.symbols;
    let symbol = symbols.get(symbols.lookup(&ident_of(name))?)?;
    // The merged table can also contain declarations from other files.
    if symbol.origin.is_some()
        || !name.text_range().contains_range(symbol.range)
        || !matches!(
            symbol.kind,
            SymbolKind::Variable {
                qualifier: VarQualifier::Global
            }
        )
    {
        return None;
    }
    Some(Global {
        origin: SymbolOrigin {
            file_id: source.file_id,
            symbol_id: symbol.id,
        },
        declaration: SharedDint {
            name: symbol.name.to_string(),
            initial: initial_value(front, &symbol.name)?,
            file: source.label.clone(),
            span: span(decl),
        },
    })
}

fn initial_value(front: &Front, name: &str) -> Option<i32> {
    let global = front
        .lowered
        .globals
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(name))?;
    if global.type_id != TypeId::DINT
        || global.address.is_some()
        || global.constant
        || global.noinit
        || global.retain != crate::RetainPolicy::Unspecified
    {
        return None;
    }
    match &global.initializer {
        None => Some(0),
        Some(Expr::Literal(Value::DInt(value))) => Some(*value),
        Some(Expr::Literal(Value::Int(value))) => Some(i32::from(*value)),
        Some(Expr::Literal(Value::SInt(value))) => Some(i32::from(*value)),
        _ => None,
    }
}

impl Context<'_> {
    pub(super) fn shared(&self, node: &SyntaxNode) -> Option<&str> {
        if self.globals.is_empty()
            || node.kind() != K::NameRef
            || node
                .descendants_with_tokens()
                .any(|token| token.kind() == K::Hash)
        {
            return None;
        }
        let id = self.source.symbol_of(node)?;
        let symbol = self.source.analysis.symbols.get(id)?;
        let origin = symbol.origin.unwrap_or(SymbolOrigin {
            file_id: self.source.file_id,
            symbol_id: id,
        });
        self.globals
            .iter()
            .find(|g| g.origin == origin)
            .map(|g| g.declaration.name.as_str())
    }
}
