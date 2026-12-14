// A socket block's literal address that the project's `runtime.toml` does not allow, at its call
// (specification 49 §8 item 5): the warning that `trust-runtime build` gives, in its words and with
// its code. The lists are those of the `runtime.toml` in the nearest folder above the file that
// holds one, read as the file is saved, as the build and the runtime read it. The file's own calls
// are checked as it is open, with the declarations of the files its project sees.

/// The socket blocks' warnings of an ST file, each at its call.
fn socket_literal_diagnostics(
    state: &ServerState,
    uri: &Url,
    content: &str,
    file_id: FileId,
) -> Vec<Diagnostic> {
    use trust_hir::db::SemanticDatabase;
    use trust_runtime::socket_literals::{allow_list, warnings, SocketFile, CODE};

    let Some(path) = uri_to_path(uri) else {
        return Vec::new();
    };
    let Some(project) = path
        .ancestors()
        .skip(1)
        .find(|folder| folder.join("runtime.toml").is_file())
    else {
        return Vec::new();
    };
    let Some(allow) = allow_list(project) else {
        return Vec::new();
    };
    let found = state.with_database(|db| {
        // The trees of the files the file's project sees, as its analysis reads them.
        let roots = db.project_syntax(file_id);
        let analysis = db.analyze(file_id);
        let files: Vec<SocketFile<'_>> = roots
            .iter()
            .map(|(id, root)| SocketFile {
                name: "",
                id: *id,
                root,
                analysis: (*id == file_id).then_some(analysis.as_ref()),
            })
            .collect();
        warnings(&allow, &files)
    });
    found
        .into_iter()
        .map(|warning| Diagnostic {
            range: Range::new(
                offset_to_position(content, warning.range.start().into()),
                offset_to_position(content, warning.range.end().into()),
            ),
            severity: Some(DiagnosticSeverity::WARNING),
            code: Some(NumberOrString::String(CODE.to_string())),
            source: Some("truST".to_string()),
            message: warning.message,
            ..Default::default()
        })
        .collect()
}
