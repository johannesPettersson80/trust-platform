//! The block families of a library's crate as its modules declare them (specification 48 RU-93): the
//! types with `#[trust_family]`, the `impl`s that name their blocks' members, and the list at the
//! crate's root. They name each other by the types' names, which a crate gives once. That a family has
//! its code, and that the compiler reads the same members, the compiler proves.

use proc_macro2::Span;
use syn::ext::IdentExt as _;
use syn::punctuated::Punctuated;
use syn::{ItemImpl, ItemMacro, ItemStruct, Path, Token};
use trust_plc_decl::family::{self, Family, Member, Members};

use super::super::RustPouError;
use super::{arguments, Module, Walk};

/// A block family of a library's crate.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryFamily {
    /// The family as its attributes declare it.
    pub family: Family,
    /// The members that its code names of each kind's blocks, in the order of the kinds.
    pub members: Vec<Vec<Member>>,
    /// The file that declares it.
    pub file: String,
    /// The line of its type in that file, 1-based.
    pub line: usize,
    /// The path the program's generated code names its type by from the crate's root.
    pub path: Vec<String>,
}

impl LibraryFamily {
    /// The refusal of the family when no `impl` names the members of one of its kinds: its code could
    /// name them only where the build does not read them, and would get another member's number.
    pub(in super::super) fn without_members(&self) -> Option<RustPouError> {
        let kind = self.members.iter().position(Vec::is_empty)?;
        let (item, kind) = (&self.family.item, &self.family.kinds[kind].name);
        let message = format!(
            "no `impl` with `#[members(kind = {kind})]` names the members of that kind of `{item}`: it is \
             written by this name and not by a macro (specification 48 RU-93)"
        );
        Some(RustPouError {
            line: self.line,
            column: 1,
            ..RustPouError::of_file(&self.file, message)
        })
    }
}

/// Where the walk found something: its file and its place there.
type At = (String, Span);

/// What the walk found of the crate's families, before it knows how they belong together.
#[derive(Default)]
pub(super) struct Families {
    types: Vec<(Family, Module, At)>,
    members: Vec<(Members, At)>,
    /// The types that `trust_plc::families!` lists.
    listed: Vec<(String, At)>,
}

impl Walk<'_> {
    /// The block family that the struct `item` of `module` declares, when `#[trust_family]` marks it.
    pub(super) fn family(&mut self, label: &str, module: &Module, item: &ItemStruct) {
        let Some(attribute) = item.attrs.iter().find(|marked| family::is_family(marked)) else {
            return;
        };
        match family::family(arguments(attribute), item) {
            Ok(family) => {
                let at = (label.to_string(), item.ident.span());
                self.families.types.push((family, module.clone(), at));
            }
            Err(error) => self.error(label, error.span(), error.to_string()),
        }
    }

    /// The members that the `impl` block `item` names of a kind's blocks, when `#[members]` marks it.
    pub(super) fn family_members(&mut self, label: &str, item: &ItemImpl) {
        let Some(attribute) = item.attrs.iter().find(|marked| family::is_members(marked)) else {
            return;
        };
        match family::members(arguments(attribute), item) {
            Ok(members) => {
                let at = (label.to_string(), members.kind.span());
                self.families.members.push((members, at));
            }
            Err(error) => self.error(label, error.span(), error.to_string()),
        }
    }

    /// The types that `trust_plc::families!` lists, when `item` at the crate's root is that; a macro of
    /// that name without the SDK's path is the crate's own.
    pub(super) fn listed_families(&mut self, label: &str, item: &ItemMacro) {
        let path = item.mac.path.segments.iter();
        if !path.map(|part| &part.ident).eq(["trust_plc", "families"]) {
            return;
        }
        let list = Punctuated::<Path, Token![,]>::parse_terminated;
        match item.mac.parse_body_with(list) {
            Ok(paths) => {
                let types = paths.iter().filter_map(|path| path.segments.last());
                let types = types.map(|segment| {
                    let at = (label.to_string(), segment.ident.span());
                    (segment.ident.unraw().to_string(), at)
                });
                self.families.listed.extend(types);
            }
            Err(error) => self.error(label, error.span(), error.to_string()),
        }
    }

    /// The crate's families in the order of its list, each with its members; what breaks RU-93 is an
    /// error where it stands.
    pub(super) fn joined_families(&mut self) -> Vec<LibraryFamily> {
        let Families {
            types,
            members,
            listed,
        } = std::mem::take(&mut self.families);
        let mut refused: Vec<(At, String)> = Vec::new();
        let mut families: Vec<LibraryFamily> = Vec::new();
        for (family, module, at) in types {
            let mut path = module.path.clone();
            path.push(family.item.clone());
            let reached = self.reach(module.public, &path, &module.path, &family.item);
            let clash = families
                .iter()
                .find(|other| other.family.item == family.item || other.family.name == family.name);
            if let Some(why) = refusal(&family, &module, clash, reached.is_some()) {
                refused.push((at.clone(), why));
            }
            if !listed.iter().any(|(item, _)| *item == family.item) {
                refused.push((at.clone(), unlisted(&family.item)));
            }
            families.push(LibraryFamily {
                members: vec![Vec::new(); family.kinds.len()],
                line: at.1.start().line,
                file: at.0,
                path: reached.unwrap_or(path),
                family,
            });
        }
        for (index, (item, at)) in listed.iter().enumerate() {
            let known = families.iter().any(|family| family.family.item == *item);
            let twice = listed[..index].iter().any(|(other, _)| other == item);
            if !known || twice {
                let why = if known {
                    "is listed twice"
                } else {
                    "is no block family of this crate: `#[trust_family]` declares one"
                };
                let message = format!("`{item}` {why} (specification 48 RU-93)");
                refused.push((at.clone(), message));
            }
        }
        for (named, at) in members {
            if let Err(why) = give_members(&mut families, &named) {
                refused.push((at, format!("{why} (specification 48 RU-93)")));
            }
        }
        for ((file, span), message) in refused {
            self.error(&file, span, message);
        }
        let place = |family: &LibraryFamily| {
            let item = &family.family.item;
            listed.iter().position(|(listed, _)| listed == item)
        };
        families.sort_by_key(place);
        families
    }
}

/// Why the crate cannot have `family`, declared in `module`, beside `clash`, the family of the same
/// type or name before it.
fn refusal(
    family: &Family,
    module: &Module,
    clash: Option<&LibraryFamily>,
    reached: bool,
) -> Option<String> {
    let item = &family.item;
    if let Some(other) = clash {
        let same = if other.family.item == *item {
            format!("the type `{item}`")
        } else {
            format!("the name \"{}\"", family.name)
        };
        return Some(format!(
            "{same} is another block family's: at {}:{} (specification 48 RU-93)",
            other.file, other.line
        ));
    }
    if !reached {
        let module = module.path.join("::");
        return Some(format!(
            "the block family `{item}` lies in the module `{module}`, which is not public: declare \
             the modules `pub mod`, or re-export it in the crate's root with `pub use \
             {module}::{item};`, so that the program's generated code can call it (specification 48 \
             RU-93)"
        ));
    }
    None
}

fn unlisted(item: &str) -> String {
    format!(
        "the block family `{item}` is not listed: `trust_plc::families!({item});` at the crate's root \
         (specification 48 RU-93)"
    )
}

/// Gives the family of `named` the members that it names of a kind's blocks.
fn give_members(families: &mut [LibraryFamily], named: &Members) -> Result<(), String> {
    let of = named.family.segments.last();
    let of = of.map_or_else(String::new, |segment| segment.ident.unraw().to_string());
    let family = families
        .iter_mut()
        .find(|family| family.family.item == of)
        .ok_or_else(|| format!("`{of}` is no block family of this crate"))?;
    let kinds = &family.family.kinds;
    let Some(kind) = kinds.iter().position(|kind| named.kind == kind.name) else {
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name.as_str()).collect();
        let (kind, names) = (&named.kind, names.join(", "));
        return Err(format!(
            "`{kind}` is no kind of `{of}`, which has the kinds {names}"
        ));
    };
    if !family.members[kind].is_empty() {
        return Err(format!(
            "another `impl` names the members of `{}` already: one names them all",
            named.kind
        ));
    }
    family.members[kind].clone_from(&named.members);
    Ok(())
}
