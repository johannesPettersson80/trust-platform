//! Locate resolved bits and configuration effects in checked syntax (53 §§4, 4.4).
//! The model is authoritative. Never choose between ambiguous declarations.

use std::collections::BTreeMap;

use trust_runtime_core::io_address::{IoAddress, IoSize};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};
use trust_tia::{body::Span, BindingOrigin, ConfigurationEffect, EffectKind};

use crate::native::front::{first_token_start, last_token_end, Front};
use crate::native::model::Binding;

pub(super) struct Origins(BTreeMap<(String, String), Option<BindingOrigin>>);

impl Origins {
    pub(super) fn get(&self, binding: &Binding) -> Option<BindingOrigin> {
        if binding.address.size != IoSize::Bit || binding.address.path.len() > 1 {
            return None;
        }
        let key = (
            binding.leaf_path.to_ascii_uppercase(),
            binding.address.to_string(),
        );
        self.0.get(&key)?.clone()
    }
}

// Inspect only the direct operator of a checked configuration node. An
// assignment in a comment or a nested expression is not a connection.
fn effect(node: &SyntaxNode) -> Option<EffectKind> {
    use SyntaxKind as K;
    node.children_with_tokens()
        .find_map(|token| match (node.kind(), token.kind()) {
            (K::ProgramConfig, K::KwRetain) => Some(EffectKind::RetainedProgram),
            (K::ConfigInit, K::Assign) => Some(EffectKind::ConfiguredInitializer),
            (K::ProgramConfigElem, K::Assign) => Some(EffectKind::ProgramInput),
            (K::ProgramConfigElem, K::Arrow) => Some(EffectKind::ProgramOutput),
            _ => None,
        })
}

pub(super) fn configuration(front: &Front) -> (Origins, Vec<ConfigurationEffect>) {
    let mut origins = BTreeMap::new();
    let mut effects = Vec::new();
    for source in &front.sources {
        for node in source.root.descendants().filter(|n| {
            matches!(
                n.kind(),
                SyntaxKind::ConfigInit | SyntaxKind::ProgramConfig | SyntaxKind::ProgramConfigElem
            )
        }) {
            let span = Span {
                start: first_token_start(&node),
                end: last_token_end(&node),
            };
            if let Some(kind) = effect(&node) {
                effects.push(ConfigurationEffect {
                    kind,
                    file: source.label.clone(),
                    span,
                });
            }
            if node.kind() != SyntaxKind::ConfigInit {
                continue;
            }
            let Some(path) = node.children().find(|n| n.kind() == SyntaxKind::AccessPath) else {
                continue;
            };
            let Some(address) = node
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == SyntaxKind::DirectAddress)
                .and_then(|t| IoAddress::parse(t.text()).ok())
            else {
                continue;
            };
            if address.size != IoSize::Bit || address.path.len() > 1 || address.wildcard {
                continue;
            }
            // Keep path punctuation. Comments and whitespace between names
            // are trivia even if they happen to contain another address.
            let mut label = String::new();
            for token in path
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
            {
                if !token.kind().is_trivia() {
                    label.push_str(token.text());
                }
            }
            let key = (label.to_ascii_uppercase(), address.to_string());
            origins
                .entry(key)
                .and_modify(|existing| *existing = None)
                .or_insert_with(|| {
                    Some(BindingOrigin {
                        file: source.label.clone(),
                        span,
                    })
                });
        }
    }
    (Origins(origins), effects)
}
