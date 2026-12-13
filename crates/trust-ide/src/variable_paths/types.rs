//! What a path names beyond its place, for the servers' own rules on a name that a configuration
//! file gives (specification 25 §12.6): the declared type of the value that it names, and whether
//! the instance that it names is of a function block or a class, by the name that the compiled
//! program gives the block, or of one derived from it.

use rustc_hash::FxHashSet;
use trust_hir::{SymbolKind, TypeId};

use super::{At, PathStep, ProgramPaths};
use crate::util::namespace_path_for_symbol;

impl ProgramPaths<'_> {
    /// The declared type of what `steps` name, through any alias, of
    /// [`Self::declaration_types`]: of a variable, a member, an element, or an instance of a
    /// function block or a class; `None` where they name a program instance, a namespace, or
    /// nothing.
    pub fn type_of(&self, steps: &[PathStep<'_>]) -> Option<TypeId> {
        self.walk(steps)?.ty
    }

    /// Whether `steps` name an instance of the function block or the class `name`, or of one
    /// derived from it, compared without case. A block that a namespace declares is named with its
    /// namespaces, `Control.PID`, as the compiled program names it. A program instance is none.
    pub fn is_instance_of(&self, steps: &[PathStep<'_>], name: &str) -> bool {
        let Some(mut block) = self.walk(steps).and_then(|at| at.owner) else {
            return false;
        };
        let mut seen = FxHashSet::default();
        while seen.insert(block) {
            let Some(symbol) = self.symbols.get(block) else {
                return false;
            };
            if !matches!(symbol.kind, SymbolKind::FunctionBlock | SymbolKind::Class) {
                return false;
            }
            let mut qualified = namespace_path_for_symbol(&self.symbols, symbol);
            qualified.push(symbol.name.clone());
            if qualified.join(".").eq_ignore_ascii_case(name) {
                return true;
            }
            match self.symbols.base_symbols(block).first() {
                Some(&base) => block = base,
                None => return false,
            }
        }
        false
    }

    /// Where `steps` leave the path, where each of them names something.
    fn walk(&self, steps: &[PathStep<'_>]) -> Option<At> {
        let (PathStep::Name(first), rest) = steps.split_first()? else {
            return None;
        };
        let (mut at, _) = self.root(first)?;
        for step in rest {
            at = self.step(&at, step)?.0;
        }
        Some(at)
    }
}
