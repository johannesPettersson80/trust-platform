//! The front of the build (specification 44 §3, steps 1 and 2): the project's sources checked by
//! trust-hir and lowered to their declarations, with each source's syntax tree and what type
//! checking learned of its expressions, which the generator reads the statements from.

use std::collections::HashMap;
use std::sync::Arc;

use smol_str::SmolStr;
use trust_hir::db::{FileAnalysis, FileId, SemanticDatabase};
use trust_hir::SymbolId;
use trust_hir::TypeId;
use trust_runtime_core::sockets::SocketAllowList;
use trust_syntax::syntax::SyntaxNode;

use super::NativeError;
use crate::harness::{
    lower_application_and_frontend, LoweredApplication, SourceDiagnostic, SourceFile,
};
use crate::io::IoAddress;
use crate::socket_literals::{self, SocketFile};
use crate::stdlib::conversions::ConversionProfile;

/// One source file.
pub(super) struct Source {
    /// The file's label: its path, or `file_<n>` without one.
    pub(super) label: String,
    /// The file's id in the analysis, by which a symbol names the file that declares it.
    pub(super) file_id: FileId,
    /// The syntax tree.
    pub(super) root: SyntaxNode,
    /// What type checking learned of the file's expressions.
    pub(super) analysis: Arc<FileAnalysis>,
    /// The byte offset where each line starts.
    line_starts: Vec<u32>,
}

impl Source {
    /// The 1-based line and byte column of byte `offset`, as `LINE_TABLE` counts them
    /// (specification 12 §6.13), so that one resolver answers alike for both (specification 44
    /// §13.1).
    pub(super) fn position(&self, offset: u32) -> (u32, u32) {
        let line = match self.line_starts.binary_search(&offset) {
            Ok(line) => line,
            Err(next) => next.saturating_sub(1),
        };
        let start = self.line_starts.get(line).copied().unwrap_or(0);
        let column = offset.saturating_sub(start);
        (
            u32::try_from(line + 1).unwrap_or(u32::MAX),
            column.saturating_add(1),
        )
    }

    /// The type trust-hir gave the expression `node`.
    pub(super) fn type_of(&self, node: &SyntaxNode) -> Option<TypeId> {
        let range = node.text_range();
        self.analysis
            .expression_types
            .get(&(u32::from(range.start()), u32::from(range.end())))
            .copied()
            .filter(|ty| *ty != TypeId::UNKNOWN)
    }

    /// The symbol trust-hir resolved `node` to: a name, a member, a callee, or the POU whose
    /// parameters a call binds.
    pub(super) fn symbol_of(&self, node: &SyntaxNode) -> Option<SymbolId> {
        let range = node.text_range();
        self.analysis
            .resolved_symbols
            .get(&(u32::from(range.start()), u32::from(range.end())))
            .copied()
    }

    /// Where `node` is, for a check's issue (specification 11 §6.8.1c): the label, and the line and
    /// the column of its first token, the column counted in UTF-16 code units, both 1-based.
    pub(super) fn place(&self, node: &SyntaxNode) -> super::SourcePlace {
        self.place_at(first_token_start(node))
    }

    /// Where the byte `offset` is, counted as `Source::place` counts a node's first token.
    pub(super) fn place_at(&self, offset: u32) -> super::SourcePlace {
        let (line, _) = self.position(offset);
        let start = line
            .checked_sub(1)
            .and_then(|index| self.line_starts.get(index as usize))
            .copied()
            .unwrap_or(0);
        let text = self.root.text().to_string();
        let units = text
            .get(start as usize..offset as usize)
            .map_or(0, |prefix| prefix.encode_utf16().count());
        super::SourcePlace {
            file: self.label.clone(),
            line,
            column: u32::try_from(units).unwrap_or(u32::MAX).saturating_add(1),
        }
    }

    /// Where `node` is, for a diagnostic: `label:line`.
    pub(super) fn at(&self, node: &SyntaxNode) -> String {
        let (line, _) = self.position(first_token_start(node));
        format!("{}:{line}", self.label)
    }
}

/// The start of the first token of `node` that is not whitespace or a comment: a node's range
/// begins with the trivia before it.
pub(super) fn first_token_start(node: &SyntaxNode) -> u32 {
    node.descendants_with_tokens()
        .find_map(|element| match element.into_token() {
            Some(token) if !token.kind().is_trivia() => Some(u32::from(token.text_range().start())),
            _ => None,
        })
        .unwrap_or_else(|| u32::from(node.text_range().start()))
}

/// The end of the last token of `node` that is not whitespace or a comment.
pub(super) fn last_token_end(node: &SyntaxNode) -> u32 {
    node.descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
        .last()
        .map_or_else(
            || u32::from(node.text_range().end()),
            |token| u32::from(token.text_range().end()),
        )
}

/// A checked project.
pub(super) struct Front {
    /// The lowered declarations.
    pub(super) lowered: LoweredApplication,
    /// The sources, in the project's order.
    pub(super) sources: Vec<Source>,
    /// The owner of each global the project declares (control-studio-runtime-protocol annex E2.3),
    /// as trust-hir judges it.
    pub(super) global_owners: Vec<trust_hir::db::GlobalOwnership>,
    /// How the generated code calls each Rust POU of the project's crate, by its name in capitals
    /// (specification 48 RU-28); empty for a project without one.
    pub(super) rust: HashMap<String, super::rust_pous::RustLink>,
    /// The path the generated code builds each structure of the project's crate by, by its name
    /// in capitals (specification 48 RU-25); empty for a project without one.
    pub(super) rust_structures: HashMap<String, String>,
    /// The Structured Text that the project's crate calls (specification 48 RU-38, RU-39); empty
    /// for a project without a crate.
    pub(super) structured_text: Vec<super::rust_pous::StructuredTextUse>,
}

impl Front {
    /// Checks and lowers `sources`.
    ///
    /// # Errors
    ///
    /// [`NativeError::Sources`] with every error trust-hir reports, labelled by file and each
    /// where it is, and [`NativeError::Compile`] for a configuration the build cannot prepare.
    pub(super) fn analyze(
        sources: &[SourceFile],
        tests: &[SmolStr],
        conversions: ConversionProfile,
    ) -> Result<Self, NativeError> {
        Self::analyze_with_rust(sources, tests, conversions, HashMap::new())
    }

    /// Checks and lowers `sources` as [`Front::analyze`] does, with the Rust POUs of the project's
    /// crate that `rust` calls (specification 48 §9).
    ///
    /// # Errors
    ///
    /// As [`Front::analyze`], and [`NativeError::Unsupported`] for a Rust POU that no item of the
    /// crate declares.
    pub(super) fn analyze_with_rust(
        sources: &[SourceFile],
        tests: &[SmolStr],
        conversions: ConversionProfile,
        rust: HashMap<String, super::rust_pous::RustLink>,
    ) -> Result<Self, NativeError> {
        // The declarations only: the statements are generated from the syntax tree (§3).
        let (lowered, frontend) = lower_application_and_frontend(sources, true, false, conversions)
            .map_err(NativeError::Sources)?;
        // The configuration as the runtime prepares it for its own build: a project without a
        // CONFIGURATION runs each PROGRAM as one instance of its name, without a task, and the
        // program types and instances are resolved and checked by the same rules (specification
        // 18 §2.2); each test program is an instance of its name without a task, as `trust-dev
        // test` builds it.
        let lowered = lowered
            .prepare_authoring(tests)
            .map_err(|error| NativeError::Compile(error.to_string()))?;
        let database = frontend.project.database();
        let mut checked = Vec::with_capacity(sources.len());
        let mut global_owners = Vec::new();
        for (index, ((file_id, root), source)) in frontend
            .file_ids
            .iter()
            .zip(frontend.syntaxes.iter())
            .zip(sources)
            .enumerate()
        {
            let mut line_starts = vec![0u32];
            for (offset, byte) in source.text.bytes().enumerate() {
                if byte == b'\n' {
                    line_starts.push(u32::try_from(offset + 1).unwrap_or(u32::MAX));
                }
            }
            checked.push(Source {
                label: source
                    .path
                    .clone()
                    .unwrap_or_else(|| format!("file_{index}")),
                file_id: *file_id,
                root: root.clone(),
                analysis: database.analyze(*file_id),
                line_starts,
            });
            global_owners.extend(database.global_owners(*file_id).iter().cloned());
        }
        refuse_rust_pous(&checked, &rust)?;
        Ok(Self {
            lowered,
            sources: checked,
            global_owners,
            rust,
            rust_structures: HashMap::new(),
            structured_text: Vec::new(),
        })
    }

    /// The directly represented variables that the bodies name (IEC 61131-3 §6.5.5.1, Table 16),
    /// each once, in the order of their text: `%IX0.1` in `x := %IX0.1;`. The address of a
    /// declaration (`AT`), of the configuration (`VAR_CONFIG`, `VAR_ACCESS`, a program connection)
    /// or of an initial value is none of them: those bind the variable they belong to.
    ///
    /// # Errors
    ///
    /// [`NativeError::Compile`] for an address that does not parse.
    pub(super) fn direct_addresses(&self) -> Result<Vec<IoAddress>, NativeError> {
        use trust_syntax::syntax::SyntaxKind as K;
        let mut found: Vec<(String, IoAddress)> = Vec::new();
        for source in &self.sources {
            for node in source
                .root
                .descendants()
                .filter(|node| node.kind() == K::NameRef)
            {
                let Some(token) = node
                    .children_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|token| !token.kind().is_trivia())
                else {
                    continue;
                };
                if token.kind() != K::DirectAddress
                    || node.ancestors().any(|ancestor| {
                        matches!(
                            ancestor.kind(),
                            K::ProgramConfigElem | K::ConfigInit | K::AccessDecl | K::VarDecl
                        )
                    })
                {
                    continue;
                }
                let address = IoAddress::parse(token.text()).map_err(|error| {
                    NativeError::Compile(format!("{}: {error}", source.at(&node)))
                })?;
                let text = address.to_string();
                if !found.iter().any(|(known, _)| *known == text) {
                    found.push((text, address));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found.into_iter().map(|(_, address)| address).collect())
    }

    /// The statement ids of every statement in every POU body, in source order: file by file,
    /// statement by statement (specification 44 §3, step 2).
    pub(super) fn statement_ids(&self) -> StatementIds {
        let mut ids = StatementIds::default();
        for (file, source) in self.sources.iter().enumerate() {
            for node in source.root.descendants() {
                if is_statement(node.kind()) {
                    let id = u32::try_from(ids.order.len()).unwrap_or(u32::MAX);
                    ids.by_node
                        .insert((file, u32::from(node.text_range().start())), id);
                    ids.order.push((file, node));
                }
            }
        }
        ids
    }

    /// The warnings for the socket blocks' literal addresses that `allow` does not allow
    /// (specification 49 §8 item 5), each at its call from its first token to its last, file by
    /// file in the project's order. A project without lists, `allow` none, gets none.
    pub(super) fn socket_warnings(&self, allow: Option<&SocketAllowList>) -> Vec<SourceDiagnostic> {
        let Some(allow) = allow else {
            return Vec::new();
        };
        let files: Vec<SocketFile<'_>> = self
            .sources
            .iter()
            .map(|source| SocketFile {
                name: &source.label,
                id: source.file_id,
                root: &source.root,
                analysis: Some(source.analysis.as_ref()),
            })
            .collect();
        socket_literals::warnings(allow, &files)
            .into_iter()
            .filter_map(|warning| {
                let source = self
                    .sources
                    .iter()
                    .find(|source| source.label == warning.file)?;
                let start = source.place_at(u32::from(warning.range.start()));
                let end = source.place_at(u32::from(warning.range.end()));
                Some(SourceDiagnostic {
                    file: Some(start.file),
                    line: start.line,
                    column: start.column,
                    end_line: end.line,
                    end_column: end.column,
                    code: socket_literals::CODE,
                    severity: "warning",
                    message: warning.message,
                })
            })
            .collect()
    }
}

/// Whether `kind` is a statement that executes: an empty statement does nothing and has no id.
pub(super) fn is_statement(kind: trust_syntax::syntax::SyntaxKind) -> bool {
    use trust_syntax::syntax::SyntaxKind as K;
    matches!(
        kind,
        K::AssignStmt
            | K::ExprStmt
            | K::IfStmt
            | K::CaseStmt
            | K::ForStmt
            | K::WhileStmt
            | K::RepeatStmt
            | K::ReturnStmt
            | K::ExitStmt
            | K::ContinueStmt
            | K::JmpStmt
            | K::LabelStmt
            | K::TryStmt
    )
}

/// The id of every statement.
#[derive(Default)]
pub(super) struct StatementIds {
    by_node: HashMap<(usize, u32), u32>,
    /// The statements by id: their file and node.
    pub(super) order: Vec<(usize, SyntaxNode)>,
}

impl StatementIds {
    /// The id of the statement `node` of file `file`.
    pub(super) fn id(&self, file: usize, node: &SyntaxNode) -> Option<u32> {
        self.by_node
            .get(&(file, u32::from(node.text_range().start())))
            .copied()
    }
}

/// Refuses each Rust POU of `sources` that no item of the project's crate declares, with its place
/// (specification 48 RU-23, §9): a declaration written by hand, or left from an item that is gone,
/// whose body would never run; and so each method of a Rust POU that no Rust method declares
/// (RU-32).
fn refuse_rust_pous(
    sources: &[Source],
    rust: &HashMap<String, super::rust_pous::RustLink>,
) -> Result<(), NativeError> {
    use trust_syntax::syntax::SyntaxKind;
    let name_of = |node: &SyntaxNode| {
        node.children()
            .find(|child| child.kind() == SyntaxKind::Name)
            .map(|name| name.text().to_string().trim().to_string())
            .unwrap_or_default()
    };
    let mut refused = Vec::new();
    for source in sources {
        for pou in source
            .root
            .descendants()
            .filter(trust_hir::rust_pous::is_rust_pou)
        {
            let link = crate::harness::qualified_pou_name(&pou)
                .ok()
                .and_then(|name| rust.get(&name.to_ascii_uppercase()));
            let name = name_of(&pou);
            let Some(link) = link else {
                refused.push(NativeError::Unsupported {
                    construct: format!(
                        "the Rust POU {name} without its Rust item (specification 48 RU-23)"
                    ),
                    at: Some(source.place(&pou)),
                });
                continue;
            };
            for method in pou
                .descendants()
                .filter(|node| node.kind() == SyntaxKind::Method)
            {
                let method_name = name_of(&method);
                if !link
                    .methods
                    .iter()
                    .any(|linked| linked.name.eq_ignore_ascii_case(&method_name))
                {
                    refused.push(NativeError::Unsupported {
                        construct: format!(
                            "the method {method_name} of the Rust POU {name} without its Rust \
                             method (specification 48 RU-32)"
                        ),
                        at: Some(source.place(&method)),
                    });
                }
            }
        }
    }
    NativeError::refusals(refused).map_or(Ok(()), Err)
}

#[cfg(test)]
#[path = "front_tests.rs"]
mod tests;
