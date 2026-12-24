//! What the attributes of library code expand to (specification 48 RU-93 to RU-95).

#[cfg(test)]
mod tests;

use proc_macro2::{Literal, TokenStream};
use quote::{quote, ToTokens};
use syn::{Data, DeriveInput, Error, Ident, ImplItem, ItemImpl, ItemStruct, Type};
use trust_plc_decl::family::{declared, family, is_family_part, kind_constant, members};

use crate::expand::refused;

/// `#[trust_family]`: the type without the attributes that its reader reads, the bit of each of its
/// kinds, and the proof that a family with `converts_from`, and no other, has a `convert`.
pub(crate) fn block_family(args: TokenStream, item: TokenStream) -> TokenStream {
    let Ok(mut parsed) = syn::parse2::<ItemStruct>(item.clone()) else {
        return refused("`#[trust_family]` declares a struct a block family", item);
    };
    let read = family(args, &parsed);
    parsed.attrs.retain(|attribute| !is_family_part(attribute));
    let read = match read {
        Ok(read) => read,
        Err(error) => return with_error(&error, &parsed),
    };
    let ident = &parsed.ident;
    let kinds = read.kinds.iter().enumerate().map(|(number, kind)| {
        let doc = format!("The bit of the kind `{}`, `{}`.", kind.name, kind.block);
        let constant = Ident::new(&kind_constant(&kind.name), ident.span());
        let bit = Literal::u64_suffixed(1 << number);
        quote! {
            #[doc = #doc]
            pub const #constant: u64 = #bit;
        }
    });
    let converts = read.converts_from.map(|_| {
        quote! {
            impl ::trust_plc::__private::ConvertsFrom for #ident {}
            const _: () = ::trust_plc::__private::converting::<#ident>();
        }
    });
    quote! {
        #parsed
        impl #ident {
            #(#kinds)*
        }
        #converts
    }
}

/// `#[members]`: each constant with the bit of its kind and its place among the kind's constants,
/// instead of the member's name, and what they declare for the generated module.
pub(crate) fn member_constants(args: TokenStream, item: TokenStream) -> TokenStream {
    let Ok(mut parsed) = syn::parse2::<ItemImpl>(item.clone()) else {
        return refused("`#[members]` names a kind's members in an `impl`", item);
    };
    let read = match members(args, &parsed) {
        Ok(read) => read,
        Err(error) => return with_error(&error, &parsed),
    };
    let family = &read.family;
    let kind = Ident::new(&kind_constant(&read.kind.to_string()), read.kind.span());
    for (place, item) in (0..).zip(&mut parsed.items) {
        if let ImplItem::Const(constant) = item {
            let ty = &constant.ty;
            let place = Literal::u32_suffixed(place);
            constant.expr = syn::parse_quote!(<#ty>::__numbered(#family::#kind, #place));
        }
    }
    let declared = declared(&read.members);
    quote! {
        #parsed
        impl ::trust_plc::__private::NamedMembers<{ #family::#kind }> for #family {
            const DECLARED: &'static str = #declared;
        }
    }
}

/// `#[derive(State)]`: the structure's fields for the macro of the interface crate that gives it the
/// trait.
pub(crate) fn state(item: TokenStream) -> TokenStream {
    let read = syn::parse2::<DeriveInput>(item).and_then(|item| {
        let fields: Vec<Type> = record_fields(&item)?.cloned().collect();
        Ok((item.ident, fields))
    });
    let (ident, fields) = match read {
        Ok(read) => read,
        Err(error) => return error.to_compile_error(),
    };
    let padding = format!(
        "`{ident}` has padding: put its larger fields first, or fill the gap with a field such as \
         `[u8; 3]` (specification 48 RU-94)"
    );
    quote! {
        ::trust_plc::__private::state!(#ident, #padding #(, #fields)*);
    }
}

/// The types of the fields of a `#[repr(C)]` structure without generic parameters.
fn record_fields(item: &DeriveInput) -> syn::Result<impl Iterator<Item = &Type>> {
    const RECORD: &str = "`State` is derived for a structure with `#[repr(C)]` alone and without \
                          generic parameters (specification 48 RU-94)";
    let other = || Error::new(item.ident.span(), RECORD);
    let Data::Struct(structure) = &item.data else {
        return Err(other());
    };
    let mut in_order = false;
    for attribute in &item.attrs {
        if attribute.path().is_ident("repr") {
            attribute.parse_nested_meta(|meta| {
                in_order = meta.path.is_ident("C");
                if in_order {
                    Ok(())
                } else {
                    Err(meta.error(RECORD))
                }
            })?;
        }
    }
    if !in_order || !item.generics.params.is_empty() {
        return Err(other());
    }
    Ok(structure.fields.iter().map(|field| &field.ty))
}

/// `item` with `error`, so that what names the item does not fail too.
fn with_error(error: &Error, item: &impl ToTokens) -> TokenStream {
    let error = error.to_compile_error();
    quote! { #error #item }
}
