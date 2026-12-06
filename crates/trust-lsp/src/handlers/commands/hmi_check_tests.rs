/// Specification 39, §4.9: a popup's bindings are checked as a page's are.
#[test]
fn hmi_file_check_checks_a_popups_bindings() {
    let root = temp_dir("trustlsp-hmi-popup");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(root.join("src/main.st"), "PROGRAM Main\nVAR\n    Level : REAL;\nEND_VAR\nEND_PROGRAM\n").expect("write source");
    let root_uri = Url::from_directory_path(&root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
        workspace_folders: vec![root_uri],
        ..MockContext::default()
    };
    let text = "format = 1\ntitle = \"Level\"\nsize = [320, 200]\n\n[[object]]\nid = \"gone\"\ntype = \"value\"\nat = [0, 0]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"Main.Gone\"\n";
    let result = hmi_checks::check_value_with_context(&context, vec![json!({ "text": text, "file": "hmi/popups/level.toml" })]);
    assert_eq!(result["ok"], true, "{result}");
    let problems = result["problems"].as_array().expect("problems");
    assert_eq!(problems.len(), 1, "{result}");
    assert_eq!((&problems[0]["object"], &problems[0]["line"]), (&json!("gone"), &json!(12)), "{result}");
}

/// Specification 39, §12.2.3: a control that needs more than the runtime's write policy
/// allows is an error in the editor, on its binding's line.
#[test]
fn hmi_file_check_reports_controls_outside_the_write_policy() {
    let root = temp_dir("trustlsp-hmi-policy");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(
        root.join("src/main.st"),
        "PROGRAM Main\nVAR\n    Setpoint : REAL;\n    Valve : REAL;\nEND_VAR\nEND_PROGRAM\n",
    )
    .expect("write source");
    std::fs::write(
            root.join("runtime.toml"),
            "[[runtime.web.hmi.write]]\npath = \"Main.Setpoint\"\nrole = \"operator\"\nmin = 0.0\nmax = 120.0\n",
        )
        .expect("write runtime.toml");
    let root_uri = Url::from_directory_path(&root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(
            root_uri.clone(),
            test_project_config(root.to_string_lossy().as_ref(), "x86_64"),
        )],
        workspace_folders: vec![root_uri],
        ..MockContext::default()
    };
    let text = "format = 1\ntitle = \"Policy\"\n\n[[object]]\nid = \"sp\"\ntype = \"setpoint\"\nat = [0, 0]\nsize = [200, 48]\n\n[object.bind]\nvalue = { path = \"Main.Setpoint\", direction = \"read-write\" }\n\n[[object]]\nid = \"valve\"\ntype = \"setpoint\"\nat = [0, 60]\nsize = [200, 48]\n\n[object.bind]\nvalue = { path = \"Main.Valve\", direction = \"read-write\" }\n";
    let result = hmi_checks::check_value_with_context(
        &context,
        vec![json!({ "text": text, "file": "hmi/pages/policy.toml" })],
    );
    assert_eq!(result["ok"], true, "{result}");
    let problems = result["problems"].as_array().expect("problems");
    assert_eq!(problems.len(), 1, "{result}");
    assert_eq!(
        (
            &problems[0]["object"],
            &problems[0]["property"],
            &problems[0]["line"]
        ),
        (&json!("valve"), &json!("value"), &json!(20))
    );
    assert!(problems[0]["message"]
        .as_str()
        .is_some_and(|message| message.contains("write policy")));
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

    /// Specification 39, §16.2.1 and §16.4: the editor check builds the bundle from the project
    /// and lists its problems before anything is sent.
    #[test]
    fn hmi_bundle_builds_the_project_bundle_and_checks_it() {
        let root = temp_dir("trustlsp-hmi-bundle");
        std::fs::create_dir_all(root.join("src")).expect("create src dir");
        std::fs::create_dir_all(root.join("hmi/pages")).expect("create pages dir");
        std::fs::write(root.join("src/main.st"), "PROGRAM Main\nVAR\n    Level : REAL;\nEND_VAR\nEND_PROGRAM\n").expect("write source");
        std::fs::write(root.join("hmi/screen.toml"), "format = 1\nsize = [1280, 720]\ntheme = \"dark\"\nsymbols = \"flat\"\n").expect("screen");
        std::fs::write(
            root.join("hmi/pages/overview.toml"),
            "format = 1\ntitle = \"Overview\"\n\n[[object]]\nid = \"level\"\ntype = \"value\"\nat = [0, 0]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"Main.Gone\"\n",
        )
        .expect("page");
        let root_uri = Url::from_directory_path(&root).expect("root uri");
        let context = MockContext {
            workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
            workspace_folders: vec![root_uri.clone()],
            ..MockContext::default()
        };
        let result = hmi_checks::bundle_value_with_context(&context, vec![json!({ "root_uri": root_uri })]);
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["bundle"]["format"], 1, "{result}");
        assert!(result["bundle"]["files"]["hmi/pages/overview.toml"].is_string(), "{result}");
        assert_eq!(result["version"], result["bundle"]["version"], "{result}");
        let problems = result["problems"].as_array().expect("problems");
        assert_eq!(problems.len(), 1, "{result}");
        assert_eq!((&problems[0]["file"], &problems[0]["line"]), (&json!("hmi/pages/overview.toml"), &json!(11)));
        assert!(problems[0]["message"].as_str().is_some_and(|message| message.contains("Main.Gone")));
        std::fs::remove_dir_all(root).expect("remove temp dir");
    }

/// Specification 39, §8.7 item 1: a faceplate binds its fields, each checked as the field's kinds;
/// its other bindings are checked against the program, and a control bound to a field is checked
/// against the write policy only when the runtime knows its instance.
#[test]
fn hmi_file_check_checks_a_faceplates_field_bindings_by_their_kinds() {
    let root = temp_dir("trustlsp-hmi-faceplate");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(root.join("src/main.st"), "PROGRAM Main\nVAR\n    Level : REAL;\nEND_VAR\nEND_PROGRAM\n").expect("write source");
    let root_uri = Url::from_directory_path(&root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
        workspace_folders: vec![root_uri],
        ..MockContext::default()
    };
    let text = "format = 1\ntitle = \"Pump\"\nsize = [400, 300]\n\n[fields.Speed]\naccepts = [\"boolean\"]\n\n[fields.Start]\naccepts = [\"boolean\"]\n\n[[object]]\nid = \"speed\"\ntype = \"gauge\"\nat = [0, 0]\nsize = [160, 160]\n\n[object.bind]\nvalue = \"$Speed\"\n\n[[object]]\nid = \"start\"\ntype = \"switch\"\nat = [0, 200]\nsize = [96, 48]\n\n[object.bind]\nvalue = { path = \"$Start\", direction = \"read-write\" }\n\n[[object]]\nid = \"gone\"\ntype = \"value\"\nat = [200, 0]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"Main.Gone\"\n";
    for authoring in [false, true] {
    let result = hmi_checks::check_value_with_context(&context, vec![json!({ "text": text, "file": "hmi/panels/pump.toml", "authoring": authoring })]);
    assert_eq!(result["ok"], true, "{result}");
    let problems: Vec<(String, i64)> = result["problems"]
        .as_array()
        .expect("problems")
        .iter()
        .map(|problem| (problem["message"].as_str().unwrap_or_default().to_string(), problem["line"].as_i64().unwrap_or_default()))
        .collect();
    assert_eq!(problems.len(), 2, "{result}");
    assert_eq!(problems[0], ("the field `Speed` takes a boolean; a gauge's value needs a number".to_string(), 18));
    assert!(problems[1].0.contains("Main.Gone"), "{result}");
    }
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

/// Specification 39, §8.6: a pair is checked against the compiled program: a field whose member
/// the block does not have is an error at the field's line, and a block the program does not have
/// at the `block` line.
#[test]
fn hmi_file_check_checks_a_pair_against_the_program() {
    let root = temp_dir("trustlsp-hmi-pair");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::create_dir_all(root.join("hmi/panels")).expect("create faceplates dir");
    std::fs::write(
        root.join("src/main.st"),
        "FUNCTION_BLOCK Pump\nVAR_OUTPUT\n    Running : BOOL;\nEND_VAR\nEND_FUNCTION_BLOCK\n\nPROGRAM Main\nVAR\n    P101 : Pump;\nEND_VAR\n    P101();\nEND_PROGRAM\n",
    )
    .expect("write source");
    std::fs::write(
        root.join("hmi/panels/pump.toml"),
        "format = 1\ntitle = \"Pump\"\nsize = [400, 300]\n\n[fields.Running]\naccepts = [\"boolean\"]\n\n[fields.Speed]\naccepts = [\"number\"]\n",
    )
    .expect("write faceplate");
    let root_uri = Url::from_directory_path(&root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
        workspace_folders: vec![root_uri],
        ..MockContext::default()
    };
    let check = |text: &str| -> Vec<(String, i64)> {
        let result = hmi_checks::check_value_with_context(&context, vec![json!({ "text": text, "file": "hmi/pairs/pump.toml" })]);
        assert_eq!(result["ok"], true, "{result}");
        result["problems"]
            .as_array()
            .expect("problems")
            .iter()
            .map(|problem| (problem["message"].as_str().unwrap_or_default().to_string(), problem["line"].as_i64().unwrap_or_default()))
            .collect()
    };
    let pair = "format = 1\nblock = \"Pump\"\nfaceplate = \"pump\"\nsymbol = \"pump\"\n\n[fields]\nSpeed = \"Gone\"\n";
    assert_eq!(check(pair), vec![("`Pump` has no member `Gone`, which the faceplate's field `Speed` needs".to_string(), 7)]);
    let declared = hmi_checks::check_value_with_context(&context, vec![json!({"text":pair,"file":"hmi/pairs/pump.toml","authoring":true})]);
    assert_eq!(declared["ok"], true, "{declared}");
    assert_eq!(declared["problems"].as_array().unwrap().len(), 1, "{declared}");
    assert_eq!(declared["problems"][0]["line"], 7);
    assert!(declared["problems"][0]["message"].as_str().unwrap().contains("Gone"));
    let nowhere = pair.replace("block = \"Pump\"", "block = \"Nope\"");
    assert_eq!(check(&nowhere), vec![("the program has no function block or program `Nope`".to_string(), 2)]);
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

/// Specification 39, §7 items 2 and 6 (checklist G415): the editor's live check refuses a write
/// binding for the reason the runtime's check gives, in its words, and a property is a variable
/// only where the program keeps it as an alias, so the editor and `hmi check` list the same
/// problems for a page.
#[test]
fn hmi_live_check_answers_member_writes_as_the_runtime_check() {
    let root = temp_dir("trustlsp-hmi-member-writes");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(
        root.join("src/main.st"),
        "FUNCTION_BLOCK Pump\nVAR_OUTPUT\n    Running : BOOL;\nEND_VAR\nVAR PUBLIC\n    Enabled : BOOL;\nEND_VAR\nVAR PUBLIC CONSTANT\n    Fixed : BOOL := TRUE;\nEND_VAR\nPUBLIC PROPERTY Ready : BOOL\nGET\n    Ready := Enabled;\nEND_GET\nEND_PROPERTY\nPUBLIC PROPERTY Busy : BOOL\nGET\n    Busy := Running AND Enabled;\nEND_GET\nEND_PROPERTY\nPUBLIC PROPERTY Armed : BOOL\nGET\n    Armed := Enabled;\nEND_GET\nSET\n    Enabled := Armed;\nEND_SET\nEND_PROPERTY\nEND_FUNCTION_BLOCK\n\nPROGRAM Main\nVAR\n    P : Pump;\nEND_VAR\n    P();\nEND_PROGRAM\n",
    )
    .expect("write source");
    let members = ["Running", "Enabled", "Fixed", "Ready", "Busy", "Armed"];
    // Every write is in the write policy, so that only the bindings' own problems remain.
    let policy: String = members
        .iter()
        .map(|member| format!("[[runtime.web.hmi.write]]\npath = \"Main.P.{member}\"\nrole = \"operator\"\n\n"))
        .collect();
    std::fs::write(root.join("runtime.toml"), policy).expect("write runtime.toml");
    let root_uri = Url::from_directory_path(&root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
        workspace_folders: vec![root_uri],
        ..MockContext::default()
    };
    let mut page = "format = 1\ntitle = \"Pump\"\n".to_string();
    for (row, member) in members.iter().enumerate() {
        page.push_str(&format!(
            "\n[[object]]\nid = \"{}\"\ntype = \"switch\"\nat = [0, {}]\nsize = [160, 48]\n\n[object.bind]\nvalue = {{ path = \"Main.P.{member}\", direction = \"read-write\" }}\n",
            member.to_ascii_lowercase(),
            row * 60
        ));
    }
    let problems = |authoring: bool| -> Vec<(String, String)> {
        let result = hmi_checks::check_value_with_context(&context, vec![json!({ "text": page, "file": "hmi/pages/pump.toml", "authoring": authoring })]);
        assert_eq!(result["ok"], true, "{result}");
        result["problems"]
            .as_array()
            .expect("problems")
            .iter()
            .map(|problem| (problem["object"].as_str().unwrap_or_default().to_string(), problem["message"].as_str().unwrap_or_default().to_string()))
            .collect()
    };
    // By hand: an output and a constant cannot be written, nor a property whose GET returns a
    // variable without a SET that only assigns it; a property whose GET computes is no variable.
    // The block's own variable `Enabled` is written, and so is the property `Armed`, whose SET
    // only assigns it. Catches the editor's former "is read-only" for all six.
    let expected: Vec<(String, String)> = [
        ("running", "\"Main.P.Running\" is an output of Pump and cannot be written"),
        ("fixed", "\"Main.P.Fixed\" is a constant and cannot be written"),
        ("ready", "\"Main.P.Ready\" is a property the HMI can only read and cannot be written"),
        ("busy", "\"Main.P.Busy\" is not a variable of the program"),
    ]
    .into_iter()
    .map(|(object, message)| (object.to_string(), message.to_string()))
    .collect();
    assert_eq!(problems(true), expected, "the editor's live check");
    assert_eq!(problems(false), expected, "the runtime's check");
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

/// The problems that the editor's live check (`authoring`) or the runtime's check list for `page`
/// in the project at `root`, as (object, message).
fn page_problems(root: &std::path::Path, page: &str, authoring: bool) -> Vec<(String, String)> {
    let root_uri = Url::from_directory_path(root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
        workspace_folders: vec![root_uri],
        ..MockContext::default()
    };
    let result = hmi_checks::check_value_with_context(&context, vec![json!({ "text": page, "file": "hmi/pages/plant.toml", "authoring": authoring })]);
    assert_eq!(result["ok"], true, "{result}");
    result["problems"]
        .as_array()
        .expect("problems")
        .iter()
        .map(|problem| (problem["object"].as_str().unwrap_or_default().to_string(), problem["message"].as_str().unwrap_or_default().to_string()))
        .collect()
}

/// A page of `value` displays, one per (id, path).
fn value_page(bindings: &[(&str, &str)]) -> String {
    let mut page = "format = 1\ntitle = \"Plant\"\n".to_string();
    for (row, (id, path)) in bindings.iter().enumerate() {
        page.push_str(&format!("\n[[object]]\nid = \"{id}\"\ntype = \"value\"\nat = [0, {}]\nsize = [160, 48]\n\n[object.bind]\nvalue = \"{path}\"\n", row * 60));
    }
    page
}

/// Specification 39, §7 items 2 and 6 (checklist G458): the editor's live check names a member
/// whatever its access specifier, names no `VAR_EXTERNAL` member, and refuses a variable of a kind
/// the property does not take in the runtime's words, naming its type as the runtime does, so the
/// editor and `hmi check` list the same problems for a page.
#[test]
fn hmi_live_check_names_members_and_types_as_the_runtime_check() {
    let root = temp_dir("trustlsp-hmi-member-access");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(
        root.join("src/main.st"),
        "VAR_GLOBAL\n    Plant : INT;\nEND_VAR\n\nTYPE Recipe :\nSTRUCT\n    Speed : REAL;\nEND_STRUCT\nEND_TYPE\n\nFUNCTION_BLOCK Pump\nVAR\n    Hours : REAL;\nEND_VAR\nVAR PRIVATE\n    Wear : REAL;\nEND_VAR\nVAR_EXTERNAL\n    Plant : INT;\nEND_VAR\nEND_FUNCTION_BLOCK\n\nPROGRAM Main\nVAR\n    P : Pump;\n    Levels : ARRAY[1..3] OF REAL;\n    R : Recipe;\nEND_VAR\n    P();\nEND_PROGRAM\n",
    )
    .expect("write source");
    let page = value_page(&[
        ("hours", "Main.P.Hours"),
        ("wear", "Main.P.Wear"),
        ("plant", "Main.P.Plant"),
        ("levels", "Main.Levels"),
        ("recipe", "Main.R"),
        ("pump", "Main.P"),
    ]);
    // By hand: `Hours`, `PROTECTED` under the IEC rules, and the `PRIVATE` `Wear` are read as any
    // variable is (§7 item 2). `Plant` names the global, which `Pump` does not hold. A `value`
    // display's value takes a single value (the catalogue), so an array, a structure and an
    // instance are refused, each named as the runtime names its value: `ARRAY`, the structure's
    // type, `INSTANCE`. Catches the editor's former "not declared yet" for `Hours` and `Wear`, and
    // its "Main.Levels has incompatible type ARRAY[1..3] OF REAL".
    let expected: Vec<(String, String)> = [
        ("plant", "\"Main.P.Plant\" is not a variable of the program"),
        ("levels", "\"Main.Levels\" is ARRAY; a value's value needs a single value"),
        ("recipe", "\"Main.R\" is Recipe; a value's value needs a single value"),
        ("pump", "\"Main.P\" is INSTANCE; a value's value needs a single value"),
    ]
    .into_iter()
    .map(|(object, message)| (object.to_string(), message.to_string()))
    .collect();
    assert_eq!(page_problems(&root, &page, true), expected, "the editor's live check");
    assert_eq!(page_problems(&root, &page, false), expected, "the runtime's check");
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

/// Specification 39, §7 item 2 (checklist G469): a path names no in-out of an instance, which
/// refers to the variable that the instance's call passes, nor a field of one; the block's own
/// variable and the variables its call passes are named. The editor's live check and the
/// runtime's check refuse a binding to either in the same words, as deployment does. Catches both
/// checks taking `Main.V.Demand` as the `REAL` it is declared as while deployment, which reads the
/// running program, refused it as a reference, and the editor's "not declared yet" for a path
/// through an in-out.
#[test]
fn hmi_live_check_names_no_in_out_as_the_runtime_check() {
    let root = temp_dir("trustlsp-hmi-in-out");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(
        root.join("src/main.st"),
        "TYPE Point :\nSTRUCT\n    X : REAL;\nEND_STRUCT\nEND_TYPE\n\nFUNCTION_BLOCK Valve\nVAR_IN_OUT\n    Demand : REAL;\n    Feed : Point;\nEND_VAR\nVAR\n    Open : BOOL;\nEND_VAR\n    Open := Demand > Feed.X;\nEND_FUNCTION_BLOCK\n\nPROGRAM Main\nVAR\n    V : Valve;\n    Level : REAL;\n    Where : Point;\nEND_VAR\n    V(Demand := Level, Feed := Where);\nEND_PROGRAM\n",
    )
    .expect("write source");
    let page = value_page(&[
        ("demand", "Main.V.Demand"),
        ("feed", "Main.V.Feed.X"),
        ("open", "Main.V.Open"),
        ("level", "Main.Level"),
        ("where", "Main.Where.X"),
    ]);
    // By hand: `Demand` and `Feed` are the block's in-outs, so neither they nor `Feed.X` name a
    // variable (§7 item 2); `Open` is the block's own `BOOL`, and `Level` and `Where.X`, the
    // variables the call passes, are `REAL`s, each a single value, as a `value` display's value
    // takes (the catalogue).
    let expected: Vec<(String, String)> = [
        ("demand", "\"Main.V.Demand\" is not a variable of the program"),
        ("feed", "\"Main.V.Feed.X\" is not a variable of the program"),
    ]
    .into_iter()
    .map(|(object, message)| (object.to_string(), message.to_string()))
    .collect();
    assert_eq!(page_problems(&root, &page, true), expected, "the editor's live check");
    assert_eq!(page_problems(&root, &page, false), expected, "the runtime's check");
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

/// Specification 39, §7 item 6, and specification 14 §6.6.2 (checklist G458): the editor reads
/// the declarations under the project's `vendor_profile`, as its build does. Under the CODESYS
/// rules a method without an access specifier is `PUBLIC` (docs/IEC_DEVIATIONS.md DEV-028), so a
/// button's command to it is taken. Catches the editor's former reading under the IEC rules,
/// which made the method `PROTECTED` and refused the command with "Choose an instance exposing
/// public I_Start.Start" while the runtime's check took it.
#[test]
fn hmi_live_check_reads_a_method_command_under_the_projects_profile() {
    let root = temp_dir("trustlsp-hmi-codesys-command");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(root.join("trust-lsp.toml"), "[project]\nvendor_profile = \"codesys\"\n").expect("write trust-lsp.toml");
    std::fs::write(
        root.join("src/main.st"),
        "INTERFACE I_Start\nMETHOD Start : BOOL\nEND_METHOD\nEND_INTERFACE\n\nFUNCTION_BLOCK Pump IMPLEMENTS I_Start\nMETHOD Start : BOOL\n    Start := TRUE;\nEND_METHOD\nEND_FUNCTION_BLOCK\n\nPROGRAM Main\nVAR\n    P : Pump;\nEND_VAR\n    P();\nEND_PROGRAM\n",
    )
    .expect("write source");
    let page = "format = 1\ntitle = \"Pump\"\n\n[[object]]\nid = \"start\"\ntype = \"button\"\nat = [0, 0]\nsize = [100, 40]\n\n[object.command]\ninterface = \"I_Start\"\nmethod = \"Start\"\ninstance = \"Main.P\"\n";
    assert_eq!(page_problems(&root, page, true), Vec::new(), "the editor's live check");
    assert_eq!(page_problems(&root, page, false), Vec::new(), "the runtime's check");
    std::fs::remove_dir_all(root).expect("remove temp dir");
}

/// Specification 39 §7 item 1 and specification 10 §4.8 (checklist G475): the editor's variable
/// picker and Tags list no variable marked `{attribute 'hide'}`, nor a `VAR` local of a block
/// marked `{attribute 'hide_all_locals'}`, as the runtime's tree leaves them out, and a binding
/// that names one still binds: the editor's live check and the runtime's check take it, and the
/// quality warnings read it. Catches the editor's list that offered `gHidden`, `Main.secret`,
/// `Main.fb.inHidden`, `Main.fb.hidden` and `Main.priv.inside`, and a fix that took them out of the
/// declarations the checks read, which would refuse each binding as "not a variable of the
/// program" and drop the unit warning of `Main.secret`.
#[test]
fn hmi_editor_lists_no_hidden_variable_and_a_binding_still_names_one() {
    let root = temp_dir("trustlsp-hmi-hidden");
    std::fs::create_dir_all(root.join("src")).expect("create src dir");
    std::fs::write(
        root.join("src/main.st"),
        "VAR_GLOBAL\n    gShown : DINT := 1;\n    {attribute 'hide'}\n    gHidden : DINT := 2;\nEND_VAR\n\nFUNCTION_BLOCK FB_Hide\nVAR_INPUT\n    inShown : INT;\n    {attribute 'hide'}\n    inHidden : INT;\nEND_VAR\nVAR_OUTPUT\n    outCopy : INT;\nEND_VAR\nVAR\n    shown : INT := 3;\n    {attribute 'hide'}\n    hidden : INT := 4;\nEND_VAR\noutCopy := hidden;\nEND_FUNCTION_BLOCK\n\n{attribute 'hide_all_locals'}\nFUNCTION_BLOCK FB_Private\nVAR_INPUT\n    visibleIn : INT;\nEND_VAR\nVAR\n    inside : INT := 5;\nEND_VAR\ninside := inside + visibleIn;\nEND_FUNCTION_BLOCK\n\nPROGRAM Main\nVAR\n    fb : FB_Hide;\n    priv : FB_Private;\n    count : DINT := 0;\n    {attribute 'hide'}\n    secret : REAL := 7.5;\nEND_VAR\ncount := count + 1;\nfb();\npriv();\nEND_PROGRAM\n",
    )
    .expect("write source");
    let root_uri = Url::from_directory_path(&root).expect("root uri");
    let context = MockContext {
        workspace_configs: vec![(root_uri.clone(), test_project_config(root.to_string_lossy().as_ref(), "x86_64"))],
        workspace_folders: vec![root_uri.clone()],
        ..MockContext::default()
    };
    fn paths(nodes: &Value, out: &mut Vec<String>) {
        for node in nodes.as_array().into_iter().flatten() {
            out.push(node["path"].as_str().unwrap_or_default().to_string());
            paths(&node["children"], out);
        }
    }
    let listed = |answer: Option<Value>| -> Vec<String> {
        let answer = answer.expect("an answer");
        assert_eq!(answer["ok"], true, "{answer}");
        let mut out = Vec::new();
        paths(&answer["variables"], &mut out);
        out.sort();
        out
    };
    // By hand: the shown global, the program, its two blocks, `count`, and each block's members
    // that no attribute hides: `FB_Hide`'s `inShown`, `outCopy` and `shown`, and `FB_Private`'s
    // input `visibleIn`, which `hide_all_locals` does not hide, as it hides `VAR` locals only.
    let mut expected: Vec<String> = [
        "gShown",
        "Main",
        "Main.fb",
        "Main.fb.inShown",
        "Main.fb.outCopy",
        "Main.fb.shown",
        "Main.priv",
        "Main.priv.visibleIn",
        "Main.count",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    expected.sort();
    assert_eq!(
        listed(hmi_bindings_value_with_context(&context, vec![json!({ "authoring": true })])),
        expected,
        "the editor's picker and Tags"
    );
    assert_eq!(listed(hmi_bindings_value_with_context(&context, vec![])), expected, "the runtime's tree");
    // By hand: each hidden variable is a single value, as a `value` display's value takes.
    let page = value_page(&[
        ("gHidden", "gHidden"),
        ("secret", "Main.secret"),
        ("inHidden", "Main.fb.inHidden"),
        ("hidden", "Main.fb.hidden"),
        ("inside", "Main.priv.inside"),
    ]);
    assert_eq!(page_problems(&root, &page, true), Vec::new(), "the editor's live check");
    assert_eq!(page_problems(&root, &page, false), Vec::new(), "the runtime's check");
    // By hand (§14.1): a number bound to a REAL without a unit is warned of, here the hidden
    // `Main.secret`, named by the object's id, as it has no label.
    let quality = hmi_quality::quality_value(
        &context,
        vec![json!({
            "root_uri": root_uri.to_string(),
            "page": { "objects": [{ "id": "secret", "type": "value", "size": [160, 48], "bind": { "value": { "path": "Main.secret" } } }], "cuts": [] },
        })],
    );
    assert_eq!(quality["ok"], true, "{quality}");
    let units: Vec<&Value> = quality["objects"]
        .as_array()
        .expect("object warnings")
        .iter()
        .filter(|warning| warning["kind"] == "unit")
        .collect();
    assert_eq!(
        units,
        [&json!({ "kind": "unit", "object": "secret", "message": "secret shows a REAL value without a unit. Add its unit, or choose No unit if the number has none." })],
        "{quality}"
    );
    std::fs::remove_dir_all(root).expect("remove temp dir");
}
