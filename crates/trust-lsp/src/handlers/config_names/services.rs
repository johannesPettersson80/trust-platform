//! What a text of a service's `writes` in `trust.toml` names beyond a variable (specification 25
//! §12.6; specification 48 RU-63): a variable that no write changes, a value that a service's
//! write cannot give as one value, and a variable that a service before it, or the service itself,
//! gives already. The build refuses each, so the rules are the build's own: a constant as the
//! program's sources mark it, `trust_runtime::native::rust_pous::not_elementary` of the declared
//! type, values told apart by their place and their type, and the services and their `writes` in
//! the order in which the build reads them.

use text_size::TextRange;
use trust_hir::db::FileId;
use trust_ide::variable_paths::{Named, Overlaid, PathPart, PathStep, ProgramPaths};
use trust_runtime::native::rust_pous::{not_elementary, NotElementary};

use crate::config_documents::{NameRule, ProgramName};

/// Why the build refuses a service's write to what `full` names, which a text of its `writes`
/// writes as `text`, and whose steps name what `parts` say: a constant, or a member or an element
/// of one, and a value that a write cannot give as one value. `None` where a service writes it,
/// and where `full` goes on to a property, an alias that no source declares as a variable, whose
/// value is not told here.
pub(super) fn value_refusal(
    paths: &ProgramPaths<'_>,
    full: &[PathStep<'_>],
    parts: &[PathPart],
    text: &str,
) -> Option<String> {
    if parts.last()?.constant {
        return Some(format!(
            "`{text}` is a constant: the build refuses a service that writes it."
        ));
    }
    let kind = not_elementary(&paths.declaration_types(), paths.type_of(full)?)?;
    Some(format!(
        "`{text}` is {}; {}",
        kind_in_words(kind),
        super::takes(NameRule::ServiceWrite)
    ))
}

/// What a value that a service's write cannot give as one value is, in words.
fn kind_in_words(kind: NotElementary) -> &'static str {
    match kind {
        NotElementary::Array => "an array",
        NotElementary::Structure => "a structure",
        NotElementary::Union => "a union",
        NotElementary::Reference => "a reference",
        NotElementary::Pointer => "a pointer",
        NotElementary::Interface => "an interface",
    }
}

/// The variable that a text of a service's `writes` names, as the build tells values apart, by
/// their place and their type: what each step names, the program instance first for a variable's
/// name alone, and the indices of each element.
type Variable = (Vec<Step>, Vec<Vec<i64>>);

/// What a step of a path names, for telling variables apart. Two paths whose steps are all alike
/// name one value: an element is its array's, which the step before it names, at its indices;
/// every other step, a union's variant among them, is its declaration; and from the first member
/// of a `STRUCT OVERLAP` that a path names, the steps are the one place in the structure's backing
/// and the type of the value that the path names, whichever members and elements reach it, so
/// that two paths into one backing that end at the same first bit with the same type name one
/// value.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Declared(FileId, TextRange),
    Overlaid(Overlaid),
    Element,
}

/// The variables that the services give, in the order in which the build reads them: each with
/// the service that gives it and the text that names it.
#[derive(Default)]
pub(super) struct Given {
    given: Vec<(Variable, String, String)>,
}

impl Given {
    /// Why the build refuses `name`, a text of a service's `writes` that it otherwise takes,
    /// because that service, or a service before it, gives the variable that `name` names already;
    /// `None` where it gives it first, which counts for the texts after it, and where `name` names
    /// no variable that is compared, such as a property.
    pub(super) fn again(&mut self, paths: &ProgramPaths<'_>, name: &ProgramName) -> Option<String> {
        let service = name.service.as_deref()?;
        let variable = variable(paths, name)?;
        let Some((_, other, earlier)) = self.given.iter().find(|(seen, ..)| *seen == variable)
        else {
            self.given
                .push((variable, service.to_owned(), name.text.clone()));
            return None;
        };
        Some(if other == service {
            format!("`[services.{other}]` writes this variable already, as `{earlier}`.")
        } else {
            format!(
                "`[services.{other}]` writes this variable already, as `{earlier}`: a variable has \
                 one service that writes it."
            )
        })
    }
}

/// The variable that `name` names, where it names what a service's `writes` names.
fn variable(paths: &ProgramPaths<'_>, name: &ProgramName) -> Option<Variable> {
    let parts = super::resolve(paths, name)?;
    let path = super::path_of(name)?;
    // Where the path's value lies in an overlap's backing, the steps end at the member of the
    // overlap that starts the steps in that backing, with the value's place there; a value below
    // a union's variant in a backing, which has none, is told apart by its steps.
    let (named, place) = match parts.last()?.overlaid.clone() {
        Some(place) => {
            let first = parts
                .iter()
                .rposition(|part| part.overlaid.is_none())
                .map_or(0, |outside| outside + 1);
            (&parts[..first], Some(place))
        }
        None => (&parts[..], None),
    };
    let elements = named
        .iter()
        .filter(|part| part.named == Named::Element)
        .count();
    let indices = super::steps_of(&path)
        .into_iter()
        .filter_map(|step| match step {
            PathStep::Index(indices) => Some(indices.to_vec()),
            PathStep::Name(_) => None,
        })
        .take(elements)
        .collect();
    let steps = named
        .iter()
        .map(|part| match part.named {
            Named::Element => Step::Element,
            _ => Step::Declared(part.declaration.file_id, part.declaration.range),
        })
        .chain(place.map(Step::Overlaid))
        .collect();
    Some((steps, indices))
}
