use super::*;

#[test]
fn lsp_code_action_adds_openot_logging_by_declared_type() {
    let source = r#"
TYPE E_Step : (Idle := 0, Filling := 1) END_TYPE

PROGRAM Main
VAR
    Step : E_Step;
    Level : REAL;
    BatchCount : DINT;
    LongLevel : LREAL;
    LongCount : ULINT;
    HighPhAlarm : BOOL;
END_VAR
END_PROGRAM
"#;
    let state = ServerState::new();
    let uri = tower_lsp::lsp_types::Url::parse("file:///openot-actions.st").unwrap();
    state.open_document(uri.clone(), 1, source.to_string());

    let step_edits = openot_action_edits(&state, &uri, source, "Step : E_Step;");
    assert!(
        step_edits.iter().any(|(title, text)| {
            title == "Add OpenOT logging"
                && text.contains("{attribute 'oot' := 'state', 'category' := 'process'}")
        }),
        "{step_edits:?}"
    );

    let level_edits = openot_action_edits(&state, &uri, source, "Level :");
    assert!(
        level_edits.iter().any(|(title, text)| {
            title == "Add OpenOT logging" && text.contains("{attribute 'oot' := 'value'}")
        }),
        "{level_edits:?}"
    );

    let count_edits = openot_action_edits(&state, &uri, source, "BatchCount :");
    assert!(
        count_edits.iter().any(|(title, text)| {
            title == "Add OpenOT logging"
                && text.contains("{attribute 'oot' := 'value'}")
                && !text.contains("unit")
                && !text.contains("deadband")
        }),
        "{count_edits:?}"
    );

    let long_level_edits = openot_action_edits(&state, &uri, source, "LongLevel :");
    assert!(
        long_level_edits
            .iter()
            .any(|(title, text)| title == "Add OpenOT logging" && text.contains("'value'")),
        "{long_level_edits:?}"
    );

    let long_count_edits = openot_action_edits(&state, &uri, source, "LongCount :");
    assert!(
        long_count_edits
            .iter()
            .any(|(title, text)| title == "Add OpenOT logging" && text.contains("'value'")),
        "{long_count_edits:?}"
    );

    let bool_edits = openot_action_edits(&state, &uri, source, "HighPhAlarm :");
    assert!(
        bool_edits.iter().any(|(title, text)| {
            title == "Add OpenOT logging as alarm"
                && text.contains("{attribute 'oot' := 'alarm'}")
                && !text.contains("class")
                && !text.contains("severity")
        }),
        "{bool_edits:?}"
    );
    assert!(
        bool_edits.iter().any(|(title, text)| {
            title == "Add OpenOT logging as message"
                && text.contains("{attribute 'oot' := 'message'}")
                && !text.contains("template")
        }),
        "{bool_edits:?}"
    );
}

fn openot_action_edits(
    state: &ServerState,
    uri: &tower_lsp::lsp_types::Url,
    source: &str,
    needle: &str,
) -> Vec<(String, String)> {
    let position = position_at(source, needle);
    let params = tower_lsp::lsp_types::CodeActionParams {
        text_document: tower_lsp::lsp_types::TextDocumentIdentifier { uri: uri.clone() },
        range: tower_lsp::lsp_types::Range {
            start: position,
            end: position,
        },
        context: tower_lsp::lsp_types::CodeActionContext {
            diagnostics: Vec::new(),
            only: None,
            trigger_kind: None,
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };

    let actions = code_action(state, params).expect("code actions");
    actions
        .into_iter()
        .filter_map(|action| match action {
            tower_lsp::lsp_types::CodeActionOrCommand::CodeAction(action) => {
                let edit_text = action
                    .edit
                    .and_then(|edit| edit.changes)
                    .into_iter()
                    .flat_map(|changes| changes.into_values())
                    .flatten()
                    .map(|edit| edit.new_text)
                    .collect::<Vec<_>>()
                    .join("");
                Some((action.title, edit_text))
            }
            tower_lsp::lsp_types::CodeActionOrCommand::Command(_) => None,
        })
        .collect()
}

#[test]
fn lsp_code_action_namespace_disambiguation() {
    let source = r#"
NAMESPACE LibA
FUNCTION Foo : INT
END_FUNCTION
END_NAMESPACE

NAMESPACE LibB
FUNCTION Foo : INT
END_FUNCTION
END_NAMESPACE

PROGRAM Main
    USING LibA;
    USING LibB;
    VAR
        x : INT;
    END_VAR
    x := Foo();
END_PROGRAM
"#;
    let state = ServerState::new();
    let uri = tower_lsp::lsp_types::Url::parse("file:///test.st").unwrap();
    state.open_document(uri.clone(), 1, source.to_string());

    let start = position_at(source, "Foo()");
    let end =
        super::lsp_utils::offset_to_position(source, (source.find("Foo()").unwrap() + 3) as u32);

    let diagnostic = tower_lsp::lsp_types::Diagnostic {
        range: tower_lsp::lsp_types::Range { start, end },
        severity: Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR),
        code: Some(tower_lsp::lsp_types::NumberOrString::String(
            "E105".to_string(),
        )),
        source: Some("truST".to_string()),
        message: "ambiguous reference to 'Foo'; qualify the name".to_string(),
        ..Default::default()
    };

    let params = tower_lsp::lsp_types::CodeActionParams {
        text_document: tower_lsp::lsp_types::TextDocumentIdentifier { uri: uri.clone() },
        range: diagnostic.range,
        context: tower_lsp::lsp_types::CodeActionContext {
            diagnostics: vec![diagnostic],
            only: None,
            trigger_kind: None,
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };

    let actions = code_action(&state, params).expect("code actions");
    let mut titles = actions
        .iter()
        .filter_map(|action| match action {
            tower_lsp::lsp_types::CodeActionOrCommand::CodeAction(code_action) => {
                Some(code_action.title.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    titles.sort();
    assert!(
        titles.iter().any(|title| title.contains("LibA.Foo")),
        "expected LibA qualification quick fix"
    );
    assert!(
        titles.iter().any(|title| title.contains("LibB.Foo")),
        "expected LibB qualification quick fix"
    );
}

#[test]
fn lsp_code_action_namespace_disambiguation_project_using() {
    let lib_a = r#"
NAMESPACE LibA
FUNCTION Foo : INT
END_FUNCTION
END_NAMESPACE
"#;
    let lib_b = r#"
NAMESPACE LibB
FUNCTION Foo : INT
END_FUNCTION
END_NAMESPACE
"#;
    let main = r#"
USING LibA;
USING LibB;

PROGRAM Main
    VAR
        x : INT;
    END_VAR
    x := Foo();
END_PROGRAM
"#;
    let state = ServerState::new();
    let lib_a_uri = tower_lsp::lsp_types::Url::parse("file:///liba.st").unwrap();
    let lib_b_uri = tower_lsp::lsp_types::Url::parse("file:///libb.st").unwrap();
    let main_uri = tower_lsp::lsp_types::Url::parse("file:///main.st").unwrap();
    state.open_document(lib_a_uri, 1, lib_a.to_string());
    state.open_document(lib_b_uri, 1, lib_b.to_string());
    state.open_document(main_uri.clone(), 1, main.to_string());

    let start = position_at(main, "Foo()");
    let end = super::lsp_utils::offset_to_position(main, (main.find("Foo()").unwrap() + 3) as u32);

    let diagnostic = tower_lsp::lsp_types::Diagnostic {
        range: tower_lsp::lsp_types::Range { start, end },
        severity: Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR),
        code: Some(tower_lsp::lsp_types::NumberOrString::String(
            "E105".to_string(),
        )),
        source: Some("truST".to_string()),
        message: "ambiguous reference to 'Foo'; qualify the name".to_string(),
        ..Default::default()
    };

    let params = tower_lsp::lsp_types::CodeActionParams {
        text_document: tower_lsp::lsp_types::TextDocumentIdentifier { uri: main_uri },
        range: diagnostic.range,
        context: tower_lsp::lsp_types::CodeActionContext {
            diagnostics: vec![diagnostic],
            only: None,
            trigger_kind: None,
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };

    let actions = code_action(&state, params).expect("code actions");
    let mut titles = actions
        .iter()
        .filter_map(|action| match action {
            tower_lsp::lsp_types::CodeActionOrCommand::CodeAction(code_action) => {
                Some(code_action.title.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    titles.sort();
    assert!(
        titles.iter().any(|title| title.contains("LibA.Foo")),
        "expected LibA qualification quick fix"
    );
    assert!(
        titles.iter().any(|title| title.contains("LibB.Foo")),
        "expected LibB qualification quick fix"
    );
}

/// The source after the "Insert missing END_*" quick fix of the server's own diagnostic `expected`,
/// and that diagnostic's start, for `source` in a document of its own.
fn end_quick_fix(source: &str, expected: &str) -> (tower_lsp::lsp_types::Position, String) {
    let state = ServerState::new();
    let uri = tower_lsp::lsp_types::Url::parse("file:///missing-end.st").unwrap();
    state.open_document(uri.clone(), 1, source.to_string());
    let report = document_diagnostic(
        &state,
        tower_lsp::lsp_types::DocumentDiagnosticParams {
            text_document: tower_lsp::lsp_types::TextDocumentIdentifier { uri: uri.clone() },
            identifier: None,
            previous_result_id: None,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    );
    let tower_lsp::lsp_types::DocumentDiagnosticReportResult::Report(
        tower_lsp::lsp_types::DocumentDiagnosticReport::Full(full),
    ) = report
    else {
        panic!("expected a full diagnostic report");
    };
    let diagnostic = full
        .full_document_diagnostic_report
        .items
        .into_iter()
        .find(|diagnostic| diagnostic.message == expected)
        .unwrap_or_else(|| panic!("no diagnostic '{expected}'"));
    let start = diagnostic.range.start;
    let actions = code_action(
        &state,
        tower_lsp::lsp_types::CodeActionParams {
            text_document: tower_lsp::lsp_types::TextDocumentIdentifier { uri },
            range: diagnostic.range,
            context: tower_lsp::lsp_types::CodeActionContext {
                diagnostics: vec![diagnostic],
                only: None,
                trigger_kind: None,
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    )
    .expect("code actions");
    let edit = actions
        .iter()
        .find_map(|action| match action {
            tower_lsp::lsp_types::CodeActionOrCommand::CodeAction(action)
                if action.title == "Insert missing END_*" =>
            {
                action
                    .edit
                    .as_ref()
                    .and_then(|edit| edit.changes.as_ref())
                    .and_then(|changes| changes.values().next())
                    .and_then(|edits| edits.first())
                    .cloned()
            }
            _ => None,
        })
        .expect("the quick fix that inserts the END keyword");
    let at = |position| {
        super::lsp_utils::position_to_offset(source, position).expect("a position in the text")
            as usize
    };
    let (from, to) = (at(edit.range.start), at(edit.range.end));
    (
        start,
        format!("{}{}{}", &source[..from], edit.new_text, &source[to..]),
    )
}

#[test]
fn lsp_code_action_inserts_a_missing_end_at_the_end_of_the_text() {
    // Specification 14 §6.2.1 and §6.4.2: a block left open at the end of the text has its error at
    // the end of the text, and the quick fix puts the END keyword on a line of its own after the
    // last line, indented as the line that opens the block, on a new line when the last line holds
    // code. Wrong behaviour: the error lies at the file's start (line 0, character 0), so the fix
    // writes END_PROGRAM above PROGRAM; the keyword is written before the last line's code; or it
    // takes the indent of the last line instead of its block's.
    let (start, fixed) = end_quick_fix("PROGRAM Pump\n    x := 1;\n", "expected END_PROGRAM");
    assert_eq!((start.line, start.character), (2, 0));
    assert_eq!(fixed, "PROGRAM Pump\n    x := 1;\nEND_PROGRAM\n");

    let (start, fixed) = end_quick_fix("PROGRAM Pump\n    x := 1;", "expected END_PROGRAM");
    assert_eq!((start.line, start.character), (1, 11));
    assert_eq!(fixed, "PROGRAM Pump\n    x := 1;\nEND_PROGRAM");

    let source = "PROGRAM Pump\n    IF x THEN\n        y := 1;";
    let (start, fixed) = end_quick_fix(source, "expected END_IF");
    assert_eq!((start.line, start.character), (2, 15));
    assert_eq!(
        fixed,
        "PROGRAM Pump\n    IF x THEN\n        y := 1;\n    END_IF"
    );

    // Two blocks left open: the fix closes the inner one, indented as its own `IF` line. Its node
    // starts with the end of the outer `THEN` line, which a fix that read the node's first line
    // would take as the block's opening line.
    let source = "PROGRAM Pump\n    IF x THEN\n        IF y THEN\n            z := 1;";
    let (start, fixed) = end_quick_fix(source, "expected END_IF");
    assert_eq!((start.line, start.character), (3, 19));
    assert_eq!(
        fixed,
        "PROGRAM Pump\n    IF x THEN\n        IF y THEN\n            z := 1;\n        END_IF"
    );
}
