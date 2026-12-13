//! The globals of a compiled program that the ADS server can publish, and what a pattern of
//! `expose` or `writable` matches of them (specification 11, "ADS server runtime publication and
//! lifecycle"; specification 25 §12.6).

use smol_str::SmolStr;
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use super::super::contracts::AdsServerRuntimeConfig;
use super::{globals_matching, publishable_globals};
use crate::CompiledVariable;

/// A variable of the stand-in compiled program: a variable of the program instance its
/// qualified `name` names, else a global.
fn variable(symbol: u32, name: &str) -> CompiledVariable {
    let (program, member) = match name.split_once('.') {
        Some((program, member)) => (Some(SmolStr::new(program)), member),
        None => (None, name),
    };
    CompiledVariable {
        symbol,
        name: SmolStr::new(name),
        program,
        member: SmolStr::new(member),
        type_name: SmolStr::new(""),
        retained: false,
        constant: false,
        instance: false,
        hidden: false,
    }
}

/// The globals `Speed : INT`, `Level : REAL`, `Mode`, an enum, `Elapsed : TIME` and the instance
/// `Timer : TON`, and `PROGRAM Vat`'s own `RegState : INT`. No global is hidden: whether the ADS
/// server publishes a hidden global, specification 11 does not say yet (checklist G666).
fn plant() -> Vec<CompiledVariable> {
    vec![
        variable(0, "Vat.RegState"),
        variable(1, "Speed"),
        variable(2, "Level"),
        variable(3, "Mode"),
        variable(4, "Elapsed"),
        CompiledVariable {
            instance: true,
            ..variable(5, "Timer")
        },
    ]
}

/// The declared types of the stand-in program by symbol, as its type table gives them. It answers
/// `BOOL` for the instance, so that only its flag leaves it out.
fn shape_of(variable: &CompiledVariable) -> Option<TypeShape> {
    Some(match variable.symbol {
        0 | 1 => TypeShape::Elementary(type_kind::INT),
        2 => TypeShape::Elementary(type_kind::REAL),
        3 => TypeShape::Enumeration {
            name: SmolStr::new("Mode"),
            size: 2,
        },
        4 => TypeShape::Elementary(type_kind::TIME),
        5 => TypeShape::Elementary(type_kind::BOOL),
        _ => return None,
    })
}

/// The server can publish the globals whose declared types have a descriptor, each as
/// `global.Name` and sorted by that name; `Plant.global.Name` with `symbol_namespace = "Plant"`. It
/// does not publish the program instance's `Vat.RegState`, the instance `Timer`, the enumeration
/// `Mode` or the `TIME` `Elapsed` (specification 11). Catches a list that the editor's hover and
/// underline would read otherwise than the server publishes.
#[test]
fn the_server_can_publish_the_globals_whose_types_have_a_descriptor() {
    let published = |config: &AdsServerRuntimeConfig| -> Vec<(String, String)> {
        publishable_globals(config, &plant(), shape_of)
            .into_iter()
            .map(|(published, name)| (published, name.to_string()))
            .collect()
    };
    let pair = |published: &str, name: &str| (published.to_owned(), name.to_owned());
    assert_eq!(
        published(&AdsServerRuntimeConfig::default()),
        vec![pair("global.Level", "Level"), pair("global.Speed", "Speed"),]
    );
    let namespaced = AdsServerRuntimeConfig {
        symbol_namespace: SmolStr::new("Plant"),
        ..AdsServerRuntimeConfig::default()
    };
    assert_eq!(
        published(&namespaced),
        vec![
            pair("Plant.global.Level", "Level"),
            pair("Plant.global.Speed", "Speed"),
        ]
    );
}

/// A pattern matches a global by the name the server publishes it under or by its own name:
/// `global.L*` and `Sp*` match, `global.level` does not, since letter case counts, and
/// `global.[` is no glob pattern, which the error names with its setting. Catches a pattern that
/// the editor would match otherwise than the server does.
#[test]
fn a_pattern_matches_a_global_by_its_published_name_or_its_own() {
    let globals = publishable_globals(&AdsServerRuntimeConfig::default(), &plant(), shape_of);
    let matching = |pattern: &str| -> Vec<String> {
        globals_matching(
            &[SmolStr::new(pattern)],
            "runtime.ads_server.expose",
            &globals,
        )
        .expect("a glob pattern")
        .into_iter()
        .map(|(published, _)| published.clone())
        .collect()
    };
    assert_eq!(matching("global.L*"), ["global.Level"]);
    assert_eq!(matching("Sp*"), ["global.Speed"]);
    assert_eq!(matching("global.level"), Vec::<String>::new());
    let refused = globals_matching(
        &[SmolStr::new("global.[")],
        "runtime.ads_server.writable",
        &globals,
    )
    .expect_err("an unclosed set is no glob pattern");
    assert!(
        refused.to_string().contains("runtime.ads_server.writable"),
        "{refused}"
    );
}
