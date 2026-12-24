//! The names in a path (specification 44 §5.7): the members that a path leads into, and where a name
//! ends.

/// What the name of a `VAR_STAT` begins with in the program image, `__STAT::<owner>::<method>::<name>` for
/// a method's, which is a member of each instance, and `__STAT::<function>::<name>` for a function's.
const STATIC: &str = "__STAT::";

/// Whether a path leads into the member `name`: a declared one, or a method's `VAR_STAT`, and none of the
/// compiler's own (`__BASE`, `__CLASS`, an input's trigger).
#[must_use]
pub fn is_step(name: &str) -> bool {
    !name.starts_with("__") || name.starts_with(STATIC)
}

/// The first name of the path `text`, and the text after it: `.`, `[` or nothing begins it.
pub(crate) fn split_name(text: &str) -> (&str, &str) {
    // The owner of a `VAR_STAT` may lie in a namespace: `__STAT::Plant.Station::Run::Count`.
    let owner = text.strip_prefix(STATIC).and_then(|rest| rest.find("::"));
    let from = owner.map_or(0, |owner| STATIC.len() + owner + "::".len());
    let end = text[from..].find(['.', '[']);
    text.split_at(end.map_or(text.len(), |end| from + end))
}

/// Whether `name`, which [`split_name`] gave, is written as a variable's name is: letters, digits and
/// `_`, and in a `VAR_STAT`'s name also what joins its parts.
pub(crate) fn is_name(name: &str) -> bool {
    let joins = |c: char| name.starts_with(STATIC) && matches!(c, ':' | '.');
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '_' || joins(c);
    !name.is_empty() && name.chars().all(allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_leads_into_declared_members_and_a_methods_statics() {
        // Specification 44 §5.7: a method's `VAR_STAT` is a step of a path under its name in the image,
        // and the compiler's own members are none. Catches a block in a method's `VAR_STAT` that no
        // service finds, and a base's variables found twice, under `__BASE` too.
        for name in ["Speed", "__STAT::Station::Run::Server", "_own"] {
            assert!(is_step(name), "{name}");
        }
        for name in ["__BASE", "__CLASS", "__TRIG_Start", "__STAT"] {
            assert!(!is_step(name), "{name}");
        }
    }

    #[test]
    fn a_name_ends_at_the_next_step() {
        // The owner's namespace holds a `.` of its own, which ends no name. Catches a path cut there.
        for (text, name, rest) in [
            ("Main.Pumps[2]", "Main", ".Pumps[2]"),
            ("Pumps[2].Speed", "Pumps", "[2].Speed"),
            ("Speed", "Speed", ""),
            ("__STAT::Run::Buffer[3]", "__STAT::Run::Buffer", "[3]"),
            (
                "__STAT::Plant.Station::Run::Server.Received",
                "__STAT::Plant.Station::Run::Server",
                ".Received",
            ),
        ] {
            assert_eq!(split_name(text), (name, rest), "{text}");
            assert!(is_name(name), "{name}");
        }
        for name in ["", "a b", "a::b", "x:y", "__STAT::A B::Run::x"] {
            assert!(!is_name(name), "{name}");
        }
    }
}
