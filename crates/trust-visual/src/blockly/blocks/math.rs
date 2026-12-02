//! The math blocks of the Blockly toolbox (specification 17 §3.3): `math_single`, `math_trig`,
//! `math_constant`, `math_round` and `math_number_property`, lowered to the numerical functions of
//! IEC 61131-3 Table 28 with the conversions they need: a `REAL` for a function that takes one,
//! Blockly's degrees for the trigonometry, and roundings to an `INT` through `REAL_TO_INT`.
//!
//! A number written into a function's argument is a typed literal (`REAL#16.0`): an untyped real
//! literal there is an `LREAL` (specification 05 §5.2.1), and the function's result would be one.

use super::{field_text, named_input_block, Converter, INTEGER_TYPES};
use crate::js;
use crate::naming::comment_text;
use crate::Json;

/// π/180, which turns Blockly's degrees into IEC's radians.
const RADIANS_PER_DEGREE: &str = "0.0174532925199433";
/// 180/π, which turns IEC's radians into Blockly's degrees.
const DEGREES_PER_RADIAN: &str = "57.2957795130823";
/// The longest value that a lowering writes more than once (the roundings up and down three
/// times, the whole-number test twice), so that nested blocks cannot multiply the text without
/// bound.
const MAX_REPEATED_TEXT: usize = 4096;

/// What a value's type lets the number tests do with it.
enum Number {
    /// An integer, or a value of no known type, which an empty input or a number reads as.
    Integer,
    /// A `REAL`.
    Real,
    /// Any other type, such as an `LREAL` that a file written by hand declares.
    Other,
}

impl<'a> Converter<'a> {
    /// `math_single`: the square root, the absolute value, the negation, the natural and the
    /// decimal logarithm, eˣ and 10ˣ; an unknown operation is the square root, Blockly's first.
    pub(super) fn math_single(&mut self, block: &'a Json) -> String {
        match field_text(block, "OP", "ROOT").as_str() {
            "ABS" => format!("ABS({})", self.plugged_code(block, "NUM", "0")),
            "NEG" => {
                let value = self.plugged_code(block, "NUM", "0");
                if value.starts_with('-') {
                    format!("(-({value}))")
                } else {
                    format!("(-{value})")
                }
            }
            "LN" => format!("LN({})", self.real_argument(block, "NUM")),
            "LOG10" => format!("LOG({})", self.real_argument(block, "NUM")),
            "EXP" => format!("EXP({})", self.real_argument(block, "NUM")),
            "POW10" => format!("EXPT(REAL#10.0, {})", self.plugged_code(block, "NUM", "0")),
            _ => format!("SQRT({})", self.real_argument(block, "NUM")),
        }
    }

    /// `math_trig`: the trigonometric functions in Blockly's degrees; an unknown function is the
    /// sine, Blockly's first.
    pub(super) fn math_trig(&mut self, block: &'a Json) -> String {
        let function = field_text(block, "OP", "SIN");
        let value = self.real_argument(block, "NUM");
        match function.as_str() {
            "ASIN" | "ACOS" | "ATAN" => format!("({function}({value}) * {DEGREES_PER_RADIAN})"),
            "COS" | "TAN" => format!("{function}(({value} * {RADIANS_PER_DEGREE}))"),
            _ => format!("SIN(({value} * {RADIANS_PER_DEGREE}))"),
        }
    }

    /// `math_constant`: π, e, φ, √2 and √½ as `REAL` literals; infinity has no literal.
    pub(super) fn math_constant(&mut self, block: &'a Json) -> String {
        let value = match field_text(block, "CONSTANT", "PI").as_str() {
            "E" => "2.71828182845905",
            "GOLDEN_RATIO" => "1.61803398874989",
            "SQRT2" => "1.4142135623731",
            "SQRT1_2" => "0.707106781186548",
            "INFINITY" => {
                return self.inexpressible(block, "Infinity has no Structured Text literal")
            }
            _ => "3.14159265358979",
        };
        format!("REAL#{value}")
    }

    /// `math_round`: `REAL_TO_INT`, which rounds a half to the even neighbour, and the counts up
    /// and down from it, one more when it is below the number and one less when it is above. An
    /// `INT` mixes with the other numbers of a workspace, which are `INT`s and `REAL`s; a value of
    /// an integer type stays as it is.
    pub(super) fn math_round(&mut self, block: &'a Json) -> String {
        let Some(value) = named_input_block(block, &["NUM"]) else {
            return "0".to_owned();
        };
        let integer = self
            .expression_type(Some(value))
            .is_some_and(|ty| INTEGER_TYPES.contains(&ty.as_str()));
        let code = self.block_code(value);
        if integer {
            return code;
        }
        let (step, compare) = match field_text(block, "OP", "ROUND").as_str() {
            "ROUNDUP" => ("+", "<"),
            "ROUNDDOWN" => ("-", ">"),
            _ => return format!("REAL_TO_INT({code})"),
        };
        if code.len() > MAX_REPEATED_TEXT {
            return self.too_long_to_repeat(block);
        }
        format!(
            "(REAL_TO_INT({code}) {step} BOOL_TO_INT((INT_TO_REAL(REAL_TO_INT({code})) {compare} {code})))"
        )
    }

    /// `math_number_property`: even, odd and divisible by through `MOD`, which takes integers;
    /// positive and negative, and whole; the prime test through the method the companion declares.
    pub(super) fn math_number_property(&mut self, block: &'a Json) -> String {
        let property = field_text(block, "PROPERTY", "EVEN");
        let value = named_input_block(block, &["NUMBER_TO_CHECK"]);
        let ty = self.expression_type(value);
        let number = match ty.as_deref() {
            Some("REAL") => Number::Real,
            Some(ty) if !INTEGER_TYPES.contains(&ty) => Number::Other,
            _ => Number::Integer,
        };
        let code = match value {
            Some(value) => self.block_code(value),
            None => "0".to_owned(),
        };
        match (property.as_str(), number) {
            ("POSITIVE", Number::Real) => format!("({code} > 0.0)"),
            ("NEGATIVE", Number::Real) => format!("({code} < 0.0)"),
            ("POSITIVE", _) => format!("({code} > 0)"),
            ("NEGATIVE", _) => format!("({code} < 0)"),
            ("WHOLE", Number::Integer) => "TRUE".to_owned(),
            ("WHOLE", Number::Real) if code.len() > MAX_REPEATED_TEXT => {
                self.too_long_to_repeat(block)
            }
            // `DINT` holds every whole number up to 2³¹, far more than an `INT`.
            ("WHOLE", Number::Real) => format!("(DINT_TO_REAL(REAL_TO_DINT({code})) = {code})"),
            ("WHOLE", Number::Other) => {
                self.inexpressible(block, "The whole-number test takes an integer or a REAL")
            }
            ("PRIME", Number::Integer) => self.prime_call(&code, ty.as_deref()),
            ("PRIME", _) => self.inexpressible(block, "The prime test takes an integer"),
            ("DIVISIBLE_BY", Number::Integer) => self.divisible_by(block, &code),
            ("DIVISIBLE_BY", _) => {
                self.inexpressible(block, "The divisible-by test takes integers")
            }
            (_, Number::Real | Number::Other) => {
                self.inexpressible(block, "The even and odd tests take an integer")
            }
            ("ODD", Number::Integer) => format!("(({code} MOD 2) <> 0)"),
            (_, Number::Integer) => format!("(({code} MOD 2) = 0)"),
        }
    }

    /// `((value MOD divisor) = 0)` for an integer divisor. A divisor that is empty or the number 0
    /// is a warning, as `MOD` by zero faults truST (`docs/IEC_DEVIATIONS.md` DEV-023) where
    /// Blockly answers false.
    fn divisible_by(&mut self, block: &'a Json, code: &str) -> String {
        let divisor = named_input_block(block, &["DIVISOR"]);
        let zero = divisor.is_none_or(|divisor| {
            divisor.str_at("type") == Some("math_number")
                && js::number_from_text(&field_text(divisor, "NUM", "0")) == Some(0.0)
        });
        if zero {
            return self.inexpressible(block, "A divisible-by test of 0 faults when it runs");
        }
        if self.expression_type(divisor).as_deref() == Some("REAL") {
            return self.inexpressible(block, "The divisible-by test takes integers");
        }
        let divisor = self.plugged_code(block, "DIVISOR", "0");
        format!("(({code} MOD {divisor}) = 0)")
    }

    /// A `REAL` argument for a function of IEC 61131-3 Table 28 that takes one: a whole number as
    /// a `REAL` literal (`REAL#16.0`; a number with a decimal point already is one), a value of an
    /// integer type through its `<type>_TO_REAL`.
    fn real_argument(&mut self, block: &'a Json, name: &str) -> String {
        let Some(value) = named_input_block(block, &[name]) else {
            return "REAL#0.0".to_owned();
        };
        let ty = self.expression_type(Some(value));
        let code = self.block_code(value);
        if value.str_at("type") == Some("math_number") && !code.starts_with("REAL#") {
            return format!("REAL#{code}.0");
        }
        match ty.as_deref() {
            Some(integer) if INTEGER_TYPES.contains(&integer) => {
                format!("{integer}_TO_REAL({code})")
            }
            _ => code,
        }
    }

    /// The comment and the warning of a block whose value is too long to repeat.
    fn too_long_to_repeat(&mut self, block: &Json) -> String {
        self.inexpressible(
            block,
            "The value is too long to repeat here; set a variable to it first",
        )
    }

    /// The comment and the warning of a block that Structured Text cannot express.
    pub(super) fn inexpressible(&mut self, block: &Json, reason: &str) -> String {
        let id = js::string(block.get("id"));
        self.errors.push(format!("{reason}: {id}"));
        format!("(* {} *)", comment_text(reason))
    }
}
