/// Whether `line` opens a `TYPE` block that the export reads: the keyword alone on its line, a
/// comment after it aside. The POU pass warns about each type whose name the export does not
/// take (specification 14 Appendix C).
fn opens_type_block(line: &str) -> bool {
    without_comments(line).trim().eq_ignore_ascii_case("TYPE")
}

/// `line` without its comments, outside string literals: each `(* ... *)` that closes on the
/// line, and a `//` comment, or a `(*` that does not close on it, to its end. A block comment over
/// several lines is not read; the POU pass warns about a type whose name it hides.
fn without_comments(line: &str) -> String {
    let mut kept = String::with_capacity(line.len());
    let mut quote = None;
    let mut characters = line.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if let Some(open) = quote {
            if character == open {
                quote = None;
            }
            kept.push(character);
            continue;
        }
        match character {
            '\'' | '"' => {
                quote = Some(character);
                kept.push(character);
            }
            '/' if line[index + 1..].starts_with('/') => break,
            '(' if line[index + 1..].starts_with('*') => {
                let Some(close) = line[index + 2..].find("*)") else {
                    break;
                };
                let resume = index + 2 + close + 2;
                while characters.next_if(|(next, _)| *next < resume).is_some() {}
                kept.push(' ');
            }
            _ => kept.push(character),
        }
    }
    kept
}

/// Whether the trimmed `line` ends a `TYPE` block after a declaration on the same line, as in
/// `A : INT; END_TYPE`, which the export does not read.
fn ends_type_block_after_declaration(line: &str) -> bool {
    let upper = line.to_ascii_uppercase();
    upper.len() > "END_TYPE".len()
        && upper.ends_with("END_TYPE")
        && upper[..upper.len() - "END_TYPE".len()]
            .ends_with(|character: char| character.is_whitespace() || character == ';')
}

fn extract_data_type_declarations(source: &LoadedSource) -> (Vec<DataTypeDecl>, Vec<String>) {
    let mut declarations = Vec::new();
    let mut warnings = Vec::new();
    let lines = source.text.lines().collect::<Vec<_>>();
    let mut line_index = 0usize;

    while line_index < lines.len() {
        if !opens_type_block(lines[line_index]) {
            line_index += 1;
            continue;
        }

        line_index += 1;
        let mut declaration_text = String::new();
        let mut declaration_start_line = line_index + 1;
        let mut struct_depth = 0usize;

        while line_index < lines.len() {
            let raw_line = without_comments(lines[line_index]);
            let trimmed = raw_line.trim();

            // A declaration that the block's end follows on its line is not read; the POU pass
            // warns about its name.
            if ends_type_block_after_declaration(trimmed) {
                declaration_text.clear();
                break;
            }

            if trimmed.eq_ignore_ascii_case("END_TYPE") {
                if !declaration_text.trim().is_empty() {
                    warnings.push(format!(
                        "{}:{} unfinished TYPE declaration skipped during PLCopen export",
                        source.path.display(),
                        declaration_start_line
                    ));
                }
                break;
            }

            if trimmed.is_empty() {
                line_index += 1;
                continue;
            }

            if declaration_text.trim().is_empty() {
                declaration_start_line = line_index + 1;
            }

            if !declaration_text.is_empty() {
                declaration_text.push('\n');
            }
            declaration_text.push_str(raw_line.trim_end());

            let upper = trimmed.to_ascii_uppercase();
            if upper.contains(": STRUCT") || upper == "STRUCT" {
                struct_depth = struct_depth.saturating_add(1);
            }
            if upper.contains("END_STRUCT") {
                struct_depth = struct_depth.saturating_sub(1);
            }

            if struct_depth == 0 && trimmed.ends_with(';') {
                if let Some((name, type_expr)) = parse_type_declaration_text(&declaration_text) {
                    declarations.push(DataTypeDecl {
                        name,
                        type_expr,
                        source: source.path.display().to_string(),
                        line: declaration_start_line,
                    });
                } else {
                    warnings.push(format!(
                        "{}:{} unsupported TYPE declaration skipped during PLCopen export",
                        source.path.display(),
                        declaration_start_line
                    ));
                }
                declaration_text.clear();
            }

            line_index += 1;
        }

        line_index += 1;
    }

    (declarations, warnings)
}

fn parse_type_declaration_text(text: &str) -> Option<(String, String)> {
    let trimmed = text.trim();
    let colon = trimmed.find(':')?;
    let name = trimmed[..colon].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let mut expr = trimmed[colon + 1..].trim().to_string();
    if expr.ends_with(';') {
        expr.pop();
    }
    let expr = expr.trim().to_string();
    if expr.is_empty() {
        None
    } else {
        Some((name, expr))
    }
}
