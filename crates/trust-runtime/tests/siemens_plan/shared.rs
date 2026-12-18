//! Specification 53 §4.3. A root owns Seen and Counter. Only SharedDint is
//! shared. The simulated scan and restart checks live in siemens_execution.

use super::{fs, json, Demo, Value, CONFIG, MAIN};

const PRODUCER: &str = "VAR_GLOBAL
    SharedDint : DINT := 0;
END_VAR
PROGRAM Producer
    SharedDint := 7;
END_PROGRAM";

fn project() -> Demo {
    let demo = Demo::new();
    let config = CONFIG.replace(
        "PROGRAM P1 WITH Cycle : Main;",
        "PROGRAM Zeta WITH Cycle : Producer;\nPROGRAM P1 WITH Cycle : Main;\nPROGRAM P2 WITH Cycle : Main;",
    );
    let main = MAIN
        .replace("Total : DINT;", "Total : DINT; Seen : DINT;")
        .replace("#Counter(Enable", "#Seen := sharedDINT;\n#Counter(Enable");
    fs::write(demo.0.join("src/Shared.st"), PRODUCER).unwrap();
    fs::write(demo.0.join("src/Main.st"), main).unwrap();
    fs::write(demo.0.join("src/Configuration.st"), config).unwrap();
    demo
}

fn body<'a>(app: &'a Value, name: &str) -> &'a Value {
    &app["programs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .expect("projected program")["body"]
}

#[test]
fn configured_instances_keep_their_own_state_in_both_preview_formats() {
    let demo = project();
    // An uncalled field needs state. A second call to Counter must not allocate another one.
    let source = demo.0.join("src/Main.st");
    let main = fs::read_to_string(&source)
        .unwrap()
        .replace(
            "Counter : FB_EdgeCounter;",
            "Spare : FB_EdgeCounter; Counter : FB_EdgeCounter;",
        )
        .replace(
            "#Counter(Enable := #Pulse);",
            "#Counter(Enable := #Pulse); #Counter(Enable := #Pulse);",
        );
    fs::write(
        &source,
        format!("{main}\nFUNCTION_BLOCK Unused\nEND_FUNCTION_BLOCK\n"),
    )
    .unwrap();
    let report = demo.report();
    assert_eq!(
        report["instance_layout"]["definitions"],
        json!([
            {"kind":"function_block","name":"FB_EdgeCounter",
             "instances":["P1.Spare","P1.Counter","P2.Spare","P2.Counter"]},
            {"kind":"program","name":"Main","instances":["P1","P2"]},
            {"kind":"program","name":"Producer","instances":["Zeta"]}
        ])
    );
    let app = &report["application"];
    assert_eq!(app["function_blocks"][1]["name"], "Unused");
    assert_eq!(app["tasks"][0]["programs"], json!(["Zeta", "P1", "P2"]));
    let statements = &body(app, "Main")["statements"];
    assert_eq!(statements[1]["instance"], "Counter");
    assert_eq!(statements[2]["instance"], "Counter");
    let result = demo.text_command().output().unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(
        text.contains("FB_EdgeCounter instances: P1.Spare, P1.Counter, P2.Spare, P2.Counter"),
        "{text}"
    );
}

#[test]
fn zeta_writes_the_same_declaration_both_roots_read_before_their_calls() {
    let demo = project();
    let report = demo.report();
    let app = &report["application"];
    assert_eq!(app["tasks"][0]["programs"], json!(["Zeta", "P1", "P2"]));
    let shared = &app["shared_dints"];
    assert_eq!(shared.as_array().unwrap().len(), 1);
    assert_eq!(shared[0]["name"], "SharedDint");
    assert_eq!(shared[0]["initial"], 0);
    assert_eq!(shared[0]["file"], "src/Shared.st");
    let range = &shared[0]["span"];
    let bytes = |key: &str| usize::try_from(range[key].as_u64().unwrap()).unwrap();
    assert_eq!(
        &PRODUCER[bytes("start")..bytes("end")],
        "SharedDint : DINT := 0;"
    );
    let write = &body(app, "Producer")["statements"][0];
    assert_eq!(write["op"], "write_global");
    assert_eq!(write["global"], "SharedDint");
    assert_eq!(write["value"]["operation"], json!({"op":"dint","value":7}));
    let main = body(app, "Main");
    assert_eq!(main["status"], "described", "{main}");
    let read = &main["statements"][0];
    assert_eq!(read["target"], "Seen");
    assert_eq!(
        read["value"]["operation"],
        json!({"op":"read_global","global":"SharedDint"})
    );
    assert_eq!(main["statements"][1]["instance"], "Counter");
    assert_eq!(report["status"], "incomplete");
}

#[test]
fn text_preview_counts_top_level_statements_and_lists_the_shared_value_once() {
    let demo = project();
    let result = demo.text_command().output().unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert_eq!(text.matches("Shared SharedDint : DINT = 0").count(), 1);
    assert!(
        text.contains("PROGRAM Producer (0 fields, 1 top-level statement)"),
        "{text}"
    );
    assert!(
        text.contains("FB FB_EdgeCounter (3 fields, 2 top-level statements)"),
        "{text}"
    );
    fs::write(
        demo.0.join("src/Shared.st"),
        PRODUCER.replace(
            "PROGRAM Producer",
            "PROGRAM Producer\nVAR Entries : DINT; END_VAR\nEntries := Entries + 1;",
        ),
    )
    .unwrap();
    let result = demo.text_command().output().unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(
        text.contains("PROGRAM Producer (1 field, 2 top-level statements)"),
        "{text}"
    );
}

#[test]
fn changing_the_declaration_only_does_not_change_the_source_operation() {
    let demo = project();
    fs::write(
        demo.0.join("src/Shared.st"),
        PRODUCER.replace(":= 0", ":= 25"),
    )
    .unwrap();
    let report = demo.report();
    let app = &report["application"];
    assert_eq!(app["shared_dints"][0]["initial"], 25);
    let write = &body(app, "Producer")["statements"][0];
    assert_eq!(write["value"]["operation"]["value"], 7);
    let path = demo.0.join("src/Main.st");
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("Seen : DINT;", "Seen : DINT; SharedDint : DINT;");
    fs::write(path, text).unwrap();
    let report = demo.report();
    let main = body(&report["application"], "Main");
    assert_eq!(
        main["statements"][0]["value"]["operation"],
        json!({"op":"read","field":"SharedDint"})
    );
}

#[test]
fn unrepresented_global_storage_cannot_be_substituted_for_ordinary_storage() {
    let demo = project();
    for unsupported in [
        PRODUCER.replace("VAR_GLOBAL", "VAR_GLOBAL RETAIN"),
        PRODUCER.replace("SharedDint : DINT", "SharedDint AT %MD0 : DINT"),
    ] {
        fs::write(demo.0.join("src/Shared.st"), unsupported).unwrap();
        let report = demo.report();
        let app = &report["application"];
        assert_eq!(
            report["instance_layout"],
            json!({
                "status":"unsupported","field":"Zeta","reason":"unsupported_program"
            })
        );
        assert!(app.get("shared_dints").is_none());
        for program in ["Producer", "Main"] {
            let body = body(app, program);
            assert_eq!(body["status"], "unsupported", "{program}: {body}");
            assert!(body.get("statements").is_none());
        }
    }
}
