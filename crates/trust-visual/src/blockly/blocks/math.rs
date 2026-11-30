//! The math blocks of the Blockly toolbox (specification 17 §3.3): `math_single`, `math_trig`,
//! `math_constant`, `math_round` and `math_number_property`, lowered to the numerical functions of
//! IEC 61131-3 Table 28 with the conversions they need: a `REAL` for a function that takes one,
//! Blockly's degrees for the trigonometry, and the rounding of `REAL_TO_DINT`.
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

impl<'a> Converter<'a> {
    /// `math_single`: the square root, the absolute value, the negation, the natural and the
    /// decimal logarithm, eˣ and 10ˣ; an unknown operation is the square root, Blockly's first.
    pub(super) fn math_single(&mut self, block: &'a Json) -> String {
        match field_text(block, "OP", "ROOT").as_str() {
            "ABS" => format!("ABS({})", self.numeric_argument(block, "NUM")),
            "NEG" => {
                let value = self.numeric_argument(block, "NUM");
                if value.starts_with('-') {
                    format!("(-({value}))")
                } else {
                    format!("(-{value})")
                }
            }
            "LN" => format!("LN({})", self.real_argument(block, "NUM")),
            "LOG10" => format!("LOG({})", self.real_argument(block, "NUM")),
            "EXP" => format!("EXP({})", self.real_argument(block, "NUM")),
            "POW10" => format!("EXPT(REAL#10.0, {})", self.numeric_argument(block, "NUM")),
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

    /// `math_round`: `REAL_TO_DINT`, which rounds a half to the even neighbour, and the counts up
    /// and down from it, one more when it is below the number and one less when it is above; a
    /// value of an integer type stays.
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
        match field_text(block, "OP", "ROUND").as_str() {
            "ROUNDUP" => format!(
                "(REAL_TO_DINT({code}) + BOOL_TO_DINT((DINT_TO_REAL(REAL_TO_DINT({code})) < {code})))"
            ),
            "ROUNDDOWN" => format!(
                "(REAL_TO_DINT({code}) - BOOL_TO_DINT((DINT_TO_REAL(REAL_TO_DINT({code})) > {code})))"
            ),
            _ => format!("REAL_TO_DINT({code})"),
        }
    }

    /// `math_number_property`: even, odd and divisible by through `MOD`, which takes integers,
    /// positive and negative, and whole; the prime test has no Structured Text expression.
    pub(super) fn math_number_property(&mut self, block: &'a Json) -> String {
        let property = field_text(block, "PROPERTY", "EVEN");
        let value = named_input_block(block, &["NUMBER_TO_CHECK"]);
        let real = self.expression_type(value).as_deref() == Some("REAL");
        let code = match value {
            Some(value) => self.block_code(value),
            None => "0".to_owned(),
        };
        let zero = if real { "0.0" } else { "0" };
        match property.as_str() {
            "POSITIVE" => format!("({code} > {zero})"),
            "NEGATIVE" => format!("({code} < {zero})"),
            "WHOLE" if real => format!("(DINT_TO_REAL(REAL_TO_DINT({code})) = {code})"),
            "WHOLE" => "TRUE".to_owned(),
            "PRIME" => {
                self.inexpressible(block, "The prime test has no Structured Text expression")
            }
            "DIVISIBLE_BY" => {
                let divisor = named_input_block(block, &["DIVISOR"]);
                let real_divisor = self.expression_type(divisor).as_deref() == Some("REAL");
                if real || real_divisor {
                    return self.inexpressible(block, "The divisible-by test takes integers");
                }
                let divisor = self.plugged_code(block, "DIVISOR", "0");
                format!("(({code} MOD {divisor}) = 0)")
            }
            _ if real => self.inexpressible(block, "The even and odd tests take an integer"),
            "ODD" => format!("(({code} MOD 2) <> 0)"),
            _ => format!("(({code} MOD 2) = 0)"),
        }
    }

    /// A `REAL` argument for a function of IEC 61131-3 Table 28 that takes one: a number as a
    /// `REAL` literal (`REAL#16.0`), a value of an integer type through its `<type>_TO_REAL`.
    fn real_argument(&mut self, block: &'a Json, name: &str) -> String {
        let Some(value) = named_input_block(block, &[name]) else {
            return "REAL#0.0".to_owned();
        };
        if value.str_at("type") == Some("math_number") {
            let number = field_text(value, "NUM", "0");
            let digits = number.strip_prefix('-').unwrap_or(&number);
            return if digits.bytes().all(|byte| byte.is_ascii_digit()) {
                format!("REAL#{number}.0")
            } else {
                format!("REAL#{number}")
            };
        }
        let ty = self.expression_type(Some(value));
        let code = self.block_code(value);
        match ty.as_deref() {
            Some(integer) if INTEGER_TYPES.contains(&integer) => {
                format!("{integer}_TO_REAL({code})")
            }
            _ => code,
        }
    }

    /// An argument of any number type: a number with a decimal point as a `REAL` literal, so that
    /// the result is a `REAL` like the type the block gives it; anything else as it is.
    fn numeric_argument(&mut self, block: &'a Json, name: &str) -> String {
        match named_input_block(block, &[name]) {
            Some(value)
                if value.str_at("type") == Some("math_number")
                    && field_text(value, "NUM", "0").contains('.') =>
            {
                format!("REAL#{}", field_text(value, "NUM", "0"))
            }
            Some(value) => self.block_code(value),
            None => "0".to_owned(),
        }
    }

    /// The comment and the warning of a block that Structured Text cannot express.
    fn inexpressible(&mut self, block: &Json, reason: &str) -> String {
        let id = js::string(block.get("id"));
        self.errors.push(format!("{reason}: {id}"));
        format!("(* {} *)", comment_text(reason))
    }
}
