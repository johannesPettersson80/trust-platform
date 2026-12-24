//! The members of a family's blocks that its code names (specification 48 RU-93): the constants of an
//! `impl` with `#[members(kind = Client)]`.

use proc_macro2::TokenStream;
use syn::parse::Parser as _;
use syn::spanned::Spanned as _;
use syn::{
    Attribute, Error, Expr, ExprLit, GenericArgument, Ident, ImplItem, ImplItemConst, ItemImpl,
    Lit, LitStr, Path, PathArguments, Type,
};

use crate::types::{wrapped, DataType};

const MEMBER: &str = "`#[members]` holds constants that each name a member of the kind's blocks: \
                      `pub const PORT: In<Sockets, u16> = In::new(\"Port\");`, an `Out<F, T>`, a \
                      `Buf<F>`, or an `Optional<...>` of one of them (specification 48 RU-93)";

/// The members of a kind's blocks that the family's code names.
#[derive(Clone)]
pub struct Members {
    /// The kind, as the family's `#[kinds]` names it.
    pub kind: Ident,
    /// The family's type.
    pub family: Path,
    /// The members, in the order of their constants.
    pub members: Vec<Member>,
}

/// A member of a kind's blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Its name in the function block.
    pub name: String,
    /// What the family's code may do with it.
    pub access: Access,
    /// Whether only types derived from the kind have it.
    pub optional: bool,
}

/// What a family's code may do with a member.
#[derive(Clone, Debug, PartialEq)]
pub enum Access {
    /// Read a member of this type.
    In(DataType),
    /// Read and write a member of this type.
    Out(DataType),
    /// Reach the program's variable behind an in-out `ARRAY[*] OF BYTE`.
    Buf,
}

/// The members `members` as one text, which others give only when their names, types and access, and
/// which of them are optional, are the same: `#[members]` leaves it in the compiled crate, where the
/// generated module compares it with that of the members that the build read. A name stands in quotes,
/// for a crate may write any text as one, that of other members included.
#[must_use]
pub fn declared(members: &[Member]) -> String {
    let texts = members.iter().map(|member| {
        let access = match &member.access {
            Access::In(value) => format!("In {}", value.iec()),
            Access::Out(value) => format!("Out {}", value.iec()),
            Access::Buf => "Buf".to_string(),
        };
        let optional = if member.optional { "Optional " } else { "" };
        format!("{:?}: {optional}{access}; ", member.name)
    });
    texts.collect()
}

/// Whether `attribute` is `#[members]`, also written with its crate's path.
#[must_use]
pub fn is_members(attribute: &Attribute) -> bool {
    crate::last_segment_is(attribute, "members")
}

/// Reads the members that the constants of `item` name, whose `#[members]` has the arguments `args`.
///
/// # Errors
///
/// An error at the part of the `impl` that breaks a rule of RU-93.
pub fn members(args: TokenStream, item: &ItemImpl) -> Result<Members, Error> {
    let mut kind: Option<Ident> = None;
    let reader = syn::meta::parser(|meta| {
        if !meta.path.is_ident("kind") {
            return Err(meta.error("`#[members]` takes `kind`, one of the family's `#[kinds]`"));
        }
        super::once(&mut kind, meta.value()?.parse()?, &meta)
    });
    reader.parse2(args)?;
    let at = item.self_ty.span();
    let kind = kind.ok_or_else(|| {
        Error::new(
            at,
            "`#[members(kind = Client)]` says whose members these are (specification 48 RU-93)",
        )
    })?;
    let mut family: Option<Path> = None;
    let mut members: Vec<Member> = Vec::new();
    for item in &item.items {
        let ImplItem::Const(constant) = item else {
            return Err(Error::new(item.span(), MEMBER));
        };
        let (of, member) = member(constant)?;
        if !same_path(family.get_or_insert_with(|| of.clone()), &of) {
            return Err(Error::new(
                of.span(),
                "the members of a kind belong to one family",
            ));
        }
        if members
            .iter()
            .any(|other| other.name.eq_ignore_ascii_case(&member.name))
        {
            return Err(Error::new(
                constant.ident.span(),
                "another constant names this member already",
            ));
        }
        members.push(member);
    }
    Ok(Members {
        kind,
        family: family.ok_or_else(|| Error::new(at, MEMBER))?,
        members,
    })
}

/// The family and the member that `constant` names.
fn member(constant: &ImplItemConst) -> Result<(Path, Member), Error> {
    let other = || Error::new(constant.ident.span(), MEMBER);
    let inner = wrapped(&constant.ty, "Optional");
    let (outer, _) = generic(&constant.ty).ok_or_else(other)?;
    let (access, types) = generic(inner.unwrap_or(&constant.ty)).ok_or_else(other)?;
    let (family, access) = match (access.to_string().as_str(), types.as_slice()) {
        ("In", [family, value]) => (family, Access::In(DataType::of(value)?)),
        ("Out", [family, value]) => (family, Access::Out(DataType::of(value)?)),
        ("Buf", [family]) => (family, Access::Buf),
        _ => return Err(other()),
    };
    let Type::Path(family) = family else {
        return Err(other());
    };
    // The block's own declaration says whether it is a member's: the build finds it there.
    let name = given_name(&constant.expr, outer).ok_or_else(other)?;
    let member = Member {
        name: name.value(),
        access,
        optional: inner.is_some(),
    };
    Ok((family.path.clone(), member))
}

/// The name of the type `ty` and its type arguments: `In` with `F` and `T` of `In<F, T>`.
fn generic(ty: &Type) -> Option<(&Ident, Vec<&Type>)> {
    let Type::Path(path) = ty else {
        return None;
    };
    let segment = path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    let types = arguments.args.iter().filter_map(|argument| match argument {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    });
    Some((&segment.ident, types.collect()))
}

/// The text of `outer::new("...")`.
fn given_name<'e>(value: &'e Expr, outer: &Ident) -> Option<&'e LitStr> {
    let Expr::Call(call) = value else {
        return None;
    };
    let Expr::Path(function) = &*call.func else {
        return None;
    };
    let mut segments = function.path.segments.iter().rev();
    if segments.next()?.ident != "new" || segments.next()?.ident != *outer {
        return None;
    }
    match call.args.iter().collect::<Vec<_>>().as_slice() {
        [Expr::Lit(ExprLit {
            lit: Lit::Str(name),
            ..
        })] => Some(name),
        _ => None,
    }
}

fn same_path(one: &Path, other: &Path) -> bool {
    let names = |path: &Path| -> Vec<Ident> {
        path.segments
            .iter()
            .map(|segment| segment.ident.clone())
            .collect()
    };
    names(one) == names(other)
}
