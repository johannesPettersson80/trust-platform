//! The attributes of library code expand as specification 48 RU-93 to RU-95 give. What the expansion does
//! is proven by the attributes' examples and by `trust-plc`'s tests, which compile it.

use proc_macro2::TokenStream;
use quote::{quote, ToTokens};
use syn::{ImplItem, Item};

use super::{block_family, member_constants, state};

fn items(expansion: TokenStream) -> Vec<Item> {
    let file: syn::File = syn::parse2(expansion).expect("the expansion is Rust items");
    file.items
}

/// The text of `tokens` without its spaces, which tell only how a token stands beside the next.
fn text(tokens: &impl ToTokens) -> String {
    tokens.to_token_stream().to_string().replace(' ', "")
}

/// Each constant of `item` as its name and its value.
fn constants(item: &Item) -> Vec<(String, String)> {
    let Item::Impl(block) = item else {
        panic!("no impl: {}", item.to_token_stream());
    };
    let constants = block.items.iter().map(|item| match item {
        ImplItem::Const(constant) => (constant.ident.to_string(), text(&constant.expr)),
        other => panic!("no constant: {}", other.to_token_stream()),
    });
    constants.collect()
}

/// RU-95: the bit of kind `k` is bit `k`, so 1, 2 and 4. Catches a kind whose code runs for another's
/// blocks, and an attribute that stays on the type, which the compiler does not know.
#[test]
fn a_family_gains_the_bit_of_each_of_its_kinds() {
    let expanded = items(block_family(
        quote!(name = "sockets", version = 1),
        quote! {
            /// Comm's TCP and UDP blocks.
            #[kinds(TcpClient = "Comm.TcpClient", Server = "Comm.TcpServer", Udp = "Comm.UdpSocket")]
            #[needs(net = 1)]
            #[budget(exchange = "20us", operation = "200us", lifecycle = "1ms")]
            #[stages(largest = 200)]
            #[derive(Debug)]
            pub struct Sockets;
        },
    ));

    let [Item::Struct(family), bits] = expanded.as_slice() else {
        panic!("a struct and its constants, and no proof of a `convert`");
    };
    let kept = family.attrs.iter().map(|attribute| {
        let path = attribute.path();
        path.to_token_stream().to_string()
    });
    assert_eq!(kept.collect::<Vec<_>>(), ["doc", "derive"]);
    let bits = constants(bits);
    let expected = [("TCP_CLIENT", "1u64"), ("SERVER", "2u64"), ("UDP", "4u64")];
    let expected = expected.map(|(name, bit)| (name.to_string(), bit.to_string()));
    assert_eq!(bits, expected);
}

/// RU-93: a family that declares `converts_from` proves in its own crate that it has a `convert`.
/// Catches a program whose online change finds no code for the records that its library says it reads.
#[test]
fn a_family_that_converts_proves_its_code() {
    let expanded = items(block_family(
        quote!(name = "sockets", version = 2, converts_from = 1),
        quote! {
            #[kinds(Client = "Comm.TcpClient")]
            #[budget(exchange = "20us", operation = "200us", lifecycle = "1ms")]
            #[stages(largest = 200)]
            pub struct Sockets;
        },
    ));

    let [_, _, marker, proof] = expanded.as_slice() else {
        panic!("a struct, its constants, the marker and the proof");
    };
    let declares = quote!(
        impl ::trust_plc::__private::ConvertsFrom for Sockets {}
    );
    let proves = quote!(
        const _: () = ::trust_plc::__private::converting::<Sockets>();
    );
    assert_eq!(
        (text(marker), text(proof)),
        (text(&declares), text(&proves))
    );
}

/// RU-93: a constant's number is its place in its `impl`, from 0, which the build counts too, and the
/// compiled crate says what its constants declare. Catches one that reads its neighbour, and constants
/// that the generated module cannot compare with those that the build read.
#[test]
fn a_members_constant_holds_its_kind_and_its_place() {
    let expanded = items(member_constants(
        quote!(kind = TcpClient),
        quote! {
            impl Client {
                /// Opens the connection.
                pub const ENABLE: In<comm::Sockets, bool> = In::new("Enable");
                const RESULT: Optional<Out<comm::Sockets, u32>> = Optional::new("SockResult");
                pub const TX: Buf<comm::Sockets> = Buf::new("TxBuffer");
            }
        },
    ));

    let [block, declared] = expanded.as_slice() else {
        panic!("the impl and what it declares");
    };
    let expected = [
        ("ENABLE", quote!(In<comm::Sockets, bool>), 0_u32),
        ("RESULT", quote!(Optional<Out<comm::Sockets, u32>>), 1),
        ("TX", quote!(Buf<comm::Sockets>), 2),
    ];
    let expected = expected.map(|(name, ty, place)| {
        let value = quote!(<#ty>::__numbered(comm::Sockets::TCP_CLIENT, #place));
        (name.to_string(), text(&value))
    });
    assert_eq!(constants(block), expected);
    let kind = quote!(
        impl ::trust_plc::__private::NamedMembers<{ comm::Sockets::TCP_CLIENT }> for comm::Sockets
    );
    assert!(
        text(declared).starts_with(&text(&kind)),
        "{}",
        text(declared)
    );
    // `text` leaves out the spaces.
    let members = format!(
        "{:?}",
        "\"Enable\":InBOOL;\"SockResult\":OptionalOutUDINT;\"TxBuffer\":Buf;"
    );
    let expected = [("DECLARED".to_string(), members)];
    assert_eq!(constants(declared), expected);
}

/// What breaks a rule stays in the crate beside its error. Catches errors of the compiler about a type
/// that the author has written.
#[test]
fn a_refused_declaration_stays_beside_its_error() {
    let family = block_family(
        quote!(),
        quote!(
            pub struct Sockets;
        ),
    );
    let members = member_constants(quote!(), quote!(impl Client {}));
    let misplaced = block_family(
        quote!(),
        quote!(
            fn sockets() {}
        ),
    );

    for (expansion, item) in [
        (family, "pub struct Sockets"),
        (members, "impl Client"),
        (misplaced, "fn sockets"),
    ] {
        let text = expansion.to_string();
        assert!(text.contains("compile_error"), "{text}");
        assert!(text.contains(item), "{text}");
    }
}

/// RU-94: a record is a `#[repr(C)]` structure without parameters, whose fields the compiler checks.
/// Catches one whose fields lie in no order that the kernel's copy could rely on.
#[test]
fn a_record_is_a_structure_in_the_order_of_its_fields() {
    let record = state(quote! {
        #[repr(C)]
        struct Socket { sent: u64, ports: [u16; 4] }
    });
    let text = record.to_string();
    assert!(text.contains("state ! (Socket ,"), "{text}");
    assert!(text.ends_with(", u64 , [u16 ; 4]) ;"), "{text}");

    for refused in [
        quote!(
            struct Socket {
                sent: u64,
            }
        ),
        quote!(
            #[repr(C, packed)]
            struct Socket {
                sent: u64,
            }
        ),
        quote!(
            #[repr(align(8))]
            struct Socket {
                sent: u64,
            }
        ),
        quote!(
            #[repr(transparent)]
            struct Socket(u64);
        ),
        quote!(
            #[repr(C)]
            struct Socket<T> {
                sent: T,
            }
        ),
        quote!(
            #[repr(C)]
            enum Socket {
                Open,
            }
        ),
        quote!(#[repr(C)] union Socket { sent: u64 }),
    ] {
        let source = refused.to_string();
        let text = state(refused).to_string();
        assert!(text.contains("compile_error"), "{source}: {text}");
        assert!(!text.contains("state !"), "{source}: {text}");
    }
}
