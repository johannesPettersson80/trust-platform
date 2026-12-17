//! The warning for a socket block's literal address that `runtime.toml` does not allow
//! (specification 49 §8 item 5), which `trust-runtime build` and the language server give in the
//! same words.
//!
//! The check reads syntax, and what trust-hir resolved of it, and nothing else: it computes no
//! expression and resolves no name. For each call of a `Comm.TcpClient`, a `Comm.TcpServer` or a
//! `Comm.UdpSocket`, or of a block that extends one of them, an input comes from the call, else
//! from the initial value of the instance's declaration, else from the input's declaration in the
//! block. The address that those literals give is checked with the words of the diagnosis's cause
//! (`connect_warning` and `listen_warning` of the core), so that the warning, the refusal and `ctl
//! diagnose` name one entry to add.
//!
//! A call is not checked, so that no warning names an address the program may not use, when
//!
//! - a part of its address is not a literal where it comes from,
//! - an argument of the call has no name, which binds by the order of the block's inputs, or
//! - an input the call leaves out belongs to an instance that is not a variable of its own: an
//!   array element, a member of another instance, a parameter or an external variable, whose
//!   initial value an enclosing instance may give; or
//! - an input the call leaves out belongs to an instance whose name the path of a `VAR_CONFIG`
//!   entry holds, whose initial value that entry may give (specification 02 §3.5).
//!
//! An instance's initial values are read from its declaration's aggregate, `(Host := '10.0.0.7',
//! Port := 4001)`. The arguments that CODESYS writes after the type go to the instance's `FB_init`
//! (specification 10 §4.8), not to its inputs, so they are not read. An input that the call leaves
//! out is read from declarations alone, as §8 item 5 says: what code assigns to it is not followed.
//!
//! A UDP socket has two addresses, each checked on its own: its `LocalHost` and `LocalPort` as a
//! server's, unless `LocalPort` is 0, which needs no entry, and its `RemoteHost` and `RemotePort`
//! as a client's. When the lists refuse both, the warning is the refusal of the local address,
//! which the diagnosis gives as the cause.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use text_size::TextRange;
use trust_hir::db::{FileAnalysis, FileId};
use trust_hir::symbols::{Symbol, SymbolKind, SymbolTable, VarQualifier};
use trust_runtime_core::sockets::diagnose::{connect_warning, listen_warning};
use trust_runtime_core::sockets::SocketAllowList;
use trust_syntax::syntax::{SyntaxKind as K, SyntaxNode};

/// The code that the build's issues and the language server's diagnostics give these warnings.
/// It is no `config.` code: `trust-runtime check` takes those for an invalid configuration, which
/// exits with its own class (specification 11 §6.8.1c), and this is a warning about the program.
pub const CODE: &str = "sockets";

/// The client block the runtime runs (specification 49 §4), by the name it finds it by.
const CLIENT_BLOCK: &str = "Comm.TcpClient";
/// The server block the runtime runs (specification 49 §5).
const SERVER_BLOCK: &str = "Comm.TcpServer";
/// The UDP socket block the runtime runs (specification 49 §6).
const UDP_BLOCK: &str = "Comm.UdpSocket";

/// A file of the program, as the check reads it.
pub struct SocketFile<'a> {
    /// The file as the caller names it, a path or a URI, which each warning of the file carries.
    pub name: &'a str,
    /// The file's id, which the symbols of the analyses name their declaring files by.
    pub id: FileId,
    /// The file's syntax tree.
    pub root: &'a SyntaxNode,
    /// What the analysis learned of the file. A file without it is only read for the declarations
    /// that the calls of the other files use: its own calls are not checked.
    pub analysis: Option<&'a FileAnalysis>,
}

/// A call of a socket block whose literal address no entry of the lists allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketWarning {
    /// The file the call is in, as the caller names it.
    pub file: String,
    /// The call, from its first token to its last: where the warning is shown.
    pub range: TextRange,
    /// The sentence that `ctl diagnose` gives as the cause of the refusal (specification 49 §8
    /// item 4).
    pub message: String,
}

/// The lists that the project's `runtime.toml` gives its socket blocks (specification 49 §3). None
/// for a project without `runtime.toml`, which names no list, and for a file the runtime refuses,
/// which has its own error. A file without `[runtime.sockets]` gives the empty lists, which allow
/// nothing (§3 item 4).
#[must_use]
pub fn allow_list(project: &Path) -> Option<SocketAllowList> {
    let file = project.join("runtime.toml");
    if !file.is_file() {
        return None;
    }
    crate::config::RuntimeConfig::load(file)
        .ok()
        .map(|config| config.sockets)
}

/// The warnings for the calls of `files` whose literal addresses `allow` does not allow
/// (specification 49 §8 item 5): file by file in the order given, each file's in source order.
#[must_use]
pub fn warnings(allow: &SocketAllowList, files: &[SocketFile<'_>]) -> Vec<SocketWarning> {
    let trees: HashMap<FileId, SyntaxNode> = files
        .iter()
        .map(|file| (file.id, file.root.clone()))
        .collect();
    let configured = configured_names(files);
    let mut found = Vec::new();
    for file in files {
        let Some(analysis) = file.analysis else {
            continue;
        };
        let reader = Reader {
            file: file.id,
            analysis,
            trees: &trees,
            configured: &configured,
        };
        for call in file
            .root
            .descendants()
            .filter(|node| node.kind() == K::CallExpr)
        {
            if let Some(message) = reader.warning(allow, &call) {
                found.push(SocketWarning {
                    file: file.name.to_string(),
                    range: trimmed(&call),
                    message,
                });
            }
        }
    }
    found
}

/// Which socket block a block is or extends.
#[derive(Clone, Copy)]
enum Kind {
    Client,
    Server,
    Udp,
}

/// Where an input's value is written.
enum Given {
    /// An expression: the call's argument, the instance's initial value or the input's
    /// declaration.
    Written(SyntaxNode),
    /// Nowhere: the input holds the default of its type, `''` or `0`.
    Default,
    /// The instance may hold a value that the check cannot read.
    Unknown,
}

impl Given {
    /// The text of the STRING literal it is; none for any other expression, and for an unknown
    /// value.
    fn text(&self) -> Option<String> {
        match self {
            Self::Written(node) => string_literal(node),
            Self::Default => Some(String::new()),
            Self::Unknown => None,
        }
    }

    /// The value of the integer literal it is; none for any other expression, and for an unknown
    /// value.
    fn number(&self) -> Option<u64> {
        match self {
            Self::Written(node) => integer_literal(node),
            Self::Default => Some(0),
            Self::Unknown => None,
        }
    }
}

/// What the instance that a call runs says of the inputs the call leaves out.
enum Instance {
    /// A variable that holds the instance itself: the aggregate of its initial value, when it has
    /// one.
    Variable(Option<SyntaxNode>),
    /// Any other instance.
    Other,
}

/// One analyzed file, with the trees of the project that its symbols' declarations are read from.
struct Reader<'a> {
    file: FileId,
    analysis: &'a FileAnalysis,
    trees: &'a HashMap<FileId, SyntaxNode>,
    /// The names on the paths of the project's `VAR_CONFIG` entries, in capitals.
    configured: &'a HashSet<String>,
}

impl Reader<'_> {
    /// The warning for `call`, when it calls a socket block whose literal address `allow` does not
    /// allow.
    fn warning(&self, allow: &SocketAllowList, call: &SyntaxNode) -> Option<String> {
        let (block, kind) = self.block(call)?;
        let arguments = named_arguments(call)?;
        let instance = self.instance(call);
        let input = |name: &str| -> Given {
            if let Some((_, value)) = arguments
                .iter()
                .find(|(given, _)| given.eq_ignore_ascii_case(name))
            {
                return Given::Written(value.clone());
            }
            match &instance {
                Instance::Other => Given::Unknown,
                Instance::Variable(initial) => initial
                    .as_ref()
                    .and_then(|list| field(list, name))
                    .map_or_else(|| self.declared(block, name), Given::Written),
            }
        };
        let local = |host: &str, port: &str| {
            let port = port_of(&input(port))?;
            listen_warning(allow, input(host).text()?.trim(), port)
        };
        match kind {
            Kind::Client => remote_warning(allow, &input("Host"), &input("Port")),
            Kind::Server => local("LocalHost", "Port"),
            // Each address on its own, the local one first: its refusal is the cause that the
            // diagnosis gives (§8 item 4). `LocalPort` 0 needs no entry (§6 item 1).
            Kind::Udp => local("LocalHost", "LocalPort")
                .or_else(|| remote_warning(allow, &input("RemoteHost"), &input("RemotePort"))),
        }
    }

    /// The block that `call` calls, with the socket block it is or extends.
    fn block(&self, call: &SyntaxNode) -> Option<(&Symbol, Kind)> {
        let symbols = &self.analysis.symbols;
        let block = symbols.get(*self.analysis.resolved_symbols.get(&key(call))?)?;
        if !matches!(block.kind, SymbolKind::FunctionBlock) {
            return None;
        }
        Some((block, kind(symbols, block)?))
    }

    /// What the instance that `call` runs says of its inputs: only a variable of its own does,
    /// and only when no `VAR_CONFIG` entry may give it another initial value.
    fn instance(&self, call: &SyntaxNode) -> Instance {
        let symbols = &self.analysis.symbols;
        let variable = call
            .children()
            .next()
            .filter(|callee| matches!(callee.kind(), K::NameRef | K::FieldExpr))
            .and_then(|callee| self.analysis.resolved_symbols.get(&key(&callee)).copied())
            .and_then(|id| symbols.get(id))
            .filter(|symbol| owns_instance(symbols, symbol))
            .filter(|symbol| !self.configured.contains(&symbol.name.to_ascii_uppercase()));
        let Some(declaration) = variable.and_then(|variable| self.declaration(variable)) else {
            return Instance::Other;
        };
        match initializer(&declaration) {
            None => Instance::Variable(None),
            Some(list) if list.kind() == K::InitializerList => Instance::Variable(Some(list)),
            Some(_) => Instance::Other,
        }
    }

    /// The input `name` of `block` as the block's declaration gives it.
    fn declared(&self, block: &Symbol, name: &str) -> Given {
        let symbols = &self.analysis.symbols;
        let member = symbols
            .resolve_member_symbol_in_hierarchy(block.id, name)
            .and_then(|id| symbols.get(id));
        let Some(declaration) = member.and_then(|member| self.declaration(member)) else {
            return Given::Unknown;
        };
        initializer(&declaration).map_or(Given::Default, Given::Written)
    }

    /// The declaration of the variable `symbol`, in the file that holds it.
    fn declaration(&self, symbol: &Symbol) -> Option<SyntaxNode> {
        let file = symbol.origin.map_or(self.file, |origin| origin.file_id);
        let root = self.trees.get(&file)?;
        if symbol.range.is_empty() || !root.text_range().contains_range(symbol.range) {
            return None;
        }
        let declaration = root
            .covering_element(symbol.range)
            .ancestors()
            .find(|node| node.kind() == K::VarDecl)?;
        // A tree that is not the one the analysis read must not give another variable's value.
        declaration
            .children()
            .filter(|child| child.kind() == K::Name)
            .any(|name| {
                identifier(&name).is_some_and(|written| written.eq_ignore_ascii_case(&symbol.name))
            })
            .then_some(declaration)
    }
}

/// Which socket block `block` is or extends, by the names the runtime finds the blocks by.
fn kind(symbols: &SymbolTable, block: &Symbol) -> Option<Kind> {
    let mut pending = vec![block.id];
    let mut seen = Vec::new();
    while let Some(id) = pending.pop() {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let Some(symbol) = symbols.get(id) else {
            continue;
        };
        let name = qualified(symbols, symbol);
        if name.eq_ignore_ascii_case(CLIENT_BLOCK) {
            return Some(Kind::Client);
        }
        if name.eq_ignore_ascii_case(SERVER_BLOCK) {
            return Some(Kind::Server);
        }
        if name.eq_ignore_ascii_case(UDP_BLOCK) {
            return Some(Kind::Udp);
        }
        pending.extend(symbols.base_symbols(id));
    }
    None
}

/// A port of 1 to 65,535 written as a literal; none for 0 and any other number, which are no
/// port to check, and for a value that is no literal.
fn port_of(given: &Given) -> Option<u16> {
    u16::try_from(given.number()?)
        .ok()
        .filter(|port| *port != 0)
}

/// The warning for the address a block connects or sends to, `host` and `port` as literals: a
/// client's `Host` and `Port`, a UDP socket's `RemoteHost` and `RemotePort`. None when either is no
/// literal, and for an empty host, which is no address.
fn remote_warning(allow: &SocketAllowList, host: &Given, port: &Given) -> Option<String> {
    let port = port_of(port)?;
    let host = host.text()?;
    let host = host.trim();
    if host.is_empty() {
        return None;
    }
    connect_warning(allow, host, port)
}

/// `symbol`'s name with the namespaces that hold it, `Comm.TcpClient`.
fn qualified(symbols: &SymbolTable, symbol: &Symbol) -> String {
    let mut name = symbol.name.to_string();
    let mut parent = symbol.parent;
    while let Some(owner) = parent.and_then(|id| symbols.get(id)) {
        if matches!(owner.kind, SymbolKind::Namespace) {
            name = format!("{}.{name}", owner.name);
        }
        parent = owner.parent;
    }
    name
}

/// Whether `symbol` is a variable that holds an instance of its own, whose initial value its
/// declaration gives alone. A member of another instance does not: an initial value of that
/// instance may give its own. Nor does a parameter, which holds the caller's instance, or an
/// external variable, which holds the global.
fn owns_instance(symbols: &SymbolTable, symbol: &Symbol) -> bool {
    matches!(
        symbol.kind,
        SymbolKind::Variable {
            qualifier: VarQualifier::Local
                | VarQualifier::Global
                | VarQualifier::Static
                | VarQualifier::Temp,
        }
    ) && !symbol
        .parent
        .and_then(|owner| symbols.get(owner))
        .is_some_and(|owner| {
            matches!(
                owner.kind,
                SymbolKind::FunctionBlock
                    | SymbolKind::Class
                    | SymbolKind::Interface
                    | SymbolKind::Type
            )
        })
}

/// The names on the paths of the `VAR_CONFIG` entries of `files`, in capitals. An entry gives the
/// variable or the component at its path its own initial value, over the declaration's
/// (specification 02 §3.5), or its address: a variable whose name a path holds is not read from its
/// declaration. The names are compared without their paths: a name that a path holds for another
/// variable can only leave a warning out, never give a wrong one. The entries are read in the
/// configurations alone, at the top of each file, since no namespace holds one (IEC 61131-3 Ed.3
/// §6.9.2): the language server reads the names of each file of the project at each change of the
/// file it checks.
fn configured_names(files: &[SocketFile<'_>]) -> HashSet<String> {
    files
        .iter()
        .flat_map(|file| file.root.children())
        .filter(|node| node.kind() == K::Configuration)
        .flat_map(|configuration| configuration.descendants())
        .filter(|node| node.kind() == K::ConfigInit)
        .filter_map(|entry| entry.children().find(|child| child.kind() == K::AccessPath))
        .flat_map(|path| path.children().filter(|child| child.kind() == K::Name))
        .filter_map(|name| identifier(&name))
        .map(|name| name.to_ascii_uppercase())
        .collect()
}

/// The arguments of `call` that give an input by its name, each with its value; none when an
/// argument has no name, which binds by the order of the block's inputs.
fn named_arguments(call: &SyntaxNode) -> Option<Vec<(String, SyntaxNode)>> {
    let list = call.children().find(|child| child.kind() == K::ArgList)?;
    let mut named = Vec::new();
    for argument in list.children().filter(|child| child.kind() == K::Arg) {
        let name = argument.children().find(|child| child.kind() == K::Name)?;
        // `=>` binds an output, and a name followed by nothing leaves the input out.
        if !argument
            .children_with_tokens()
            .any(|part| part.kind() == K::Assign)
        {
            continue;
        }
        if let (Some(name), Some(value)) = (
            identifier(&name),
            argument.children().find(|child| child.kind() != K::Name),
        ) {
            named.push((name, value));
        }
    }
    Some(named)
}

/// The value written for `name` in `list`, the aggregate of an instance's initial value: the
/// expression right after its name.
fn field(list: &SyntaxNode, name: &str) -> Option<SyntaxNode> {
    let field = list.children().find(|child| {
        child.kind() == K::Name
            && identifier(child).is_some_and(|written| written.eq_ignore_ascii_case(name))
    })?;
    field
        .next_sibling()
        .filter(|value| value.kind().is_initializer_expression_node())
}

/// The initial value that the variable declaration `declaration` writes.
fn initializer(declaration: &SyntaxNode) -> Option<SyntaxNode> {
    declaration
        .children()
        .find(|child| child.kind().is_initializer_expression_node())
}

/// The text of the first token of `node` that is not whitespace or a comment.
fn identifier(node: &SyntaxNode) -> Option<String> {
    node.descendants_with_tokens()
        .filter_map(|part| part.into_token())
        .find(|token| !token.kind().is_trivia())
        .map(|token| token.text().to_string())
}

/// What trust-hir keyed the node `node` by: its range's start and end.
fn key(node: &SyntaxNode) -> (u32, u32) {
    let range = node.text_range();
    (u32::from(range.start()), u32::from(range.end()))
}

/// The range of `node` from its first token to its last that is not whitespace or a comment: a
/// node's range begins with the trivia before it.
fn trimmed(node: &SyntaxNode) -> TextRange {
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(|part| part.into_token())
        .filter(|token| !token.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return node.text_range();
    };
    let end = tokens
        .last()
        .map_or(first.text_range().end(), |last| last.text_range().end());
    TextRange::new(first.text_range().start(), end)
}

/// The text of the one token of the literal `node` that is a `kind`, after the name of its type
/// (`UINT#`) when it has one.
fn literal_token(node: &SyntaxNode, kind: K) -> Option<String> {
    if node.kind() != K::Literal {
        return None;
    }
    let mut tokens = node
        .children_with_tokens()
        .filter_map(|part| part.into_token())
        .filter(|token| !token.kind().is_trivia());
    let first = tokens.next()?;
    let value = if first.kind() == K::TypedLiteralPrefix {
        tokens.next()?
    } else {
        first
    };
    (value.kind() == kind && tokens.next().is_none()).then(|| value.text().to_string())
}

/// The value of the STRING literal `node` as the runtime holds it, its `$` escapes decoded; none
/// for another expression.
fn string_literal(node: &SyntaxNode) -> Option<String> {
    decode(&literal_token(node, K::StringLiteral)?)
}

/// The value of the integer literal `node`, decimal or based (`2#`, `8#`, `16#`), with its
/// underscores; none for another expression, and for a value that does not fit 64 bits.
fn integer_literal(node: &SyntaxNode) -> Option<u64> {
    let text = literal_token(node, K::IntLiteral)?.replace('_', "");
    let Some((base, digits)) = text.split_once('#') else {
        return text.parse().ok();
    };
    let radix = match base {
        "2" => 2,
        "8" => 8,
        "16" => 16,
        _ => return None,
    };
    u64::from_str_radix(digits, radix).ok()
}

/// The characters of `text`, a STRING literal with its quotes: `$$`, `$'`, `$L`, `$N`, `$P`, `$R`
/// and `$T` in either case, and `$hh` for the character of the code `hh` (IEC 61131-3 Ed.3 §6.3.3,
/// Table 7), as the compiled program decodes them. None for an escape that the lexer lets through
/// and this does not know.
fn decode(text: &str) -> Option<String> {
    let inner = text.strip_prefix('\'')?.strip_suffix('\'')?;
    let mut value = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '$' {
            value.push(character);
            continue;
        }
        let decoded = match characters.next()? {
            '$' => '$',
            '\'' => {
                // The trailing spelling `$'''` denotes one apostrophe, as the program reads it.
                let rest = characters.as_str();
                if !rest.is_empty() && rest.chars().all(|character| character == '\'') {
                    value.push('\'');
                    return Some(value);
                }
                '\''
            }
            'L' | 'l' | 'N' | 'n' => '\n',
            'P' | 'p' => '\u{0C}',
            'R' | 'r' => '\r',
            'T' | 't' => '\t',
            high => {
                let code = high.to_digit(16)? * 16 + characters.next()?.to_digit(16)?;
                char::from_u32(code)?
            }
        };
        value.push(decoded);
    }
    Some(value)
}

#[cfg(test)]
#[path = "socket_literals/tests.rs"]
mod tests;
