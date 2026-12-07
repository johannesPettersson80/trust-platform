use super::*;

pub(super) fn handle_language_route(
    mut request: tiny_http::Request,
    method: &Method,
    url: &str,
    ctx: &IdeRouteContext<'_>,
) -> IdeRouteOutcome {
    let ide_state = ctx.ide_state;

    if *method == Method::Post && url == "/api/ide/diagnostics" {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
        let payload: IdeDiagnosticsRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
                let _ = request.respond(response);
                return IdeRouteOutcome::Handled;
            }
        };
        match ide_state.diagnostics(
            session_token.as_str(),
            payload.path.as_str(),
            payload.content,
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/ide/hover" {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
        let payload: IdeHoverRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
                let _ = request.respond(response);
                return IdeRouteOutcome::Handled;
            }
        };
        let position = trust_wasm_analysis::Position {
            line: payload.position.line,
            character: payload.position.character,
        };
        match ide_state.hover(
            session_token.as_str(),
            payload.path.as_str(),
            payload.content,
            position,
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/ide/completion" {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
        let payload: IdeCompletionRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
                let _ = request.respond(response);
                return IdeRouteOutcome::Handled;
            }
        };
        let position = trust_wasm_analysis::Position {
            line: payload.position.line,
            character: payload.position.character,
        };
        match ide_state.completion(
            session_token.as_str(),
            payload.path.as_str(),
            payload.content,
            position,
            payload.limit,
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/ide/document-highlight" {
        return handle_document_highlight(request, ide_state);
    }
    if *method == Method::Post && url == "/api/ide/definition" {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
        let payload: IdeHoverRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
                let _ = request.respond(response);
                return IdeRouteOutcome::Handled;
            }
        };
        let position = trust_wasm_analysis::Position {
            line: payload.position.line,
            character: payload.position.character,
        };
        match ide_state.definition(
            session_token.as_str(),
            payload.path.as_str(),
            payload.content,
            position,
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/ide/references" {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
        let payload: IdeReferencesRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
                let _ = request.respond(response);
                return IdeRouteOutcome::Handled;
            }
        };
        let position = trust_wasm_analysis::Position {
            line: payload.position.line,
            character: payload.position.character,
        };
        match ide_state.references(
            session_token.as_str(),
            payload.path.as_str(),
            payload.content,
            position,
            payload.include_declaration.unwrap_or(true),
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/ide/rename" {
        return handle_rename(request, ctx);
    }
    if *method == Method::Get && url.starts_with("/api/ide/search") {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let query = query_value(url, "q").unwrap_or_default();
        let include = query_value(url, "include");
        let exclude = query_value(url, "exclude");
        let limit = parse_limit(url).unwrap_or(50).clamp(1, 500) as usize;
        match ide_state.workspace_search(
            session_token.as_str(),
            query.as_str(),
            include.as_deref(),
            exclude.as_deref(),
            limit,
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Get && url.starts_with("/api/ide/symbols") {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let query = query_value(url, "q").unwrap_or_default();
        let limit = parse_limit(url).unwrap_or(100).clamp(1, 1000) as usize;
        let path = query_value(url, "path");
        let result = if let Some(path) = path {
            ide_state.file_symbols(session_token.as_str(), path.as_str(), query.as_str(), limit)
        } else {
            ide_state.workspace_symbols(session_token.as_str(), query.as_str(), limit)
        };
        match result {
            Ok(items) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": items }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }
    if *method == Method::Post && url == "/api/ide/format" {
        let Some(session_token) = ide_session_token(&request) else {
            let response = Response::from_string(
                json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
            )
            .with_status_code(StatusCode(401));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        };
        let mut body = String::new();
        if request.as_reader().read_to_string(&mut body).is_err() {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
        let payload: IdeFormatRequest = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => {
                let response = Response::from_string(
                    json!({ "ok": false, "error": "invalid json" }).to_string(),
                )
                .with_status_code(StatusCode(400));
                let _ = request.respond(response);
                return IdeRouteOutcome::Handled;
            }
        };
        match ide_state.format_source(
            session_token.as_str(),
            payload.path.as_str(),
            payload.content,
        ) {
            Ok(result) => {
                let response =
                    Response::from_string(json!({ "ok": true, "result": result }).to_string())
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        );
                let _ = request.respond(response);
            }
            Err(error) => {
                let _ = request.respond(ide_error_response(error));
            }
        }
        return IdeRouteOutcome::Handled;
    }

    IdeRouteOutcome::NotHandled(request)
}

/// `POST /api/ide/document-highlight`: the places of the open file that name the symbol at the
/// cursor, each a read or a write (specification 11, 6.8.1e; checklist G505).
fn handle_document_highlight(
    mut request: tiny_http::Request,
    ide_state: &WebIdeState,
) -> IdeRouteOutcome {
    let Some(session_token) = ide_session_token(&request) else {
        let response = Response::from_string(
            json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
        )
        .with_status_code(StatusCode(401));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    };
    let mut body = String::new();
    if request.as_reader().read_to_string(&mut body).is_err() {
        let response =
            Response::from_string(json!({ "ok": false, "error": "invalid body" }).to_string())
                .with_status_code(StatusCode(400));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    }
    let payload: IdeDocumentHighlightRequest = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(_) => {
            let response =
                Response::from_string(json!({ "ok": false, "error": "invalid json" }).to_string())
                    .with_status_code(StatusCode(400));
            let _ = request.respond(response);
            return IdeRouteOutcome::Handled;
        }
    };
    let position = trust_wasm_analysis::Position {
        line: payload.position.line,
        character: payload.position.character,
    };
    match ide_state.document_highlight(
        session_token.as_str(),
        payload.path.as_str(),
        payload.content,
        position,
    ) {
        Ok(result) => {
            let response =
                Response::from_string(json!({ "ok": true, "result": result }).to_string())
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = request.respond(response);
        }
        Err(error) => {
            let _ = request.respond(ide_error_response(error));
        }
    }
    IdeRouteOutcome::Handled
}

/// `POST /api/ide/rename`: Rename symbol runs on the saved files, as a task does. It renames
/// nothing while an open tab holds other text than its file, then renames the symbol in every
/// source file of the project and writes each file that changes (specification 11, 6.8.1e;
/// checklist G505b). The session is checked before any file of the project is read.
fn handle_rename(mut request: tiny_http::Request, ctx: &IdeRouteContext<'_>) -> IdeRouteOutcome {
    let ide_state = ctx.ide_state;
    let Some(session_token) = ide_session_token(&request) else {
        let response = Response::from_string(
            json!({ "ok": false, "error": "missing X-Trust-Ide-Session" }).to_string(),
        )
        .with_status_code(StatusCode(401));
        let _ = request.respond(response);
        return IdeRouteOutcome::Handled;
    };
    // The body is read up to the 1 MiB of a JSON request (specification 11, 6.9.7), the unsaved
    // tabs' texts among it, as a task's request is.
    let payload: IdeRenameRequest = match read_json_body(&mut request, MAX_JSON_REQUEST_BYTES) {
        Ok(value) => value,
        Err(error) => {
            let _ = request.respond(json_body_error_response(error));
            return IdeRouteOutcome::Handled;
        }
    };
    if let Err(error) = ide_state.require_editor_session(session_token.as_str()) {
        let _ = request.respond(ide_error_response(error));
        return IdeRouteOutcome::Handled;
    }
    if let Some(project_root) = ide_state.active_project_root()
        && let Err(error) =
            ide_state.require_saved_tabs_for(&project_root, &payload.unsaved, "Rename symbol")
    {
        let _ = request.respond(ide_error_response(error));
        return IdeRouteOutcome::Handled;
    }
    let position = trust_wasm_analysis::Position {
        line: payload.position.line,
        character: payload.position.character,
    };
    match ide_state.rename_symbol(
        session_token.as_str(),
        payload.path.as_str(),
        position,
        payload.new_name.as_str(),
        ide_write_enabled(ctx.control_state),
    ) {
        Ok(result) => {
            let response =
                Response::from_string(json!({ "ok": true, "result": result }).to_string())
                    .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = request.respond(response);
        }
        Err(error) => {
            let _ = request.respond(ide_error_response(error));
        }
    }
    IdeRouteOutcome::Handled
}
