//! `[plants.validity]` (specification 46 §3.7): the rules by which the runtime refuses a validity
//! range, and which start the ranges check. Every expected value is worked out by hand from that
//! section.

use crate::simulation::SimulationConfig;

/// A `first_order` plant, with one command, one state and one measurement that all start at 0,
/// followed by the tables `tables`.
fn plant(tables: &str) -> String {
    format!(
        "[[plants]]\nid = \"lag\"\nmodel = \"first_order\"\ncommand_sources = [\"%QL0\"]\n\
         feedback_targets = [\"%IL0\"]\n[plants.parameters]\ntime_constant_s = 1.0\n{tables}\n"
    )
}

/// Each rule of §3.7 refuses the range that breaks it, with a message that names the range: a
/// minimum without its maximum, a count other than one per channel, a minimum above its maximum,
/// an `out_of_range` other than `"fault"`, and an initial state or input outside its range; the
/// actuator's `initial_applied` is the input that the range checks at the start. Wrong behaviour
/// caught: a range that loads with half its pair and checks nothing, or a plant that starts
/// outside the region in which its model holds.
#[test]
fn a_validity_range_that_breaks_a_rule_of_specification_46_is_refused() {
    for (tables, rule) in [
        (
            "[plants.validity]\ninput_minimum = [0.0]",
            "plants.validity.input_minimum and input_maximum must be declared together",
        ),
        (
            "[plants.validity]\nstate_minimum = [0.0, 0.0]\nstate_maximum = [1.0, 1.0]",
            "plants.validity state bounds require exactly 1 values",
        ),
        (
            "[plants.validity]\noutput_minimum = [1.0]\noutput_maximum = [0.0]",
            "plants.validity output bounds must be finite and ordered",
        ),
        (
            "[plants.validity]\nout_of_range = \"clamp\"",
            "plants.validity.out_of_range supports only 'fault'",
        ),
        (
            "[plants.validity]\nstate_minimum = [1.0]\nstate_maximum = [2.0]",
            "plants initial state channel 0 value 0 is outside [1, 2]",
        ),
        (
            "[plants.validity]\ninput_minimum = [1.0]\ninput_maximum = [2.0]",
            "plants initial input channel 0 value 0 is outside [1, 2]",
        ),
    ] {
        let refused = SimulationConfig::from_toml_text(&plant(tables), "validity")
            .err()
            .unwrap_or_else(|| panic!("{tables}: loaded, though it breaks a rule"));
        assert!(refused.to_string().contains(rule), "{tables}: {refused}");
    }
    for tables in [
        "[plants.validity]\nout_of_range = \"fault\"\noutput_minimum = [-1.0]\n\
         output_maximum = [1.0]",
        "[plants.actuator]\ninitial_applied = 1.5\n[plants.validity]\ninput_minimum = [1.0]\n\
         input_maximum = [2.0]",
    ] {
        let loaded = SimulationConfig::from_toml_text(&plant(tables), "validity");
        assert!(loaded.is_ok(), "{tables}: {loaded:?}");
    }
}
