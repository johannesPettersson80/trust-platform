//! Programs of random statements whose variables overlap at their addresses, against the one memory
//! that the addresses stand for (specification 03 §5, "Variables at Overlapping Addresses";
//! specification 44 §7.7). The model of each statement is a write of some bits of 32 bytes, whichever
//! variable it goes through, and after every statement all variables must read those bytes. So the
//! test finds the store that no `share` follows, in a form that no other test names.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::fmt::Write as _;

use trust_hir::Dialect;
use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::value::Value;

/// The statements of one program.
const STATEMENTS: usize = 70;

/// A small generator of numbers, the same for the same seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() >> 33).expect("31 bits fit") % bound
    }

    fn of<'a, T>(&mut self, choices: &[&'a T]) -> &'a T {
        choices[self.below(choices.len())]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Type {
    Bool,
    Byte,
    USInt,
    Word,
    Int,
    DWord,
    LWord,
}

impl Type {
    fn bits(self) -> usize {
        match self {
            Self::Bool => 1,
            Self::Byte | Self::USInt => 8,
            Self::Word | Self::Int => 16,
            Self::DWord => 32,
            Self::LWord => 64,
        }
    }

    /// The expression of this type with the lowest bits of `lword`, an `LWORD` expression.
    fn of_lword(self, lword: &str) -> String {
        match self {
            Self::Bool => format!("((({lword}) AND LWORD#16#1) <> LWORD#16#0)"),
            Self::Byte => format!("LWORD_TO_BYTE({lword})"),
            Self::USInt => format!("BYTE_TO_USINT(LWORD_TO_BYTE({lword}))"),
            Self::Word => format!("LWORD_TO_WORD({lword})"),
            Self::Int => format!("WORD_TO_INT(LWORD_TO_WORD({lword}))"),
            Self::DWord => format!("LWORD_TO_DWORD({lword})"),
            Self::LWord => format!("({lword})"),
        }
    }

    /// The bits of `value`, an expression of this type, as an `LWORD`.
    fn to_lword(self, value: &str) -> String {
        match self {
            Self::Bool => format!("SEL({value}, LWORD#16#0, LWORD#16#1)"),
            Self::Byte => format!("BYTE_TO_LWORD({value})"),
            Self::USInt => format!("BYTE_TO_LWORD(USINT_TO_BYTE({value}))"),
            Self::Word => format!("WORD_TO_LWORD({value})"),
            Self::Int => format!("WORD_TO_LWORD(INT_TO_WORD({value}))"),
            Self::DWord => format!("DWORD_TO_LWORD({value})"),
            Self::LWord => value.to_owned(),
        }
    }
}

/// An elementary variable, element, component or direct variable, and the first of its bits.
#[derive(Clone, Debug)]
struct Leaf {
    text: String,
    ty: Type,
    bit: usize,
}

fn leaf(text: impl Into<String>, ty: Type, byte: usize, bit: usize) -> Leaf {
    Leaf {
        text: text.into(),
        ty,
        bit: byte * 8 + bit,
    }
}

/// The memory that the addresses stand for.
#[derive(Clone)]
struct Memory([u8; 32]);

impl Memory {
    fn read(&self, bit: usize, bits: usize) -> u64 {
        (0..bits)
            .filter(|index| self.0[(bit + index) / 8] >> ((bit + index) % 8) & 1 == 1)
            .fold(0, |value, index| value | 1 << index)
    }

    fn write(&mut self, bit: usize, bits: usize, value: u64) {
        for index in 0..bits {
            let (byte, mask) = ((bit + index) / 8, 1 << ((bit + index) % 8));
            if value >> index & 1 == 1 {
                self.0[byte] |= mask;
            } else {
                self.0[byte] &= !mask;
            }
        }
    }

    fn of(&self, leaf: &Leaf) -> u64 {
        self.read(leaf.bit, leaf.ty.bits())
    }

    fn set(&mut self, leaf: &Leaf, value: u64) {
        self.write(leaf.bit, leaf.ty.bits(), value);
    }
}

type Effect = Box<dyn Fn(&mut Memory)>;

/// The variables of the program, all of them within the first 32 bytes of the area `%<area>`.
fn declarations(area: char) -> (String, String, String, Vec<Leaf>) {
    let types = "TYPE Pair : STRUCT Lo : BYTE; Hi : BYTE; Rest : WORD; END_STRUCT END_TYPE\n";
    let blocks = format!(
        "FUNCTION_BLOCK Holder
VAR_INPUT Mask : WORD; END_VAR
VAR_OUTPUT Low AT %{area}B13 : BYTE; END_VAR
VAR
    Whole AT %{area}W12 : WORD;
    Flag AT %{area}X12.1 : BOOL;
END_VAR
Whole := Whole XOR Mask;
Flag := NOT Flag;
Low := Low XOR BYTE#16#81;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Turner
VAR_INPUT Mask : WORD; END_VAR
VAR_IN_OUT Target : WORD; END_VAR
Target := Target XOR Mask;
Target.%X0 := NOT Target.%X0;
END_FUNCTION_BLOCK

FUNCTION Turn : BOOL
VAR_INPUT Mask : WORD; END_VAR
VAR_IN_OUT Target : WORD; END_VAR
Target := Target XOR Mask;
Target.%X0 := NOT Target.%X0;
Turn := Target.%X0;
END_FUNCTION

FUNCTION Give : BYTE
VAR_INPUT Source : WORD; END_VAR
VAR_OUTPUT First : WORD; Second : BYTE; END_VAR
First := Source;
Second := WORD_TO_BYTE(Source) XOR BYTE#16#FF;
Give := BYTE#16#5A;
END_FUNCTION
"
    );
    let variables = format!(
        "    Bit3 AT %{area}X0.3 : BOOL;
    Word0 AT %{area}W0 : WORD;
    Byte1 AT %{area}B1 : BYTE;
    Long0 AT %{area}D0 : DWORD;
    Lang0 AT %{area}L0 : LWORD;
    Small2 AT %{area}B2 : USINT;
    Count2 AT %{area}W2 : INT;
    Bytes AT %{area}B4 : ARRAY[0..3] OF BYTE;
    Words AT %{area}W4 : ARRAY[0..1] OF WORD;
    Couple AT %{area}B8 : Pair;
    Long8 AT %{area}D8 : DWORD;
    Bit9 AT %{area}X9.0 : BOOL;
    Word11 AT %{area}W11 : WORD;
    Lang20 AT %{area}L20 : LWORD;
    Words22 AT %{area}W22 : ARRAY[0..2] OF WORD;
    Bit25 AT %{area}X25.7 : BOOL;
"
    );
    let mut leaves = vec![
        leaf("Bit3", Type::Bool, 0, 3),
        leaf("Word0", Type::Word, 0, 0),
        leaf("Byte1", Type::Byte, 1, 0),
        leaf("Long0", Type::DWord, 0, 0),
        leaf("Lang0", Type::LWord, 0, 0),
        leaf("Small2", Type::USInt, 2, 0),
        leaf("Count2", Type::Int, 2, 0),
        leaf("Couple.Lo", Type::Byte, 8, 0),
        leaf("Couple.Hi", Type::Byte, 9, 0),
        leaf("Couple.Rest", Type::Word, 10, 0),
        leaf("Long8", Type::DWord, 8, 0),
        leaf("Bit9", Type::Bool, 9, 0),
        leaf("Word11", Type::Word, 11, 0),
        leaf("Lang20", Type::LWord, 20, 0),
        leaf("Bit25", Type::Bool, 25, 7),
        leaf("Far6", Type::Word, 6, 0),
        leaf("Kept14", Type::Word, 14, 0),
        leaf(format!("%{area}W5"), Type::Word, 5, 0),
        leaf(format!("%{area}X21.4"), Type::Bool, 21, 4),
    ];
    for index in 0..4 {
        leaves.push(leaf(format!("Bytes[{index}]"), Type::Byte, 4 + index, 0));
    }
    for index in 0..2 {
        leaves.push(leaf(
            format!("Words[{index}]"),
            Type::Word,
            4 + 2 * index,
            0,
        ));
    }
    for index in 0..3 {
        leaves.push(leaf(
            format!("Words22[{index}]"),
            Type::Word,
            22 + 2 * index,
            0,
        ));
    }
    (types.to_owned(), blocks, variables, leaves)
}

/// One random statement with what it writes into the memory.
fn statement(random: &mut Random, leaves: &[Leaf], depth: usize) -> (String, Effect) {
    let any: Vec<&Leaf> = leaves.iter().collect();
    let of =
        |ty: Type| -> Vec<&Leaf> { any.iter().copied().filter(|leaf| leaf.ty == ty).collect() };
    let words = of(Type::Word);
    let bytes = of(Type::Byte);
    let bools = of(Type::Bool);
    let mask = random.next();
    match random.below(if depth == 0 { 13 } else { 11 }) {
        0 => {
            let to = random.of(&any).clone();
            let value = to.ty.of_lword(&format!("LWORD#16#{mask:X}"));
            (
                format!("{} := {value};", to.text),
                Box::new(move |memory| memory.set(&to, mask)),
            )
        }
        1 | 2 => {
            let (to, from) = (random.of(&any).clone(), random.of(&any).clone());
            let value = to.ty.of_lword(&from.ty.to_lword(&from.text));
            (
                format!("{} := {value};", to.text),
                Box::new(move |memory| memory.set(&to, memory.of(&from))),
            )
        }
        3 => {
            let to = random.of(&any).clone();
            let (one, two) = (random.of(&any).clone(), random.of(&any).clone());
            let value = to.ty.of_lword(&format!(
                "({} XOR {}) XOR LWORD#16#{mask:X}",
                one.ty.to_lword(&one.text),
                two.ty.to_lword(&two.text)
            ));
            (
                format!("{} := {value};", to.text),
                Box::new(move |memory| memory.set(&to, memory.of(&one) ^ memory.of(&two) ^ mask)),
            )
        }
        4 => {
            let wide: Vec<&Leaf> = any
                .iter()
                .copied()
                .filter(|leaf| {
                    matches!(leaf.ty, Type::Word | Type::DWord | Type::LWord)
                        && !leaf.text.starts_with('%')
                })
                .collect();
            let to = random.of(&wide).clone();
            let (letter, bits, ty) = [("X", 1, Type::Bool), ("B", 8, Type::Byte)][random.below(2)];
            let index = random.below(to.ty.bits() / bits);
            let value = ty.of_lword(&format!("LWORD#16#{mask:X}"));
            let first = to.bit + index * bits;
            (
                format!("{}.%{letter}{index} := {value};", to.text),
                Box::new(move |memory| memory.write(first, bits, mask)),
            )
        }
        5 => {
            let index = random.below(4);
            let from = random.of(&bytes).clone();
            (
                format!("Index := {index}; Bytes[Index] := {};", from.text),
                Box::new(move |memory| memory.write((4 + index) * 8, 8, memory.of(&from))),
            )
        }
        6 => {
            let (which, first, bits, value) = [
                ("Bytes := SpareBytes;", 4, 32, 0x7856_3412),
                ("Words := SpareWords;", 4, 32, 0xDEF0_9ABC),
                ("Couple := SparePair;", 8, 32, 0x1357_3C0F),
                ("Words := Words22Part;", 4, 32, 0),
            ][random.below(3)];
            (
                which.to_owned(),
                Box::new(move |memory| memory.write(first * 8, bits, value)),
            )
        }
        7 => {
            let named: Vec<&Leaf> = words
                .iter()
                .copied()
                .filter(|leaf| !leaf.text.starts_with('%'))
                .collect();
            let to = random.of(&named).clone();
            let turned = mask & 0xFFFF;
            let call = [
                format!(
                    "Turned := Turn(Mask := WORD#16#{turned:X}, Target := {});",
                    to.text
                ),
                format!("Wheel(Mask := WORD#16#{turned:X}, Target := {});", to.text),
            ];
            (
                call[random.below(2)].clone(),
                Box::new(move |memory| memory.set(&to, memory.of(&to) ^ turned ^ 1)),
            )
        }
        8 => {
            let (first, second, result) = (
                random.of(&words).clone(),
                random.of(&bytes).clone(),
                random.of(&bytes).clone(),
            );
            let source = mask & 0xFFFF;
            (
                format!(
                    "Taken := Give(Source := WORD#16#{source:X}, First => {}, Second => {}); {} := Taken;",
                    first.text, second.text, result.text
                ),
                Box::new(move |memory| {
                    memory.set(&first, source);
                    memory.set(&second, (source & 0xFF) ^ 0xFF);
                    memory.set(&result, 0x5A);
                }),
            )
        }
        9 => {
            let turned = mask & 0xFFFF;
            let block = ["One", "Many[0]", "Many[1]", "Far"][random.below(4)];
            (
                format!("{block}(Mask := WORD#16#{turned:X});"),
                Box::new(move |memory| {
                    memory.write(12 * 8, 16, memory.read(12 * 8, 16) ^ turned);
                    memory.write(12 * 8 + 1, 1, memory.read(12 * 8 + 1, 1) ^ 1);
                    memory.write(13 * 8, 8, memory.read(13 * 8, 8) ^ 0x81);
                }),
            )
        }
        10 => {
            let named: Vec<&Leaf> = words
                .iter()
                .copied()
                .filter(|leaf| !leaf.text.starts_with('%'))
                .collect();
            let to = random.of(&named).clone();
            (
                format!(
                    "Point := ADR({}); Point^ := WORD#16#{:X};",
                    to.text,
                    mask & 0xFFFF
                ),
                Box::new(move |memory| memory.set(&to, mask)),
            )
        }
        11 => {
            let on = random.of(&bools).clone();
            let (yes, then) = statement(random, leaves, depth + 1);
            let (no, otherwise) = statement(random, leaves, depth + 1);
            (
                format!("IF {} THEN {yes} ELSE {no} END_IF;", on.text),
                Box::new(move |memory| {
                    if memory.of(&on) == 1 {
                        then(memory);
                    } else {
                        otherwise(memory);
                    }
                }),
            )
        }
        _ => {
            let (text, each) = statement(random, leaves, depth + 1);
            (
                format!("FOR Pass := 1 TO 3 DO {text} END_FOR;"),
                Box::new(move |memory| (0..3).for_each(|_| each(memory))),
            )
        }
    }
}

/// Two scans of the program of `seed`, whose variables lie in the area `%<area>`: after each
/// statement every variable reads the memory's bits.
fn follows_the_memory(seed: u64, area: char) {
    let mut random = Random(seed);
    let (types, blocks, variables, mut leaves) = declarations(area);
    let written = leaves.clone();
    for name in ["One.Low", "Many[0].Low", "Many[1].Low", "Far.Low"] {
        leaves.push(leaf(name, Type::Byte, 13, 0));
    }
    let statements: Vec<(String, Effect)> = (0..STATEMENTS)
        .map(|_| statement(&mut random, &written, 0))
        .collect();
    let mut body = String::new();
    for (number, (text, _)) in statements.iter().enumerate() {
        let _ = writeln!(body, "{text}\nKeep(Row := {number});");
    }
    let mut keep = String::new();
    for (column, leaf) in leaves.iter().enumerate() {
        let value = leaf.ty.to_lword(&leaf.text);
        let _ = writeln!(keep, "Seen[Row, {column}] := {value};");
    }
    let source = format!(
        "{types}
VAR_GLOBAL
    Far6 AT %{area}W6 : WORD;
    Far : Holder;
END_VAR
VAR_GLOBAL RETAIN
    Kept14 AT %{area}W14 : WORD;
END_VAR

{blocks}
PROGRAM Main
VAR
{variables}
    One : Holder;
    Many : ARRAY[0..1] OF Holder;
    Wheel : Turner;
    SpareBytes : ARRAY[0..3] OF BYTE := [16#12, 16#34, 16#56, 16#78];
    SpareWords : ARRAY[0..1] OF WORD := [16#9ABC, 16#DEF0];
    SparePair : Pair := (Lo := 16#0F, Hi := 16#3C, Rest := 16#1357);
    Point : POINTER TO WORD;
    Index : INT;
    Pass : INT;
    Turned : BOOL;
    Taken : BYTE;
    Seen : ARRAY[0..{}, 0..{}] OF LWORD;
END_VAR
{body}
METHOD Keep
VAR_INPUT Row : INT; END_VAR
{keep}
END_METHOD
END_PROGRAM
",
        STATEMENTS - 1,
        leaves.len() - 1
    );
    let session = CompileSession::from_source(&source).with_language_profile(Dialect::Codesys);
    let mut harness = TestHarness::from_session(session)
        .unwrap_or_else(|error| panic!("seed {seed}: must build: {error}\n{source}"));
    let mut memory = Memory([0; 32]);
    for scan in 1..=2 {
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "seed {seed}: {:?}", cycle.errors);
        let Some(Value::Array(seen)) = harness.get_output("Seen") else {
            panic!("seed {seed}: `Seen` is an array");
        };
        let mut seen = seen.elements().iter();
        for (number, (text, effect)) in statements.iter().enumerate() {
            effect(&mut memory);
            for leaf in &leaves {
                let value = seen.next().expect("a value of every variable");
                assert_eq!(
                    *value,
                    Value::LWord(memory.of(leaf)),
                    "seed {seed}, scan {scan}, statement {number}, `{text}`: {} reads another \
                     value than its bits of the memory",
                    leaf.text
                );
            }
        }
    }
}

/// Markers. Catches a store of the generated code after which the variables at the same bits keep an
/// older value, or that gives them more than the bits written.
#[test]
fn every_statement_reaches_every_variable_at_its_markers() {
    for seed in [0x5EED_0001, 0x5EED_0002, 0x5EED_0003] {
        follows_the_memory(seed, 'M');
    }
}

/// Outputs, whose image takes the variables only at the end of the scan.
#[test]
fn every_statement_reaches_every_variable_at_its_outputs() {
    for seed in [0x0_0007, 0x0_0070] {
        follows_the_memory(seed, 'Q');
    }
}
