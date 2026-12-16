mod call_bindings;
mod configuration;
mod context;
mod expression;
mod globals;
mod located_overlap;
mod nondeterminism;
mod oop;
mod rust_pous;
mod shared_globals;
mod test_attributes;
mod type_check;
mod unreachable;
mod unused;
mod using;

#[cfg(test)]
mod constant_part_tests;
#[cfg(test)]
mod tests;

pub(super) use call_bindings::check_empty_named_actuals;
pub(super) use complexity::check_cyclomatic_complexity;
pub(super) use configuration::check_configuration_semantics;
pub(super) use context::{expression_context, is_pou_kind, namespace_path_for_symbol};
pub(super) use expression::{expression_by_id, is_expression_kind, ExpressionIndex};
pub(super) use globals::{
    ambiguous_type_message, check_global_external_links_with_project,
    resolve_pending_types_with_table, used_external_globals,
};
pub(super) use located_overlap::check_overlapping_located_storage;
pub(super) use nondeterminism::{
    check_nondeterminism, compute_host_clock_sources, HostClockSources,
};
pub(super) use oop::{
    check_abstract_instantiations, check_class_semantics, check_dut_extends_semantics,
    check_extends_implements_semantics, check_interface_conformance, check_property_accessors,
};
pub(super) use rust_pous::check_rust_pous;
pub(super) use shared_globals::{
    check_shared_global_task_hazards, shared_global_owners, CallFacts,
};
pub(super) use test_attributes::check_test_attributes;
pub(super) use type_check::type_check_file;
pub(super) use unreachable::check_unreachable_statements;
pub(super) use unused::{add_unused_symbol_warnings, collect_used_symbols};
pub(super) use using::check_using_directives;
mod complexity;
