//! The names of variables of the program in a configuration file (specification 25 §12.6): their
//! hover and Go to Definition, and the underline of a name that names no variable as its setting
//! names one. A name resolves, as its setting names a variable, in the program that the server
//! analyses for the file's project; the hover and the place are the variable's own, and the
//! underline says why the name names none. A rename in the program's sources renames the names'
//! parts that name what it renames, and Find All References lists them (`rename`).

use smol_str::SmolStr;
use tower_lsp::lsp_types::{
    Diagnostic, DiagnosticSeverity, Hover, HoverParams, Location, NumberOrString, Range,
    TextDocumentIdentifier, TextDocumentPositionParams, Url, WorkDoneProgressParams,
};
use trust_hir::db::FileId;
use trust_ide::variable_paths::{Named, PathPart, PathStep, ProgramPaths};
use trust_runtime::hmi::member_paths::{MemberPath, PathSegment};
use trust_runtime::openot_authoring::{generates_producer, GENERATED_PRODUCER_NAME};
use trust_runtime::runtime_core::native::reflect::is_variable_path;

use super::lsp_utils::offset_to_position;
use crate::config_documents::{NameRule, ProgramName};
use crate::state::{uri_to_path, ServerState};

mod alerts;
mod historian;
mod patterns;
mod plants;
mod rename;
mod services;
pub(crate) use patterns::{config_pattern_diagnostics, config_pattern_hover};
pub(crate) use rename::{config_name_references, config_name_renames};

/// The code of the underline of a name that names no variable as its setting names one.
const CODE: &str = "config.variable";

/// What an MQTT `tag` names.
const TAG_TAKES: &str = "an MQTT tag names a program instance's variable, as `Instance.Variable`.";

/// What an OpenOT producer names.
const PRODUCER_TAKES: &str =
    "a producer names a function block instance of a program instance, as `Program.Instance`.";

/// The hover of the name `name` of the configuration document `uri`, whose range there is
/// `range`: the hover of the declaration of the variable that it names. `None` where it names
/// none.
pub(crate) fn config_name_hover(
    state: &ServerState,
    uri: &Url,
    name: &ProgramName,
    range: Range,
) -> Option<Hover> {
    let declared = config_name_definition(state, uri, name)?;
    let mut hover = super::hover(
        state,
        HoverParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier { uri: declared.uri },
                position: declared.range.start,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
        },
    )?;
    hover.range = Some(range);
    Some(hover)
}

/// The place of the declaration of the variable that the name `name` of the configuration
/// document `uri` names: of the member that it names, and of the array of an element. `None` where
/// it names none.
pub(crate) fn config_name_definition(
    state: &ServerState,
    uri: &Url,
    name: &ProgramName,
) -> Option<Location> {
    let file_id = project_file(state, uri)?;
    let parts = state.with_database(|db| resolve(&ProgramPaths::new(db, file_id), name))?;
    let declared = parts.last()?.declaration.clone();
    let document = state.document_for_file_id(declared.file_id)?;
    Some(Location {
        uri: document.uri,
        range: Range {
            start: offset_to_position(&document.content, declared.range.start().into()),
            end: offset_to_position(&document.content, declared.range.end().into()),
        },
    })
}

/// The underlines of the names `names` of the configuration document `uri`, whose text is `text`,
/// each with its range there: one for each name that names no variable as its setting names one,
/// an error where the runtime refuses to start with it or fails its first scan, or a plant faults
/// with it at its first publish, and a warning where it leaves it out; one for each alert's
/// `variable` that names a value that the historian does not compare (`alerts`); and one for each
/// plant's signal that names a variable whose value the plant does not convert, or after `pid:`
/// no controller that takes its measurement (`plants`); and one for each text of a service's
/// `writes` that names a variable that the service cannot write, or that it or a service before it
/// gives already (`services`). None where the server reads no source of the document's project.
pub(crate) fn config_name_diagnostics(
    state: &ServerState,
    uri: &Url,
    text: &str,
    names: &[(ProgramName, Range)],
) -> Vec<Diagnostic> {
    if names.is_empty() {
        return Vec::new();
    }
    let Some(file_id) = project_file(state, uri) else {
        return Vec::new();
    };
    state.with_database(|db| {
        let paths = ProgramPaths::new(db, file_id);
        // What the historian records, found once, for the first alert that needs it.
        let mut recorded = None;
        // The variables that the services give, as far as the names read.
        let mut given = services::Given::default();
        names
            .iter()
            .filter_map(|(name, range)| {
                let message = match refusal(&paths, name) {
                    Some(message) => message,
                    None if name.rule == NameRule::Alert && !name.text.trim().is_empty() => {
                        recorded
                            .get_or_insert_with(|| alerts::Recorded::new(&paths, uri, text))
                            .as_ref()?
                            .refusal(&name.text)?
                    }
                    None if name.rule == NameRule::ServiceWrite => given.again(&paths, name)?,
                    None => return None,
                };
                Some(Diagnostic {
                    range: *range,
                    severity: Some(severity(name.rule)),
                    code: Some(NumberOrString::String(CODE.to_owned())),
                    source: Some("truST".to_owned()),
                    message,
                    ..Diagnostic::default()
                })
            })
            .collect()
    })
}

/// What each step of `name` names, where it names what its setting names; `None` elsewhere.
fn resolve(paths: &ProgramPaths<'_>, name: &ProgramName) -> Option<Vec<PathPart>> {
    let path = path_of(name)?;
    let steps = steps_of(&path);
    let read = read(paths, name.rule, &steps).ok()?;
    let named: Vec<Named> = read.parts.iter().map(|part| part.named).collect();
    let whole = read.parts.len() == steps.len() + usize::from(read.instance.is_some());
    (whole && fits(name.rule, &named)).then_some(read.parts)
}

/// What each step of `name` names that a rename renames: where it names what its setting names,
/// as [`resolve`] finds it, and where it goes on to what no source declares as a variable (see
/// [`names_beyond_sources`]), each step before that; `None` elsewhere.
fn renamed_parts(paths: &ProgramPaths<'_>, name: &ProgramName) -> Option<Vec<PathPart>> {
    if let Some(parts) = resolve(paths, name) {
        return Some(parts);
    }
    let path = path_of(name)?;
    let steps = steps_of(&path);
    let parts = paths.resolve_prefix(&steps);
    names_beyond_sources(paths, name.rule, &steps, &parts).then_some(parts)
}

/// Whether `steps`, the steps of a name of a setting of `rule`, of which `parts` name what the
/// program's sources declare, go on to what the runtime takes though no source declares it as a
/// variable, so that the name is not underlined:
/// - in a write rule's `path`, a plant's signal and a service's `writes`, a property of an
///   instance: the runtime HMI writes, a plant reads and writes, and a service writes a property
///   that the program keeps as an alias of a variable (specification 39 §7 item 2; specification
///   44 §5.8, whose name lookup finds the alias), and the editor does not tell an alias from a
///   property that computes its value;
/// - in a producer, the hidden producer instance that the compile session gives a program with a
///   variable that has an OpenOT attribute (specification 27 §10.3), `Filler.OotProducer`.
fn names_beyond_sources(
    paths: &ProgramPaths<'_>,
    rule: NameRule,
    steps: &[PathStep<'_>],
    parts: &[PathPart],
) -> bool {
    match rule {
        NameRule::HmiPoint | NameRule::HmiBelow | NameRule::PlantValue | NameRule::ServiceWrite => {
            paths.names_property(steps)
        }
        NameRule::Producer => match (steps, parts) {
            ([_, PathStep::Name(producer)], [instance]) => {
                instance.named == Named::Instance
                    && producer.eq_ignore_ascii_case(GENERATED_PRODUCER_NAME)
                    && instance.instance_of.as_deref().is_some_and(|program| {
                        paths
                            .program_source(program)
                            .is_some_and(|text| generates_producer(&text, program))
                    })
            }
            _ => false,
        },
        _ => false,
    }
}

/// A name as its setting writes it, read as a path: `None` for a text that is no path, for one
/// that names another runtime's variable (`peer:path`), and for a text of a service's `writes` that
/// the build does not read as a path, such as one with a space in a name.
fn path_of(name: &ProgramName) -> Option<MemberPath> {
    if name.rule == NameRule::ServiceWrite && !is_variable_path(&name.text) {
        return None;
    }
    MemberPath::parse(text_of_name(name))
        .ok()
        .filter(|path| !path.root.contains(':'))
}

/// The text of `name` that names the variable: an OPC UA client's point without its `global.`.
fn text_of_name(name: &ProgramName) -> &str {
    match name.rule {
        NameRule::PrefixedGlobal => {
            trust_runtime::opcua::opcua_client_global_storage_name(&name.text)
        }
        _ => name.text.as_str(),
    }
}

/// The steps of `path`.
fn steps_of(path: &MemberPath) -> Vec<PathStep<'_>> {
    std::iter::once(PathStep::Name(path.root.as_str()))
        .chain(path.segments.iter().map(|segment| match segment {
            PathSegment::Field(name) => PathStep::Name(name.as_str()),
            PathSegment::Index(indices) => PathStep::Index(indices),
        }))
        .collect()
}

/// How far a name names something, as its setting reads it.
struct Read {
    /// The program instance whose variable a variable's name alone names, before the name's own
    /// steps.
    instance: Option<SmolStr>,
    /// What each step names, as far as the steps name something: the instance first, where there
    /// is one.
    parts: Vec<PathPart>,
}

/// How far `steps`, the steps of a name of a setting of `rule`, name something. In `publish`,
/// `subscribe` and a service's `writes`, a first name that names no global, program instance or
/// namespace is a variable's
/// name alone, which names the variable of that name of the one program instance that declares
/// one, as the runtime reads it (specification 10 §11.1.2). `Err` with the instances, in order of
/// name, where more than one declares it.
fn read(
    paths: &ProgramPaths<'_>,
    rule: NameRule,
    steps: &[PathStep<'_>],
) -> Result<Read, Vec<SmolStr>> {
    let parts = paths.resolve_prefix(steps);
    let alone = matches!(
        rule,
        NameRule::Path
            | NameRule::Variable
            | NameRule::PlantValue
            | NameRule::PlantController
            | NameRule::ServiceWrite
    ) && parts.is_empty();
    let first = match steps.first() {
        Some(&PathStep::Name(first)) if alone => first,
        _ => {
            return Ok(Read {
                instance: None,
                parts,
            })
        }
    };
    let mut declaring = declaring(paths, first);
    if declaring.len() > 1 {
        return Err(declaring);
    }
    let Some(instance) = declaring.pop() else {
        return Ok(Read {
            instance: None,
            parts,
        });
    };
    let parts = {
        let mut named = vec![PathStep::Name(instance.as_str())];
        named.extend_from_slice(steps);
        paths.resolve_prefix(&named)
    };
    Ok(Read {
        instance: Some(instance),
        parts,
    })
}

/// Whether `named`, what the steps of a name name, is what a setting of `rule` names
/// (specification 25 §12.6).
fn fits(rule: NameRule, named: &[Named]) -> bool {
    match rule {
        NameRule::Global | NameRule::PrefixedGlobal => matches!(
            named.split_last(),
            Some((Named::Global, namespaces)) if namespaces.iter().all(|it| *it == Named::Namespace)
        ),
        NameRule::InstanceVariable | NameRule::Producer => {
            named == [Named::Instance, Named::ProgramVariable]
        }
        // Whether a plant's `pid:` names a `PID` is told after (`plants`).
        NameRule::Path
        | NameRule::Variable
        | NameRule::HmiPoint
        | NameRule::PlantValue
        | NameRule::PlantController
        | NameRule::ServiceWrite => named.last() != Some(&Named::Namespace),
        NameRule::HmiBelow => !named.is_empty(),
        NameRule::Alert => matches!(
            named.last(),
            Some(Named::Global | Named::ProgramVariable | Named::Member | Named::Element)
        ),
    }
}

/// The underline's severity for a name of a setting of `rule`: an error where the runtime refuses
/// to start, or fails its first scan, with a name that names no variable, the plant whose name it
/// is faults at its first publish (specification 46 §13.2), or the build refuses the project
/// (specification 48 RU-63); a warning where the runtime runs and leaves the name out.
fn severity(rule: NameRule) -> DiagnosticSeverity {
    match rule {
        NameRule::Path
        | NameRule::Variable
        | NameRule::HmiPoint
        | NameRule::HmiBelow
        | NameRule::Alert => DiagnosticSeverity::WARNING,
        NameRule::Global
        | NameRule::PrefixedGlobal
        | NameRule::InstanceVariable
        | NameRule::Producer
        | NameRule::PlantValue
        | NameRule::PlantController
        | NameRule::ServiceWrite => DiagnosticSeverity::ERROR,
    }
}

/// Why `name` names no variable as its setting names one, in the words of specification 25
/// §12.6; `None` where it names one, and for an empty text.
fn refusal(paths: &ProgramPaths<'_>, name: &ProgramName) -> Option<String> {
    if name.text.trim().is_empty() {
        return None;
    }
    let message = match path_of(name) {
        None => names_nothing(paths, name.rule, &[PathStep::Name(text_of_name(name))]),
        Some(path) => {
            let steps = steps_of(&path);
            match read(paths, name.rule, &steps) {
                Err(instances) => {
                    let first = text_of(&steps, 1);
                    let named: Vec<String> = instances
                        .iter()
                        .map(|instance| format!("`{instance}.{first}`"))
                        .collect();
                    format!(
                        "More than one program instance declares `{first}`: {}.",
                        named.join(", ")
                    )
                }
                Ok(read) => {
                    let instance = read.instance.as_ref().map(|it| PathStep::Name(it.as_str()));
                    let full: Vec<PathStep<'_>> =
                        instance.into_iter().chain(steps.iter().copied()).collect();
                    match why_not(paths, name, &full, &read.parts) {
                        Some(message) => message,
                        None if name.rule == NameRule::Variable => {
                            return constant(&full, &read.parts);
                        }
                        None if name.rule == NameRule::PlantValue => {
                            return plants::value_refusal(paths, &full, &name.text);
                        }
                        None if name.rule == NameRule::PlantController => {
                            return plants::controller_refusal(paths, &full, &name.text);
                        }
                        None if name.rule == NameRule::ServiceWrite => {
                            return services::value_refusal(paths, &full, &read.parts, &name.text);
                        }
                        None => return None,
                    }
                }
            }
        }
    };
    Some(match name.rule {
        NameRule::Path | NameRule::Variable => format!("{message} The runtime leaves it out."),
        NameRule::HmiPoint | NameRule::HmiBelow => format!("{message} The rule covers no point."),
        NameRule::Alert => format!("{message} {}", alerts::NEVER_FIRES),
        NameRule::Global
        | NameRule::PrefixedGlobal
        | NameRule::InstanceVariable
        | NameRule::Producer
        | NameRule::PlantValue
        | NameRule::PlantController
        | NameRule::ServiceWrite => message,
    })
}

/// Why a value of `subscribe`, whose steps `full` name what `parts` say, takes no sample: it names
/// a constant, or a member or an element of one, and the runtime refuses each sample for it as it
/// refuses a write to a constant (specification 11, "Data sharing"); `None` where it takes them.
fn constant(full: &[PathStep<'_>], parts: &[PathPart]) -> Option<String> {
    parts.last()?.constant.then(|| {
        format!(
            "`{}` is a constant: the runtime refuses each sample for it.",
            text_of(full, parts.len())
        )
    })
}

/// Why `name`, read as the steps `full`, of which the first `parts.len()` name what `parts` say,
/// names no variable as its setting names one; `None` where it names one.
fn why_not(
    paths: &ProgramPaths<'_>,
    name: &ProgramName,
    full: &[PathStep<'_>],
    parts: &[PathPart],
) -> Option<String> {
    let count = parts.len();
    if count == 0 {
        return Some(names_nothing(paths, name.rule, full));
    }
    if let Some(step) = full.get(count) {
        if names_beyond_sources(paths, name.rule, full, parts) {
            return None;
        }
        let before = text_of(full, count);
        return Some(match step {
            PathStep::Name(next) => match parts[count - 1].named {
                Named::Instance => format!("Program instance `{before}` has no variable `{next}`."),
                Named::Namespace => format!("Namespace `{before}` has no `{next}`."),
                _ => format!("`{before}` has no member `{next}`."),
            },
            PathStep::Index(_) => {
                format!(
                    "`{before}` has no element `{}`.",
                    text_of(&full[count..], 1)
                )
            }
        });
    }
    let named: Vec<Named> = parts.iter().map(|part| part.named).collect();
    if !fits(name.rule, &named) {
        return Some(format!(
            "`{}` is {}; {}",
            name.text,
            what(&named),
            takes(name.rule)
        ));
    }
    // An instance is a point of a write rule, whose method commands the rule's role governs
    // (specification 39 §21.2), and the one thing that a producer and a plant's `pid:` name.
    match (name.rule, parts.last()?.instance_of.as_ref()) {
        (NameRule::Producer, None) => Some(format!(
            "`{}` is no function block instance; {PRODUCER_TAKES}",
            name.text
        )),
        (
            NameRule::HmiPoint
            | NameRule::HmiBelow
            | NameRule::Producer
            | NameRule::PlantController,
            _,
        )
        | (_, None) => None,
        (_, Some(program)) => Some(format!(
            "`{}` is an instance of `{program}`, which holds no value of its own.",
            name.text
        )),
    }
}

/// The program instances that declare a variable named `name`, in order of name.
fn declaring(paths: &ProgramPaths<'_>, name: &str) -> Vec<SmolStr> {
    let mut declaring: Vec<SmolStr> = paths
        .program_instances()
        .into_iter()
        .filter(|instance| {
            paths
                .resolve(&[PathStep::Name(instance.as_str()), PathStep::Name(name)])
                .is_some()
        })
        .collect();
    declaring.sort_by_key(|instance| instance.to_ascii_lowercase());
    declaring
}

/// Why the steps `full` of a name of a setting of `rule`, whose first name names nothing, name no
/// variable. An MQTT tag that is a variable's name alone, which one program instance declares, is
/// told the full name to write, as the runtime's refusal tells it (specification 32 §5).
fn names_nothing(paths: &ProgramPaths<'_>, rule: NameRule, full: &[PathStep<'_>]) -> String {
    let first = text_of(full, 1);
    match rule {
        NameRule::Global | NameRule::PrefixedGlobal if full.len() == 1 => {
            format!("The program declares no global variable `{first}`.")
        }
        NameRule::Global | NameRule::PrefixedGlobal => {
            format!("The program declares no namespace `{first}`.")
        }
        NameRule::InstanceVariable if full.len() == 1 => {
            match declaring(paths, &first).as_slice() {
                [instance] => {
                    format!(
                        "`{first}` leaves out its program instance: write `{instance}.{first}`."
                    )
                }
                _ => capitalized(TAG_TAKES),
            }
        }
        NameRule::Producer if full.len() == 1 => capitalized(PRODUCER_TAKES),
        NameRule::InstanceVariable | NameRule::Producer => {
            format!("The program has no program instance `{first}`.")
        }
        NameRule::Path
        | NameRule::Variable
        | NameRule::PlantValue
        | NameRule::PlantController
        | NameRule::ServiceWrite => format!("The program declares no variable `{first}`."),
        NameRule::HmiPoint | NameRule::HmiBelow | NameRule::Alert => format!(
            "The program declares no global variable, program instance or namespace `{first}`."
        ),
    }
}

/// What the last of `named` is, in words.
fn what(named: &[Named]) -> &'static str {
    match named.last() {
        Some(Named::Namespace) => "a namespace",
        Some(Named::Global) => "a global variable",
        Some(Named::Instance) => "a program instance",
        Some(Named::ProgramVariable) => "a variable of a program instance",
        Some(Named::Member) if named.contains(&Named::Element) => "a member of an array element",
        Some(Named::Member) => "a member",
        Some(Named::Element) => "an array element",
        None => "nothing",
    }
}

/// What a setting of `rule` names, in words.
fn takes(rule: NameRule) -> &'static str {
    match rule {
        NameRule::InstanceVariable => TAG_TAKES,
        NameRule::Global | NameRule::PrefixedGlobal => "a point's `var` names a global variable.",
        NameRule::Path => "`publish` names a variable.",
        NameRule::Variable => "`subscribe` names a variable.",
        NameRule::HmiPoint | NameRule::HmiBelow => {
            "a write rule's `path` names a point, or with `.*` the points below one."
        }
        NameRule::Alert => "an alert names a value that the historian records.",
        NameRule::Producer => PRODUCER_TAKES,
        NameRule::PlantValue => "a plant takes a variable.",
        NameRule::PlantController => "`pid:` names an instance of the Control library's `PID`.",
        NameRule::ServiceWrite => {
            "a service writes a variable of an elementary type, an enumeration or a subrange."
        }
    }
}

/// `text` with its first letter in capitals.
fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The text of the first `count` of `steps`, as a configuration file writes a path:
/// `Main.Levels[2]`.
fn text_of(steps: &[PathStep<'_>], count: usize) -> String {
    let mut text = String::new();
    for step in steps.iter().take(count) {
        match step {
            PathStep::Name(name) => {
                if !text.is_empty() {
                    text.push('.');
                }
                text.push_str(name);
            }
            PathStep::Index(indices) => {
                let indices: Vec<String> = indices.iter().map(i64::to_string).collect();
                text.push('[');
                text.push_str(&indices.join(", "));
                text.push(']');
            }
        }
    }
    text
}

/// A source of the project of the configuration document `uri`, whose program its names name: of
/// the project whose settings govern the document, or else of the nearest folder above the
/// document that holds a source that the server reads.
fn project_file(state: &ServerState, uri: &Url) -> Option<FileId> {
    if let Some(config) = state.workspace_config_for_uri(uri)
        && let Some(file_id) = state
            .file_ids_for_config(&config)
            .into_iter()
            .min_by_key(|id| id.0)
    {
        return Some(file_id);
    }
    let path = uri_to_path(uri)?;
    let documents = state.documents();
    path.ancestors().skip(1).find_map(|folder| {
        documents
            .iter()
            .filter(|document| {
                uri_to_path(&document.uri).is_some_and(|source| source.starts_with(folder))
            })
            .map(|document| document.file_id)
            .min_by_key(|id| id.0)
    })
}
