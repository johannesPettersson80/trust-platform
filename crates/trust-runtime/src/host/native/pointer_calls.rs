//! The calls through function pointers of a program module (specification 44 §8.5, specification 48
//! RU-18), read from the module's optimised LLVM code, which the compiler writes beside the link.
//!
//! The linked module names the callee of a direct call in a relocation, but nothing of what a call
//! through a pointer reaches. Its LLVM code gives each such call with the types of its result and
//! its parameters, and every use of a function that is no call of it, which takes the function's
//! address. A pointer call reaches the functions of its own types whose address is taken. The direct
//! calls are read too: they say which of the module's address loads are calls (`call_graph`). The
//! compiler lists fewer for some calls (`!callees`), but when it gives two functions with the same
//! code one body, the body keeps the list of one alone.
//!
//! The same code says which functions use a constant that holds addresses, which a CPU's module cannot
//! have (specification 48 RU-13).
//!
//! The reader knows the code that the toolchain's own compiler writes. It refuses a call or a
//! function that it cannot read, so that a form of a later compiler fails the build and is never a
//! call left out.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::iter::Peekable;

use trust_runtime_core::native::image::Target;

use super::call_graph::demangled;
use super::NativeError;

/// The functions that call the kernel's. What they call lies outside the module, and the stack
/// bound adds the kernel's stack for it (specification 44 §8.5). No other crate has this one's name
/// (specification 48 RU-20).
const KERNEL_CALLS: &str = "trust_plc_abi::module::kernel_calls::";

/// What the LLVM code of a module says of its calls through pointers, each function by its symbol.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PointerCalls {
    /// The names of the functions that the code defines, each with the function's own name: a
    /// function that has second names stands under them too.
    pub(super) defined: HashMap<String, String>,
    /// For each function that calls functions of the module directly, those, all by their own names.
    pub(super) direct: BTreeMap<String, BTreeSet<String>>,
    /// For each function that calls through a pointer, the functions that these calls can reach,
    /// all by their own names.
    pub(super) reached: BTreeMap<String, BTreeSet<String>>,
    /// The constants whose value holds an address, such as a table of texts.
    pub(super) address_constants: BTreeSet<String>,
    /// The functions that use one of them, all by their own names.
    pub(super) address_users: BTreeSet<String>,
}

/// The types of a function's result and parameters, or of a call's callee, each as [`type_text`]
/// writes it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Types {
    result: String,
    parameters: Vec<String>,
}

/// What the lines of a module's code say of its functions and calls.
struct Code<'a> {
    /// The type of a number of an address's size.
    address: &'static str,
    /// The functions that the module defines or declares, with their types.
    functions: HashMap<&'a str, Types>,
    defined: HashSet<&'a str>,
    /// Each second name of a function, with the name that it stands for.
    aliases: HashMap<&'a str, &'a str>,
    /// The names whose address the module takes.
    taken: HashSet<&'a str>,
    /// The direct calls: the function that makes each and the name that it calls.
    direct: Vec<(&'a str, &'a str)>,
    /// The calls through pointers: the function that makes each and the types of what it calls.
    calls: Vec<(&'a str, Types)>,
    /// The constants whose value holds an address.
    addresses: HashSet<&'a str>,
    /// Each name that a function's instructions give, with the function.
    uses: Vec<(&'a str, &'a str)>,
}

/// The calls through pointers of the module for `target` whose LLVM code is `llvm`.
///
/// # Errors
///
/// [`NativeError::Module`] for a line that defines or calls a function in a form that this reader
/// does not know.
pub(super) fn read(llvm: &str, target: Target) -> Result<PointerCalls, NativeError> {
    let mut code = Code {
        address: if target.pointer_bytes() == 8 {
            "i64"
        } else {
            "i32"
        },
        functions: HashMap::new(),
        defined: HashSet::new(),
        aliases: HashMap::new(),
        taken: HashSet::new(),
        direct: Vec::new(),
        calls: Vec::new(),
        addresses: HashSet::new(),
        uses: Vec::new(),
    };
    // The function whose body the lines are in.
    let mut body = None;
    for line in llvm.lines() {
        body = code.line(line, body).ok_or_else(|| {
            NativeError::Module(format!(
                "the build cannot read a line of the module's LLVM code, so it does not know what \
                 the module calls (specification 44 §8.5): {}",
                line.trim()
            ))
        })?;
    }
    Ok(code.calls())
}

impl<'a> Code<'a> {
    /// Takes in a line that stands in the function `body`, or outside every function, and gives
    /// the function that the next line stands in; `None` for a line that it cannot read.
    fn line(&mut self, line: &'a str, body: Option<&'a str>) -> Option<Option<&'a str>> {
        if line == "}" {
            return Some(None);
        }
        let mut tokens = Tokens(line).peekable();
        if let Some(caller) = body {
            each_name(Tokens(line), &mut |name| self.uses.push((caller, name)));
            self.instruction(tokens, caller)?;
            return Some(body);
        }
        match tokens.next() {
            Some(Token::Word(word @ ("define" | "declare"))) => {
                let Head::Direct(name, types, _) = head(&mut tokens, self.address)? else {
                    return None;
                };
                self.functions.insert(name, types);
                while let Some(token) = tokens.next() {
                    if token == Token::Word("personality") {
                        // The routine that unwinds: a module aborts on a panic and never calls it.
                        tokens.nth(1)?;
                    } else {
                        self.take(token);
                    }
                }
                if word == "define" {
                    self.defined.insert(name);
                    return Some(Some(name));
                }
            }
            // The compiler's list of what the link has to keep.
            Some(Token::Global("llvm.used" | "llvm.compiler.used")) => {}
            Some(Token::Global(name)) => {
                if tokens.clone().any(|token| token == Token::Word("alias")) {
                    let named = tokens.filter_map(|token| match token {
                        Token::Global(function) => Some(function),
                        _ => None,
                    });
                    self.aliases.insert(name, named.last()?);
                } else {
                    let constant = |token| token == Token::Word("constant");
                    if tokens.clone().any(constant) && holds_address(tokens.clone()) {
                        self.addresses.insert(name);
                    }
                    tokens.for_each(|token| self.take(token));
                }
            }
            _ => {}
        }
        Some(None)
    }

    /// Takes in the instruction `tokens` of the function `caller`; `None` for a call that it
    /// cannot read.
    fn instruction(&mut self, mut tokens: Peekable<Tokens<'a>>, caller: &'a str) -> Option<()> {
        if matches!(tokens.peek(), Some(Token::Local(_))) {
            // The name of its result and the `=` behind it.
            tokens.nth(1);
        }
        while matches!(
            tokens.peek(),
            Some(Token::Word("tail" | "musttail" | "notail"))
        ) {
            tokens.next();
        }
        if !matches!(
            tokens.peek(),
            Some(Token::Word("call" | "invoke" | "callbr"))
        ) {
            tokens.for_each(|token| self.take(token));
            return Some(());
        }
        tokens.next();
        match head(&mut tokens, self.address)? {
            Head::Direct(callee, _, arguments) => {
                self.take(arguments);
                self.direct.push((caller, callee));
            }
            Head::Pointer(types, arguments) => {
                self.take(arguments);
                self.calls.push((caller, types));
            }
            Head::Assembly => {}
        }
        tokens.for_each(|token| self.take(token));
        Some(())
    }

    /// Notes each function that `token` names, in its brackets too, as one whose address the
    /// module takes.
    fn take(&mut self, token: Token<'a>) {
        match token {
            Token::Global(name) => {
                self.taken.insert(name);
            }
            Token::Group(group) => inside(group).for_each(|token| self.take(token)),
            _ => {}
        }
    }

    /// The function that `name` stands for.
    fn function(&self, name: &'a str) -> &'a str {
        let mut function = name;
        // A second name may stand for another one; no chain is longer than their number.
        for _ in 0..self.aliases.len() {
            match self.aliases.get(function) {
                Some(named) => function = named,
                None => break,
            }
        }
        function
    }

    /// The calls of the whole code.
    fn calls(&self) -> PointerCalls {
        let mut direct: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (caller, callee) in &self.direct {
            let callee = self.function(callee);
            if self.defined.contains(callee) {
                direct
                    .entry((*caller).to_owned())
                    .or_default()
                    .insert(callee.to_owned());
            }
        }
        let mut by_types: HashMap<&Types, BTreeSet<&'a str>> = HashMap::new();
        for name in &self.taken {
            let name = self.function(name);
            if let Some(types) = self.functions.get(name) {
                by_types.entry(types).or_default().insert(name);
            }
        }
        let mut reached: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (caller, types) in &self.calls {
            if demangled(caller).starts_with(KERNEL_CALLS) {
                continue;
            }
            let callees = by_types.get(types).into_iter().flatten();
            reached
                .entry((*caller).to_owned())
                .or_default()
                .extend(callees.map(|callee| (*callee).to_owned()));
        }
        let second_names = self.aliases.keys().copied();
        let names = second_names.chain(self.defined.iter().copied());
        let uses = self.uses.iter();
        PointerCalls {
            defined: names
                .map(|name| (name, self.function(name)))
                .filter(|(_, function)| self.defined.contains(function))
                .map(|(name, function)| (name.to_owned(), function.to_owned()))
                .collect(),
            direct,
            reached,
            address_constants: self
                .addresses
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            address_users: uses
                .filter(|(_, name)| self.addresses.contains(name))
                .map(|(function, _)| (*function).to_owned())
                .collect(),
        }
    }
}

/// Gives `with` each name of a function or a constant among `tokens`, those in brackets too.
fn each_name<'a>(tokens: Tokens<'a>, with: &mut impl FnMut(&'a str)) {
    for token in tokens {
        match token {
            Token::Global(name) => with(name),
            Token::Group(group) => each_name(inside(group), with),
            _ => {}
        }
    }
}

/// Whether the value of a constant, `tokens`, holds the address of a function or of another constant. The
/// distance of two addresses (`sub`), which the compiler writes into a table of its own, is a number.
fn holds_address<'a>(tokens: impl Iterator<Item = Token<'a>>) -> bool {
    let mut distance = false;
    for token in tokens {
        let holds = match token {
            Token::Global(_) => true,
            Token::Group(group) => !distance && holds_address(inside(group)),
            _ => false,
        };
        if holds {
            return true;
        }
        distance = token == Token::Word("sub");
    }
    false
}

/// What a call calls, or a function's first line defines, with its arguments or parameters.
enum Head<'a> {
    /// The function of this name.
    Direct(&'a str, Types, Token<'a>),
    /// What a pointer names.
    Pointer(Types, Token<'a>),
    /// Inline assembly, which calls no function: safe Rust has only the empty one of
    /// `core::hint::black_box`.
    Assembly,
}

/// Reads `tokens` from behind `call` or `define` to the end of the parameters: attributes, then
/// the type of the result, which stands last before the name, the name and the parameters. `None`
/// for another form.
fn head<'a>(tokens: &mut Peekable<Tokens<'a>>, address: &str) -> Option<Head<'a>> {
    let mut result = None;
    while let Some(token) = tokens.next() {
        let parameters =
            tokens.next_if(|next| matches!(next, Token::Group(group) if group.starts_with('(')));
        match (token, parameters) {
            (Token::Global(name), Some(parameters)) => {
                let types = types(result?, parameters, address)?;
                return Some(Head::Direct(name, types, parameters));
            }
            (Token::Local(_), Some(parameters)) => {
                let types = types(result?, parameters, address)?;
                return Some(Head::Pointer(types, parameters));
            }
            (Token::Word("asm"), _) => return Some(Head::Assembly),
            // The whole type of a function with a variable number of parameters, which stands in
            // its calls alone: safe Rust calls none.
            (token, Some(_)) if type_text(token, address).is_some() => return None,
            // An attribute, the value in brackets behind one and a number are no types.
            (Token::Word(_) | Token::Local(_) | Token::Group(_), _) => {
                result = type_text(token, address).or(result);
            }
            _ => return None,
        }
    }
    None
}

/// The types of a callee with the result `result` and the parameters or arguments `parameters`,
/// each of which begins with its type; `...` stands for a variable number of them.
fn types(result: String, parameters: Token<'_>, address: &str) -> Option<Types> {
    let Token::Group(group) = parameters else {
        return None;
    };
    let mut parameters = Vec::new();
    let mut at_type = true;
    for token in inside(group) {
        if at_type {
            parameters.push(if token == Token::Word("...") {
                "...".to_owned()
            } else {
                type_text(token, address)?
            });
        }
        at_type = token == Token::Comma;
    }
    Some(Types { result, parameters })
}

/// The type that `token` is: a word such as `i32` and `void`, or a structure, an array or a vector
/// in its brackets. `None` for what is no type, and for a named one, which the compiler gives no
/// parameter and no result.
///
/// An address is written as a number of its size, `address`. The compiler makes no difference
/// between the two when it gives two functions with the same code one body, and the calls of that
/// body have the types of one of them.
fn type_text(token: Token<'_>, address: &str) -> Option<String> {
    let number = |digits: &str| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    match token {
        Token::Word("ptr") => Some(address.to_owned()),
        Token::Word(
            word @ ("void" | "half" | "bfloat" | "float" | "double" | "fp128" | "x86_fp80"
            | "ppc_fp128" | "x86_amx" | "metadata" | "token" | "label"),
        ) => Some(word.to_owned()),
        Token::Word(word) => word
            .strip_prefix('i')
            .is_some_and(number)
            .then(|| word.to_owned()),
        Token::Group(group) if !group.starts_with('(') => {
            let mut text = group[..1].to_owned();
            for part in inside(group) {
                text += " ";
                match part {
                    Token::Comma => text += ",",
                    // The number of an array's or a vector's elements, and the `x` behind it.
                    Token::Word(word) if word == "x" || number(word) => text += word,
                    part => text += &type_text(part, address)?,
                }
            }
            Some(text)
        }
        _ => None,
    }
}

/// A part of a line of LLVM code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'a> {
    /// The name of a function or a constant, `@name`, without its sign and its quotes.
    Global(&'a str),
    /// A name inside a function or a type's, `%name`, with its sign.
    Local(&'a str),
    /// A word or a number.
    Word(&'a str),
    /// Brackets of any kind with all between them; without the closing one where the line ends
    /// first, as at a `switch`.
    Group(&'a str),
    Comma,
    /// The name or the number of metadata, `!name`, a text in quotes or another sign.
    Other,
}

/// The parts of a line of LLVM code, or of what stands between brackets, up to a comment.
#[derive(Clone)]
struct Tokens<'a>(&'a str);

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        let text = self.0.trim_start();
        let first = text.chars().next().filter(|first| *first != ';')?;
        let (token, length) = match first {
            '@' => name(text, Token::Global),
            '!' => (Token::Other, 1 + word_length(&text[1..])),
            '%' => {
                let (_, length) = name(text, Token::Local);
                (Token::Local(&text[..length]), length)
            }
            '(' | '[' | '{' | '<' => {
                let length = group_length(text);
                (Token::Group(&text[..length]), length)
            }
            '"' => (Token::Other, quoted_length(text)),
            ',' => (Token::Comma, 1),
            _ => match word_length(text) {
                0 => (Token::Other, first.len_utf8()),
                length => (Token::Word(&text[..length]), length),
            },
        };
        self.0 = &text[length..];
        Some(token)
    }
}

/// The name behind the sign that `text` begins with, as `token`, and the length of both. A name
/// with other characters than a word's stands in quotes.
fn name<'a>(text: &'a str, token: fn(&'a str) -> Token<'a>) -> (Token<'a>, usize) {
    let name = &text[1..];
    if name.starts_with('"') {
        let length = quoted_length(name);
        let bare = name[1..length].trim_end_matches('"');
        (token(bare), 1 + length)
    } else {
        let length = word_length(name);
        (token(&name[..length]), 1 + length)
    }
}

/// The length of the word that `text` begins with.
fn word_length(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'$' | b'.' | b'_')
        })
        .count()
}

/// The length of the text in quotes that `text` begins with: a quote inside is written `\22`.
fn quoted_length(text: &str) -> usize {
    text[1..].find('"').map_or(text.len(), |end| end + 2)
}

/// The length of the brackets that `text` begins with and of all between them.
fn group_length(text: &str) -> usize {
    let (mut at, mut depth) = (0, 0_usize);
    while let Some(byte) = text.as_bytes().get(at) {
        match byte {
            b'"' => {
                at += quoted_length(&text[at..]);
                continue;
            }
            b'(' | b'[' | b'{' | b'<' => depth += 1,
            b')' | b']' | b'}' | b'>' => depth -= 1,
            _ => {}
        }
        at += 1;
        if depth == 0 {
            break;
        }
    }
    at
}

/// The parts between the brackets of `group`.
fn inside(group: &str) -> Tokens<'_> {
    Tokens(
        group[1..]
            .strip_suffix([')', ']', '}', '>'])
            .unwrap_or(&group[1..]),
    )
}

#[cfg(test)]
#[path = "pointer_calls_tests.rs"]
mod tests;
