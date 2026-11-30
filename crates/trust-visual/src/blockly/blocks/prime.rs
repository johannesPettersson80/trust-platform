//! The prime test of `math_number_property` (specification 17 §3.3): Structured Text has no prime
//! function, so the companion declares one private method that tests the odd divisors up to the
//! square root (IEC 61131-3 §6.6.5.4), once, and each block calls it with its value.

use super::{Converter, INTEGER_TYPES};

/// The method's name while no variable, instance, procedure or parameter has it.
const PRIME_METHOD: &str = "is_prime";

impl Converter<'_> {
    /// `is_prime(n := value)` for the integer `code` of type `ty`: a `SINT`, `INT` or `DINT` (and an
    /// untyped number) widens to the method's `DINT` input, and any other integer type goes through
    /// its `<type>_TO_DINT`.
    pub(super) fn prime_call(&mut self, code: &str, ty: Option<&str>) -> String {
        let name = self.prime_method();
        let argument = match ty {
            Some(ty) if INTEGER_TYPES.contains(&ty) && !matches!(ty, "SINT" | "INT" | "DINT") => {
                format!("{ty}_TO_DINT({code})")
            }
            _ => code.to_owned(),
        };
        format!("{name}(n := {argument})")
    }

    /// The name of the prime test's method, chosen at its first use: `is_prime`, else
    /// `is_prime_2`, `is_prime_3` … while a variable, an instance, a procedure or a parameter of
    /// one has the name, compared without case (IEC 61131-3 §6.1.2).
    fn prime_method(&mut self) -> String {
        if let Some(name) = &self.prime_method {
            return name.clone();
        }
        let taken = |name: &str| {
            self.variables
                .iter()
                .map(|(variable, _)| variable)
                .chain(self.instances.iter().map(|(instance, _)| instance))
                .chain(self.procedure_names())
                .any(|other| other.eq_ignore_ascii_case(name))
        };
        let mut name = PRIME_METHOD.to_owned();
        let mut number = 2;
        while taken(&name) {
            name = format!("{PRIME_METHOD}_{number}");
            number += 1;
        }
        self.prime_method = Some(name.clone());
        name
    }

    /// The prime test's method, when a block called it.
    pub(super) fn prime_method_text(&self) -> Option<String> {
        self.prime_method.as_deref().map(method_text)
    }
}

/// `METHOD PRIVATE name : BOOL`: below 2 nothing is prime, 2 and 3 are, and an odd number from 5 is
/// when no odd divisor up to its square root divides it. The bound is `divisor <= n / divisor`,
/// as `divisor * divisor` overflows a `DINT` near its largest value, which truST faults.
fn method_text(name: &str) -> String {
    format!(
        "METHOD PRIVATE {name} : BOOL\n\
         VAR_INPUT\n  n : DINT;\nEND_VAR\n\
         VAR\n  divisor : DINT;\nEND_VAR\n\
         {name} := FALSE;\n\
         IF (n < 2) THEN\n  RETURN;\nEND_IF;\n\
         IF (n < 4) THEN\n  {name} := TRUE;\n  RETURN;\nEND_IF;\n\
         IF ((n MOD 2) = 0) THEN\n  RETURN;\nEND_IF;\n\
         divisor := 3;\n\
         WHILE (divisor <= (n / divisor)) DO\n\
         \x20 IF ((n MOD divisor) = 0) THEN\n    RETURN;\n  END_IF;\n\
         \x20 divisor := (divisor + 2);\n\
         END_WHILE;\n\
         {name} := TRUE;\n\
         END_METHOD"
    )
}
