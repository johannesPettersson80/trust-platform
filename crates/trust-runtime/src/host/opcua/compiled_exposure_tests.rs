//! What a compiled program publishes over OPC UA (specification 11, "OPC UA server surface,
//! security, and cold start").

use std::cell::RefCell;

use smol_str::SmolStr;

use super::{compile_exposure_patterns, compiled_exposed_nodes, OpcUaDataType, OpcUaVariant};
use crate::value::Value;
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
    }
}

/// `PROGRAM Vat` with `RegState : INT := 1;` and `Timer : TON;`, and the globals
/// `Speed : INT := 5;` and `Level : INT := 7;`, in the order of `CompiledState::variables`: the
/// program instance's own variables, then the globals.
fn vat() -> [CompiledVariable; 4] {
    [
        variable(0, "Vat.RegState", "INT"),
        CompiledVariable {
            instance: true,
            ..variable(1, "Vat.Timer", "TON")
        },
        variable(2, "Speed", "INT"),
        variable(3, "Level", "INT"),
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
        _ => None,
    }
}

/// The program instance's own variable is published as `Vat.RegState` and the globals by their
/// declared names (specification 11), each `INT` as the signed 16-bit integer of the
/// projection, in the state's order. Catches a program's variables left out, which made every
/// `expose` pattern naming one match nothing (G353), an instance published as a node, and a
/// value outside the projection.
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
            ("Vat.RegState", OpcUaDataType::Int16, OpcUaVariant::Int16(1)),
            ("Speed", OpcUaDataType::Int16, OpcUaVariant::Int16(5)),
            ("Level", OpcUaDataType::Int16, OpcUaVariant::Int16(7)),
        ]
    );
}

/// `runtime.opcua.expose = ["Vat.*"]` publishes the program instance's variable and reads
/// only its symbol: the instance `Vat.Timer` matches the pattern but is no node, and its symbol
/// is not read. Catches a program-instance pattern that matches nothing, and an instance
/// published or read because its name matches.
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
