# Standard Functions Coverage Checklist (IEC 61131-3 Ed 3, Tables 22-36, 39, 43-46)

Use this checklist to track coverage of standard functions in trust-hir.

Legend:
- [ ] not implemented
- [x] implemented
- [~] partial

Status (current codebase; refactor-only check): All standard functions listed
below are implemented in trust-hir. Runtime execution coverage is tracked in
internal test checklists. trust-ide surfaces IEC-referenced standard function
docs in hover/completion (`stdlib_docs`).

Runtime behavior is asserted directly in
`crates/trust-runtime/tests/stdlib_core_contract.rs`,
`crates/trust-runtime/tests/stdlib_helper_contract.rs`, and the focused
conversion, comparison, string, selection, and assertion suites; compiled
programs call the conversions, every truncation form among them, in
`crates/trust-runtime/tests/stdlib_oracle_conversions.rs`. Checked HIR
signature boxes below do not by themselves claim runtime execution. Bounded
receiving-storage behavior remains a separate assignment-capacity contract.
truST product clock sources `TIME()` and `CURRENT_DT()` are outside the IEC
standard-function tables and are specified and tested as product runtime
helpers. Under a CODESYS `vendor_profile` `TIME()` counts whole milliseconds, as
the timers of Table 46 below do.

A formal call of a function of fixed inputs may be incomplete, each omitted
input taking the default value of its type (IEC 61131-3 Ed.3 §6.6.1.4.2;
specification 07 §1, "Calls"). The type rules are asserted in
`crates/trust-hir/tests/semantic_type_checking/incomplete_standard_calls.rs`
and the values in `crates/trust-runtime/tests/stdlib_incomplete_formal_calls.rs`.

An unsigned integer beside a wider signed one, or beside a real that holds its
values, needs no conversion function (IEC 61131-3 Ed.3 Figures 11 and 12;
specification 02 §5; `docs/IEC_DECISIONS.md`, 22 December 2026), so the
overloaded functions of Tables 29, 32 and 33 take such a pair and work in the
wider type. `unsigned_integers_widen_to_signed_integers_and_reals`
(`crates/trust-runtime/tests/coercion_proof.rs`) asserts it for the operators and
for `MAX`, under the IEC and the CODESYS rules.

The private runtime registration lists use fixed named arrays for firmware placement.
Their 89 entries, parameter lists and implementations remain unchanged; existing
registration-baseline and hosted-override tests pin that representation change.
No IEC function-table coverage row is reduced by this placement work (Tables 22–36).

Spec 34 A1 routes numerical functions through the shared locked libm primitives.
`portable_numeric_contract.rs` adds finite reference, width, signed-zero, fault and
control-threshold assertions (IEC §6.6.2.5.8, Tables 28/29). Execution evidence is
recorded in the portability checklist; these added assertions are not board qualification.

Spec 34 A4 places scalar standard functions, conversions and storage-backed standard
function blocks in `trust-runtime-core::stdlib`; hosted modules are compatibility
facades. Native shared-library, saved-artifact numeric/control and hosted regression
suites cover this relocation. Clock access remains an explicit platform service.
These source/test mappings do not establish a passed A4 batch, bounded RUN or
hardware qualification; current evidence stays in the portability checklist.

A compiled program calls the functions and function blocks below from the program library
compiled into its image (spec 44 §6.9); it imports none of them, so a device checks no import
contract (spec 34 §5.2.1). The bytecode engine's version-1 import contracts, and the test that
compared them with the registration, went with that engine. No row below changes.

## Table 22 - Data Type Conversion Function Forms
- [x] `SRC_TO_DST` typed conversion
- [x] `TO_DST` overloaded conversion (deprecated)
- [x] `TRUNC` overloaded truncation (deprecated)
- [x] `TRUNC_DST` overloaded truncation
- [x] `SRC_TRUNC_DST` typed truncation (deprecated)
- [x] `SRC_BCD_TO_DST` typed BCD conversion
- [x] `BCD_TO_DST` overloaded BCD conversion
- [x] `DST_TO_BCD_SRC` typed BCD conversion
- [x] `TO_BCD_DST` overloaded BCD conversion
- [x] CODESYS's address-width conversions under every profile (specification 07 §2.11):
  `SRC_TO___XINT`, `__XINT_TO_DST`, `TO___XINT` and the same for `__UXINT` and `__XWORD`

## Table 23 - Data Type Conversion of Numeric Data Types
- [x] LREAL -> {REAL, LINT, DINT, INT, SINT, ULINT, UDINT, UINT, USINT}
- [x] REAL -> {LREAL, LINT, DINT, INT, SINT, ULINT, UDINT, UINT, USINT}
- [x] LINT -> {LREAL, REAL, DINT, INT, SINT, ULINT, UDINT, UINT, USINT}
- [x] DINT -> {LREAL, REAL, LINT, INT, SINT, ULINT, UDINT, UINT, USINT}
- [x] INT -> {LREAL, REAL, LINT, DINT, SINT, ULINT, UDINT, UINT, USINT}
- [x] SINT -> {LREAL, REAL, LINT, DINT, INT, ULINT, UDINT, UINT, USINT}
- [x] ULINT -> {LREAL, REAL, LINT, DINT, INT, SINT, UDINT, UINT, USINT}
- [x] UDINT -> {LREAL, REAL, LINT, DINT, INT, SINT, ULINT, UINT, USINT}
- [x] UINT -> {LREAL, REAL, LINT, DINT, INT, SINT, ULINT, UDINT, USINT}
- [x] USINT -> {LREAL, REAL, LINT, DINT, INT, SINT, ULINT, UDINT, UINT}

## Table 24 - Data Type Conversion of Bit Data Types
- [x] BYTE <-> WORD
- [x] BYTE <-> DWORD
- [x] BYTE <-> LWORD
- [x] WORD <-> DWORD
- [x] WORD <-> LWORD
- [x] DWORD <-> LWORD
- [x] LWORD_TO_BOOL, DWORD_TO_BOOL, WORD_TO_BOOL, BYTE_TO_BOOL (rightmost bit)
- [ ] BOOL_TO_LWORD, BOOL_TO_DWORD, BOOL_TO_WORD, BOOL_TO_BYTE

## Table 25 - Data Type Conversion of Bit and Numeric Types
- [x] LWORD_TO_LREAL
- [x] DWORD_TO_REAL
- [x] LWORD_TO_LINT
- [x] LWORD_TO_DINT
- [x] LWORD_TO_INT
- [x] LWORD_TO_SINT
- [x] LWORD_TO_ULINT
- [x] LWORD_TO_UDINT
- [x] LWORD_TO_UINT
- [x] LWORD_TO_USINT
- [x] DWORD_TO_LINT
- [x] DWORD_TO_DINT
- [x] DWORD_TO_INT
- [x] DWORD_TO_SINT
- [x] DWORD_TO_ULINT
- [x] DWORD_TO_UDINT
- [x] DWORD_TO_UINT
- [x] DWORD_TO_USINT
- [x] WORD_TO_LINT
- [x] WORD_TO_DINT
- [x] WORD_TO_INT
- [x] WORD_TO_SINT
- [x] WORD_TO_ULINT
- [x] WORD_TO_UDINT
- [x] WORD_TO_UINT
- [x] WORD_TO_USINT
- [x] BYTE_TO_LINT
- [x] BYTE_TO_DINT
- [x] BYTE_TO_INT
- [x] BYTE_TO_SINT
- [x] BYTE_TO_ULINT
- [x] BYTE_TO_UDINT
- [x] BYTE_TO_UINT
- [x] BYTE_TO_USINT
- [x] BOOL_TO_LINT
- [x] BOOL_TO_DINT
- [x] BOOL_TO_INT
- [x] BOOL_TO_SINT
- [x] BOOL_TO_ULINT
- [x] BOOL_TO_UDINT
- [x] BOOL_TO_UINT
- [x] BOOL_TO_USINT
- [x] LREAL_TO_LWORD
- [x] REAL_TO_DWORD
- [x] LINT_TO_LWORD
- [x] LINT_TO_DWORD
- [x] LINT_TO_WORD
- [x] LINT_TO_BYTE
- [x] DINT_TO_LWORD
- [x] DINT_TO_DWORD
- [x] DINT_TO_WORD
- [x] DINT_TO_BYTE
- [x] INT_TO_LWORD
- [x] INT_TO_DWORD
- [x] INT_TO_WORD
- [x] INT_TO_BYTE
- [x] SINT_TO_LWORD
- [x] SINT_TO_DWORD
- [x] SINT_TO_WORD
- [x] SINT_TO_BYTE
- [x] ULINT_TO_LWORD
- [x] ULINT_TO_DWORD
- [x] ULINT_TO_WORD
- [x] ULINT_TO_BYTE
- [x] UDINT_TO_LWORD
- [x] UDINT_TO_DWORD
- [x] UDINT_TO_WORD
- [x] UDINT_TO_BYTE
- [x] UINT_TO_LWORD
- [x] UINT_TO_DWORD
- [x] UINT_TO_WORD
- [x] UINT_TO_BYTE
- [x] USINT_TO_LWORD
- [x] USINT_TO_DWORD
- [x] USINT_TO_WORD
- [x] USINT_TO_BYTE

A conversion of an integer into a wider bit string fills the other bytes with zeros ("rest = 0"),
also those of a negative integer: `INT_TO_DWORD(-1)` is `16#0000_FFFF`. The CODESYS conversion
profile extends the sign, `16#FFFF_FFFF` (DEV-066; specification 07 §2.3 and §2.10).
`a_negative_integer_fills_a_wider_bit_string_with_zeros`
(`crates/trust-runtime/tests/coercion_proof.rs`) asserts both, by the typed and by the overloaded
name (22 December 2026).

## Vendor Extension Conversions (docs/specs/07-standard-functions.md 2.9)
- [x] REAL_TO_BYTE, REAL_TO_WORD, REAL_TO_LWORD, LREAL_TO_BYTE, LREAL_TO_WORD, LREAL_TO_DWORD
- [x] <ANY_INT>_TO_BOOL, <ANY_REAL>_TO_BOOL, TO_BOOL of a number
- [x] BOOL_TO_REAL, BOOL_TO_LREAL
- [x] Under a CODESYS `vendor_profile` only (`docs/IEC_DEVIATIONS.md` 2026-10-28): TO_STRING and the
  typed *_TO_STRING of an enumerated value, BOOL, TIME and LTIME; TIME_TO_<int> and LTIME_TO_<int>;
  TOD_TO_DWORD and LTOD_TO_DWORD
- [x] Under a CODESYS `vendor_profile` only (`docs/IEC_DEVIATIONS.md` 2026-11-06, round 2 of DEV-036,
  values measured on a live e!COCKPIT runtime, spec 07 2.10): <ANY_INT>_TO_TIME;
  REAL_TO_TIME and LREAL_TO_TIME; DWORD_TO_TOD; STRING_TO_<int>/STRING_TO_<bit string> and the
  overloaded TO_<int>(STRING)/TO_<bit string>(STRING) with the one CODESYS parse rule

## Table 26 - Data Type Conversion of Date and Time Types
- [x] LTIME_TO_TIME
- [x] TIME_TO_LTIME
- [x] LDT_TO_DT
- [x] LDT_TO_DATE
- [x] LDT_TO_LTOD
- [x] LDT_TO_TOD
- [x] DT_TO_LDT
- [x] DT_TO_DATE
- [x] DT_TO_LTOD
- [x] DT_TO_TOD
- [x] LTOD_TO_TOD
- [x] TOD_TO_LTOD

Implementer extensions tracked outside IEC Table 26:
- [x] TIME_TO_DWORD
- [x] DWORD_TO_TIME

## Table 27 - Data Type Conversion of Character Types
- [x] WSTRING_TO_STRING
- [x] WSTRING_TO_WCHAR
- [x] STRING_TO_WSTRING
- [x] STRING_TO_CHAR
- [x] WCHAR_TO_WSTRING
- [x] WCHAR_TO_CHAR
- [x] CHAR_TO_STRING
- [x] CHAR_TO_WCHAR

Implementer extensions tracked outside IEC Table 27:
- [x] CHAR_TO_BYTE
- [x] WCHAR_TO_WORD

Runtime text-conversion behavior:
- [ ] Compact lossless float text backend: authored differential coverage against
  the previous Rust parser/formatter; validation pending footprint correction 5.
- [x] Direct native tests cover `DINT_TO_STRING`, `REAL_TO_STRING`,
  `DWORD_TO_STRING`, and `STRING_TO_DINT`.
- [x] Non-finite `STRING_TO_REAL`/`STRING_TO_LREAL` text is rejected; the
  runtime-error variant is intentionally not fixed.

## Table 28 - Numerical and Arithmetic Functions (Single Input)
- [x] ABS
- [x] SQRT
- [x] LN
- [x] LOG
- [x] EXP
- [x] SIN
- [x] COS
- [x] TAN
- [x] ASIN
- [x] ACOS
- [x] ATAN
- [x] ATAN2

## Table 29 - Arithmetic Functions (Two or More Inputs)
- [x] ADD (extensible)
- [x] SUB
- [x] MUL (extensible)
- [x] DIV
- [x] MOD (by name `MOD(A, B)` and as the operator)
- [x] EXPT
- [x] MOVE

## Table 30 - Bit Shift/Rotate Functions
- [x] SHL
- [x] SHR
- [x] ROL
- [x] ROR

`IN` is a bit string, as the table requires. Under a CODESYS `vendor_profile` it may also be an
integer, whose bits move within its width; `SHR` of a signed one shifts its sign in (DEV-065;
specification 07 §4; 22 December 2026):

- the types: `the_codesys_profile_takes_integers_in_the_bit_operators` and
  `the_iec_rules_refuse_integers_in_the_bit_operators`
  (`crates/trust-hir/tests/semantic_type_checking/integer_bit_operands.rs`);
- the values: `shifts_and_rotations_move_an_integers_bits_within_its_width`
  (`crates/trust-runtime/tests/codesys_language_profile/integer_bits.rs`),
  `the_bits_of_an_address_width_integer_move_within_the_address_width`
  (`crates/trust-runtime/tests/address_width_integers.rs`) and
  `shr_of_a_signed_integer_fills_with_its_sign` (trust-plc-lib).

## Table 31 - Bitwise Boolean Functions
- [x] AND (extensible; by name `AND(B, C, D)` and as the operator)
- [x] OR (extensible; by name and as the operator)
- [x] XOR (extensible; by name and as the operator)
- [x] NOT (as the operator, on a parenthesized operand for `NOT(B)`)

Under a CODESYS `vendor_profile` all four take integers too, by name and as the operators (DEV-065;
specification 05 §4.3; specification 07 §5; 22 December 2026).
`the_bit_operators_work_on_an_integers_bits` and
`the_bit_functions_join_their_inputs_as_the_operators_do`
(`crates/trust-runtime/tests/codesys_language_profile/integer_bits.rs`) assert the values, and
the tests in `crates/trust-hir` named under Table 30 the types. The IEC rules refuse an integer there.

## Table 32 - Selection Functions
- [x] SEL
- [x] MAX (extensible)
- [x] MIN (extensible)
- [x] LIMIT
- [x] MUX (extensible)

## Table 33 - Comparison Functions
- [x] GT (extensible)
- [x] GE (extensible)
- [x] EQ (extensible)
- [x] LE (extensible)
- [x] LT (extensible)
- [x] NE (non-extensible)

## Table 34 - String Functions
- [x] LEN
- [x] LEFT
- [x] RIGHT
- [x] MID
- [x] CONCAT (extensible)
- [x] INSERT
- [x] DELETE
- [x] REPLACE
- [x] FIND

Runtime note:
- The shipped VM/runtime applies the `DEV-017` element model consistently across `LEN`, `LEFT`, `RIGHT`, `MID`, `INSERT`, `DELETE`, `REPLACE`, and `FIND`.
- Native runtime string tests assert these operations directly.
- A result longer than the implementer maximum of 65,535 bytes (`STRING`) or UTF-16 code units (`WSTRING`) is the error `runtime_string_capacity_exceeded` (§6.6.2.5.11; `docs/IEC_DECISIONS.md` 2026-10-17), asserted for `CONCAT`, `INSERT` and `REPLACE` and for `WSTRING_TO_STRING` (Table 27). The assignment helper `__TRUST_LIMIT_STRING` cuts to a capacity in bytes or code units.

## Table 35 - Time/Duration Arithmetic Functions
- [x] ADD (overloaded): the time of day or date and time first, the duration second (items 2a, 3a); the duration first is `InvalidArgumentType` (2 November 2026, `add_takes_the_duration_second_as_table_35_lists`)
- [x] ADD_TIME
- [x] ADD_LTIME
- [x] ADD_TOD_TIME
- [x] ADD_LTOD_LTIME
- [x] ADD_DT_TIME
- [x] ADD_LDT_LTIME
- [x] SUB (overloaded)
- [x] SUB_TIME
- [x] SUB_LTIME
- [x] SUB_DATE_DATE
- [x] SUB_LDATE_LDATE
- [x] SUB_TOD_TIME
- [x] SUB_LTOD_LTIME
- [x] SUB_TOD_TOD
- [x] SUB_LTOD_LTOD
- [x] SUB_DT_TIME
- [x] SUB_LDT_LTIME
- [x] SUB_DT_DT
- [x] SUB_LDT_LDT
- [x] MUL (overloaded)
- [x] MUL_TIME
- [x] MUL_LTIME
- [x] DIV (overloaded)
- [x] DIV_TIME
- [x] DIV_LTIME

## Table 36 - CONCAT/SPLIT and DAY_OF_WEEK
- [x] CONCAT_DATE_TOD
- [x] CONCAT_DATE_LTOD
- [x] CONCAT_DATE
- [x] CONCAT_TOD
- [x] CONCAT_LTOD
- [x] CONCAT_DT
- [x] CONCAT_LDT
- [x] SPLIT_DATE
- [x] SPLIT_TOD
- [x] SPLIT_LTOD
- [x] SPLIT_DT
- [x] SPLIT_LDT
- [x] DAY_OF_WEEK

## Table 39 - Validate Functions
- [x] IS_VALID
- [x] IS_VALID_BCD (`BYTE`/`WORD`/`DWORD`/`LWORD`; `BOOL` rejected)

## Non-IEC Extensions (MP-014 Test Framework)
- [x] ASSERT_TRUE
- [x] ASSERT_FALSE
- [x] ASSERT_EQUAL
- [x] ASSERT_NOT_EQUAL
- [x] ASSERT_GREATER
- [x] ASSERT_LESS
- [x] ASSERT_GREATER_OR_EQUAL
- [x] ASSERT_LESS_OR_EQUAL
- [x] ASSERT_NEAR
- [x] TEST_FINISHED (specification 22, "Multi-cycle tests": marks a multi-cycle test finished at the end of its cycle)

Runtime assertion note:
- [x] Native tests assert success-`Null`, `AssertionFailed`, mixed-numeric
  comparison, and bounded user-facing message behavior.

## Table 43 - Bistable Function Blocks
- [x] RS (rows 2a and 2b; long input names SET and RESET1 normalized at compile time)
- [x] SR (rows 1a and 1b; long input names SET1 and RESET normalized at compile time)

## Table 44 - Edge Detection Function Blocks
- [x] R_TRIG
- [x] F_TRIG
- [x] DIFU (the alias of R_TRIG; specification 08, section 3)
- [x] DIFD (the alias of F_TRIG; specification 08, section 3)

## Table 45 - Counter Function Blocks
- [x] CTU (row 1a: the INT counter `CTU_INT`; an untyped literal PV is an INT)
- [x] CTD (row 2a: the INT counter `CTD_INT`)
- [x] CTUD (row 3a: the INT counter `CTUD_INT`)
- [x] CTU_INT
- [x] CTD_INT
- [x] CTUD_INT
- [x] CTU_DINT
- [x] CTD_DINT
- [x] CTUD_DINT
- [x] CTU_LINT
- [x] CTD_LINT
- [x] CTUD_LINT
- [x] CTU_UDINT
- [x] CTD_UDINT
- [x] CTUD_UDINT
- [x] CTU_ULINT
- [x] CTD_ULINT
- [x] CTUD_ULINT

## Table 46 - Timer Function Blocks
- [x] TP
- [x] TON
- [x] TOF
- [x] TP_TIME
- [x] TON_TIME
- [x] TOF_TIME
- [x] TP_LTIME
- [x] TON_LTIME
- [x] TOF_LTIME

Execution evidence: `TEST_IEC_TIMER_TRACE_001` runs committed scan-step traces,
`TEST_IEC_TIMER_RUNTIME_VARIANTS_001` executes the overloaded TIME/LTIME
variants, and `explicit_time_timer_variants_execute_with_time_values` executes
all three explicit TIME variants through real Structured Text. The three
`TEST_IEC_TIMER_*_DURATION_OVERFLOW_001`
regressions assert overflow-safe elapsed accumulation for TON, TOF, and TP.
Restart, PT-change, skipped-call, nonmonotonic-clock, and TP short-input/retrigger
branches remain explicit test debt and are not implied by these checked rows.

Under a CODESYS `vendor_profile` every timer but the `*_LTIME` forms counts whole
milliseconds, as CODESYS's `TIME` does (specification 02 §1; specification 08 §5;
22 December 2026). `an_et_lies_on_one_side_of_two_neighbouring_milliseconds`,
`the_timers_and_time_read_whole_milliseconds`, with `TIME()` and `SERVICE_FRESH`, and
`a_timer_that_a_task_runs_reads_whole_milliseconds`
(`crates/trust-runtime/tests/codesys_language_profile/time_milliseconds.rs`) assert it, and
that the IEC rules and the `*_LTIME` forms keep nanoseconds.

SPLIT_DATE/TOD/LTOD/DT/LDT VM output handling retains exact binding and transaction semantics; output slice shapes are checked before writes. The native short-arity case asserts that destinations remain unchanged.
Ties-to-even parity uses exact integer parity only on representable half-integers; exponent-boundary and randomized native equivalence assertions preserve the original remainder-based result.

## truST Function Blocks (specification 08, section 5A)
- [x] SERVICE_FRESH

Execution evidence: `service_fresh_follows_the_heartbeat` and
`service_fresh_counts_any_change_and_saturates` (trust-plc-lib) work the block's
rules by hand, and `stdlib_service_fresh` runs it compiled through Structured
Text, a cold restart included. The `iec` stdlib profile does not offer it
(specification 14).

## Compiled programs (specification 44 §6.8)

A program compiled into a native module calls the program library (`trust-plc-lib`) instead of the
runtime's functions. `crates/trust-runtime/tests/native_stdlib.rs` runs each family compiled and in
the runtime in lockstep and compares every result and every fault. Compiled today:

- Tables 22 to 27 conversions between the integers, the reals and the bit strings, `TIME` and
  `DWORD`, between the date and time types, numbers and characters to and from `STRING`, numbers
  to and from `CHAR`, and BCD; the other conversions are refused at build (NX-09).
- Table 23 numerical functions: `ABS`, `SQRT`, `LN`, `LOG`, `EXP`, `SIN`, `COS`, `TAN`, `ASIN`,
  `ACOS`, `ATAN`, `ATAN2`, `EXPT`; Table 24 `ADD`, `SUB`, `MUL`, `DIV` in function form, `MOVE`.
- Table 26 `SHL`, `SHR`, `ROL`, `ROR`; Tables 29 to 31 `SEL`, `MAX`, `MIN`, `LIMIT`, `MUX`, `GT`,
  `GE`, `EQ`, `LE`, `LT`, `NE`.
- Table 34 `LEN`, `LEFT`, `RIGHT`, `MID`, `CONCAT`, `INSERT`, `DELETE`, `REPLACE`, `FIND`.
- Tables 43 to 46: `SR`, `RS`, `R_TRIG`, `F_TRIG`, the counters in all five count types, `TP`,
  `TON`, `TOF`.
- Tables 36 and 37: the date and time operators and functions (`ADD_TOD_TIME`, `SUB_DT_DT`,
  `MUL_TIME`, `CONCAT_DATE`, `CONCAT_DT`, `SPLIT_DATE`, `SPLIT_DT`, `DAY_OF_WEEK`, … and their
  long forms) and the conversions between the date and time types.
- The assertion functions of the non-IEC extensions (MP-014) on scalars (`ASSERT_TRUE`,
  `ASSERT_FALSE`, `ASSERT_EQUAL`, `ASSERT_NOT_EQUAL`, `ASSERT_GREATER`, `ASSERT_LESS`,
  `ASSERT_GREATER_OR_EQUAL`, `ASSERT_LESS_OR_EQUAL`, `ASSERT_NEAR`), with the runtime's messages, and
  `TEST_FINISHED`, which sets the test build's finished mark and does nothing in a production build.
- Not yet: `WSTRING` and `WCHAR` texts, and assertions of texts.
