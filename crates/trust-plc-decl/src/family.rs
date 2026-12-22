//! The block families of a library's Rust code (specification 48 RU-93, RU-96): what
//! `#[trust_family]` and the attributes below it declare, and the members of the families' blocks
//! ([`members`]).

mod members;
#[cfg(test)]
mod tests;

use std::ops::RangeInclusive;

use proc_macro2::{Span, TokenStream};
use syn::meta::ParseNestedMeta;
use syn::parse::Parser as _;
use syn::spanned::Spanned as _;
use syn::{Attribute, Error, Ident, ItemStruct, LitInt, LitStr, Token, Visibility};

pub use members::{declared, is_members, members, Access, Member, Members};

/// The most kinds of a family: a kind is a bit of the methods' `KINDS` (RU-95).
const MOST_KINDS: usize = 64;
/// The most bytes of one staged record (specification 44 NX-28).
const LARGEST_RECORD: u32 = 0x0FFF_FFFF;
/// The attributes that `#[trust_family]` reads.
const PARTS: [&str; 4] = ["kinds", "needs", "budget", "stages"];

/// A block family, as its library's code declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// Its name, the second field of the image's family table (specification 44 NX-23).
    pub name: String,
    /// The Rust type's name.
    pub item: String,
    /// The version of its records.
    pub version: u32,
    /// The oldest version that its `convert` accepts; none without `convert`.
    pub converts_from: Option<u32>,
    /// The most instances that it serves; none without a limit.
    pub max_instances: Option<u32>,
    /// Its kinds, 1 to 64: a kind's number is its place here.
    pub kinds: Vec<Kind>,
    /// The system families that its code calls.
    pub needs: Vec<Need>,
    /// The longest that one call of each part may take.
    pub budget: PartBudgets,
    /// The most that it stages.
    pub stages: Stages,
}

/// A kind of a family: a function block type that the library declares in Structured Text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// Its name in the family's code, `Client`.
    pub name: String,
    /// The qualified name of its type, `Comm.TcpClient`.
    pub block: String,
}

/// A system family that a family's code calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    /// The number of the kind that needs it; none when the family does.
    pub kind: Option<usize>,
    /// Its name, `net`.
    pub system: String,
    /// The oldest version of it that the code can use.
    pub version: u32,
}

/// The longest that one call of each part of a family may take, in nanoseconds (RU-96).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartBudgets {
    /// The exchange.
    pub exchange_ns: u64,
    /// The operation.
    pub operation_ns: u64,
    /// One call of the lifecycle.
    pub lifecycle_ns: u64,
}

/// The most that a family stages (RU-96).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stages {
    /// The bytes of its largest record.
    pub largest: u32,
    /// By one exchange.
    pub exchange: StagedBytes,
    /// By one Retire.
    pub retire: StagedBytes,
    /// By a Stop.
    pub stop: StagedBytes,
    /// The bytes of the queue that the renumbering call fills.
    pub renumber: u32,
}

/// The bytes of the queue that one call fills at most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedBytes {
    /// For the family as a whole.
    pub family: u32,
    /// For one instance of each kind, in the order of the kinds.
    pub kinds: Vec<u32>,
}

/// Whether `attribute` is `#[trust_family]`, also written with its crate's path.
#[must_use]
pub fn is_family(attribute: &Attribute) -> bool {
    crate::last_segment_is(attribute, "trust_family")
}

/// Whether `attribute` is one that `#[trust_family]` reads: `#[kinds]`, `#[needs]`, `#[budget]` or
/// `#[stages]`.
#[must_use]
pub fn is_family_part(attribute: &Attribute) -> bool {
    PARTS
        .iter()
        .any(|part| crate::last_segment_is(attribute, part))
}

/// The constant of the family's type that holds the bit of the kind `name` (RU-95): `TCP_CLIENT` of
/// `TcpClient`.
#[must_use]
pub fn kind_constant(name: &str) -> String {
    let mut constant = String::new();
    let mut after_small = false;
    for character in name.chars() {
        if after_small && character.is_uppercase() {
            constant.push('_');
        }
        after_small = character.is_lowercase() || character.is_ascii_digit();
        constant.extend(character.to_uppercase());
    }
    constant
}

/// Reads the family that `item` declares, whose `#[trust_family]` has the arguments `args`.
///
/// # Errors
///
/// An error at the part of the declaration that breaks a rule of RU-93 or RU-96.
pub fn family(args: TokenStream, item: &ItemStruct) -> Result<Family, Error> {
    let at = item.ident.span();
    if !matches!(item.vis, Visibility::Public(_)) || !item.generics.params.is_empty() {
        return Err(Error::new(
            at,
            "a block family is a `pub` type without generic parameters: the program's generated \
             code names it (specification 48 RU-93)",
        ));
    }
    let own = own(args, at)?;
    let kinds = kinds(required(item, "kinds", "Client = \"Comm.TcpClient\"")?)?;
    let needs = match part(item, "needs")? {
        Some(attribute) => needs(attribute, &kinds)?,
        None => Vec::new(),
    };
    let budget = budget(required(
        item,
        "budget",
        "exchange = \"20us\", operation = \"200us\", lifecycle = \"1ms\"",
    )?)?;
    let stages = stages(
        required(item, "stages", "largest = 200, exchange(Client = 768)")?,
        &kinds,
    )?;
    Ok(Family {
        name: own.name,
        item: item.ident.to_string(),
        version: own.version,
        converts_from: own.converts_from,
        max_instances: own.max_instances,
        kinds,
        needs,
        budget,
        stages,
    })
}

/// What `#[trust_family(...)]` itself says.
struct Own {
    name: String,
    version: u32,
    converts_from: Option<u32>,
    max_instances: Option<u32>,
}

fn own(args: TokenStream, at: Span) -> Result<Own, Error> {
    let (mut name, mut version) = (None, None);
    let (mut converts_from, mut max_instances) = (None, None);
    let reader = syn::meta::parser(|meta| {
        if meta.path.is_ident("name") {
            let text = text(&meta)?;
            if text.value().is_empty() {
                return Err(Error::new(
                    text.span(),
                    "a block family's name is not empty",
                ));
            }
            once(&mut name, text.value(), &meta)
        } else if meta.path.is_ident("version") {
            once(&mut version, number(&meta, 1..=u32::MAX)?, &meta)
        } else if meta.path.is_ident("converts_from") {
            once(&mut converts_from, number(&meta, 1..=u32::MAX)?, &meta)
        } else if meta.path.is_ident("max_instances") {
            once(&mut max_instances, number(&meta, 1..=u32::MAX)?, &meta)
        } else {
            Err(meta.error(
                "`#[trust_family]` takes `name`, `version`, `converts_from` and `max_instances` \
                 (specification 48 RU-93)",
            ))
        }
    });
    reader.parse2(args)?;
    let (Some(name), Some(version)) = (name, version) else {
        return Err(Error::new(
            at,
            "a block family has a name and the version of its records: \
             `#[trust_family(name = \"sockets\", version = 1)]` (specification 48 RU-93)",
        ));
    };
    if converts_from.is_some_and(|oldest| oldest >= version) {
        return Err(Error::new(
            at,
            "`converts_from` is a version before the family's own, whose records `convert` reads \
             (specification 48 RU-93)",
        ));
    }
    Ok(Own {
        name,
        version,
        converts_from,
        max_instances,
    })
}

fn kinds(attribute: &Attribute) -> Result<Vec<Kind>, Error> {
    let mut kinds: Vec<Kind> = Vec::new();
    attribute.parse_nested_meta(|meta| {
        let name = meta.path.require_ident()?.to_string();
        let block = text(&meta)?;
        let block = crate::structured_text_name(&block.value(), block.span())?;
        if name == "family" {
            return Err(meta.error("`family` names the family as a whole in `#[stages]`"));
        }
        if kinds.len() == MOST_KINDS {
            return Err(meta.error("a block family has 64 kinds at most (specification 48 RU-93)"));
        }
        let constant = kind_constant(&name);
        if kinds.iter().any(|kind| {
            kind_constant(&kind.name) == constant || kind.block.eq_ignore_ascii_case(&block)
        }) {
            return Err(meta.error(
                "each kind of a block family has its own name and its own function block type \
                 (specification 48 RU-93)",
            ));
        }
        kinds.push(Kind { name, block });
        Ok(())
    })?;
    if kinds.is_empty() {
        return Err(Error::new(
            attribute.span(),
            "a block family has a kind at least (specification 48 RU-93)",
        ));
    }
    Ok(kinds)
}

fn needs(attribute: &Attribute, kinds: &[Kind]) -> Result<Vec<Need>, Error> {
    let mut needs: Vec<Need> = Vec::new();
    attribute.parse_nested_meta(|meta| {
        let first = meta.path.require_ident()?;
        let (kind, system) = if meta.input.peek(Token![:]) {
            meta.input.parse::<Token![:]>()?;
            let system: Ident = meta.input.parse()?;
            (Some(kind_of(first, kinds)?), system.to_string())
        } else {
            (None, first.to_string())
        };
        let version = number(&meta, 1..=u32::MAX)?;
        if needs
            .iter()
            .any(|need| (need.kind, &need.system) == (kind, &system))
        {
            return Err(meta.error("a system family is needed once, by the family or by a kind"));
        }
        needs.push(Need {
            kind,
            system,
            version,
        });
        Ok(())
    })?;
    Ok(needs)
}

fn budget(attribute: &Attribute) -> Result<PartBudgets, Error> {
    let (mut exchange, mut operation, mut lifecycle) = (None, None, None);
    attribute.parse_nested_meta(|meta| {
        let part = if meta.path.is_ident("exchange") {
            &mut exchange
        } else if meta.path.is_ident("operation") {
            &mut operation
        } else if meta.path.is_ident("lifecycle") {
            &mut lifecycle
        } else {
            return Err(meta.error(WHOLE_BUDGET));
        };
        once(part, crate::budget::duration(&text(&meta)?)?, &meta)
    })?;
    match (exchange, operation, lifecycle) {
        (Some(exchange_ns), Some(operation_ns), Some(lifecycle_ns)) => Ok(PartBudgets {
            exchange_ns,
            operation_ns,
            lifecycle_ns,
        }),
        _ => Err(Error::new(attribute.span(), WHOLE_BUDGET)),
    }
}

const WHOLE_BUDGET: &str = "a block family's budget names the longest that one call of its \
                            `exchange`, its `operation` and its `lifecycle` may take \
                            (specification 48 RU-96)";

fn stages(attribute: &Attribute, kinds: &[Kind]) -> Result<Stages, Error> {
    let (mut largest, mut renumber) = (None, None);
    let (mut exchange, mut retire, mut stop) = (None, None, None);
    attribute.parse_nested_meta(|meta| {
        if meta.path.is_ident("largest") {
            once(&mut largest, number(&meta, 1..=LARGEST_RECORD)?, &meta)
        } else if meta.path.is_ident("renumber") {
            once(&mut renumber, number(&meta, 0..=u32::MAX)?, &meta)
        } else if meta.path.is_ident("exchange") {
            once(&mut exchange, staged_bytes(&meta, kinds)?, &meta)
        } else if meta.path.is_ident("retire") {
            once(&mut retire, staged_bytes(&meta, kinds)?, &meta)
        } else if meta.path.is_ident("stop") {
            once(&mut stop, staged_bytes(&meta, kinds)?, &meta)
        } else {
            Err(meta.error(
                "`#[stages]` takes `largest`, `exchange(...)`, `retire(...)`, `stop(...)` and \
                 `renumber` (specification 48 RU-96)",
            ))
        }
    })?;
    let renumber = renumber.unwrap_or(0);
    // A handle to close is a record of 4 bytes.
    let least = if renumber > 0 { 4 } else { 1 };
    let Some(largest) = largest.filter(|largest| *largest >= least) else {
        return Err(Error::new(
            attribute.span(),
            "`#[stages]` names `largest`, the bytes of the largest record that the family stages, 4 \
             at least when it closes handles as an online change renumbers it (specification 48 \
             RU-96)",
        ));
    };
    let none = || StagedBytes {
        family: 0,
        kinds: vec![0; kinds.len()],
    };
    Ok(Stages {
        largest,
        exchange: exchange.unwrap_or_else(none),
        retire: retire.unwrap_or_else(none),
        stop: stop.unwrap_or_else(none),
        renumber,
    })
}

/// The bounds of one call, `(family = 0, Client = 768)`.
fn staged_bytes(call: &ParseNestedMeta<'_>, kinds: &[Kind]) -> Result<StagedBytes, Error> {
    let mut family = None;
    let mut of_kinds = vec![None; kinds.len()];
    call.parse_nested_meta(|meta| {
        let bound = if meta.path.is_ident("family") {
            &mut family
        } else {
            &mut of_kinds[kind_of(meta.path.require_ident()?, kinds)?]
        };
        once(bound, number(&meta, 0..=u32::MAX)?, &meta)
    })?;
    Ok(StagedBytes {
        family: family.unwrap_or(0),
        kinds: of_kinds
            .into_iter()
            .map(|bound| bound.unwrap_or(0))
            .collect(),
    })
}

/// The number of the kind `name`.
fn kind_of(name: &Ident, kinds: &[Kind]) -> Result<usize, Error> {
    kinds
        .iter()
        .position(|kind| name == &kind.name)
        .ok_or_else(|| Error::new(name.span(), format!("`#[kinds]` names no kind `{name}`")))
}

/// The attribute `name` below `#[trust_family]`, once at most.
fn part<'a>(item: &'a ItemStruct, name: &str) -> Result<Option<&'a Attribute>, Error> {
    let mut found = item
        .attrs
        .iter()
        .filter(|attribute| crate::last_segment_is(attribute, name));
    let first = found.next();
    match found.next() {
        Some(second) => Err(Error::new(
            second.span(),
            format!("`#[{name}]` is given twice"),
        )),
        None => Ok(first),
    }
}

fn required<'a>(item: &'a ItemStruct, name: &str, example: &str) -> Result<&'a Attribute, Error> {
    part(item, name)?.ok_or_else(|| {
        Error::new(
            item.ident.span(),
            format!(
                "a block family has `#[{name}({example})]` below its `#[trust_family]` \
                 (specification 48 RU-93)"
            ),
        )
    })
}

/// Keeps `value` in `slot`, which an attribute fills once.
fn once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta<'_>) -> Result<(), Error> {
    if slot.replace(value).is_some() {
        return Err(meta.error("this is given twice"));
    }
    Ok(())
}

fn text(meta: &ParseNestedMeta<'_>) -> Result<LitStr, Error> {
    meta.value()?.parse()
}

fn number(meta: &ParseNestedMeta<'_>, range: RangeInclusive<u32>) -> Result<u32, Error> {
    let number: LitInt = meta.value()?.parse()?;
    let value = number.base10_parse().ok();
    value.filter(|value| range.contains(value)).ok_or_else(|| {
        Error::new(
            number.span(),
            format!(
                "this is a whole number from {} to {}",
                range.start(),
                range.end()
            ),
        )
    })
}
