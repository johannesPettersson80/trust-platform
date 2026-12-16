//! The running values of a source (specification 14 §7.1.3): each variable that the visible part
//! of a source names and whose value the running program holds, with the path that `variables.read`
//! reads it by (specification 11, "Reading variables") and the form in which its value is shown.
//!
//! A global is read by the name that the runtime gives it; a variable of a program by its program
//! instance's name and its own, when exactly one instance runs the program. A variable of a
//! function block, a class, a function or a method has none: the editor cannot tell which instance
//! or call is meant. Nor has a temporary, a constant, whose value the inline hints show, or a
//! variable that holds no single value, such as a structure or an instance.

use smol_str::SmolStr;
use text_size::TextRange;
use trust_hir::db::FileId;
use trust_hir::types::TypeRegistry;
use trust_hir::{Database, Type, TypeId};

use crate::inline_values::{inline_value_data, InlineValueScope};
use crate::variable_paths::{ProgramPaths, ProgramVariable};

/// How a running value is shown: as an IEC 61131-3 literal of its type (§6.3.3, Tables 5 to 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// A `BOOL`: `TRUE` or `FALSE`.
    Bool,
    /// An integer, a bit string or a real number: its number.
    Number,
    /// A `TIME` (`T#1s500ms`), or with `long` an `LTIME` (`LT#…`).
    Duration {
        /// Whether the value is an `LTIME`.
        long: bool,
    },
    /// A `DATE` (`D#2026-12-16`), or with `long` an `LDATE`.
    Date {
        /// Whether the value is an `LDATE`.
        long: bool,
    },
    /// A `TIME_OF_DAY` (`TOD#08:30:00`), or with `long` an `LTOD`.
    TimeOfDay {
        /// Whether the value is an `LTOD`.
        long: bool,
    },
    /// A `DATE_AND_TIME` (`DT#2026-12-16-08:30:00`), or with `long` an `LDT`.
    DateAndTime {
        /// Whether the value is an `LDT`.
        long: bool,
    },
    /// A `STRING` or a `CHAR` in single quotes, or with `wide` a `WSTRING` or a `WCHAR` in double
    /// quotes.
    Text {
        /// Whether the value is a `WSTRING` or a `WCHAR`.
        wide: bool,
    },
    /// An enumeration's value: its enumerator's name.
    Enumerator,
}

/// A variable that the visible part of a source names, whose running value is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningTarget {
    /// Where the source names it.
    pub range: TextRange,
    /// Its path, as `variables.read` names it.
    pub path: SmolStr,
    /// How its value is shown.
    pub shown: Shown,
}

/// The variables that `range` of the source `file_id` names and whose running values are read, in
/// the order in which the source names them.
#[must_use]
pub fn running_targets(db: &Database, file_id: FileId, range: TextRange) -> Vec<RunningTarget> {
    let named = inline_value_data(db, file_id, range).targets;
    if named.is_empty() {
        return Vec::new();
    }
    let paths = ProgramPaths::new(db, file_id);
    let variables = paths.variables();
    let types = paths.declaration_types();
    named
        .into_iter()
        .filter_map(|target| {
            let named_alike =
                |variable: &&ProgramVariable| variable.member.eq_ignore_ascii_case(&target.name);
            let variable = match target.scope {
                InlineValueScope::Global | InlineValueScope::Retain => only(
                    variables
                        .iter()
                        .filter(|variable| variable.program.is_none())
                        .filter(named_alike),
                ),
                InlineValueScope::Local => {
                    let instances = paths.instances_of(target.owner.as_deref()?);
                    let [instance] = instances.as_slice() else {
                        return None;
                    };
                    only(
                        variables
                            .iter()
                            .filter(|variable| variable.program.as_ref() == Some(instance))
                            .filter(named_alike),
                    )
                }
            }?;
            if variable.constant {
                return None;
            }
            Some(RunningTarget {
                range: target.range,
                path: variable.name.clone(),
                shown: shown(&types, variable.type_id)?,
            })
        })
        .collect()
}

/// The one variable of `found`; none when there are none or several.
fn only<'v>(mut found: impl Iterator<Item = &'v ProgramVariable>) -> Option<&'v ProgramVariable> {
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// How a value of the type `type_id` is shown, through its aliases and a subrange's base; none for a
/// type that holds no single value.
fn shown(types: &TypeRegistry, type_id: TypeId) -> Option<Shown> {
    let mut ty = types.get(type_id)?;
    // An alias names a type, and a subrange's values are its base's: a chain is short, and a
    // circular one, which the type check refuses, ends here too.
    for _ in 0..16 {
        match ty {
            Type::Alias { target, .. } => ty = types.get(*target)?,
            Type::Subrange { base, .. } => ty = types.get(*base)?,
            _ => break,
        }
    }
    Some(match ty {
        Type::Bool => Shown::Bool,
        Type::Time | Type::LTime => Shown::Duration {
            long: matches!(ty, Type::LTime),
        },
        Type::Date | Type::LDate => Shown::Date {
            long: matches!(ty, Type::LDate),
        },
        Type::Tod | Type::LTod => Shown::TimeOfDay {
            long: matches!(ty, Type::LTod),
        },
        Type::Dt | Type::Ldt => Shown::DateAndTime {
            long: matches!(ty, Type::Ldt),
        },
        Type::String { .. } | Type::Char => Shown::Text { wide: false },
        Type::WString { .. } | Type::WChar => Shown::Text { wide: true },
        Type::Enum { .. } => Shown::Enumerator,
        _ if ty.is_numeric() || ty.is_bit_string() => Shown::Number,
        _ => return None,
    })
}
