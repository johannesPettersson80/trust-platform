//! Locate a resolved bit's VAR_CONFIG entry in the checked syntax tree (53 §4).
//! The model is authoritative. Never choose between ambiguous declarations.

use std::collections::BTreeMap;

use trust_runtime_core::io_address::{IoAddress, IoSize};
use trust_syntax::syntax::SyntaxKind;
use trust_tia::{body::Span, BindingOrigin};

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

pub(super) fn binding_origins(front: &Front) -> Origins {
    let mut origins = BTreeMap::new();
    for source in &front.sources {
        for node in source
            .root
            .descendants()
            .filter(|n| n.kind() == SyntaxKind::ConfigInit)
        {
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
                        span: Span {
                            start: first_token_start(&node),
                            end: last_token_end(&node),
                        },
                    })
                });
        }
    }
    Origins(origins)
}
