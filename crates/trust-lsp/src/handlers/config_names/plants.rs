//! What a plant's command source or feedback target in `simulation.toml` names beyond a variable
//! (specification 25 §12.6; specification 46 §13.1, §13.2): a variable whose value the plant
//! converts to a number or from one, and after `pid:` an instance of the Control library's `PID`
//! with the members that hold the measurement. The rules are the runtime's own, asked of the
//! program's sources: `trust_runtime::simulation::plant_converts` of the variable's starting
//! value, and `is_plant_controller`.

use trust_ide::variable_paths::{PathStep, ProgramPaths};
use trust_runtime::simulation::{is_plant_controller, plant_converts, PLANT_CONTROLLER_MEMBERS};
use trust_runtime::starting_values::starting_value;

/// Why the variable that `full` names, which a plant's command source or feedback target writes
/// as `text`, holds a value that the plant does not convert, with which the plant faults at its
/// first publish; `None` where the plant converts it, and where `full` goes on to a property, an
/// alias that no source declares as a variable, whose value is not told here.
pub(super) fn value_refusal(
    paths: &ProgramPaths<'_>,
    full: &[PathStep<'_>],
    text: &str,
) -> Option<String> {
    let value = starting_value(&paths.declaration_types(), paths.type_of(full)?)?;
    (!plant_converts(&value)).then(|| {
        format!(
            "A plant converts only a `BOOL`, an integer, a bit string, `REAL` or `LREAL`, and \
             `{text}` is none."
        )
    })
}

/// Why what `full` names, which a plant's feedback target writes after `pid:` as `text`, is no
/// controller that the plant gives its measurement, with which the plant faults at its first
/// publish; `None` where it is one.
pub(super) fn controller_refusal(
    paths: &ProgramPaths<'_>,
    full: &[PathStep<'_>],
    text: &str,
) -> Option<String> {
    let has = |member: &str| {
        let mut steps = full.to_vec();
        steps.push(PathStep::Name(member));
        paths.resolve(&steps).is_some()
    };
    if !is_plant_controller(|name| paths.is_instance_of(full, name), has) {
        return Some(format!(
            "`{text}` is no instance of the Control library's `PID`."
        ));
    }
    (!PLANT_CONTROLLER_MEMBERS.iter().all(|member| has(member))).then(|| {
        format!(
            "`{text}` is a `PID` without the simulation members `HeldMeasurement` and \
             `MeasurementHeld`."
        )
    })
}
