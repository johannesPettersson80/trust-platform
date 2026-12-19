//! Language differences relevant to analysis and native execution (specification 09).

use super::Dialect;

/// Default access to function block members (DEV-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberVisibility {
    Protected,
    Public,
}

/// Binding function block outputs (DEV-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputBinding {
    PositionalOrNamed,
    NamedOnly,
}

/// How a function may return without assigning its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionResult {
    RequireAssignment,
    AllowDefault,
}

/// One-based character positions or zero-based code unit offsets (DEV-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringIndex {
    CharacterPosition,
    CodeUnitOffset,
}

/// Result type of SIZEOF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeOfType {
    Dint,
    Udint,
}

/// Visibility and assignment for instances.
#[derive(Debug)]
pub struct MemberRules {
    /// Default access to function block members (DEV-028).
    pub visibility: MemberVisibility,
    /// Allow a block or program to assign its own value inputs (DEV-029).
    pub writable_instance_inputs: bool,
    /// Allow calling a program by its type name (DEV-030).
    pub program_calls: bool,
    /// Resolve program-qualified member references (DEV-030).
    pub program_member_access: bool,
}

/// Identifiers and qualified names.
#[derive(Debug)]
pub struct NameRules {
    /// Allow contextual keywords as field, enum member or variable names (DEV-034).
    pub keyword_member_names: bool,
    /// Warn when a declaration shadows a reserved vendor operator.
    pub warn_operator_names: bool,
    /// Allow namespace-qualified enumeration members.
    pub qualified_enum_members: bool,
}

/// Names inherited from a base type.
#[derive(Debug)]
pub struct InheritanceRules {
    /// Allow reuse of an inherited temporary variable name.
    pub inherited_temp_shadowing: bool,
    /// Keep an interface's own redeclaration of an inherited prototype.
    pub redeclare_interface_prototypes: bool,
    /// Recognize a function block method override by name (DEV-064).
    pub implicit_fb_override: bool,
}

/// Initializers and function declarations.
#[derive(Debug)]
pub struct DeclarationRules {
    /// Use variables' initial values in declared size expressions (DEV-033).
    pub variable_size_expressions: bool,
    /// Permit the explicit VOID return type (DEV-043).
    pub void_functions: bool,
    /// How a function may return without assigning its result.
    pub function_result: FunctionResult,
    /// Admit conversion calls with constant arguments in initializers.
    pub constant_conversions: bool,
}

/// Actual parameters and argument binding.
#[derive(Debug)]
pub struct ArgumentRules {
    /// Treat a named actual without a value as unbound (DEV-032).
    pub empty_named_arguments: bool,
    /// Binding function block outputs (DEV-044).
    pub outputs: OutputBinding,
    /// Bind in-out strings with different declared capacities.
    pub in_out_string_capacities: bool,
    /// Allow byte-buffer pointer bindings (DEV-039).
    pub byte_buffer_pointers: bool,
}

/// Dereferencing and copying referents.
#[derive(Debug)]
pub struct ReferenceRules {
    /// Use the referent in value operations without an explicit dereference (DEV-031).
    pub implicit_reference_deref: bool,
    /// Bind a REFERENCE TO input to a variable supplied by the caller.
    pub reference_inputs: bool,
    /// Read and write through a reference in value assignments.
    pub reference_value_copies: bool,
}

/// Expression types, operations and narrowing.
#[derive(Debug)]
pub struct ValueRules {
    /// One-based character positions or zero-based code unit offsets (DEV-046).
    pub string_index: StringIndex,
    /// Use an ordinary enumeration value as its integer base.
    pub enum_base_values: bool,
    /// Diagnose integer and bit-string narrowing as a warning.
    pub integer_narrowing_warning: bool,
    /// Allow unsigned arithmetic on bit strings.
    pub bit_string_arithmetic: bool,
    /// Result type of SIZEOF.
    pub sizeof: SizeOfType,
}

/// Conversions between strings and other types.
#[derive(Debug)]
pub struct TextConversions {
    /// Convert an enumeration value to its member name.
    pub enum_name_conversion: bool,
    /// Allow text conversion of booleans and durations.
    pub bool_duration_text: bool,
    /// Allow conversion from STRING to a bit string.
    pub text_to_bit_string: bool,
}

/// Numerical conversions of temporal values.
#[derive(Debug)]
pub struct TimeConversions {
    /// Convert durations to and from numeric millisecond values.
    pub duration_milliseconds: bool,
    /// Convert time of day to and from a DWORD millisecond value.
    pub time_of_day_milliseconds: bool,
}

/// Function block lifecycle hooks.
#[derive(Debug)]
pub struct LifecycleRules {
    /// Run the block initialization hook and admit declaration arguments.
    pub fb_init: bool,
    /// Run the block exit hook.
    pub fb_exit: bool,
    /// Run the block reinitialization hook after a change.
    pub fb_reinit: bool,
}

/// Behavior selected before analysis. Each dialect must supply every rule.
#[derive(Debug)]
pub struct LanguageRules {
    pub members: MemberRules,
    pub names: NameRules,
    pub inheritance: InheritanceRules,
    pub declarations: DeclarationRules,
    pub arguments: ArgumentRules,
    pub references: ReferenceRules,
    pub values: ValueRules,
    pub text: TextConversions,
    pub time: TimeConversions,
    pub lifecycle: LifecycleRules,
}

impl Dialect {
    /// The rules for this analysis, independent of the numeric conversion profile.
    #[must_use]
    pub const fn rules(self) -> &'static LanguageRules {
        match self {
            Self::Iec => &IEC,
            Self::Codesys => &CODESYS,
        }
    }
}

const IEC: LanguageRules = LanguageRules {
    members: MemberRules {
        visibility: MemberVisibility::Protected,
        writable_instance_inputs: false,
        program_calls: false,
        program_member_access: false,
    },
    names: NameRules {
        keyword_member_names: false,
        warn_operator_names: false,
        qualified_enum_members: false,
    },
    inheritance: InheritanceRules {
        inherited_temp_shadowing: false,
        redeclare_interface_prototypes: false,
        implicit_fb_override: false,
    },
    declarations: DeclarationRules {
        variable_size_expressions: false,
        void_functions: false,
        function_result: FunctionResult::RequireAssignment,
        constant_conversions: false,
    },
    arguments: ArgumentRules {
        empty_named_arguments: false,
        outputs: OutputBinding::PositionalOrNamed,
        in_out_string_capacities: false,
        byte_buffer_pointers: false,
    },
    references: ReferenceRules {
        implicit_reference_deref: false,
        reference_inputs: false,
        reference_value_copies: false,
    },
    values: ValueRules {
        string_index: StringIndex::CharacterPosition,
        enum_base_values: false,
        integer_narrowing_warning: false,
        bit_string_arithmetic: false,
        sizeof: SizeOfType::Dint,
    },
    text: TextConversions {
        enum_name_conversion: false,
        bool_duration_text: false,
        text_to_bit_string: false,
    },
    time: TimeConversions {
        duration_milliseconds: false,
        time_of_day_milliseconds: false,
    },
    lifecycle: LifecycleRules {
        fb_init: false,
        fb_exit: false,
        fb_reinit: false,
    },
};

const CODESYS: LanguageRules = LanguageRules {
    members: MemberRules {
        visibility: MemberVisibility::Public,
        writable_instance_inputs: true,
        program_calls: true,
        program_member_access: true,
    },
    names: NameRules {
        keyword_member_names: true,
        warn_operator_names: true,
        qualified_enum_members: true,
    },
    inheritance: InheritanceRules {
        inherited_temp_shadowing: true,
        redeclare_interface_prototypes: true,
        implicit_fb_override: true,
    },
    declarations: DeclarationRules {
        variable_size_expressions: true,
        void_functions: true,
        function_result: FunctionResult::AllowDefault,
        constant_conversions: true,
    },
    arguments: ArgumentRules {
        empty_named_arguments: true,
        outputs: OutputBinding::NamedOnly,
        in_out_string_capacities: true,
        byte_buffer_pointers: true,
    },
    references: ReferenceRules {
        implicit_reference_deref: true,
        reference_inputs: true,
        reference_value_copies: true,
    },
    values: ValueRules {
        string_index: StringIndex::CodeUnitOffset,
        enum_base_values: true,
        integer_narrowing_warning: true,
        bit_string_arithmetic: true,
        sizeof: SizeOfType::Udint,
    },
    text: TextConversions {
        enum_name_conversion: true,
        bool_duration_text: true,
        text_to_bit_string: true,
    },
    time: TimeConversions {
        duration_milliseconds: true,
        time_of_day_milliseconds: true,
    },
    lifecycle: LifecycleRules {
        fb_init: true,
        fb_exit: true,
        fb_reinit: true,
    },
};
