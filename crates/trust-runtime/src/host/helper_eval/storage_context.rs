//! Type context for detached helper evaluation, including nested indices.
use trust_hir::types::TypeRegistry;

pub(super) struct EvaluationTypes<'a> {
    pub(super) registry: &'a TypeRegistry,
    /// Whether the bit operators and functions take integers, as in a program of the CODESYS
    /// profile (specification 05 §4.3).
    pub(super) integer_bits: bool,
}
impl std::ops::Deref for EvaluationTypes<'_> {
    type Target = TypeRegistry;
    fn deref(&self) -> &Self::Target {
        self.registry
    }
}
