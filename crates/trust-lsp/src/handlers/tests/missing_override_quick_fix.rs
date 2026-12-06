//! The quick fix that inserts `OVERRIDE` (specification 14 §6.4.2; checklist G465). Under the IEC
//! rules a method of a class or function block that overrides a base method without `OVERRIDE` is
//! an error (IEC 61131-3 Ed.3 §6.6.5.5.3, §6.6.7.2.8; specification 04, rule 10 of section 3), and
//! the keyword's place is right before the method's name, after the access specifier and `FINAL`
//! or `ABSTRACT` (Table 48).

use super::*;
use tower_lsp::lsp_types as lsp;

/// The diagnostics of `uri`'s pulled full report.
fn pulled_diagnostics(state: &ServerState, uri: &lsp::Url) -> Vec<lsp::Diagnostic> {
    let result = document_diagnostic(
        state,
        lsp::DocumentDiagnosticParams {
            text_document: lsp::TextDocumentIdentifier { uri: uri.clone() },
            identifier: None,
            previous_result_id: None,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        },
    );
    match result {
        lsp::DocumentDiagnosticReportResult::Report(lsp::DocumentDiagnosticReport::Full(full)) => {
            full.full_document_diagnostic_report.items
        }
        other => panic!("{uri}: a full report, got {other:?}"),
    }
}

/// The messages of `diagnostics` that are errors, sorted.
fn error_messages(diagnostics: &[lsp::Diagnostic]) -> Vec<String> {
    let mut messages: Vec<String> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Some(lsp::DiagnosticSeverity::ERROR))
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    messages.sort();
    messages
}

/// The edits of the "Insert OVERRIDE" actions offered for `diagnostic`.
fn override_edits(
    state: &ServerState,
    uri: &lsp::Url,
    diagnostic: &lsp::Diagnostic,
) -> Vec<lsp::TextEdit> {
    let params = lsp::CodeActionParams {
        text_document: lsp::TextDocumentIdentifier { uri: uri.clone() },
        range: diagnostic.range,
        context: lsp::CodeActionContext {
            diagnostics: vec![diagnostic.clone()],
            only: None,
            trigger_kind: None,
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    };
    code_action(state, params)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|action| match action {
            lsp::CodeActionOrCommand::CodeAction(action) if action.title == "Insert OVERRIDE" => {
                Some(action)
            }
            _ => None,
        })
        .flat_map(|action| {
            let mut changes = action
                .edit
                .and_then(|edit| edit.changes)
                .expect("the action's changes");
            changes.remove(uri).expect("an edit of this document")
        })
        .collect()
}

/// `source` with `edits`, each of which inserts its text at its start, applied.
fn applied(source: &str, mut edits: Vec<lsp::TextEdit>) -> String {
    edits.sort_by_key(|edit| (edit.range.start.line, edit.range.start.character));
    let mut text = source.to_string();
    for edit in edits.iter().rev() {
        assert_eq!(edit.range.start, edit.range.end, "an insertion");
        let offset = super::lsp_utils::position_to_offset(&text, edit.range.start)
            .expect("an offset in the source") as usize;
        text.insert_str(offset, &edit.new_text);
    }
    text
}

const OVERRIDING: &str = "CLASS Base
METHOD PUBLIC Area : REAL
Area := 1.0;
END_METHOD
END_CLASS
CLASS Square EXTENDS Base
METHOD PUBLIC Area : REAL
Area := 4.0;
END_METHOD
END_CLASS
FUNCTION_BLOCK Motor
METHOD PUBLIC Start
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Pump EXTENDS Motor
METHOD PUBLIC FINAL Start
END_METHOD
END_FUNCTION_BLOCK
";

/// The IEC rules refuse `Square`'s `Area` and `Pump`'s `Start`, each of which overrides its base's
/// method without the keyword. Each error offers one quick fix, which inserts `OVERRIDE` before
/// the method's name: after `PUBLIC`, and after `FINAL` where the method has it. Applying both
/// leaves no error. Catches the fix missing for a block's method or a class's, the keyword put
/// before `FINAL` or the access specifier (a syntax error), and a fix offered twice.
#[test]
fn lsp_quick_fix_inserts_override_before_the_methods_name() {
    let state = ServerState::new();
    let uri = lsp::Url::parse("file:///overrides.st").expect("a uri");
    state.open_document(uri.clone(), 1, OVERRIDING.to_string());

    let diagnostics = pulled_diagnostics(&state, &uri);
    assert_eq!(
        error_messages(&diagnostics),
        vec![
            "method 'Area' overrides a base method and must use OVERRIDE".to_string(),
            "method 'Start' overrides a base method and must use OVERRIDE".to_string(),
        ]
    );
    let mut edits = Vec::new();
    for diagnostic in diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Some(lsp::DiagnosticSeverity::ERROR))
    {
        let offered = override_edits(&state, &uri, diagnostic);
        assert_eq!(offered.len(), 1, "one fix for: {}", diagnostic.message);
        edits.extend(offered);
    }

    let fixed = applied(OVERRIDING, edits);
    assert_eq!(
        fixed,
        "CLASS Base
METHOD PUBLIC Area : REAL
Area := 1.0;
END_METHOD
END_CLASS
CLASS Square EXTENDS Base
METHOD PUBLIC OVERRIDE Area : REAL
Area := 4.0;
END_METHOD
END_CLASS
FUNCTION_BLOCK Motor
METHOD PUBLIC Start
END_METHOD
END_FUNCTION_BLOCK
FUNCTION_BLOCK Pump EXTENDS Motor
METHOD PUBLIC FINAL OVERRIDE Start
END_METHOD
END_FUNCTION_BLOCK
"
    );
    state.open_document(uri.clone(), 2, fixed);
    assert_eq!(
        error_messages(&pulled_diagnostics(&state, &uri)),
        Vec::<String>::new()
    );
}

/// The quick fix answers only the missing keyword. An override whose signature differs from its
/// base's and an `ABSTRACT` method of a class that is not abstract get other E202 errors at the
/// method, and no `OVERRIDE` inserted; nor does a method that has the keyword already, when the
/// client still holds the error from before the fix. Catches a fix keyed on E202 alone (offered at
/// `Draw`), and a second `OVERRIDE` inserted (at `Area`).
#[test]
fn lsp_quick_fix_inserts_no_override_for_another_error_or_a_second_time() {
    let state = ServerState::new();
    let uri = lsp::Url::parse("file:///signature.st").expect("a uri");
    let source = "CLASS Base
METHOD PUBLIC Area : REAL
Area := 1.0;
END_METHOD
END_CLASS
CLASS Square EXTENDS Base
METHOD PUBLIC OVERRIDE Area : INT
Area := 4;
END_METHOD
END_CLASS
CLASS Plain
METHOD PUBLIC ABSTRACT Draw
END_METHOD
END_CLASS
";
    state.open_document(uri.clone(), 1, source.to_string());
    let diagnostics = pulled_diagnostics(&state, &uri);
    assert_eq!(
        error_messages(&diagnostics),
        vec![
            "abstract method requires an ABSTRACT class".to_string(),
            "method 'Area' does not match base signature".to_string(),
        ]
    );
    let errors: Vec<&lsp::Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Some(lsp::DiagnosticSeverity::ERROR))
        .collect();
    for error in &errors {
        assert_eq!(
            override_edits(&state, &uri, error),
            Vec::new(),
            "{}",
            error.message
        );
    }

    let signature = errors
        .iter()
        .find(|error| error.message.contains("signature"))
        .expect("the signature error");
    let stale = lsp::Diagnostic {
        message: "method 'Area' overrides a base method and must use OVERRIDE".to_string(),
        ..(*signature).clone()
    };
    assert_eq!(override_edits(&state, &uri, &stale), Vec::new());
}
