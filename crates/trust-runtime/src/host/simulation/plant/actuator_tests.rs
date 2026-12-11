//! `[plants.actuator]` and `[[plants.actuators]]` (specification 46 §3.4 and §8): how an on-off
//! actuator switches, and the rules by which the runtime refuses an actuator table. Every expected
//! value is worked out by hand from those sections.

use super::*;
use crate::simulation::SimulationConfig;

/// The actuator that the TOML table `text` describes, for a command whose `initial_input` is 0.
fn actuator(text: &str) -> ActuatorState {
    let section: ActuatorSection = toml::from_str(text).expect("an actuator table");
    ActuatorState::new(section.into_config(0.0).expect("a valid actuator"))
}

/// A `[[plants]]` entry with one command (`static_gain`) or two (`state_space`), followed by the
/// tables `tables`.
fn plant(two_commands: bool, tables: &str) -> String {
    let (model, commands, parameters) = if two_commands {
        (
            "state_space",
            r#"["%QL0", "%QL8"]"#,
            "a = [[-1.0]]\nb = [[1.0, 1.0]]\nc = [[1.0]]\nd = [[0.0, 0.0]]",
        )
    } else {
        ("static_gain", r#"["%QL0"]"#, "")
    };
    format!(
        "[[plants]]\nid = \"valve\"\nmodel = \"{model}\"\ncommand_sources = {commands}\n\
         feedback_targets = [\"%IL0\"]\n[plants.parameters]\n{parameters}\n{tables}\n"
    )
}

/// An on-off actuator between 0 and 10, with a least on time of 0.75 s and a least off time of
/// 0.5 s, on steps of 0.25 s: the command 5, the midpoint, asks for 10, which the actuator takes at
/// the second step, once it has held 0 for 0.5 s from the start; the command 4.99 then asks for 0,
/// which it takes at the third step after it switched on, once it has held 10 for 0.75 s. Wrong
/// behaviour caught: a switch without the least times (10, 10, 0, 0, 0), a least time that must be
/// exceeded rather than reached (0 throughout), a midpoint that asks for `minimum` (0 throughout),
/// or the command passed on as it is (5, 5, 4.99, 4.99, 4.99).
#[test]
fn an_on_off_actuator_switches_at_the_midpoint_after_its_least_on_and_off_times() {
    let mut actuator = actuator(
        "kind = \"on-off\"\nminimum = 0.0\nmaximum = 10.0\nminimum_on_s = 0.75\n\
         minimum_off_s = 0.5\ninitial_applied = 0.0\n",
    );
    let applied: Vec<f64> = [5.0, 5.0, 4.99, 4.99, 4.99]
        .into_iter()
        .map(|command| actuator.advance(command, 0.25))
        .collect();
    assert_eq!(applied, [0.0, 10.0, 10.0, 10.0, 0.0]);
}

/// Each rule of §3.4 refuses the table that breaks it, with a message that names the rule, while
/// an on-off actuator with its two levels and one actuator per command of a two-command plant
/// load. A characteristic or an on-off actuator without both bounds is refused, as an absent bound
/// would make the span of the characteristic infinite or a level -1.8e308. Wrong behaviour caught:
/// a broken rule that loads, such as `[plants.actuator]` on a plant of two commands, which would
/// act on its first command alone, a dwell time that a continuous actuator ignores, or an absent
/// bound taken for a level.
#[test]
fn an_actuator_table_that_breaks_a_rule_of_specification_46_is_refused() {
    for (two_commands, tables, rule) in [
        (
            true,
            "[plants.actuator]\nlag_s = 1.0",
            "plants.actuator requires a scalar-input model",
        ),
        (
            true,
            "[[plants.actuators]]\nlag_s = 1.0",
            "plants.actuators must match the ordered input count",
        ),
        (
            false,
            "[plants.actuator]\n[[plants.actuators]]",
            "declare plants.actuator or plants.actuators, not both",
        ),
        (
            false,
            "[plants.actuator]\nminimum = 5.0\nmaximum = 1.0",
            "plants.actuator.minimum must not exceed maximum",
        ),
        (
            false,
            "[plants.actuator]\nrate_up_per_s = -1.0",
            "plants.actuator.rate_up_per_s must be >= 0",
        ),
        (
            false,
            "[plants.actuator]\nstiction_band = 1.0\nslip_jump = 2.0",
            "plants.actuator.slip_jump must not exceed stiction_band",
        ),
        (
            false,
            "[plants.actuator]\ncharacteristic_exponent = 0.0",
            "plants.actuator.characteristic_exponent must be > 0",
        ),
        (
            false,
            "[plants.actuator]\ncharacteristic_exponent = 2.0",
            "plants.actuator non-linear characteristic requires finite minimum < maximum",
        ),
        (
            false,
            "[plants.actuator]\nmaximum = 10.0\ninitial_applied = 20.0",
            "plants.actuator.initial_applied must be within saturation limits",
        ),
        (
            false,
            "[plants.actuator]\nkind = \"toggle\"",
            "plants.actuator.kind must be continuous or on-off",
        ),
        (
            false,
            "[plants.actuator]\nkind = \"on-off\"\nminimum = 0.0\nmaximum = 10.0\n\
             initial_applied = 5.0",
            "on-off actuator requires distinct finite levels and an initial applied level",
        ),
        (
            false,
            "[plants.actuator]\nkind = \"on-off\"\nmaximum = 10.0\ninitial_applied = 10.0",
            "on-off actuator requires distinct finite levels and an initial applied level",
        ),
        (
            false,
            "[plants.actuator]\nminimum_on_s = 1.0",
            "on/off dwell belongs to a switching actuator",
        ),
    ] {
        let refused = SimulationConfig::from_toml_text(&plant(two_commands, tables), "actuator")
            .err()
            .unwrap_or_else(|| panic!("{tables}: loaded, though it breaks a rule"));
        assert!(refused.to_string().contains(rule), "{tables}: {refused}");
    }
    for (two_commands, tables) in [
        (
            false,
            "[plants.actuator]\nkind = \"on-off\"\nminimum = 0.0\nmaximum = 10.0\n\
             minimum_on_s = 1.0",
        ),
        (
            true,
            "[[plants.actuators]]\nkind = \"on-off\"\nminimum = 0.0\nmaximum = 1.0\n\
             [[plants.actuators]]\nlag_s = 1.0",
        ),
    ] {
        let loaded = SimulationConfig::from_toml_text(&plant(two_commands, tables), "actuator");
        assert!(loaded.is_ok(), "{tables}: {loaded:?}");
    }
}
