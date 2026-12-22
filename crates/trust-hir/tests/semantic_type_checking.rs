mod common;

#[path = "semantic_type_checking/abstract_copies.rs"]
mod abstract_copies;
#[path = "semantic_type_checking/abstract_instances.rs"]
mod abstract_instances;
#[path = "semantic_type_checking/abstract_methods.rs"]
mod abstract_methods;
#[path = "semantic_type_checking/array_wildcard_compatibility.rs"]
mod array_wildcard_compatibility;
#[path = "semantic_type_checking/assignments_and_var_access.rs"]
mod assignments_and_var_access;
#[path = "semantic_type_checking/basics_and_warnings.rs"]
mod basics_and_warnings;
#[path = "semantic_type_checking/block_overrides.rs"]
mod block_overrides;
#[path = "semantic_type_checking/bounded_value_semantics.rs"]
mod bounded_value_semantics;
#[path = "semantic_type_checking/call_binding_contract_acceptance.rs"]
mod call_binding_contract_acceptance;
#[path = "semantic_type_checking/call_binding_contract_rejection.rs"]
mod call_binding_contract_rejection;
#[path = "semantic_type_checking/call_transfer_overlap_messages.rs"]
mod call_transfer_overlap_messages;
#[path = "semantic_type_checking/codesys_operator_names.rs"]
mod codesys_operator_names;
#[path = "semantic_type_checking/codesys_qualified_only_and_strict.rs"]
mod codesys_qualified_only_and_strict;
#[path = "semantic_type_checking/codesys_string_bytes.rs"]
mod codesys_string_bytes;
#[path = "semantic_type_checking/codesys_try_catch.rs"]
mod codesys_try_catch;
#[path = "semantic_type_checking/control_flow_and_calls.rs"]
mod control_flow_and_calls;
#[path = "semantic_type_checking/control_flow_contract_acceptance.rs"]
mod control_flow_contract_acceptance;
#[path = "semantic_type_checking/control_flow_contract_rejection.rs"]
mod control_flow_contract_rejection;
#[path = "semantic_type_checking/edge_declaration_contract.rs"]
mod edge_declaration_contract;
#[path = "semantic_type_checking/enum_unqualified_in_expressions.rs"]
mod enum_unqualified_in_expressions;
#[path = "semantic_type_checking/expression_operator_contract_acceptance.rs"]
mod expression_operator_contract_acceptance;
#[path = "semantic_type_checking/expression_operator_contract_rejection.rs"]
mod expression_operator_contract_rejection;
#[path = "semantic_type_checking/generic_type_contract.rs"]
mod generic_type_contract;
#[path = "semantic_type_checking/header_names.rs"]
mod header_names;
#[path = "semantic_type_checking/hir_mutation_hardening.rs"]
mod hir_mutation_hardening;
#[path = "semantic_type_checking/imported_data_types.rs"]
mod imported_data_types;
#[path = "semantic_type_checking/incomplete_standard_calls.rs"]
mod incomplete_standard_calls;
#[path = "semantic_type_checking/inherited_names.rs"]
mod inherited_names;
#[path = "semantic_type_checking/integer_bit_operands.rs"]
mod integer_bit_operands;
#[path = "semantic_type_checking/internal_namespace_elements.rs"]
mod internal_namespace_elements;
#[path = "semantic_type_checking/member_access_acceptance.rs"]
mod member_access_acceptance;
#[path = "semantic_type_checking/member_access_declaration_rejection.rs"]
mod member_access_declaration_rejection;
#[path = "semantic_type_checking/member_access_use_rejection.rs"]
mod member_access_use_rejection;
#[path = "semantic_type_checking/method_in_out_parameter_writes.rs"]
mod method_in_out_parameter_writes;
#[path = "semantic_type_checking/parameter_constant_qualifier.rs"]
mod parameter_constant_qualifier;
#[path = "semantic_type_checking/partial_access_acceptance.rs"]
mod partial_access_acceptance;
#[path = "semantic_type_checking/partial_access_rejection.rs"]
mod partial_access_rejection;
#[path = "semantic_type_checking/phase18_behavior_closure.rs"]
mod phase18_behavior_closure;
#[path = "semantic_type_checking/pointer_param_write_through.rs"]
mod pointer_param_write_through;
#[path = "semantic_type_checking/pointer_target_lenient_bindings.rs"]
mod pointer_target_lenient_bindings;
#[path = "semantic_type_checking/project_diagnostics_stability.rs"]
mod project_diagnostics_stability;
#[path = "semantic_type_checking/project_imports.rs"]
mod project_imports;
#[path = "semantic_type_checking/project_scopes.rs"]
mod project_scopes;
#[path = "semantic_type_checking/property_accessors.rs"]
mod property_accessors;
#[path = "semantic_type_checking/reference_contract_acceptance.rs"]
mod reference_contract_acceptance;
#[path = "semantic_type_checking/reference_contract_rejection.rs"]
mod reference_contract_rejection;
#[path = "semantic_type_checking/reference_copies.rs"]
mod reference_copies;
#[path = "semantic_type_checking/reference_inputs.rs"]
mod reference_inputs;
#[path = "semantic_type_checking/reference_spellings.rs"]
mod reference_spellings;
#[path = "semantic_type_checking/sizeof_semantics.rs"]
mod sizeof_semantics;
#[path = "semantic_type_checking/standard_block_collisions.rs"]
mod standard_block_collisions;
#[path = "semantic_type_checking/stored_elements.rs"]
mod stored_elements;
#[path = "semantic_type_checking/string_index_contract.rs"]
mod string_index_contract;
#[path = "semantic_type_checking/string_length_contract.rs"]
mod string_length_contract;
#[path = "semantic_type_checking/string_size_qualified_references.rs"]
mod string_size_qualified_references;
#[path = "semantic_type_checking/struct_initializers.rs"]
mod struct_initializers;
#[path = "semantic_type_checking/type_names_across_files.rs"]
mod type_names_across_files;
#[path = "semantic_type_checking/types_and_references.rs"]
mod types_and_references;
#[path = "semantic_type_checking/unused_parameters_of_implementing_methods.rs"]
mod unused_parameters_of_implementing_methods;
#[path = "semantic_type_checking/user_type_contract_acceptance.rs"]
mod user_type_contract_acceptance;
#[path = "semantic_type_checking/user_type_contract_rejection.rs"]
mod user_type_contract_rejection;
#[path = "semantic_type_checking/variable_initializer_constant_expression.rs"]
mod variable_initializer_constant_expression;
#[path = "semantic_type_checking/variable_section_qualifier_acceptance.rs"]
mod variable_section_qualifier_acceptance;
#[path = "semantic_type_checking/variable_section_qualifier_rejection.rs"]
mod variable_section_qualifier_rejection;
#[path = "semantic_type_checking/varying_array_parameter_binding.rs"]
mod varying_array_parameter_binding;
#[path = "semantic_type_checking/vendor_conversion_extensions.rs"]
mod vendor_conversion_extensions;
#[path = "semantic_type_checking/wrong_kind_resolution.rs"]
mod wrong_kind_resolution;
