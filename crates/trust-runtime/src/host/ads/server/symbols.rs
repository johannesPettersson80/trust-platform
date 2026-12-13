//! Runtime-to-ADS symbol publication.

use std::sync::{Arc, Mutex, RwLock};

use glob::Pattern;
use smol_str::SmolStr;
use trust_ads_core::{
    AdsDataTypeDescriptor, ArrayDimension, IecDataType, SymbolFlag, SymbolSnapshot,
};
use trust_ads_server::{
    build_server_symbol_snapshot, ServerSymbolError, ServerSymbolSpec, SymbolSource,
    SymbolVersionCounter, DEFAULT_SERVER_SYMBOL_INDEX_GROUP,
};
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use crate::debug::DebugSnapshot;
use crate::error::RuntimeError;
use crate::runtime::CompiledVariable;
use crate::value::Value;

use super::contracts::AdsServerRuntimeConfig;

/// Builds an ADS symbol snapshot from the current runtime globals.
///
/// Empty `runtime.ads_server.expose` means "expose nothing". A compiled program's symbols come
/// from its symbol table and their descriptors from its type table, as
/// [`build_compiled_symbol_snapshot`] builds them.
///
/// # Errors
///
/// Returns a runtime configuration error when glob compilation, type mapping,
/// or deterministic ADS address assignment fails.
pub fn build_runtime_symbol_snapshot(
    config: &AdsServerRuntimeConfig,
    snapshot: &DebugSnapshot,
) -> Result<SymbolSnapshot, RuntimeError> {
    // A compiled program's variables are read through its symbol table (specification 44 §8.8,
    // §13.3); its snapshot holds no storage.
    if let Some(state) = snapshot.compiled.as_deref() {
        return build_compiled_symbol_snapshot(config, &state.variables(), |variable| {
            state.shape_of(variable.symbol)
        });
    }
    let max_string_bytes = config.max_string_bytes;
    build_symbol_snapshot(
        config,
        snapshot.storage.globals().iter().map(|(name, value)| {
            let descriptor = move || descriptor_for_value(value, max_string_bytes);
            (name.as_str(), descriptor)
        }),
    )
}

/// Builds an ADS symbol snapshot from the variables of a compiled program (specification 44
/// §13.3): each global is published by its declared name with the descriptor of its declared
/// type, [`descriptor_for_shape`] of the shape that `shape_of` gives; a program instance's
/// variables and an instance of a function block or a class, which holds no value, are left out.
/// `shape_of` is asked only of an exposed variable.
///
/// # Errors
///
/// Returns a runtime configuration error as [`build_runtime_symbol_snapshot`] does.
pub fn build_compiled_symbol_snapshot(
    config: &AdsServerRuntimeConfig,
    variables: &[CompiledVariable],
    shape_of: impl Fn(&CompiledVariable) -> Option<TypeShape>,
) -> Result<SymbolSnapshot, RuntimeError> {
    let shape_of = &shape_of;
    let max_string_bytes = config.max_string_bytes;
    build_symbol_snapshot(
        config,
        published_globals(variables).map(|variable| {
            let descriptor = move || {
                shape_of(variable).and_then(|shape| descriptor_for_shape(&shape, max_string_bytes))
            };
            (variable.name.as_str(), descriptor)
        }),
    )
}

/// The variables of a compiled program that the ADS server publishes where their values have a
/// descriptor: the globals that are no instance.
fn published_globals(variables: &[CompiledVariable]) -> impl Iterator<Item = &CompiledVariable> {
    variables
        .iter()
        .filter(|variable| variable.program.is_none() && !variable.instance)
}

/// The globals of a compiled program that the ADS server can publish, each by the name that it
/// publishes the global under, as [`server_symbol_name`] gives it, and by the global's own name,
/// in the order of the published names: those that [`build_compiled_symbol_snapshot`] publishes
/// where a pattern of `expose` matches them, whose declared types, the shapes that `shape_of`
/// gives, have a descriptor. `max_symbols` does not count. The language server lists with them
/// what a pattern of `expose` or `writable` matches (specification 25 §12.6).
#[must_use]
pub fn publishable_globals(
    config: &AdsServerRuntimeConfig,
    variables: &[CompiledVariable],
    shape_of: impl Fn(&CompiledVariable) -> Option<TypeShape>,
) -> Vec<(String, SmolStr)> {
    let mut globals: Vec<(String, SmolStr)> = published_globals(variables)
        .filter(|variable| {
            shape_of(variable).is_some_and(|shape| {
                descriptor_for_shape(&shape, config.max_string_bytes).is_some()
            })
        })
        .map(|variable| {
            (
                server_symbol_name(config, &variable.name),
                variable.name.clone(),
            )
        })
        .collect();
    globals.sort();
    globals
}

/// The globals of `globals`, each a name that the server publishes a global under and the
/// global's own name, that a pattern of `patterns`, the setting `field`'s, matches by either name,
/// as the server matches `expose` and `writable`: letter case counts.
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] naming `field` for a text that is not a glob pattern, which the
/// configuration refuses.
pub fn globals_matching<'a>(
    patterns: &[SmolStr],
    field: &str,
    globals: &'a [(String, SmolStr)],
) -> Result<Vec<&'a (String, SmolStr)>, RuntimeError> {
    let patterns = compile_patterns(patterns, field)?;
    Ok(globals
        .iter()
        .filter(|(published, name)| matches_any(&patterns, published, name))
        .collect())
}

/// The ADS symbol table of `variables`, each a runtime name with the function that gives its
/// descriptor, which is called only for an exposed name.
fn build_symbol_snapshot<'a, D>(
    config: &AdsServerRuntimeConfig,
    variables: impl IntoIterator<Item = (&'a str, D)>,
) -> Result<SymbolSnapshot, RuntimeError>
where
    D: FnOnce() -> Option<AdsDataTypeDescriptor>,
{
    let expose = compile_patterns(&config.expose, "runtime.ads_server.expose")?;
    let writable = compile_patterns(&config.writable, "runtime.ads_server.writable")?;
    let mut specs = Vec::new();

    if expose.is_empty() {
        return build_server_symbol_snapshot(
            route_name(config),
            specs,
            DEFAULT_SERVER_SYMBOL_INDEX_GROUP,
        )
        .map_err(symbol_error);
    }

    for (name, descriptor) in variables {
        let canonical = server_symbol_name(config, name);
        if !matches_any(&expose, canonical.as_str(), name) {
            continue;
        }
        let Some(descriptor) = descriptor() else {
            continue;
        };
        let mut spec = ServerSymbolSpec::readable(canonical.clone(), descriptor);
        if config.writes_enabled && matches_any(&writable, canonical.as_str(), name) {
            spec = spec.with_flag(SymbolFlag::Write);
        }
        specs.push(spec);
    }
    specs.sort_by(|left, right| left.name.cmp(&right.name));
    specs.truncate(config.max_symbols);

    build_server_symbol_snapshot(route_name(config), specs, DEFAULT_SERVER_SYMBOL_INDEX_GROUP)
        .map_err(symbol_error)
}

/// Returns the ADS symbol name for a global variable.
#[must_use]
pub fn server_symbol_name(config: &AdsServerRuntimeConfig, global_name: &str) -> String {
    if config.symbol_namespace.is_empty() {
        format!("global.{global_name}")
    } else {
        format!("{}.global.{global_name}", config.symbol_namespace)
    }
}

/// Resolves a server ADS symbol name back to a runtime global name.
#[must_use]
pub fn global_name_for_server_symbol<'a>(
    config: &AdsServerRuntimeConfig,
    symbol_name: &'a str,
) -> Option<&'a str> {
    let prefix = if config.symbol_namespace.is_empty() {
        "global.".to_string()
    } else {
        format!("{}.global.", config.symbol_namespace)
    };
    symbol_name.strip_prefix(prefix.as_str())
}

/// The ADS descriptor of a compiled program's global of the declared type `shape`, named and sized
/// as TwinCAT names and sizes it (specification 11, "ADS server runtime publication and
/// lifecycle"): an elementary type of the v1 set, or a subrange of one, by its name; a
/// `STRING[n]` as `STRING(n)` of n + 1 bytes, its text and the zero byte that ends it, whatever
/// text it holds; an array of one of these with its declared bounds, `ARRAY [1..2] OF
/// STRING(20)`. `None` for any other type, an array of arrays, and a `STRING` of more than
/// `max_string_bytes` characters.
#[must_use]
pub fn descriptor_for_shape(
    shape: &TypeShape,
    max_string_bytes: usize,
) -> Option<AdsDataTypeDescriptor> {
    match shape {
        TypeShape::Elementary(kind) | TypeShape::Subrange(kind) => elementary_descriptor(*kind),
        TypeShape::Text {
            wide: false,
            capacity,
        } => {
            let length = u16::try_from(*capacity)
                .ok()
                .filter(|length| usize::from(*length) <= max_string_bytes)?;
            Some(AdsDataTypeDescriptor::string(
                format!("STRING({length})"),
                length,
            ))
        }
        TypeShape::Array {
            element,
            dimensions,
        } => {
            if matches!(**element, TypeShape::Array { .. }) {
                return None;
            }
            let element = descriptor_for_shape(element, max_string_bytes)?;
            let bounds = dimensions
                .iter()
                .map(|(lower, upper)| format!("{lower}..{upper}"))
                .collect::<Vec<_>>()
                .join(",");
            Some(AdsDataTypeDescriptor {
                source_name: format!("ARRAY [{bounds}] OF {}", element.source_name),
                dimensions: dimensions
                    .iter()
                    .map(|(lower, upper)| ArrayDimension {
                        lower: *lower,
                        upper: *upper,
                    })
                    .collect(),
                ..element
            })
        }
        TypeShape::Text { wide: true, .. } | TypeShape::Enumeration { .. } | TypeShape::Other => {
            None
        }
    }
}

/// The descriptor of the elementary type `kind` of the type table, for a type of the v1 set:
/// `BOOL`, the signed and unsigned integers, `REAL`, `LREAL` and the bit strings.
fn elementary_descriptor(kind: u32) -> Option<AdsDataTypeDescriptor> {
    let (name, iec_type) = match kind {
        type_kind::BOOL => ("BOOL", IecDataType::Bool),
        type_kind::SINT => ("SINT", IecDataType::Sint),
        type_kind::INT => ("INT", IecDataType::Int),
        type_kind::DINT => ("DINT", IecDataType::Dint),
        type_kind::LINT => ("LINT", IecDataType::Lint),
        type_kind::USINT => ("USINT", IecDataType::Usint),
        type_kind::UINT => ("UINT", IecDataType::Uint),
        type_kind::UDINT => ("UDINT", IecDataType::Udint),
        type_kind::ULINT => ("ULINT", IecDataType::Ulint),
        type_kind::REAL => ("REAL", IecDataType::Real),
        type_kind::LREAL => ("LREAL", IecDataType::Lreal),
        type_kind::BYTE => ("BYTE", IecDataType::Byte),
        type_kind::WORD => ("WORD", IecDataType::Word),
        type_kind::DWORD => ("DWORD", IecDataType::Dword),
        type_kind::LWORD => ("LWORD", IecDataType::Lword),
        _ => return None,
    };
    Some(scalar(name, iec_type))
}

/// Maps a value of an interpreted program's global, which carries no declaration, to the v1 ADS
/// descriptor set; a compiled program's globals take [`descriptor_for_shape`].
///
/// Returns `None` for values v1 does not expose over ADS server yet, such as
/// structs, function-block instances, references, and IEC date/time values.
#[must_use]
pub fn descriptor_for_value(
    value: &Value,
    max_string_bytes: usize,
) -> Option<AdsDataTypeDescriptor> {
    match value {
        Value::Bool(_) => Some(scalar("BOOL", IecDataType::Bool)),
        Value::SInt(_) => Some(scalar("SINT", IecDataType::Sint)),
        Value::Int(_) => Some(scalar("INT", IecDataType::Int)),
        Value::DInt(_) => Some(scalar("DINT", IecDataType::Dint)),
        Value::LInt(_) => Some(scalar("LINT", IecDataType::Lint)),
        Value::USInt(_) => Some(scalar("USINT", IecDataType::Usint)),
        Value::UInt(_) => Some(scalar("UINT", IecDataType::Uint)),
        Value::UDInt(_) => Some(scalar("UDINT", IecDataType::Udint)),
        Value::ULInt(_) => Some(scalar("ULINT", IecDataType::Ulint)),
        Value::Real(_) => Some(scalar("REAL", IecDataType::Real)),
        Value::LReal(_) => Some(scalar("LREAL", IecDataType::Lreal)),
        Value::Byte(_) => Some(scalar("BYTE", IecDataType::Byte)),
        Value::Word(_) => Some(scalar("WORD", IecDataType::Word)),
        Value::DWord(_) => Some(scalar("DWORD", IecDataType::Dword)),
        Value::LWord(_) => Some(scalar("LWORD", IecDataType::Lword)),
        Value::String(value) => {
            let len = value
                .len()
                .max(80)
                .min(max_string_bytes)
                .min(usize::from(u16::MAX));
            Some(AdsDataTypeDescriptor::string("STRING", len as u16))
        }
        Value::Array(array) => {
            let first = array.elements().first()?;
            let mut descriptor = descriptor_for_value(first, max_string_bytes)?;
            if array.elements().iter().any(|value| {
                descriptor_for_value(value, max_string_bytes) != Some(descriptor.clone())
            }) {
                return None;
            }
            descriptor.source_name = format!("ARRAY OF {}", descriptor.source_name);
            descriptor.dimensions = array
                .dimensions()
                .iter()
                .map(|(lower, upper)| ArrayDimension {
                    lower: *lower,
                    upper: *upper,
                })
                .collect();
            Some(descriptor)
        }
        _ => None,
    }
}

/// Runtime ADS symbol provider.
#[derive(Debug, Clone)]
pub struct AdsServerSymbolSource {
    snapshot: Arc<RwLock<Arc<SymbolSnapshot>>>,
    counter: Arc<Mutex<SymbolVersionCounter>>,
}

impl AdsServerSymbolSource {
    /// Builds an empty symbol source for an enabled server that has not
    /// received a runtime snapshot yet.
    ///
    /// # Errors
    ///
    /// Returns a runtime configuration error when empty symbol publication fails.
    pub fn empty(config: &AdsServerRuntimeConfig) -> Result<Self, RuntimeError> {
        let snapshot = build_server_symbol_snapshot(
            route_name(config),
            Vec::new(),
            DEFAULT_SERVER_SYMBOL_INDEX_GROUP,
        )
        .map_err(symbol_error)?;
        let mut counter = SymbolVersionCounter::new();
        counter.observe_snapshot(&snapshot).map_err(symbol_error)?;
        Ok(Self {
            snapshot: Arc::new(RwLock::new(Arc::new(snapshot))),
            counter: Arc::new(Mutex::new(counter)),
        })
    }

    /// Builds a symbol source from a runtime snapshot.
    ///
    /// # Errors
    ///
    /// Returns a runtime configuration error when symbol publication fails.
    pub fn from_runtime_snapshot(
        config: &AdsServerRuntimeConfig,
        snapshot: &DebugSnapshot,
    ) -> Result<Self, RuntimeError> {
        let snapshot = build_runtime_symbol_snapshot(config, snapshot)?;
        let mut counter = SymbolVersionCounter::new();
        counter.observe_snapshot(&snapshot).map_err(symbol_error)?;
        Ok(Self {
            snapshot: Arc::new(RwLock::new(Arc::new(snapshot))),
            counter: Arc::new(Mutex::new(counter)),
        })
    }

    /// Refreshes the symbol table from a new runtime snapshot and returns the ADS symbol version.
    ///
    /// The version bumps only when the exposed symbol layout changes. Existing
    /// client requests keep using the snapshot clone they already acquired;
    /// subsequent requests see the refreshed table and `ADSIGRP_SYM_VERSION`.
    ///
    /// # Errors
    ///
    /// Returns a runtime configuration error when symbol publication fails.
    pub fn refresh_from_runtime_snapshot(
        &self,
        config: &AdsServerRuntimeConfig,
        snapshot: &DebugSnapshot,
    ) -> Result<u32, RuntimeError> {
        let next = build_runtime_symbol_snapshot(config, snapshot)?;
        let version = {
            let mut counter = self
                .counter
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            counter.observe_snapshot(&next).map_err(symbol_error)?
        };
        let mut guard = self
            .snapshot
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Arc::new(next);
        Ok(version)
    }
}

impl SymbolSource for AdsServerSymbolSource {
    fn snapshot(&self) -> Arc<SymbolSnapshot> {
        self.snapshot
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn version(&self) -> u32 {
        self.counter
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .version()
    }
}

fn route_name(config: &AdsServerRuntimeConfig) -> String {
    config
        .ams_net_id
        .as_ref()
        .map(|net_id| net_id.0.clone())
        .unwrap_or_else(|| "trust-runtime".to_string())
}

fn scalar(source_name: &str, iec_type: IecDataType) -> AdsDataTypeDescriptor {
    AdsDataTypeDescriptor::scalar(source_name, iec_type)
}

fn compile_patterns(patterns: &[SmolStr], field: &str) -> Result<Vec<Pattern>, RuntimeError> {
    patterns
        .iter()
        .map(|pattern| {
            Pattern::new(pattern.as_str()).map_err(|err| {
                RuntimeError::InvalidConfig(
                    format!("{field} invalid pattern '{}': {err}", pattern).into(),
                )
            })
        })
        .collect()
}

fn matches_any(patterns: &[Pattern], canonical: &str, bare: &str) -> bool {
    patterns
        .iter()
        .any(|pattern| pattern.matches(canonical) || pattern.matches(bare))
}

fn symbol_error(error: ServerSymbolError) -> RuntimeError {
    RuntimeError::InvalidConfig(
        format!("runtime.ads_server symbol publication failed: {error}").into(),
    )
}

#[cfg(test)]
#[path = "symbols_tests.rs"]
mod tests;
