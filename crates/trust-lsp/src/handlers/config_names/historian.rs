//! The names that the historian can record of the program that the language server analyses
//! (specification 25 §12.6): the historian's own rule (specification 11, "Runtime historian
//! recording and export contract"), `trust_runtime::historian::recordable_names`, applied to the
//! variables that the compiled program will have, each instance's members among them, each
//! holding its starting value.

use trust_hir::types::TypeRegistry;
use trust_hir::TypeId;
use trust_ide::variable_paths::{ProgramPaths, ProgramVariable};
use trust_runtime::historian::recordable_values;
use trust_runtime::starting_values::{value_count, whole_starting_value};
use trust_runtime::CompiledVariable;

/// The most values that the editor lists for the historian, counting each value of a variable, a
/// member or an element and each instance. A program that holds more is not listed
/// (specification 25 §12.6), so that a large array, or a bound mistyped as one, does not hold up
/// the editor.
const MOST: u64 = 100_000;

/// The names that the historian can record of the program of `paths`, whose variables are
/// `variables` and whose declared types are `types`, in the order that it records them; `None`
/// for a program that holds more than [`MOST`] values.
pub(super) fn historian_names(
    paths: &ProgramPaths<'_>,
    variables: &[ProgramVariable],
    types: &TypeRegistry,
) -> Option<Vec<String>> {
    historian_values(paths, variables, types)
        .map(|values| values.into_iter().map(|(name, _)| name).collect())
}

/// [`historian_names`], each with whether an alert compares its value, a number
/// (`trust_runtime::historian::recordable_values`).
pub(super) fn historian_values(
    paths: &ProgramPaths<'_>,
    variables: &[ProgramVariable],
    types: &TypeRegistry,
) -> Option<Vec<(String, bool)>> {
    let mut listed = Listed::default();
    let top = variables
        .iter()
        .map(|variable| listed.gather(paths, variable.clone(), &mut Vec::new()))
        .collect::<Option<Vec<u32>>>()?;
    let values = listed
        .variables
        .iter()
        .map(|variable| {
            if variable.instance {
                1
            } else {
                value_count(types, variable.type_id)
            }
        })
        .fold(0_u64, u64::saturating_add);
    if values > MOST {
        return None;
    }
    let compiled: Vec<CompiledVariable> = (0_u32..)
        .zip(&listed.variables)
        .map(|(symbol, variable)| super::patterns::compiled(symbol, variable))
        .collect();
    let at = |symbol: u32| usize::try_from(symbol).ok();
    let top: Vec<CompiledVariable> = top
        .into_iter()
        .filter_map(|symbol| compiled.get(at(symbol)?).cloned())
        .collect();
    let value_of = |symbol: u32| {
        let variable = listed.variables.get(at(symbol)?)?;
        whole_starting_value(types, variable.type_id)
    };
    let members_of = |symbol: u32| {
        at(symbol)
            .and_then(|index| listed.members.get(index))
            .into_iter()
            .flatten()
            .filter_map(|member| compiled.get(at(*member)?).cloned())
            .collect::<Vec<CompiledVariable>>()
    };
    Some(recordable_values(&top, &value_of, &members_of))
}

/// The variables listed so far, each at its symbol, with the symbols of each one's members.
#[derive(Default)]
struct Listed {
    variables: Vec<ProgramVariable>,
    members: Vec<Vec<u32>>,
}

impl Listed {
    /// Lists `variable`, giving its symbol, and below an instance its members (`Main.Timer.Q`).
    /// An instance of a type of `open`, the types of the instances that hold it, has none listed:
    /// it is a block that holds itself, which a program being written can declare and no program
    /// that runs holds. `None` once more than [`MOST`] are listed.
    fn gather(
        &mut self,
        paths: &ProgramPaths<'_>,
        variable: ProgramVariable,
        open: &mut Vec<TypeId>,
    ) -> Option<u32> {
        if u64::try_from(self.variables.len()).ok()? >= MOST {
            return None;
        }
        let symbol = u32::try_from(self.variables.len()).ok()?;
        let members = if open.contains(&variable.type_id) {
            Vec::new()
        } else {
            paths.members(&variable)
        };
        open.push(variable.type_id);
        self.variables.push(variable);
        self.members.push(Vec::new());
        let gathered = members
            .into_iter()
            .map(|member| self.gather(paths, member, open))
            .collect::<Option<Vec<u32>>>();
        open.pop();
        *self.members.get_mut(usize::try_from(symbol).ok()?)? = gathered?;
        Some(symbol)
    }
}
