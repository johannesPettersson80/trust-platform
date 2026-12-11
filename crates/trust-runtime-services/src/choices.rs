//! The values of a setting of fixed choices and what each means, which the hover of the setting's
//! configuration file lists (specification 25 §12.2). Each list stands beside the check that the
//! setting's value passes, and a test of the list's crate ties the two with [`tie_mismatch`]: the
//! check takes each value, and each other spelling of it, to a value of its own, and refuses a
//! value of none of them.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::{json, Value};

/// A value of a setting of fixed choices, its other spellings, and what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// The value, as the file writes it.
    pub value: &'static str,
    /// The other spellings of the value that the check takes, such as `warning` for `warn`.
    pub also: &'static [&'static str],
    /// What the value means, in a sentence for the user of the file.
    pub meaning: &'static str,
}

impl Choice {
    /// The value `value`, which means `meaning`, without other spellings.
    #[must_use]
    pub const fn new(value: &'static str, meaning: &'static str) -> Self {
        Self {
            value,
            also: &[],
            meaning,
        }
    }

    /// This value, which the check takes also as each of `spellings`.
    #[must_use]
    pub const fn also(self, spellings: &'static [&'static str]) -> Self {
        Self {
            also: spellings,
            ..self
        }
    }

    /// What the value means, followed by its other spellings: `Also written `a` or `b`.`
    #[must_use]
    pub fn described(&self) -> String {
        let spellings: Vec<String> = self
            .also
            .iter()
            .map(|spelling| format!("`{spelling}`"))
            .collect();
        match spellings.split_last() {
            None => self.meaning.into(),
            Some((last, [])) => format!("{} Also written {last}.", self.meaning),
            Some((last, rest)) => {
                format!(
                    "{} Also written {} or {last}.",
                    self.meaning,
                    rest.join(", ")
                )
            }
        }
    }
}

/// The JSON Schema `oneOf` of a setting of fixed choices: a branch for each value, its `const`,
/// with what it means and its other spellings as the branch's `description`.
#[must_use]
pub fn one_of(choices: &[Choice]) -> Value {
    choices
        .iter()
        .map(|choice| json!({ "const": choice.value, "description": choice.described() }))
        .collect()
}

/// Where `choices` and `check`, the runtime's check of the setting's value, disagree, or `None`
/// where they agree: `check` takes each value of `choices` and each of its other spellings to the
/// variant at the same place in `variants`, which name each variant that the setting can take
/// once; and it refuses a value of none of them.
pub fn tie_mismatch<T: PartialEq + core::fmt::Debug, E>(
    choices: &[Choice],
    check: impl Fn(&str) -> Result<T, E>,
    variants: &[T],
) -> Option<String> {
    if choices.len() != variants.len() {
        return Some(format!(
            "{} values for {} variants",
            choices.len(),
            variants.len()
        ));
    }
    for (choice, variant) in choices.iter().zip(variants) {
        for spelling in core::iter::once(&choice.value).chain(choice.also) {
            match check(spelling) {
                Ok(checked) if checked == *variant => {}
                Ok(checked) => {
                    return Some(format!("{spelling:?} is {checked:?}, not {variant:?}"))
                }
                Err(_) => return Some(format!("{spelling:?} is refused")),
            }
        }
    }
    check("no-such-value")
        .ok()
        .map(|checked| format!("a value of none of them is {checked:?}"))
}

#[cfg(test)]
#[path = "choices_tests.rs"]
mod tests;
