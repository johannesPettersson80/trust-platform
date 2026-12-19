//! Ordered declaration facts shared by the engineering host and the TIA target.

use serde::{Deserialize, Serialize};

/// A reader must recognize the wire version before interpreting any facts.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Version {
    #[serde(rename = "1")]
    V1,
}

/// The application as declared, before any deployment override or target mapping.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Application {
    pub version: Version,
    pub source_hash: [u8; 32],
    pub vendor_profile: String,
    pub conversion_profile: String,
    pub configuration: Option<String>,
    pub resource: Option<String>,
    pub instances: Vec<Instance>,
    pub tasks: Vec<Task>,
    pub background: Vec<String>,
    pub bindings: Vec<Binding>,
    /// Settings outside the body which can affect startup and program entry.
    /// Absent in older v1 previews, distinct from an examined empty list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration_effects: Option<Vec<ConfigurationEffect>>,
    /// Absent in older v1 reports. An examined source with no FBs gives an empty list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function_blocks: Option<Vec<crate::body::Block>>,
    /// Program definitions, independent of how many roots instantiate each one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programs: Option<Vec<crate::body::Block>>,
    /// Top-level shared DINT declarations supported by the preview.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_dints: Vec<crate::body::SharedDint>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigurationEffect {
    pub kind: EffectKind,
    pub file: String,
    pub span: crate::body::Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    RetainedProgram,
    ConfiguredInitializer,
    ProgramInput,
    ProgramOutput,
}

impl EffectKind {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::RetainedProgram => "retained_program",
            Self::ConfiguredInitializer => "configured_initializer",
            Self::ProgramInput => "program_input",
            Self::ProgramOutput => "program_output",
        }
    }
}

/// A program declaration can have multiple independently stateful roots.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub name: String,
    pub program: String,
}

/// Activation runs these programs in order, then the separately assigned function blocks.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub name: String,
    pub interval_ns: u64,
    pub priority: u32,
    pub single: Option<String>,
    pub programs: Vec<String>,
    pub blocks: Vec<String>,
}

/// IEC process-image area, independent of the compiler's internal memory layout.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Input,
    Output,
    Memory,
}

/// A configuration entry in the sources identified by the application hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingOrigin {
    pub file: String,
    pub span: crate::body::Span,
}

/// One resolved leaf. The full IEC address retains its size and any hierarchical path.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub path: String,
    pub area: Area,
    pub address: String,
    pub byte: u32,
    pub bit: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<BindingOrigin>,
}
