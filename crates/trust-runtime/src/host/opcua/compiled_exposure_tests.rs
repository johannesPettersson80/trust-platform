//! What a compiled program publishes over OPC UA (specification 11, "OPC UA server surface,
//! security, and cold start").

use std::cell::RefCell;

use smol_str::SmolStr;

use super::{
    compile_exposure_patterns, compiled_exposed_nodes, names_matching, publishable_names,
    unmatched_expose_patterns, OpcUaDataType, OpcUaVariant,
};
use crate::value::{Duration, Value};
use crate::CompiledVariable;

/// A variable of the stand-in compiled program: a variable of the program instance its
/// qualified `name` names, else a global.
fn variable(symbol: u32, name: &str, type_name: &str) -> CompiledVariable {
    let (program, member) = match name.split_once('.') {
        Some((program, member)) => (Some(SmolStr::new(program)), member),
        None => (None, name),
    };
    CompiledVariable {
        symbol,
        name: SmolStr::new(name),
        program,
        member: SmolStr::new(member),
        type_name: SmolStr::new(type_name),
        retained: false,
        constant: false,
        instance: false,
        hidden: false,
    }
}

/// `PROGRAM Vat` with `RegState : INT := 1;`, `Timer : TON;` and the hidden `Secret : INT := 9;`,
/// and the globals `Speed : INT := 5;`, `Level : INT := 7;` and the hidden `Key : INT := 3;`, in
/// the order of `CompiledState::variables`: the program instance's own variables, then the globals.
fn vat() -> [CompiledVariable; 6] {
    [
        variable(0, "Vat.RegState", "INT"),
        CompiledVariable {
            instance: true,
            ..variable(1, "Vat.Timer", "TON")
        },
        CompiledVariable {
            hidden: true,
            ..variable(4, "Vat.Secret", "INT")
        },
        variable(2, "Speed", "INT"),
        variable(3, "Level", "INT"),
        CompiledVariable {
            hidden: true,
            ..variable(5, "Key", "INT")
        },
    ]
}

/// The values of the stand-in state by symbol. It answers for the instance too, so that only
/// its flag leaves it out.
fn value_of(symbol: u32) -> Option<Value> {
    match symbol {
        0 => Some(Value::Int(1)),
        1 => Some(Value::Bool(true)),
        2 => Some(Value::Int(5)),
        3 => Some(Value::Int(7)),
        4 => Some(Value::Int(9)),
        5 => Some(Value::Int(3)),
        _ => None,
    }
}

/// The globals are published by their declared names and then the program instance's own
/// variable as `Vat.RegState` (specification 11), each `INT` as the signed 16-bit integer of the
/// projection; the instance and the hidden variables are not. Catches a program's variables left
/// out, which made every `expose` pattern naming one match nothing (G353), globals put after them,
/// where a large program would crowd them out of `max_nodes`, an instance published as a node, a
/// hidden variable published (specification 10 §4.8), and a value outside the projection.
#[test]
fn a_compiled_program_publishes_its_program_variables_and_its_globals() {
    let nodes = compiled_exposed_nodes(&vat(), value_of, &[], 100);
    let published: Vec<_> = nodes
        .iter()
        .map(|node| (node.name.as_str(), node.data_type, node.value.clone()))
        .collect();
    assert_eq!(
        published,
        vec![
            ("Speed", OpcUaDataType::Int16, OpcUaVariant::Int16(5)),
            ("Level", OpcUaDataType::Int16, OpcUaVariant::Int16(7)),
            ("Vat.RegState", OpcUaDataType::Int16, OpcUaVariant::Int16(1)),
        ]
    );
}

/// `runtime.opcua.expose = ["Vat.*"]` publishes the program instance's variable and reads
/// only its symbol: the instance `Vat.Timer` and the hidden `Vat.Secret` match the pattern but
/// are no nodes, and their symbols are not read. Catches a program-instance pattern that matches
/// nothing, and an instance or a hidden variable published or read because its name matches.
#[test]
fn a_program_instance_pattern_publishes_its_variables_but_not_its_instances() {
    let patterns = compile_exposure_patterns(&[SmolStr::new("Vat.*")]).expect("pattern");
    let read_symbols = RefCell::new(Vec::new());
    let nodes = compiled_exposed_nodes(
        &vat(),
        |symbol| {
            read_symbols.borrow_mut().push(symbol);
            value_of(symbol)
        },
        &patterns,
        100,
    );
    let published: Vec<_> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(published, vec!["Vat.RegState"]);
    assert_eq!(read_symbols.into_inner(), vec![0]);
}

/// `max_nodes = 2` with no patterns publishes the two globals and not the program's variable:
/// the globals come first. Catches program variables that crowd the globals out.
#[test]
fn max_nodes_keeps_the_globals_before_the_program_variables() {
    let nodes = compiled_exposed_nodes(&vat(), value_of, &[], 2);
    let published: Vec<_> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(published, vec!["Speed", "Level"]);
}

/// `runtime.opcua.expose = ["Sp*"]` publishes only `Speed`, and the state is read only for it
/// (specification 44 §8.8: no copy decodes every variable). Catches patterns that a compiled
/// program ignores, and a read of every variable.
#[test]
fn a_compiled_program_publishes_and_reads_only_the_variables_the_patterns_expose() {
    let patterns = compile_exposure_patterns(&[SmolStr::new("Sp*")]).expect("pattern");
    let read_symbols = RefCell::new(Vec::new());
    let nodes = compiled_exposed_nodes(
        &vat(),
        |symbol| {
            read_symbols.borrow_mut().push(symbol);
            value_of(symbol)
        },
        &patterns,
        100,
    );
    let published: Vec<_> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(published, vec!["Speed"]);
    assert_eq!(read_symbols.into_inner(), vec![2]);
}

/// The patterns of `expose` that match none of the variables the server can publish, in their
/// order and as written (specification 11): `Vat.Timer` names an instance, `Vat.Secret` and `Key`
/// hidden variables, `Vat` the program instance itself, `Tank*` no name, and `Vat.Elapsed` a
/// `TIME`, whose value the projection omits; `Vat.*` matches `Vat.RegState` and `Sp?ed` matches
/// `Speed`. Catches a pattern that matches nothing passing silently, as the example lists that
/// named program variables did (G353), and a pattern counted as matching a variable the server
/// does not publish.
#[test]
fn the_patterns_that_match_no_publishable_variable_are_found() {
    let mut variables = vat().to_vec();
    variables.push(variable(6, "Vat.Elapsed", "TIME"));
    let expose = [
        "Vat.*",
        "Vat.Timer",
        "Sp?ed",
        "Vat.Secret",
        "Key",
        "Vat",
        "Tank*",
        "Vat.Elapsed",
    ]
    .map(SmolStr::new);
    let unmatched = unmatched_expose_patterns(
        &variables,
        |symbol| match symbol {
            6 => Some(Value::Time(Duration::ZERO)),
            other => value_of(other),
        },
        &expose,
    )
    .expect("the patterns are glob patterns");
    assert_eq!(
        unmatched,
        ["Vat.Timer", "Vat.Secret", "Key", "Vat", "Tank*", "Vat.Elapsed"].map(SmolStr::new)
    );
}

/// The names that the server can publish, in its order: the globals `Speed` and `Level`, then
/// `Vat.RegState`, and not the instance `Vat.Timer`, the hidden `Vat.Secret` and `Key`, nor
/// `Vat.Elapsed`, a `TIME` (specification 11). Of them, `Vat.*` matches `Vat.RegState`, and
/// `vat.*` matches nothing, since letter case counts; `Vat.[` is no glob pattern. Catches a list
/// that the editor's hover and underline would read otherwise than the server publishes
/// (specification 25 §12.6).
#[test]
fn the_names_the_server_can_publish_and_those_a_pattern_matches_are_listed() {
    let mut variables = vat().to_vec();
    variables.push(variable(6, "Vat.Elapsed", "TIME"));
    let names = publishable_names(&variables, |symbol| match symbol {
        6 => Some(Value::Time(Duration::ZERO)),
        other => value_of(other),
    });
    assert_eq!(names, ["Speed", "Level", "Vat.RegState"].map(SmolStr::new));
    let matching = |pattern: &str| names_matching(&SmolStr::new(pattern), &names);
    assert_eq!(
        matching("Vat.*").expect("a glob pattern"),
        [SmolStr::new("Vat.RegState")]
    );
    assert_eq!(
        matching("vat.*").expect("a glob pattern"),
        Vec::<SmolStr>::new()
    );
    assert!(matching("Vat.[").is_err(), "an unclosed set is no glob pattern");
}
