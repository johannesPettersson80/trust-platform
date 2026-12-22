//! A block family is declared as specification 48 RU-93 and RU-96 give it. Every expected value is
//! theirs or worked out by hand from them.

use proc_macro2::TokenStream;
use syn::{parse_quote, ItemImpl, ItemStruct};

use super::{
    declared, family, kind_constant, members, Access, Family, Kind, Member, Need, PartBudgets,
    StagedBytes, Stages,
};
use crate::{DataType, Elementary};

fn args(text: &str) -> TokenStream {
    text.parse().expect("the arguments are tokens")
}

const SOCKETS: &str = "name = \"sockets\", version = 1, max_instances = 1000";

/// RU-93's example, with a need of a kind and a version that it converts from. A bound that is not
/// named is 0; `20us` are 20,000 ns, `200us` 200,000 and `1ms` 1,000,000. Catches a kind that gets
/// another's number or bound, and a part that is read as another.
#[test]
fn the_specifications_family_is_read_as_it_is_declared() {
    let item: ItemStruct = parse_quote! {
        /// Comm's TCP and UDP blocks.
        #[kinds(Client = "Comm.TcpClient", Server = "Comm.TcpServer", Udp = "Comm.UdpSocket")]
        #[needs(net = 1, Server: net = 2)]
        #[budget(exchange = "20us", operation = "200us", lifecycle = "1ms")]
        #[stages(largest = 200, exchange(family = 0, Client = 768, Server = 1536, Udp = 768),
                 retire(Client = 512, Server = 1024, Udp = 512), stop(family = 32), renumber = 16000)]
        pub struct Sockets;
    };
    let own = "name = \"sockets\", version = 3, max_instances = 1000, converts_from = 2";

    let read = family(args(own), &item).expect("the family is read");

    let kind = |name: &str, block: &str| Kind {
        name: name.into(),
        block: block.into(),
    };
    let need = |kind, version| Need {
        kind,
        system: "net".into(),
        version,
    };
    let staged = |family, kinds: [u32; 3]| StagedBytes {
        family,
        kinds: kinds.into(),
    };
    let expected = Family {
        name: "sockets".into(),
        item: "Sockets".into(),
        version: 3,
        converts_from: Some(2),
        max_instances: Some(1000),
        kinds: vec![
            kind("Client", "Comm.TcpClient"),
            kind("Server", "Comm.TcpServer"),
            kind("Udp", "Comm.UdpSocket"),
        ],
        needs: vec![need(None, 1), need(Some(1), 2)],
        budget: PartBudgets {
            exchange_ns: 20_000,
            operation_ns: 200_000,
            lifecycle_ns: 1_000_000,
        },
        stages: Stages {
            largest: 200,
            exchange: staged(0, [768, 1536, 768]),
            retire: staged(0, [512, 1024, 512]),
            stop: staged(32, [0, 0, 0]),
            renumber: 16_000,
        },
    };
    assert_eq!(read, expected);
}

/// The refusal of a family whose `#[trust_family]` has the arguments `own` and whose struct has the
/// attributes `below`.
fn refusal(own: &str, below: &str) -> String {
    let item: ItemStruct =
        syn::parse_str(&format!("{below} pub struct Sockets;")).expect("a struct");
    let refused = family(args(own), &item).expect_err(&format!("{own} {below}"));
    refused.to_string()
}

/// RU-93 and RU-96, one rule broken at a time. Catches a declaration whose error would only show in
/// the image that the build makes of it, or not at all.
#[test]
fn a_family_that_breaks_a_rule_is_refused() {
    const KINDS: &str = "#[kinds(Client = \"Comm.TcpClient\", Udp = \"Comm.UdpSocket\")]";
    const BUDGET: &str =
        "#[budget(exchange = \"20us\", operation = \"200us\", lifecycle = \"1ms\")]";
    const STAGES: &str = "#[stages(largest = 200)]";
    let own = |own: &str| (own.to_string(), format!("{KINDS} {BUDGET} {STAGES}"));
    let below = |below: String| (SOCKETS.to_string(), below);
    let kinds = |kinds: &str| below(format!("#[kinds({kinds})] {BUDGET} {STAGES}"));
    let needs = |needs: &str| below(format!("{KINDS} #[needs({needs})] {BUDGET} {STAGES}"));
    let budget = |budget: &str| below(format!("{KINDS} #[budget({budget})] {STAGES}"));
    let stages = |stages: &str| below(format!("{KINDS} {BUDGET} #[stages({stages})]"));
    let many: Vec<String> = (0..65).map(|n| format!("K{n} = \"Comm.K{n}\"")).collect();
    let cases = [
        (own("name = \"sockets\""), "the version of its records"),
        (own("version = 1"), "a name"),
        (own("name = \"\", version = 1"), "not empty"),
        (
            own("name = \"sockets\", version = 0"),
            "from 1 to 4294967295",
        ),
        (own("name = \"sockets\", version = 1, version = 2"), "twice"),
        (
            own("name = \"sockets\", version = 2, converts_from = 2"),
            "before the family's own",
        ),
        (
            own("name = \"sockets\", version = 2, converts_from = 0"),
            "from 1 to 4294967295",
        ),
        (
            own("name = \"sockets\", version = 1, max_instances = 0"),
            "from 1 to 4294967295",
        ),
        (
            own("name = \"sockets\", version = 1, limit = 3"),
            "takes `name`",
        ),
        (below(format!("{BUDGET} {STAGES}")), "`#[kinds("),
        (below(format!("{KINDS} {STAGES}")), "`#[budget("),
        (below(format!("{KINDS} {BUDGET}")), "`#[stages("),
        (below(format!("{KINDS} {KINDS} {BUDGET} {STAGES}")), "twice"),
        (kinds(""), "a kind at least"),
        (kinds(&many.join(", ")), "64 kinds at most"),
        (
            kinds("Client = \"Comm.A\", Client = \"Comm.B\""),
            "its own name",
        ),
        (
            kinds("TcpA = \"Comm.A\", TCP_A = \"Comm.B\""),
            "its own name",
        ),
        (kinds("A = \"Comm.Tcp\", B = \"COMM.TCP\""), "its own name"),
        (kinds("family = \"Comm.Tcp\""), "as a whole"),
        (
            kinds("Client = \"Comm.Tcp Client\""),
            "not a Structured Text name",
        ),
        (needs("net = 0"), "from 1 to 4294967295"),
        (needs("Server: net = 1"), "no kind `Server`"),
        (needs("Udp: net = 1, net = 1, Udp: net = 2"), "needed once"),
        (
            budget("exchange = \"20us\", operation = \"200us\""),
            "`lifecycle`",
        ),
        (
            budget("exchange = \"0us\", operation = \"1us\", lifecycle = \"1us\""),
            "above zero",
        ),
        (stages("exchange(Client = 8)"), "names `largest`"),
        (stages("largest = 0"), "from 1 to 268435455"),
        (stages("largest = 268435456"), "from 1 to 268435455"),
        (stages("largest = 3, renumber = 16"), "names `largest`"),
        (
            stages("largest = 8, exchange(Server = 8)"),
            "no kind `Server`",
        ),
        (stages("largest = 8, exchange(Udp = 8, Udp = 8)"), "twice"),
        (stages("largest = 8, convert(Udp = 8)"), "takes `largest`"),
        (
            stages("largest = 8, renumber = 4294967296"),
            "to 4294967295",
        ),
    ];
    for ((own, below), reason) in cases {
        let message = refusal(&own, &below);
        assert!(message.contains(reason), "{own} {below}: {message}");
    }
    // The largest version, bound and record, and 64 kinds, are none too many.
    let item: ItemStruct = syn::parse_str(&format!(
        "#[kinds({})] {BUDGET} #[stages(largest = 268435455, stop(K63 = 4294967295))] pub struct Most;",
        many[..64].join(", ")
    ))
    .expect("a struct");
    let most = family(args("name = \"most\", version = 4294967295"), &item).expect("the most");
    assert_eq!((most.version, most.stages.largest), (u32::MAX, 0x0FFF_FFFF));
    assert_eq!(most.stages.stop.kinds[63], u32::MAX);
}

/// RU-93: the generated code names the type, so it is `pub`, and one type is one family.
#[test]
fn a_family_is_a_type_that_generated_code_can_name() {
    let private: ItemStruct = parse_quote!(
        struct Sockets;
    );
    let generic: ItemStruct = parse_quote!(
        pub struct Sockets<T>(T);
    );
    for item in [private, generic] {
        let refused = family(args(SOCKETS), &item).expect_err("the type is refused");
        assert!(refused.to_string().contains("a `pub` type"), "{refused}");
    }
}

/// RU-95: a kind's constant is its name in capitals, a new word after a small letter or a digit.
#[test]
fn a_kinds_constant_is_its_name_in_capitals() {
    let constants = ["Client", "TcpClient", "S7Get", "UDP", "Udp2Socket"].map(kind_constant);
    assert_eq!(
        constants,
        ["CLIENT", "TCP_CLIENT", "S7_GET", "UDP", "UDP2_SOCKET"]
    );
}

/// RU-93's example of members, in the order of its constants, which is that of their numbers, with one
/// whose name is a reserved word that the CODESYS profile takes as a member's (DEV-034): the block's own
/// declaration says which names it has. Catches an output that is read as an input, an optional member
/// that the build would refuse in a kind without it, and a block that library code cannot serve because
/// of a member's name.
#[test]
fn the_specifications_members_are_read_in_their_order() {
    let item: ItemImpl = parse_quote! {
        impl Client {
            /// Opens the connection.
            pub const ENABLE: In<Sockets, bool> = In::new("Enable");
            pub const PORT: In<Sockets, u16> = In::new("Port");
            const CONNECTED: family::Out<Sockets, bool> = family::Out::new("Connected");
            pub const TX: Buf<Sockets> = Buf::new("TxBuffer");
            pub const ACTIVE: In<Sockets, bool> = In::new("ON");
            pub const RESULT: Optional<Out<Sockets, u32>> = Optional::new("SockResult");
        }
    };

    let read = members(args("kind = Client"), &item).expect("the members are read");

    assert_eq!(read.kind, "Client");
    assert!(read.family.is_ident("Sockets"));
    let member = |name: &str, access, optional| Member {
        name: name.into(),
        access,
        optional,
    };
    let boolean = DataType::Elementary(Elementary::Bool);
    let port = DataType::Elementary(Elementary::Uint);
    let result = DataType::Elementary(Elementary::Udint);
    assert_eq!(
        read.members,
        [
            member("Enable", Access::In(boolean.clone()), false),
            member("Port", Access::In(port), false),
            member("Connected", Access::Out(boolean), false),
            member("TxBuffer", Access::Buf, false),
            member(
                "ON",
                Access::In(DataType::Elementary(Elementary::Bool)),
                false
            ),
            member("SockResult", Access::Out(result), true),
        ]
    );
}

/// RU-93: the generated module takes two declarations for the same by their texts. Catches a constant
/// that is compiled as another member, type or access than the one the build gave a number to, also when
/// the name of an optional member is written as the text of two others.
#[test]
fn the_text_of_a_declaration_tells_every_difference() {
    let text = |constants: &str| {
        let item: ItemImpl =
            syn::parse_str(&format!("impl Client {{ {constants} }}")).expect("an impl");
        declared(
            &members(args("kind = Client"), &item)
                .expect("the members")
                .members,
        )
    };
    let port = "const PORT: In<Sockets, u16> = In::new(\"Port\");";
    let rx = "const RX: Buf<Sockets> = Buf::new(\"Rx\");";
    let both = text(&format!("{port} {rx}"));
    assert_eq!(both, "\"Port\": In UINT; \"Rx\": Buf; ");
    for other in [
        port.to_string(),
        format!("{rx} {port}"),
        format!("{} {rx}", port.replace("Port", "Ports")),
        format!("{} {rx}", port.replace("u16", "u32")),
        format!("{} {rx}", port.replace("In", "Out")),
        format!(
            "{} {rx}",
            port.replace("In<Sockets, u16>", "Optional<In<Sockets, u16>>")
                .replace("In::", "Optional::")
        ),
    ] {
        assert_ne!(text(&other), both, "{other}");
    }

    let two = "const A: Optional<In<Sockets, bool>> = Optional::new(\"A\");
               const B: Optional<In<Sockets, bool>> = Optional::new(\"B\");";
    for name in ["A: Optional In BOOL; B", "A\\\": Optional In BOOL; \\\"B"] {
        let one = format!("const A: Optional<In<Sockets, bool>> = Optional::new(\"{name}\");");
        assert_ne!(text(&one), text(two), "{name}");
    }
}

/// RU-93: the constants of an `impl` with `#[members]` are the only way to name a member, so each is
/// one. Catches a constant that names a member and gets no number, or the number of another.
#[test]
fn an_impl_that_names_no_members_as_it_should_is_refused() {
    let constants = |constants: &str| ("kind = Client", format!("impl Client {{ {constants} }}"));
    let one = "const PORT: In<Sockets, u16> = In::new(\"Port\");";
    let cases = [
        (
            ("", format!("impl Client {{ {one} }}")),
            "says whose members",
        ),
        (
            ("name = 1", format!("impl Client {{ {one} }}")),
            "takes `kind`",
        ),
        (constants(""), "a member of the kind's blocks"),
        (
            constants(&format!("{one} fn port() {{}}")),
            "a member of the kind's blocks",
        ),
        (
            constants("const PORT: u16 = 7;"),
            "a member of the kind's blocks",
        ),
        (
            constants("const PORT: In<Sockets> = In::new(\"Port\");"),
            "a member of the kind's blocks",
        ),
        (
            constants("const PORT: In<Sockets, u16> = Out::new(\"Port\");"),
            "a member of the kind's blocks",
        ),
        (
            constants("const PORT: Optional<In<Sockets, u16>> = In::new(\"Port\");"),
            "a member of the kind's blocks",
        ),
        (
            constants("const PORT: In<Sockets, u16> = In::new(PORT_NAME);"),
            "a member of the kind's blocks",
        ),
        (
            constants("const PORT: In<Sockets, usize> = In::new(\"Port\");"),
            "one of the types",
        ),
        (
            constants(&format!("{one} const RX: Buf<Clients> = Buf::new(\"Rx\");")),
            "one family",
        ),
        (
            constants(&format!(
                "{one} const RX: Buf<Sockets> = Buf::new(\"PORT\");"
            )),
            "already",
        ),
    ];
    for ((own, item), reason) in cases {
        let block: ItemImpl = syn::parse_str(&item).expect("an impl");
        let refused = members(args(own), &block).err().expect(&item).to_string();
        assert!(refused.contains(reason), "{item}: {refused}");
    }
}
