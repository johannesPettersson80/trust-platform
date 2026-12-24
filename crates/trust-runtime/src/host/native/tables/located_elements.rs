//! The symbols of the variables inside arrays that a declaration puts at an address (specification 44
//! §5.6, §5.7).

use std::collections::HashMap;

use trust_runtime_core::native::image::{NONE, SYMBOL_RETAINED};

use super::super::addresses::Part;
use super::{Pending, Symbols};

impl Symbols<'_, '_> {
    /// The variables inside arrays that a declaration puts at an address, which the bindings name
    /// (§5.6): each a hidden symbol at its element's path, as a marked `noinit` member there is.
    pub(super) fn located_elements(&mut self) {
        let bindings = self.model.bindings.iter().map(|binding| &binding.part);
        let mut parts: Vec<&Part> = bindings.filter(|part| part.name.contains('[')).collect();
        parts.dedup_by(|a, b| a.name == b.name);
        if parts.is_empty() {
            return;
        }
        let variables = self.pending.iter().enumerate();
        let variables: HashMap<&str, usize> = variables
            .map(|(index, symbol)| (symbol.canonical.as_str(), index))
            .collect();
        let mut elements = Vec::with_capacity(parts.len());
        for part in parts {
            let array = part.symbol.join(".").to_ascii_uppercase();
            let Some(array) = variables.get(array.as_str()).map(|&at| &self.pending[at]) else {
                continue;
            };
            elements.push(Pending {
                canonical: part.name.to_ascii_uppercase(),
                display: part.name.clone(),
                type_index: part.ty.0,
                area: array.area,
                flags: array.flags & SYMBOL_RETAINED,
                noinit: false,
                hidden: true,
                owner: array.owner,
                offset: array.offset + part.offset,
                size: self.model.types.info(part.ty).size,
                parent: Some(array.canonical.clone()),
                pou: NONE,
            });
        }
        self.pending.extend(elements);
    }
}
