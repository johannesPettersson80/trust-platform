//! The layer's names, each with its CODESYS library's namespace and alone (specification 49 §14
//! item 1, D1).

use std::collections::BTreeMap;

use super::{err, Plc, DATAGRAM_CALLS, LOOKUP, MISC_CALLS, SHORT_NAMES, STREAM_CALLS, TYPES};

/// What `short_names.st` must say of an element: for a data type and a constant the declaration that
/// names the element, for a call its result, its parameters and the call of the element.
type Names = BTreeMap<String, String>;

/// `text` without its comments and with one space between its words.
fn words(text: &str) -> String {
    let mut bare = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("(*") {
        bare.push_str(&rest[..start]);
        let end = rest[start..].find("*)").expect("a comment ends") + start;
        rest = &rest[end + 2..];
    }
    bare.push_str(rest);
    bare.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of `source` between the line `begin` and the line `end` that follows it.
fn between<'a>(source: &'a str, begin: &str, end: &str) -> &'a str {
    let from = source.find(begin).unwrap_or_else(|| panic!("{begin:?}")) + begin.len();
    let to = source[from..]
        .find(end)
        .unwrap_or_else(|| panic!("{end:?}"));
    &source[from..from + to]
}

/// The constants that `part` declares, with the declaration of the short name of each: its type, and
/// the element in `namespace` as its value.
fn constants(namespace: &str, part: &str) -> Names {
    let list = between(part, "VAR_GLOBAL CONSTANT\n", "END_VAR");
    words(list)
        .split(';')
        .filter_map(|declaration| declaration.trim().split_once(" : "))
        .map(|(name, rest)| {
            let (data_type, _) = rest.split_once(" := ").expect("a value");
            let short = format!("{name} : {data_type} := {namespace}.{name}");
            (name.to_string(), short)
        })
        .collect()
}

/// The data types that `part` declares, with the declaration of the short name of each.
fn data_types(namespace: &str, part: &str) -> Names {
    part.lines()
        .filter_map(|line| line.strip_prefix("TYPE "))
        .map(|line| {
            let (name, _) = line.split_once(" :").expect("a type's name");
            (name.to_string(), format!("{name} : {namespace}.{name}"))
        })
        .collect()
}

/// The calls that `source` declares, those whose names begin with `SysSock`, with the function that
/// the short name of each is: the same result and parameters, and a call of the element with them.
fn calls(source: &str) -> Names {
    let mut found = Names::new();
    for function in source.split("\nFUNCTION SysSock").skip(1) {
        let (heading, rest) = function.split_once('\n').expect("a heading");
        let (name, result) = heading.split_once(" : ").expect("a result type");
        let name = format!("SysSock{name}");
        let mut sections = String::new();
        let mut parameters = Vec::new();
        let mut rest = rest;
        while rest.starts_with("VAR_INPUT") || rest.starts_with("VAR_IN_OUT") {
            let end = rest.find("END_VAR\n").expect("the section ends") + "END_VAR\n".len();
            let section = words(&rest[..end]);
            parameters.extend(
                section
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .windows(2)
                    .filter(|pair| pair[1] == ":")
                    .map(|pair| pair[0].to_string()),
            );
            sections.push_str(&section);
            sections.push(' ');
            rest = &rest[end..];
        }
        let arguments = parameters.join(", ");
        found.insert(
            name.clone(),
            format!("{result} {sections}{name} := SysSocket.{name}({arguments});"),
        );
    }
    found
}

/// The functions of `short_names.st`, each as its result, its parameters and its one statement.
fn short_calls() -> Names {
    SHORT_NAMES
        .split("\nFUNCTION ")
        .skip(1)
        .map(|function| {
            let (heading, rest) = function.split_once('\n').expect("a heading");
            let (name, result) = heading.split_once(" : ").expect("a result type");
            let body = words(rest.split("END_FUNCTION").next().expect("a body"));
            (name.to_string(), format!("{result} {body}"))
        })
        .collect()
}

/// The declarations of a list of `short_names.st`, by name.
fn short_declarations(list: &str) -> Names {
    words(list)
        .split(';')
        .filter_map(|declaration| {
            let declaration = declaration.trim();
            let (name, _) = declaration.split_once(" : ")?;
            Some((name.to_string(), declaration.to_string()))
        })
        .collect()
}

/// Catches an element of the layer that has no short name, a short name of no element, and one whose
/// type, value or parameters are not the element's (item 1, D1): the layer's own files say what
/// `SysTypes`, `SysSocket` and `CmpErrors` declare, and `short_names.st` declares exactly each of
/// these names again, a data type as the element's, a constant with the element's type and value, and
/// a call with the element's result and parameters, in their order, which calls the element.
#[test]
fn every_element_has_its_short_name_and_there_is_no_other() {
    let sys_types = between(TYPES, "NAMESPACE SysTypes\n", "\nEND_NAMESPACE");
    let sys_socket = between(TYPES, "NAMESPACE SysSocket\n", "\nEND_NAMESPACE");
    let errors = between(TYPES, "NAMESPACE CmpErrors\n", "\nEND_NAMESPACE");

    let mut expected = data_types("SysTypes", sys_types);
    expected.extend(data_types("SysSocket", sys_socket));
    assert!(expected.contains_key("SOCK_HOSTENT"), "the types are read");
    let list = between(SHORT_NAMES, "\nTYPE\n", "END_TYPE");
    assert_eq!(short_declarations(list), expected);

    let mut expected = constants("SysTypes", sys_types);
    expected.extend(constants("SysSocket", sys_socket));
    assert!(expected.contains_key("SOCKET_FIONBIO"), "the list is read");
    let list = between(SHORT_NAMES, "\nVAR_GLOBAL CONSTANT\n", "END_VAR");
    assert_eq!(short_declarations(list), expected);

    let expected = constants("CmpErrors.Errors", errors);
    assert!(expected.contains_key("ERR_SOCK_WOULDBLOCK"), "the codes");
    let list = between(
        between(SHORT_NAMES, "NAMESPACE Errors\n", "END_NAMESPACE"),
        "VAR_GLOBAL CONSTANT\n",
        "END_VAR",
    );
    assert_eq!(short_declarations(list), expected);

    let mut expected = Names::new();
    for source in [STREAM_CALLS, DATAGRAM_CALLS, LOOKUP, MISC_CALLS] {
        expected.extend(calls(source));
    }
    assert!(
        expected.contains_key("SysSockInetNtoa"),
        "the calls are read"
    );
    assert_eq!(short_calls(), expected);
}

/// Catches a namespace that a program cannot write before a name, and a short name that is another
/// thing than its element (item 1, D1): the program makes one socket by each name; 16#1234 has the
/// bytes 16#3412 in network order on this little-endian computer, 13330, by each; a result of either
/// type is `ERR_OK`, which a `CASE` finds by each name of the code; a variable of the one address type
/// is given to a call as the other, and stored in it; both closes answer `ERR_OK`.
#[test]
fn a_program_may_write_the_librarys_namespace_before_every_name() {
    let mut plc = Plc::with_program(
        "
PROGRAM Main
VAR
    result : SysTypes.RTS_IEC_RESULT := CmpErrors.Errors.ERR_FAILED;
    shortResult : RTS_IEC_RESULT := Errors.ERR_FAILED;
    handle : SysTypes.RTS_IEC_HANDLE := SysTypes.RTS_INVALID_HANDLE;
    shortHandle : RTS_IEC_HANDLE := RTS_INVALID_HANDLE;
    address : SysSocket.SOCKADDRESS;
    shortAddress : SOCKADDRESS;
    text : STRING(20);
    made : BOOL;
    shortMade : BOOL;
    found : DINT;
    port : UINT;
    shortPort : UINT;
    closed : SysTypes.RTS_IEC_RESULT := CmpErrors.Errors.ERR_FAILED;
    shortClosed : RTS_IEC_RESULT := Errors.ERR_FAILED;
END_VAR
handle := SysSocket.SysSockCreate(
    SysSocket.SOCKET_AF_INET, SysSocket.SOCKET_STREAM, SysSocket.SOCKET_IPPROTO_TCP, ADR(result));
shortHandle := SysSockCreate(SOCKET_AF_INET, SOCKET_DGRAM, SOCKET_IPPROTO_UDP, ADR(shortResult));
made := handle <> SysTypes.RTS_INVALID_HANDLE;
shortMade := shortHandle <> RTS_INVALID_HANDLE AND shortHandle <> handle;
found := 0;
CASE result OF
    CmpErrors.Errors.ERR_FAILED: found := 1;
    CmpErrors.Errors.ERR_OK: found := 2;
END_CASE;
CASE shortResult OF
    Errors.ERR_FAILED: found := found + 10;
    Errors.ERR_OK: found := found + 20;
END_CASE;
port := WORD_TO_UINT(SysSocket.SysSockHtons(16#1234));
shortPort := WORD_TO_UINT(SysSockHtons(16#1234));
SysSockInetAddr('10.0.1.7', ADR(address.sin_addr.ulAddr));
shortAddress := address;
SysSocket.SysSockInetNtoa(ADR(shortAddress.sin_addr), text, 20);
closed := SysSocket.SysSockClose(shortHandle);
shortClosed := SysSockClose(handle);
END_PROGRAM
",
        &[],
        &[],
    );
    plc.scan();
    assert!(plc.bool("made"), "a socket by the long name");
    assert!(plc.bool("shortMade"), "another by the short name");
    assert_eq!(plc.dint("found"), 22, "CASE on both results");
    assert_eq!((plc.uint("port"), plc.uint("shortPort")), (13_330, 13_330));
    assert_eq!(plc.text("text"), "10.0.1.7");
    assert_eq!(
        (plc.udint("closed"), plc.udint("shortClosed")),
        (err::OK, err::OK)
    );
}
