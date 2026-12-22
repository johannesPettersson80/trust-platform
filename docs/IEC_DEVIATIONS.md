# IEC Deviations Log

Authoritative location:
- This tracked file is the repository source of truth for IEC deviations.
- Do not point tracked docs or code comments at legacy internal IEC deviation-log paths.

This file tracks known, intentional departures from normative IEC 61131-3
requirements. Every entry must cite the exact IEC section/table, state the
normative requirement, state truST's behavior, and explain the concrete
conflict, omission, or relaxation.

IEC-silent, out-of-scope, implementation-specific, platform/runtime, and
truST-only API behavior belongs in the relevant product specification, not in
this log. IEC-permitted interpretation choices belong in
`docs/IEC_DECISIONS.md`. Existing entries are not classification precedent;
re-check them against this rule when touched.

## 2026-10-29 - CODESYS language profile: public function block members

- ID: DEV-028
- Area: Access to a function block's members under the CODESYS language
  profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.3.2 item 11:
  "Variables of the VAR section (static) may be declared PUBLIC or PRIVATE.
  The access specifier PRIVATE is default." Section 6.6.5.9 makes PROTECTED
  the default of a method.
- truST behavior and conflict:
  - The default language rules keep a function block's `VAR` and `VAR_STAT`
    members, methods and properties without an access specifier PROTECTED:
    reachable inside the block and the blocks derived from it, not through an
    instance from outside.
  - Under the CODESYS profile they are PUBLIC: `fbInst.member` reads and
    writes them from any POU, as CODESYS does. An explicit specifier is kept;
    `VAR_IN_OUT`, `VAR_TEMP` and `VAR_EXTERNAL` members stay PROTECTED.
  - Making the default public contradicts the PRIVATE default of item 11.
- Impact:
  - A project with the CODESYS profile may reach a block's internal state from
    outside it; the same source fails on the default rules and on a strictly
    conforming IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to projects whose `vendor_profile` is `codesys`,
    `beckhoff` or `twincat` (specification 14); the default rules are unchanged.
  - Portable source declares the members it shares `PUBLIC`.

## 2026-10-29 - CODESYS language profile: a function block assigns its own inputs

- ID: DEV-029
- Area: Assignment to `VAR_INPUT` under the CODESYS language profile
  (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.3.4.2, Figure 13
  rule 2a: an input assignment inside the function block is "Not allowed"
  (only the caller assigns an input, in the call or separately before it).
- truST behavior and conflict:
  - The default language rules reject an assignment to a function block's or
    program's own input in its body; an assignment from outside the instance
    (`fbInst.input := value`, rule 2b) is accepted under both rules.
  - Under the CODESYS profile the body of a function block or program may
    assign its own inputs between calls, as CODESYS does. A function's or
    method's parameter stays call-local, and a pointer or reference input stays
    read-only (specification 02 section 4.4).
  - Assigning an input inside the block contradicts rule 2a.
- Impact:
  - Such a block overwrites what its caller passed until the next call; the
    same source fails on the default rules.
- Mitigation:
  - The profile applies only to CODESYS, Beckhoff and TwinCAT projects
    (specification 14). Portable source copies the input to a `VAR` member.

## 2026-10-29 - CODESYS language profile: a program reached by its name

- ID: DEV-030
- Area: Access to a program's variables and actions, and program calls, under
  the CODESYS language profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.4 items 2 and 3:
  "Programs can only be instantiated within resources", and a program's
  variables are reached from outside through access paths (`VAR_ACCESS`), not
  by the program's name.
- truST behavior and conflict:
  - The default language rules reject `ProgramName.member`,
    `ProgramName.action()` and `ProgramName();` in another POU.
  - Under the CODESYS profile a program is one instance named by its type, as
    in CODESYS: `ProgramName.member` reads and writes its variables (also
    through its function block instances), `ProgramName.action()` runs its
    action and `ProgramName();` runs its body. A program name alone in value
    position stays an error.
  - Reaching a program by its name and calling it contradicts items 2 and 3.
- Impact:
  - The same source fails on the default rules and on a strictly conforming
    IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to CODESYS, Beckhoff and TwinCAT projects
    (specification 14). Portable source shares state through global variables
    or `VAR_ACCESS` paths.

## 2026-10-29 - CODESYS language profile: references dereferenced without `^`

- ID: DEV-031
- Area: Use of a reference's value under the CODESYS language profile
  (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.4.4.10.3:
  "Dereferencing shall be done explicitly. A reference can be dereferenced
  using a succeeding '^' (caret)."
- truST behavior and conflict:
  - The default language rules dereference only with `^`: `r.x`, `r[i]`,
    `v := r`, `r := 3`, `r + 1` and passing `r` where its value is expected are
    errors for a reference `r`.
  - Under the CODESYS profile a reference (`REF_TO T` or its spelling
    `REFERENCE TO T`) in value position denotes the value it references, as
    CODESYS's `REFERENCE TO` does: member access, indexing, arithmetic,
    assignment and arguments use the referenced value. `:=` into a
    `REFERENCE TO` writes the variable it names for any value but `NULL`,
    another reference to a value of the same type included (`ra := rb` is
    `ra^ := rb^`), as CODESYS copies a value whenever references are assigned
    with `:=` (specification 06 §2, rule 5). A reference assigned to a `REF_TO` still rebinds it, `REF=`
    rebinds explicitly, and a `POINTER TO` still needs `^`.
  - Referencing is implicit in the same way: an argument that is a value binds
    a `REFERENCE TO` input to the variable it names, as CODESYS's
    `fbDoIt(riInput := iValue)` binds it (`ADR(iValue)` in pointer notation),
    and a value assigned to a reference input in its POU writes the variable
    the input names (specification 06 §3.1, specification 02 §4.4).
  - Implicit dereferencing contradicts the explicit dereferencing required.
- Impact:
  - The same source fails on the default rules and on a strictly conforming
    IEC 61131-3 implementation; `r := 3` writes the referenced variable instead
    of failing, and `ra := rb` between two `REFERENCE TO` copies the value `rb`
    names where the IEC rules rebind `ra`.
- Mitigation:
  - The profile applies only to CODESYS, Beckhoff and TwinCAT projects
    (specification 14). Portable source writes `r^`.

## 2026-10-29 - CODESYS language profile: a named actual without a value

- ID: DEV-032
- Area: Formal call arguments under the CODESYS language profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.1.4.2: a formal
  call assigns "values to input and in-out variables using the ':=' operator"
  and "the values of output variables to variables using the '=>' operator".
- truST behavior and conflict:
  - The default language rules report a named actual without a value
    (`Value := )`, `Done =>,`) as "expected expression" at the delimiter after
    the operator.
  - Under the CODESYS profile such an input is left unbound and takes its
    initial value, and such an output is discarded, as CODESYS reads it. `?=`
    still needs its target.
  - An assignment without a value or variable contradicts the formal call's
    assignments.
- Impact:
  - The same source fails on the default rules and on a strictly conforming
    IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to CODESYS, Beckhoff and TwinCAT projects
    (specification 14). Portable source omits the actual.

## 2026-10-29 - CODESYS language profile: ON, NULL and SET as names

- ID: DEV-034
- Area: Identifiers under the CODESYS language profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.1.3 and Table 1 list
  `NULL`, `ON` and `SET` as keywords, which "shall not be used for any other
  purpose, for example, variable names".
- truST behavior and conflict:
  - The default language rules reject `ON`, `NULL` and `SET` as names.
  - Under the CODESYS profile they are accepted as names of variables,
    structure and union members, parameters and enumeration values, as
    CODESYS and real libraries use them (OSCAT `TIMER_EXT.ON`,
    `FF_DRE.SET`, WAGO `eChar.Null`); `ON` in value position is the variable.
    The keyword positions keep their meaning: `NULL` in value position is the
    null reference, and `ON` separates `RESOURCE ... ON <name>`.
  - Using the keywords as names contradicts section 6.1.3.
- Impact:
  - The same source fails on the default rules and on a strictly conforming
    IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to CODESYS, Beckhoff and TwinCAT projects
    (specification 14). POU and method names and the other keywords stay
    rejected.

## 2026-10-23 - Warm restart of a RETAIN global's instances: instance initializers of reset variables

- ID: DEV-027
- Area: Warm restart of the running runtime (`RETAIN` globals that hold
  function-block or class instances)
- Normative IEC requirement: IEC 61131-3 Ed.3 §6.5.6.1 requires a variable in a
  `NON_RETAIN` section to be initialized on a warm restart, and §6.5.6.2
  initializes a variable with its variable-specific user-defined value first
  (for an instance member, the value an instance initializer gives it), then the
  type-specific value, then the type's default.
- truST behavior and conflict:
  - A warm restart of the running runtime carries the instances of a `RETAIN`
    global over whole, so references and aliases to them stay valid
    (specification 10 §4.8).
  - Each variable in them that is not kept (its type declares it
    `NON_RETAIN`, or it belongs to a nested instance declared `NON_RETAIN`) runs
    its declaration's initializer in its type again. An instance initializer
    that set such a variable (`G : FB := (Speed := 50.0)`) is not applied
    again, so the variable takes its type's initial value.
  - A restart from the retain store (power loss, reload) constructs every
    instance anew and applies all initializers, so it follows §6.5.6.2 exactly.
- Impact:
  - Only a variable that is not kept and that an instance initializer sets
    differs, and only on a warm restart of the running runtime.
- Mitigation:
  - Give such a setting its value in the function block type, or declare it
    `RETAIN` so it keeps its value.

## 2026-10-21 - CODESYS language profile: declaration sizes from initialized variables

- ID: DEV-033
- Area: `STRING`/`WSTRING` declared lengths and array dimension bounds under
  the CODESYS language profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.4.4.5.1: "The limits
  of the index subrange(s) shall be literals or constant expressions"; section
  6.4.2.2 and the Annex A grammar give a string's maximum length as an unsigned
  integer. A plain (non-`CONSTANT`) variable is neither.
- truST behavior and conflict:
  - The default language rules accept only literals and constant expressions
    as declaration sizes; a size that names a plain variable is an error.
  - Under the CODESYS profile a declaration size may name a plain variable
    of any file of the project whose own initializer is a literal or a
    constant expression, also qualified (`STRING(GVLMqtt.uiLenMsgState)`)
    and in bound expressions (`ARRAY[0..(GVLMqtt.udiLenMsgBuffer - 1)]`): the
    declared initial value fixes the size when the program is built, as
    CODESYS does.
  - Taking a size from a variable contradicts the constant sizes required.
- Impact:
  - The size is fixed from the declared initial value; writes to the variable
    while the program runs never resize anything (CODESYS sizes the same way).
- Mitigation:
  - The profile applies only to CODESYS, Beckhoff and TwinCAT projects
    (specification 14), and only to the two declaration-size contexts. `TEMP`
    and interface-direction sections are excluded, chains through other
    mutable variables keep the standing diagnostics, and every other
    constant-expression context keeps the strict rule.

## 2026-10-15 - MOD by zero faults

- ID: DEV-023
- Area: Integer arithmetic (`MOD` function and operator)
- Normative IEC requirement: IEC 61131-3 Ed.3 Table 29 defines `MOD` as the
  result of the ST statements `IF (IN2 = 0) THEN OUT := 0; ELSE OUT := IN1 -
  (IN1/IN2)*IN2; END_IF`, so `MOD` by zero yields `0`.
- truST behavior and conflict:
  - `MOD` by zero raises `RuntimeError::ModuloByZero` (stable code
    `runtime_modulo_by_zero`) and aborts the containing assignment before
    storage, as integer division by zero raises `DivisionByZero`
    (specification 10 §6.4, specification 07 §3.1).
  - For a nonzero divisor truST computes exactly the Table 29 formula.
  - Faulting replaces the normative zero result for a zero divisor.
- Impact:
  - A program that relies on `MOD(x, 0) = 0` faults on truST instead of
    continuing with `0`.
- Mitigation:
  - A silent `0` hides a logic error in a control program, so truST reports it
    as it reports integer division by zero. Portable source that needs the
    Table 29 result guards the divisor: `IF d = 0 THEN r := 0; ELSE r := x MOD
    d; END_IF`.

## 2026-10-07 - CODESYS conversion profile: rounding of ties

- ID: DEV-024
- Area: Type conversion functions under the CODESYS conversion profile
  (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.2.5.2, Table 22
  footnote: "Conversion from type REAL or LREAL to SINT, INT, DINT or LINT
  shall round according to the convention of IEC 60559, according to which,
  if the two nearest integers are equally near, the result shall be the
  nearest even integer" (`REAL_TO_INT(2.5)` is 2, `REAL_TO_INT(-1.5)` is -2).
  Section 6.6.2.5.3 and Table 23 apply the same rounding to every conversion
  from a floating point number to an integer type.
- truST behavior and conflict:
  - The default conversion rules round ties to even, as required.
  - Under the CODESYS conversion profile, selected by `vendor_profile`
    `codesys`, `beckhoff` or `twincat` in the project manifest or by a
    `trust-harness` request, the rounding conversions from `REAL`/`LREAL` to
    integer and bit-string types round ties away from zero:
    `REAL_TO_INT(2.5)` is 3 and `REAL_TO_INT(-2.5)` is -3.
  - Rounding ties away from zero contradicts the required IEC 60559
    ties-to-even rounding.
- Impact:
  - A project using the CODESYS profile (a CODESYS, Beckhoff or TwinCAT
    project) computes CODESYS results for ties; the same source gives
    different results under the default rules and on a strictly conforming
    IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to projects whose `vendor_profile` is
    `codesys`, `beckhoff` or `twincat`, and to conversion functions only; the
    default rules are unchanged.
  - `TRUNC_*` truncation is the same under both rules; portable source can
    state the rounding it needs explicitly.
  - Specified in `docs/specs/07-standard-functions.md` section 2.10.

## 2026-10-07 - CODESYS conversion profile: numeric REAL and DWORD/LWORD conversions

- ID: DEV-025
- Area: Type conversion functions under the CODESYS conversion profile
  (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.2.5.5, rule 1 ("Data
  type conversion is done as binary transfer") and Table 25 rows 1, 2, 43 and
  44: `LWORD_TO_LREAL`, `DWORD_TO_REAL`, `LREAL_TO_LWORD` and `REAL_TO_DWORD`
  are binary transfers of the bit pattern.
- truST behavior and conflict:
  - The default conversion rules transfer the bit pattern, as required.
  - Under the CODESYS conversion profile these four functions convert the
    numeric value instead: `REAL_TO_DWORD(3.7)` is `DWORD#4` and
    `DWORD_TO_REAL(DWORD#5)` is `5.0`, where the binary transfers give
    `DWORD#16#406CCCCD` and about `7.0E-45`.
  - Converting the value instead of transferring the bit pattern contradicts
    the binary transfer that rule 1 and Table 25 require.
- Impact:
  - Code that moves floating point bit patterns through these functions, for
    example to pack a `REAL` into a fieldbus word, gets other values under the
    CODESYS profile.
- Mitigation:
  - The profile applies only to projects whose `vendor_profile` is
    `codesys`, `beckhoff` or `twincat`; the default rules keep the binary
    transfers.
  - Specified in `docs/specs/07-standard-functions.md` section 2.10.

## 2026-10-07 - CODESYS conversion profile: bit string to BOOL

- ID: DEV-026
- Area: Type conversion functions under the CODESYS conversion profile
  (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.2.5.4 and Table 24
  rows 4, 8, 12 and 16: `LWORD_TO_BOOL`, `DWORD_TO_BOOL`, `WORD_TO_BOOL` and
  `BYTE_TO_BOOL` are a "binary transfer of the rightmost bit into the target".
- truST behavior and conflict:
  - The default conversion rules transfer the rightmost bit, as required:
    `BYTE_TO_BOOL(16#80)` is `FALSE`.
  - Under the CODESYS conversion profile these functions, and the overloaded
    `TO_BOOL` of a bit string, return `TRUE` when the value is not zero:
    `BYTE_TO_BOOL(16#80)` is `TRUE`.
  - Testing the whole value instead of transferring the rightmost bit
    contradicts Table 24.
- Impact:
  - A bit string whose rightmost bit is 0 but which is not zero converts to
    `TRUE` under the CODESYS profile and to `FALSE` under the default rules and
    on a strictly conforming IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to projects whose `vendor_profile` is
    `codesys`, `beckhoff` or `twincat`; the default rules keep the IEC
    conversion.
  - Portable source can compare with zero (`b <> 0`) or select a bit
    explicitly (`b.0`).
  - Specified in `docs/specs/07-standard-functions.md` section 2.10.

## 2026-07-30 - Value-bearing RETURN statement

- ID: DEV-022
- Area: Structured Text subprogram control statements
- Normative IEC requirement: IEC 61131-3 Ed.3 section 7.3.3.2.4 and the
  `Subprog_Ctrl_Stmt` production in Annex A define the textual `RETURN`
  statement as the keyword `RETURN` without an expression. Function results
  are assigned through the function-name result variable.
- truST behavior and conflict:
  - truST additionally accepts `RETURN <expression>` in a function or
    value-returning method.
  - The expression is checked against the declared result type, supplies that
    result, and exits the POU immediately.
  - Accepting an expression after `RETURN` extends both the normative grammar
    and the normative function-result assignment model.
- Impact:
  - Source using value-bearing `RETURN` is accepted by truST but is not
    portable to a strictly conforming IEC 61131-3 implementation.
- Mitigation:
  - Portable source should assign the function-name result variable and then
    use bare `RETURN`.
  - truST rejects a value-bearing `RETURN` in a POU without a declared return
    type and type-checks the expression before execution.

## 2026-07-27 - Integer-base exponentiation

- ID: DEV-021
- Area: Structured Text arithmetic expressions
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.2.5.8 and Table 29
  define `EXPT`/`**` with `IN1` of generic type `ANY_REAL`, `IN2` of generic
  type `ANY_NUM`, and an output of the same type as `IN1`.
- truST behavior and conflict:
  - truST additionally accepts the reviewed integer expression
    `INT#2 ** INT#3` and evaluates it to `INT#8`.
  - A negative integer exponent faults the scan (`TypeMismatch`), as no
    integer holds its result, and a result outside the base's type faults it
    (`Overflow`).
  - Accepting an integer `IN1` extends the normative input domain beyond
    `ANY_REAL`.
- Impact:
  - Source that uses this reviewed integer-base expression is accepted by
    truST but is not portable to a strictly conforming IEC 61131-3
    implementation.
- Mitigation:
  - Portable source should convert the base to `REAL` or `LREAL` before
    exponentiation.
  - The expression and runtime specifications label that reviewed integer
    form as a truST extension. Other integer operand combinations and
    boundaries require their own specification behavior and focused proof.

## 2026-07-26 - `REF(...)` rejects CONSTANT-qualified variables

- ID: DEV-020
- Area: Structured Text reference operations
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.4.4.10.3 defines
  `REF(...)` for a variable or instance and forbids temporary variables,
  including `VAR_TEMP` and variables inside functions. Section 6.5.4 defines
  CONSTANT-qualified declarations as variables and does not exclude them from
  `REF(...)`.
- truST behavior and conflict:
  - `trust-hir` rejects `REF(c)` whenever `c` is CONSTANT-qualified.
  - This adds a restriction not present in the normative reference-operation
    rule.
- Impact:
  - IEC source may read a constant through a reference, but the equivalent
    source is rejected by truST.
- Mitigation:
  - Pass the constant value directly or copy it into non-CONSTANT storage
    before taking a reference.
  - This deviation closes when the type system can represent a read-only
    reference target without permitting mutation through the reference.

## 2026-07-26 - Non-NULL reference defaults on type and aggregate members

- ID: DEV-019
- Area: Structured Text reference initialization
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.4.4.10.2 permits a
  reference to be initialized with `NULL` or with `REF(...)` naming an already
  declared variable, function-block instance, or class instance.
- truST behavior and conflict:
  - truST accepts `NULL` as a reference type/member default.
  - During user-defined type and aggregate-member default collection,
    `trust-hir` rejects every non-`NULL` reference initializer, including
    `REF(target)`, with `InvalidOperation`.
  - Rejecting the standard-permitted `REF(target)` form omits part of the
    normative reference-initialization model.
- Impact:
  - IEC source that embeds an address-bound reference default in a type or
    aggregate member is rejected by truST.
- Mitigation:
  - Use a `NULL` default and assign the reference after an instance has been
    created.
  - This deviation closes only when HIR retains and validates safe
    address-bound reference defaults without weakening lifetime checks.

## 2026-07-26 - Mixed positional-prefix and formal-suffix calls

- ID: DEV-018
- Area: Structured Text textual call parameter binding
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.1.4.2 defines a
  textual parameter list as either:
  - a formal parameter list consisting of `:=` input/in-out assignments and
    `=>` output assignments, whose ordering is insignificant; or
  - a non-formal parameter list containing exactly the parameters of the
    definition in declaration order, excluding `EN` and `ENO`.
- truST behavior and conflict:
  - truST additionally accepts a hybrid call when all positional arguments
    precede all formal assignments, for example `Add(1, b := 2)`.
  - Such a list is neither the IEC formal form nor the IEC non-formal form, so
    accepting it extends the normative textual-call grammar and binding rules.
  - A formal assignment followed by a positional argument remains rejected.
- Impact:
  - Source using this convenience syntax is accepted by truST but is not
    portable to strictly conforming IEC 61131-3 implementations.
- Mitigation:
  - Portable source should use either a wholly formal or wholly non-formal
    parameter list.
  - The semantic specification labels the hybrid form as a truST extension,
    and the compiler still enforces the positional-prefix ordering.

## 2026-04-20 - Runtime STRING / WSTRING element semantics

- ID: DEV-017
- Area: Runtime string indexing, character access, and standard string operations
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.3.3 and Table 10 define
  `STRING` as a single-byte character string and `WSTRING` as a double-byte
  character string using the ISO/IEC 10646 character model.
- truST behavior and conflict:
  - truST stores both `STRING` and `WSTRING` as Rust `String` values.
  - Capacity counts storage units: `STRING[n]` holds at most n bytes of UTF-8
    and `WSTRING[n]` at most n UTF-16 code units, and `SIZEOF(STRING[n])` and
    `SIZEOF(WSTRING[n])` are `n` and `2n` (`docs/IEC_DECISIONS.md` 2026-10-17).
  - Element operations count characters: indexed access and `LEN`, `LEFT`,
    `RIGHT`, `MID`, `INSERT`, `DELETE`, `REPLACE`, and `FIND` operate on
    Unicode scalar elements rather than raw single bytes or UTF-16 code units.
  - Materializing a `STRING` element as `CHAR` still requires the selected
    scalar value to fit in `u8`; materializing a `WSTRING` element as `WCHAR`
    requires it to fit in `u16`.
  - This conflicts with the standard's single-byte and double-byte element
    model for non-ASCII text: a `STRING` character outside ASCII is one element
    but two to four bytes of capacity, and a `WSTRING` character outside the
    Basic Multilingual Plane is one element but two code units of capacity.
- Impact:
  - Non-ASCII text behaves consistently across VM reference indexing and the
    shipped string library, but it is not raw IEC byte/code-unit indexing.
  - Such a text holds fewer characters than its declared length.
- Mitigation:
  - The runtime and specifications use one explicit element model and one
    explicit capacity unit end to end.
  - A raw-byte/raw-code-unit rewrite is a separate compatibility change because
    it requires changing the underlying runtime value representation.

## 2026-04-20 - Simplified `VAR_ACCESS` / `VAR_CONFIG` path validation

- ID: DEV-003
- Area: Structured Text access-path and configuration-variable validation
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.5.2.2 and Tables 13-16
  define access paths and configuration-variable targets across configurations,
  resources, program instances, globals, function blocks, and directly
  represented variables, including matching target types.
- truST behavior and conflict:
  - truST validates the accepted access-path shape and target-type compatibility.
  - `trust-hir` does not completely model or statically validate every
    cross-resource and cross-program-instance mapping required by those forms.
  - The missing topology validation is an omission from the normative access
    path model, not an IEC-silent product choice.
- Impact:
  - Full IEC communication-service topology is not statically proven in the
    language layer.
- Mitigation:
  - The supported subset is documented in the variables specification and
    enforced consistently for accepted forms.

## 2026-04-20 - Assignment-attempt compatibility is runtime-oriented

- ID: DEV-006
- Area: `?=` assignment-attempt semantics
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.6.7 and Table 52
  define `?=` as a compatibility check for interface implementation and safe
  class/function-block reference downcasts, returning a valid reference only
  for a compatible instance and `NULL` otherwise.
- truST behavior and conflict:
  - truST accepts `?=` for typed reference-style assignment attempts.
  - `trust-hir` does not fully enforce inheritance/interface compatibility for
    every source/target pair during static analysis; some incompatibility is
    deferred to runtime `NULL` behavior.
  - Deferring compatibility checks that can be derived statically is an
    incomplete implementation of the normative assignment-attempt type model.
- Impact:
  - Some compatibility failures are observed at runtime instead of being
    diagnosed statically.
- Mitigation:
  - The operator remains typed, null-producing behavior is documented, and
    callers must test the result before dereference.

## 2026-04-20 - ASCII-only identifier validation

- ID: DEV-013
- Area: Lexical identifier support
- Normative IEC requirement: IEC 61131-3 Ed.3 sections 6.1.1-6.1.2 and Tables
  1-2 define textual characters using ISO/IEC 10646 and identifiers using
  letters, digits, and permitted underscores.
- truST behavior and conflict:
  - truST accepts ASCII letters, digits, and `_` in identifiers and uses ASCII
    case folding.
  - Non-ASCII ISO/IEC 10646 letters are rejected even when they otherwise form
    a valid IEC identifier.
  - Rejecting those standard-defined characters is a supported-character-set
    omission.
- Impact:
  - IEC source using non-ASCII identifiers does not compile in truST.
- Mitigation:
  - The lexer specification and diagnostics state the current ASCII subset
    explicitly.

## 2026-04-11 - Optional `VAR_EXTERNAL` for vendor-parity global access

- Area: Structured Text global-variable access
- Normative IEC requirement: IEC 61131-3 Ed.3 sections 6.5.2.1-6.5.2.2 and
  Figure 8 require a global variable to be redeclared in the consuming POU with
  a matching `VAR_EXTERNAL` declaration before it is accessible there.
- truST behavior and conflict:
  - truST accepts direct global access without a matching `VAR_EXTERNAL`
    declaration.
  - `VAR_EXTERNAL` remains supported and type-checked when authors declare it.
  - This relaxed path applies to configuration/resource globals, file-scope
    vendor GVLs, and qualified namespaced GVL access.
  - Permitting direct access relaxes the normative explicit-linkage requirement.
- Impact:
  - CODESYS/TwinCAT-style source without injected `VAR_EXTERNAL` blocks compiles
    directly in truST.
- Mitigation:
  - Undefined names still diagnose as errors, and strict IEC export/adapter
    flows may synthesize `VAR_EXTERNAL` declarations.

## 2026-04-11 - Missing WHILE/REPEAT termination-guarantee analysis

- Area: Structured Text iteration safety
- Normative IEC requirement: IEC 61131-3 Ed.3 section 7.3.3.4.1 requires an
  error when a `WHILE` or `REPEAT` algorithm cannot guarantee satisfaction of
  its termination condition or execution of an `EXIT` statement.
- truST behavior and conflict:
  - truST parses, type-checks, and executes `WHILE` and `REPEAT`, but
    `trust-hir` does not prove that each loop can terminate.
  - A loop whose termination cannot be guaranteed is therefore not rejected
    solely for that normative error condition.
- Impact:
  - Source can compile even when the standard requires rejection because the
    loop can act as an unbounded wait or execution loop.
- Mitigation:
  - Authors must keep termination conditions locally evident and must not use
    iteration for inter-process synchronization; a future control-flow analysis
    must diagnose the missing guarantee before this deviation can close.

## 2026-02-27 - LD contact/coil symbol subset

- Area: Ladder Diagram symbol set exposed in schema v2/editor tooling
- Normative IEC requirement: IEC 61131-3 Ed.3 Tables 75-76 define the standard
  contact and coil symbol families, including transition-sensing forms.
- truST behavior and conflict:
  - The current schema v2/editor profile implements static contacts (`NO`,
    `NC`) and coil variants (`NORMAL`, `NEGATED`, `SET`, `RESET`).
  - Transition-sensing contact/coil variants from Tables 75-76 are not
    represented in the node schema.
  - The missing standard symbols are an omission from the IEC LD surface.
- Impact:
  - Users cannot model transition-sensing LD symbols directly in the current
    profile.
- Mitigation:
  - Unsupported symbol forms are rejected explicitly rather than silently
    coerced.

## 2026-02-25 - CTUD single-input profile in LD v2 node model

- Area: Ladder Diagram counter node representation
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.3.5.4 and Table 45
  define `CTUD` with separate `CU`, `CD`, `R`, `LD`, and `PV` inputs and `QU`,
  `QD`, and `CV` outputs.
- truST behavior and conflict:
  - The LD schema v2 `counter` node exposes one power input.
  - `CTUD` is executed as CU-driven rising-edge increment; separate `CD`, `QD`,
    `R`, and `LD` wiring is not represented by this node profile.
  - This omits required `CTUD` inputs, outputs, and state transitions from the
    IEC-defined function-block behavior available through this LD surface.
- Impact:
  - Full dual-input `CTUD` semantics are unavailable in the current LD node
    contract.
- Mitigation:
  - The subset is explicit in tests and the LD profile; a future schema version
    can add dedicated `CU`, `CD`, `R`, and `LD` pins plus `QU`/`QD` outputs.


## 2026-10-25 - Dotted declaration sizes over flattened library containers
- Area: `STRING`/`WSTRING` declared lengths and array dimension bounds whose
  size expression is a dotted constant reference, under the CODESYS language
  profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`).
- Normative IEC requirement: IEC 61131-3 Ed.3 resolves qualified symbolic
  variables through their declared namespace/containers (§6.2.2.2); a dotted
  reference must name an existing container path. The standard text was
  unavailable on the authoring machine; the clause numbers mirror the
  citations already used in `docs/specs/02-data-types.md`.
- truST behavior and conflict:
  - Library documentation routinely qualifies constants through a GVL level
    (`WagoTypesLog.LogParameter.MAX_LOG_MSG_LEN`) while vendor stubs flatten
    that level into namespace-level constants. In the two declaration-size
    contexts only, a dotted reference that fails strict container resolution
    falls back to a unique-leaf match: the reference's last segment must
    match exactly one constant or initializer-backed declared value
    table-wide. More than one match keeps the strict diagnostic; none keeps
    `undefined constant`.
  - Bare (non-dotted) names never take this tolerance: a constant visible
    only inside a namespace stays unimported for callers without `USING`
    (matching the unimported-namespace no-leak rule).
  - The compiler's lowering resolves a dotted reference with one lookup in
    every constant context, declaration sizes and ordinary constant
    initializers alike (DEV-042): exactly one registered constant, and in a
    declaration size also a declared initial value (DEV-033), must carry the
    reference's last segment. The analyzer admits a flattened container only
    in the two declaration-size contexts, so an ordinary initializer that
    names one keeps `undefined constant`.
- Impact: documentation-faithful sizes (128/20/40-class stub constants)
  compile at their declared values instead of failing or being rewritten to
  a numeric fallback downstream.
- Mitigation: the tolerance is confined to the CODESYS profile and to the two
  declaration-size contexts (string capacities, array bounds); under the IEC
  rules a dotted size reference must name an existing container path, so a
  flattened one stays `undefined constant`. The analyzer keeps the strict
  rule for ordinary initializers and the other constant-expression contexts,
  so the lowering's lookup resolves there only what the analyzer admitted;
  references whose root names a scope-local value (FB instance member
  access) are excluded, and ambiguity is rejected rather than silently bound.


- PLCopen import/export (trust-plcopen): `<string length>` /
  `<wstring maxLength>` attributes and `STRING[…]` export expressions pass
  symbolic lengths through verbatim, mirroring the array-dimension
  lower/upper pass-through; the analyzer owns resolution and validation, so
  numeric-only length filtering no longer fails POUs closed at import.

## 2026-10-26 - Enum values as their base integer, and fully qualified member access

- Area: enumerated values in assignments, comparisons, call arguments, and
  CASE labels; dotted `Namespace.EnumType.Member` references of any depth.
- Normative IEC requirement: IEC 61131-3 Ed.3 treats an enumeration as a
  distinct type whose members are not integer literals (§6.4.4.2); assigning
  an enumerated value to an integer variable of the underlying base type is
  not an implicit conversion the standard defines. Qualified member access
  is spelled `EnumType#Value` (§6.4.4.2); the standard text was unavailable
  on the authoring machine and the clause numbers mirror the citations
  already used in `docs/specs/02-data-types.md`.
- truST behavior and conflict:
  - CODESYS treats an enum as its base type freely: an enumerated value
    converts to its declared integer base in assignments, comparisons, and
    call arguments, and members are reachable through fully qualified dotted
    paths (`WagoTypesLog.eSysLogPriority.LOG_ERR`). truST now follows: any
    enum source converts to its base (base-less enums are `INT`-based), and
    dotted member access accepts any namespace depth. Integer assignment
    INTO a base-less ("closed") enum and cross-enum assignment stay
    rejected, preserving the existing user-type contract.
- Impact: real CODESYS projects (the downstream tree carries ~154 such
  sites: `eSysLogPriority`, `eLedID`, `eArea` classes) stop reporting E202
  "cannot be used as a value" and IncompatibleAssignment for enum-to-base
  flows; the strict reading rejects the same code.
- Mitigation: the leniency is one-directional (enum → base only); integer
  into closed enums, cross-enum assignment, and unknown member references
  keep their diagnostics; generic `ANY` matching still does not treat an
  enum as an integer actual beyond this base conversion.
- Amended 8 November 2026: an enumeration declared `{attribute 'strict'}`
  keeps CODESYS's strict programming rules (specification 02 §3.1):
  arithmetic with its values is rejected, as CODESYS rejects it, while
  reading a value as its base integer stays valid, as CODESYS allows it.

## 2026-10-28 - In-out string binding across declared capacities

- ID: DEV-035
- Area: `VAR_IN_OUT` parameter binding for `STRING[n]`/`WSTRING[n]` actuals.
- Normative IEC requirement: IEC 61131-3 Ed.3 requires the actual parameter
  of a `VAR_IN_OUT` formal to be a variable of the same data type
  (§6.6.2.2). String capacity is part of a string type, so binding a
  `STRING[255]` actual to a `STRING[1]` formal is not a same-type binding
  and the strict reading rejects it. The standard text was unavailable on
  the authoring machine; the clause number mirrors the citation style
  already used in `docs/specs/02-data-types.md`.
- truST behavior and conflict: truST requires only the same string family
  (`STRING` vs `WSTRING`) and accepts in-out binding across declared
  capacities, matching CODESYS. CODESYS accepts the vendor buffer idiom — a
  `STRING(1)` in-out formal (used by every `WagoAppString` function) whose
  real capacity arrives in a separate size argument
  (`StrAppend(sBuffer, SIZEOF(sBuffer), sAppendee)`) — so the
  capacity-strict reading rejects library calls that compile clean in the
  vendor toolchain.
- Impact: vendor-library call sites with in-out string formals (the
  downstream tree carries several hundred `WagoAppString` in-out and size
  call arguments) now pass the compile gate; the previous
  capacity-equality rule rejected the same code.
- Mitigation: nothing is lost at the boundary — the callee still sees the
  actual variable through the reference and owns the capacity contract
  through its formal capacity or size argument; the caller's variable keeps
  its own storage. Cross-family binding and non-string in-out type
  mismatches keep their diagnostics.

## 2026-10-28 - Vendor conversion extensions: enums, BOOL, durations, strings

- ID: DEV-036
- Area: typed `*_TO_*`/`TO_*` standard conversion functions.
- Normative IEC requirement: IEC 61131-3 Ed.3 Tables 22-27 enumerate the
  typed conversions; enumerated source types appear in no conversion table
  (`§6.4.4.2` treats an enumeration as a distinct type), `BOOL`/`TIME`
  string forms are not listed, duration-to-narrow-integer forms exceed the
  listed `TIME`/`DWORD` pair, and `TOD`/`LTOD` to `DWORD` is not listed.
  The standard text was unavailable on the authoring machine; the clause
  numbers mirror the citations already used in
  `docs/specs/07-standard-functions.md`.
- truST behavior and conflict: under a CODESYS `vendor_profile`
  (specification 14), truST accepts — matching the CODESYS / TwinCAT vendor
  toolchain — (a) `TO_STRING`/`*_TO_STRING` over an enumerated value
  (`TO_STRING`/`TO_WSTRING` yield the variant name for an enumeration
  declared `{attribute 'to_string'}` and the number otherwise, a typed
  `*_TO_STRING` the number; amended 8 November 2026 from the vendor's help,
  after truST had written every enumerated value as its name since 6
  November), over `BOOL` (`'TRUE'`/`'FALSE'`) and over
  `TIME`/`LTIME` (the vendor's duration text, measured on a WAGO PFC200 on
  2026-11-06: each unit that is not zero, `'T#1s500ms'`, `'T#0ms'`,
  `'LTIME#1h2m3s4ms5us6ns'`; specification 07 2.7); (b) `TIME_TO_<int>` /
  `LTIME_TO_<int>` (ms / ns magnitude truncated into the destination,
  negative durations overflow); (c) `TOD_TO_DWORD` / `LTOD_TO_DWORD`
  (ms-of-day magnitude). The strict table reading rejects vendor-project
  call sites that compile clean in the vendor toolchain (the downstream
  tree carries ~130 such sites: `TO_STRING(eArea)` families, boot-report
  `TIME_TO_DINT` chains, `TOD_TO_DWORD` day-phase math).
- Impact: those call sites pass the compile gate, and a compiled program
  converts as (a) to (c) say: the native generator lowers each entry under the
  CODESYS rules (specification 44 §6.8, since 6 November 2026; before, it
  refused (b), (c) and a `BOOL` as text, and spelled an enumerated value as
  its number, and refused a `TIME`/`LTIME` as text until the vendor's text
  was measured), and the runtime's evaluator (`trust-runtime-core`) gives the
  same values; before the measurement it wrote a duration with the largest
  single unit that divides (`'T#1500ms'`).
- Mitigation: the IEC dialect keeps the tables' reading and rejects all
  of (a) to (c); `TO_STRING` over a `STRING[n]` value is an identity copy
  in every dialect, since a `STRING[n]` is a `STRING`. The extension set is
  deliberately bounded — time-of-day and date string forms, and
  REAL-to-bitstring conversions (upstream #127 territory), stay rejected
  under every profile; integer destinations wrap rather than fault on
  magnitude overflow, matching the vendor toolchain's silent narrowing
  documented in DEV-023's neighborhood.

## 2026-10-28 - Integer/bit-string narrowing bindings as warnings

- ID: DEV-037
- Area: implicit integer↔bit-string conversions at assignments and call
  arguments (`E203` "cannot assign", `E205` "expected '<int>' for parameter").
- Normative IEC requirement: IEC 61131-3 Ed.3 defines implicit assignments
  only where value and accuracy are preserved (`§6.6.1.6`); a signed to
  narrower-unsigned store (`SINT` into `BYTE`, `INT` into `BYTE`,
  `UDINT` into `DWORD`) is not an implicit conversion the standard defines.
  The standard text was unavailable on the authoring machine; the clause
  mirrors the citation style already used in `docs/specs/02-data-types.md`.
- truST behavior and conflict: a binding whose target and source are both
  integer/bit-string types is diagnosed as a **warning** with the same
  message and code, not an error — matching CODESYS, which compiles the
  store silently with a compiler warning. Diagnostics outside that type
  class (REAL targets, enums, strings, aggregates) stay errors. `SIZEOF`
  additionally yields its natural unsigned magnitude (`UDINT`) like the
  vendor toolchain, so vendor `udiSize` parameters bind directly.
- Impact: vendor-idiom call sites and configuration wiring tables (the
  downstream tree carries 57 narrowing assignments, 7 port arguments, and
  ~163 `SIZEOF`-into-`UDINT` sites) pass the compile gate while every
  narrowed store remains individually visible.
- Mitigation: the demotion is type-class-scoped, not blanket — mixed
  (non-integer) mismatches keep their errors, and each narrowed binding
  still produces one warning so recurrence is loud.
- Compiled programs: the native generator compiles the store of an
  integer as a bit string of its width and of a bit string as an integer
  of its width (`UINT := WORD`, `WORD := INT`), keeping the bits as the
  explicit conversion does, and the store into a wider type, extending a
  signed integer by its sign and any other value by zeros (`UINT := BYTE`,
  `DWORD := INT`). An input and a declaration's initial value take their
  values so too, and so does a literal (`INT := WORD#16#FFFE` is -2). An
  output into a variable of the other family is refused (`E205`). The store
  into a narrower type still stops the build (specification 44, NX-09), and
  so does an integer literal whose number the target, another integer type,
  does not hold (`UINT := INT#-1`).

## 2026-10-28 - Mixed-family comparisons and bit-string arithmetic

- ID: DEV-038
- Area: comparison operators (`= <> < <= > >=`) over mixed integer
  families, and `+ - * /` over bit-string operands.
- Normative IEC requirement: IEC 61131-3 Ed.3 `§6.6.1.6` admits implicit
  operations only where value and accuracy are preserved; signed/unsigned
  pairs have no accuracy-preserving common type in the reviewed matrix,
  and bit-strings (`ANY_BIT` minus `BOOL`) are not `ANY_NUM` operands at
  all, so `DWORD - DWORD` and `INT < UINT` are not defined operations.
  The standard text was unavailable on the authoring machine; the clause
  mirrors the citation style already used in `docs/specs/05-expressions.md`.
- truST behavior and conflict: comparisons over any mix of
  signed/unsigned/bit-string integer operands are admitted and evaluate
  through one mathematical magnitude (i128 promotion at runtime); two
  bit-string operands participate in `+ - * /` as unsigned magnitudes
  whose result carries the wider operand's width and wraps like the
  vendor toolchain (`Div`/`Mod` keep the unsigned zero-divisor faults;
  `Pow` stays rejected). This matches CODESYS, which compiles the
  downstream tree's `UINT` vs division-result comparisons and
  `DWORD - DWORD` energy-meter arithmetic silently. The strict reading
  rejects both families (62 downstream sites).
- Impact: mixed-sign comparisons, integer/bit-string comparisons, and
  bit-string arithmetic pass the compile gate and execute correctly in
  the runtime (the VM promotes instead of faulting); MOD keeps its
  integer-only gate, mixed integer/bit-string *arithmetic* (`INT +
  UINT`, `WORD + INT`), and integer/REAL accuracy-loss combinations keep
  their diagnostics. The compile-time constant evaluator promotes true
  mixed signed×unsigned pairs the same way (exact i128 math, materialized
  LINT/ULINT) so array bounds and initializers like
  `ARRAY[0..SIZEOF(x)-1]` keep working with an unsigned SIZEOF; narrow
  same-sign pairs (`SINT`/`INT`/`USINT`/`UINT` operands) that fault only
  on the narrow materialization — untyped literals materialize
  narrowest-fitting, so the vendor syslog idiom `LOG_LOCAL0 := 16 * 8`
  arrives as an i8 multiply — are retried exactly in i128 and materialize
  LINT/ULINT as well, while typed `DINT`/`LINT` pairs keep their
  fault-on-overflow contract; the VM execution path keeps its stricter
  contract.
- Mitigation: admission is silent (matches the vendor toolchain and the
  existing logical-operator precedent) but type-class-scoped — BOOL and
  non-scalar pairs, REAL accuracy-loss pairs, and mixed-family
  arithmetic keep their errors; the runtime promotion lives in the
  compare/arithmetic paths, leaving the value-helper rejection pins
  intact.
- Open note (2026-10-30): the narrow same-sign exact fold was added
  after the downstream dialect-parity rounds produced the first compile
  to reach bytecode lowering, unmasking a positionless arithmetic
  overflow on `WagoTypesLog.eSysLogFacility` members written as `N * 8`
  (`LOG_LOCAL0..LOG_LOCAL7`). Untyped-literal constant folding is exact;
  a representable magnitude cannot fail at compile time, and typed
  `DINT`/`LINT` overflow keeps its fault.

## 2026-10-29 - Pointer-target lenient bindings

- ID: DEV-039
- Area: pointer bindings at call arguments and plain assignments
  (`E205` "pointer target mismatch for parameter ...", `E203` "cannot
  assign") where the two pointer targets differ by a 1-byte scalar class
  (`CHAR` ↔ `BYTE`) or by the vendor byte-buffer idiom (`ADR(STRING[n])`
  against a `POINTER TO ARRAY[i..j] OF BYTE` formal, or against a plain
  `POINTER TO BYTE` formal at the string's base address).
- Normative IEC requirement: IEC 61131-3 Ed.3 defines no implicit
  conversion between pointer targets; `§6.6.1.6` admits implicit
  assignments only where value and accuracy are preserved, and strict
  reading requires identical pointee types. The standard text was
  unavailable on the authoring machine; the clause mirrors the citation
  style already used in `docs/specs/09-semantic-rules.md`.
- truST behavior and conflict: under the CODESYS profiles those two
  binding forms are accepted, matching CODESYS, which compiles them as
  implicit pointer conversions without a compiler diagnostic; only its
  optional Static Analysis rule SA0019 "Implicit pointer conversions"
  reports them (corrected 7 November 2026, #295: this entry said that the
  CODESYS compiler warns). A binding whose source is an explicit `ADR(...)`
  call, inside any parentheses, is silent, the whole object and an element
  alike (round 2, #295); a binding from any other pointer source, such as a
  pointer variable, is a **warning** with the same code and message, not an
  error. `ADR` is a keyword, so no user POU can stand in for the operator.
  Under the other profiles both forms stay errors. `ADR` keeps its pointee typing (`ADR(str)` stays
  `POINTER TO STRING[n]`, and `ADR(str[1])` is a `POINTER TO BYTE`, the
  byte at offset 1, since a `STRING`'s element is that `BYTE` under the
  profile, DEV-046), so the
  vendor `MemCopy`/`MemCopySecure` `POINTER TO BYTE` formals bind an
  `ADR` of a string element, and the string's base address binds both
  the vendor `Fb_JSON_ParseAndModify` `pData : POINTER TO ARRAY[0..65535]
  OF BYTE` formal and plain `POINTER TO BYTE` formals.
  Every other pointee mismatch stays an error (wider scalar classes,
  array bound widening, records, other families).
- Impact: the downstream tree's pointer sites (2×
  `MemCopy`/`MemCopySecure` string-offset byte-pointer bindings, 1×
  JSON-parser data binding, 1× `MemCopy` string-base copy loop whose
  payload must start at the string's first byte) pass the compile gate,
  silently since round 2, as all of them bind an `ADR` call. The base-address form
  is the correct vendor usage, not a variant to rewrite away: indexing
  the string (`ADR(s[1])`) copies from offset one and loses the first
  byte, which a vendor project observed live as a broken payload on the
  wire. A compiled program (specification 44 §7.3) names the string's
  first byte for a `POINTER TO BYTE` and its bytes, the array's length of
  them or at most the string's capacity, for a `POINTER TO ARRAY[i..j] OF
  BYTE`; an element past the bytes a pointer names is refused with
  `IndexOutOfBounds`, where CODESYS reads the memory after the string.
  Those bytes are laid out as CODESYS lays out a string, its text followed
  by its "terminating null character" (CODESYS help, "Data type: STRING",
  `_cds_datatype_string.html`). Every write of a string's text puts a 0
  byte after it when the capacity leaves room. The bytes after that 0 keep
  what they held, as CODESYS keeps "the contents of the (old) string, which
  exist after the terminating null character". So a scan of the bytes for
  the 0 stops where the text ends (specification 44 §6.2). Bytes written
  through such a pointer change the text as CODESYS reads it, to its first
  0 byte: a copy into an empty string, its 0 last, becomes its text; a 0
  written into the text ends it there; a byte other than 0 written over the
  0 after the text extends it to the next 0, through what an earlier,
  longer text left; a byte written after that 0 leaves the text as it was
  (specification 44 §7.3). A 0 that a text holds of its own, from a
  literal's `$00`, does not end it, where CODESYS ends it there.
- Mitigation: the demotion is form-scoped, not blanket — element/record
  boundary mismatches keep their errors. A lenient binding whose source is
  a pointer value, not an `ADR` call, still produces one warning, so a
  reinterpretation hidden in a pointer variable stays loud. An `ADR` source
  names the object whose address it takes; whether the base address or an
  element is right is the program's intent, which a test of the payload
  checks, not a lint (the warning fired for both forms alike). Function/method
  `VAR_OUT`/`VAR_IN_OUT` pointer arms and variable initializers are not
  wired (mirroring the narrowing record's scoping (DEV-037)) and keep the error until a
  downstream need appears.
- Round 3 (14 December 2026, owner's decision of 11 December 2026): an array's
  address binds a `POINTER TO BYTE` too, as CODESYS code passes a buffer
  (`SysSockSend(hSocket, ADR(abyData), SIZEOF(abyData), ...)`). The binding is
  silent from an `ADR` and a warning from another pointer to the array, as
  the forms above. The pointer points at the array's first byte and reaches
  its bytes, `SIZEOF` of the array (specification 02 §4.4, specification 44
  §7.3); a byte past them is `IndexOutOfBounds`, where CODESYS reads on. The
  array's elements hold no reference, pointer, interface or instance at any
  depth, since a program may write the bytes the pointer reaches, and the
  bytes of a reference must not be forged; any other array keeps the error.
  The conflict is the one above: §6.6.1.6 admits no implicit conversion
  between pointer targets, here an array and a `BYTE`.
- Round 4 (22 December 2026): an array binds only when a running program holds
  its elements in the bytes that `SIZEOF` counts (specification 02 §4.4). An
  array of texts, of unions or of structures whose pack mode or relative
  addresses put a field elsewhere bound before, and the pointer reached the
  program's storage: a text's length before its characters, and the padding
  that `{attribute 'pack_mode' := '1'}` leaves out. So `p[0]` of an
  `ARRAY[0..1] OF STRING(4)` that holds `'AB'` was 2, and a packed structure
  went to a socket with its padding. Such an array keeps the error now, where
  CODESYS binds it. An array of `BYTE` over a packed structure in a
  `STRUCT OVERLAP` has the bytes CODESYS sends (specification 02 §3.6).
- Round 5 (22 December 2026): three more forms in which CODESYS code passes an
  address (specification 02 §4.4), so that the "every other pointee mismatch"
  above no longer includes them. `ADR` of any value held in the bytes that
  `SIZEOF` counts binds a `POINTER TO BYTE`, a structure as an array does, which
  is how a program sends a telegram (`SysSockSend(h, ADR(stTelegram),
  SIZEOF(stTelegram), ...)`). A pointer to an integer or a bit string binds one
  of the same size (`POINTER TO DWORD` from `POINTER TO UDINT`). And a
  `POINTER TO POINTER TO T` given to a `POINTER TO T` gives the pointer it points
  at, always with a warning. The conflict is the one above: §6.6.1.6 admits no
  implicit conversion between pointer targets. In the last form truST differs
  from CODESYS too: CODESYS reads the inner pointer's own bytes as the `T`, a
  number without a meaning, and only SA0019 reports it. A program that means those
  bytes does not get them, which the warning tells its author. A `POINTER TO BYTE`
  given a pointer variable to a `STRING` names the string's bytes, as one given
  `ADR(s)` does: truST had given it the length that it keeps in front of them, so
  `p[0]` of `'AB'` was 2. A pointer to a `USINT` or a `SINT` that names a
  `STRING`'s byte, and one to a `UINT` or an `INT` that names a `WSTRING`'s word,
  set the text's length at a write as those to a `BYTE` and a `WORD` do.

- ID: DEV-040
- Area: call-argument bindings between a concrete array and a
  bound-agnostic `ARRAY[*]` formal (`W005` `ImplicitConversion`), all
  parameter directions (input, output, in-out — both arms of an in-out
  binding pair).
- Normative IEC requirement: IEC 61131-3 Ed.3 varying arrays — a
  fixed-length array of the same element type binds to a varying-length
  formal as a view over the argument's storage; `§6.6.1.6`'s implicit
  conversions for elementary types do not apply, because no value
  conversion takes place. The standard text was unavailable on the
  authoring machine; the clause mirrors the citation style already used
  in `docs/specs/09-semantic-rules.md`.
- truST behavior and conflict: the binding itself was accepted
  (compatibility's wildcard arms) but each binding arm raised the
  fidelity warning. The warning is now suppressed for the wildcard pair,
  matching CODESYS, which admits concrete arrays for `ARRAY[*]` formals
  silently in every parameter direction.
- Impact: the downstream tree's 9 remaining binding sites (MQTT subscribe
  payload/parameter buffers and JSON writer parameter arrays binding
  through `VAR_IN_OUT`/`VAR_OUTPUT` stub formals) lose their per-arm
  warnings. No runtime mirror is needed: the binding copies no elements —
  the formal aliases the argument's storage for the call.
- Mitigation: the suppression is shape-scoped — same element type and at
  least one wildcard side. Element mismatches keep
  `InvalidArgumentType` (pinned in
  `array_wildcard_compatibility.rs`) and concrete-to-concrete bound
  mismatches keep their rejection (pinned alongside), so the error
  channel stays exactly as loud as before.

## 2026-10-30 - Empty named call arguments bind nothing

- ID: DEV-041
- Area: formal call arguments in the bytecode lowerer — a named binding
  with an empty right-hand side (`RST := ,` for inputs, `Q => ` or
  `Q => ,` for outputs).
- Normative IEC requirement: IEC 61131-3 Ed.3 §6.6.1.4.1 and Table 50
  distinguish complete from incomplete formal calls; an input/output
  mapping may be absent (the formal keeps its default or, for
  function-block instances, its stored value), while a VAR_IN_OUT mapping
  must always be present. The standard text was unavailable on the
  authoring machine; the clause mirrors the citation style already used
  in `docs/specs/09-semantic-rules.md`.
- truST behavior and conflict: the parser already accepted the empty
  form (CODESYS parity — vendor projects write `RST := , Q => )` to
  document explicitly-defaulted inputs and unconnected outputs) and the
  type-checker already dropped expression-less arguments, but the
  bytecode lowerer required an expression child and rejected the
  positionless "missing call argument". The lowerer now drops those
  arguments the same way: an unbound input takes the function-block
  retained value or the declared default (function parameters use the
  declared initializer), and an unbound output simply stays unconnected.
  The downstream s4 tree carries 40 such call sites across five POUs
  (TOF/RTRIG/DEBOUNCE/dimmer calls written `RST := , Q => )`).
- Impact: those call sites pass the compile gate and execute with the
  same not-passed contract positional omission already uses — the VM's
  binding paths have complete default/retain/Null arms for missing
  arguments, so no uninitialized storage is reachable.
- Mitigation: the admission is name-scoped — an empty binding must carry
  a parameter name to bind nothing (a positional empty slot stays
  rejected); `?=` reference assignments always require a target;
  VAR_IN_OUT formals keep their missing-binding diagnostic (analyzer
  first, runtime trap behind it); struct-initializer
  `(field := value)` aggregates are a different product form and keep
  their value requirement.

## 2026-10-30 - Qualified compile-time constant and enum-member references

- ID: DEV-042
- Area: dotted references inside compile-time constant evaluation -
  qualified enum members (`Namespace.EnumType.Member`,
  `EnumType.Member`) and flattened-library constant references
  (`LogParameter.MAX_LOG_MSG_LEN` over namespace-level constants).
- Normative IEC requirement: IEC 61131-3 Ed.3 scopes symbolic constants
  to their declaring namespace/POU with explicit qualification for
  out-of-scope references; the flattened library form names a container
  level (GVL list or documentation section) that carries no IEC scoping
  role. The standard text was unavailable on the authoring machine; the
  clause mirrors the citation style already used in
  `docs/specs/09-semantic-rules.md`.
- truST behavior and conflict: the type-checker already accepts both
  forms where they occur in the s4 tree - qualified enum members as
  global initializers (runtime-evaluated, resolved through the symbol
  table's suffix matching over registered type names) and flattened
  constants in declared-size positions (the unique-leaf tolerance
  documented for declared sizes, IEC_DEVIATIONS 2026-10-25) - but the
  bytecode lowerer's constant evaluation resolved only exact dotted
  keys and bare members, rejecting the downstream s4 tree's initializers
  with a positionless "expression is not a compile-time constant"
  (`WagoTypesLog.eSysLogPriority.LOG_INFO` log-level globals,
  `LogParameter.MAX_LOG_MSG_LEN` interface-method capacities, and
  project-enum members such as `eDayPhase.Night`).
- Impact: those initializers lower - qualified enum members resolve
  through exact or unique-suffix enum-name matching with ambiguity kept
  unresolved, and flattened constant references resolve when exactly one
  registered constant carries the reference's last segment. Bare names
  never take the leaf fallback (an unimported namespace's operand stays
  unimported) and ambiguous matches keep the strict error. Evaluating
  qualified references inside declared `VAR_CONSTANT` initializers
  (which requires extending the type-checker's constant evaluator
  itself) stays out of scope and keeps its diagnostic.
- Mitigation: the tolerance is shape-scoped - dotted references only,
  ambiguity stays unresolved, and the bare-name strictness documented
  for the size view carries over; the unqualified-member ambiguity rule
  of `resolve_enum_value_by_name` is unchanged.

## 2026-11-02 - CODESYS language profile: VOID function returns

- ID: DEV-043
- Area: the declared return type of a `FUNCTION` under the CODESYS language
  profile (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.1.2 declares a
  function's result through its return type (`FUNCTION name : <data type>`),
  and the declared type is one of the data types of section 6.3 — no `VOID`
  type exists among them. A function always returns a value of its declared
  type.
- truST behavior and conflict:
  - The default language rules reject a function whose declared return type
    is `VOID` (`E207` at the declaration): the IEC dialect knows no such data
    type.
  - Under the CODESYS profile the declaration is accepted, as CODESYS does:
    `FUNCTION MemCopy : VOID` declares a function without a result. The
    function carries no return slot, a call captures no result, and the body
    may exit early with a value-less `RETURN;`. A `RETURN` with a value stays
    an error (`E207`), and the return-checking rules of specification 04
    section 2 treat the function like the other no-result POU forms.
  - Admitting the declaration departs from the requirement that a function's
    declared type names a data type of section 6.3.
- Impact:
  - A CODESYS-profile project compiles the vendor library stubs whose
    functions return nothing (`WagoSysPlainMem.MemCopy` and its idiom); the
    same source fails on the default rules and on a strictly conforming
    IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to projects whose `vendor_profile` is `codesys`,
    `beckhoff` or `twincat` (specification 14); the default rules are
    unchanged and the rejection is pinned by a native test.
  - The runtime treats an admitted `VOID` function like the other no-result
    POU forms — no return slot is allocated — so the departure changes no
    compiled-program behavior beyond accepting the declaration.

## 2026-11-03 - CODESYS language profile: function block positional association excludes output formals

- ID: DEV-044
- Area: the association of positional actuals in a function block invocation
  under the CODESYS language profile (`vendor_profile` `codesys`, `beckhoff`
  or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.1.4.2 e), the
  non-formal call: "The parameter list shall contain exactly the same number
  of parameters, in exactly the same order and of the same data types as
  given in the function definition, except the execution control parameters
  EN and ENO". Section 6.6.3.4.1 applies it to a function block invocation
  ("The features of the function block call (including the formal and the
  non-formal call) are similar to those of the functions"). So the positional
  actuals associate with the formals in their declaration order, inputs,
  outputs and in-outs alike, and a complete positional call provides one
  actual for every formal parameter. Table 42 lists the formal and graphical
  calls of a function block.
- truST behavior and conflict:
  - The default language rules keep that association: a function block call
    that is positional in whole or in prefix fills the formals in declaration
    order, an output formal included, and a positional call that provides
    fewer actuals than there are formals is rejected (`E204`).
  - Under the CODESYS profile the invocation binds positionally to the input
    and in-out formals only, in declaration order, base-first through the
    EXTENDS chain, as the vendor toolchain does. An output formal binds only
    by name with `=>` and otherwise keeps its default or stored value;
    positional actuals beyond the input and in-out formals are rejected
    (`E204`). Functions and methods keep the full positional association.
  - Admitting the rule departs from the requirement that a positional actual
    associates with every formal parameter in declaration order, an output
    formal included.
- Impact:
  - A CODESYS-profile project compiles the vendor calls that pass the block's
    inputs positionally and leave the outputs unconnected (`fb(1, 2)` on a
    block with an output formal); the same source fails on the default rules
    and on a strictly conforming IEC 61131-3 implementation.
- Mitigation:
  - The profile applies only to projects whose `vendor_profile` is `codesys`,
    `beckhoff` or `twincat` (specification 14); the default rules are
    unchanged and both associations are pinned by native tests.
  - The analyzer and the compiled-program generator bind with the same rule,
    so the compiled program stores what the analyzer accepted.

## 2026-11-06 - CODESYS conversion profile: integer/real to TIME, DWORD to TOD, one string parse rule

- ID: DEV-045
- Area: typed `*_TO_*`/`TO_*` standard conversion functions (round 2 of
  DEV-036)
- Normative IEC requirement: IEC 61131-3 Ed.3 Tables 22-27 enumerate the
  typed conversions; none of `ANY_INT` to `TIME`, `REAL`/`LREAL` to `TIME`,
  `DWORD` to `TOD` or `STRING` to a bit string appears in them (Table 26
  lists the time-type pairs, Table 27 the character-string pairs), and the
  string conversions of section 6.6.2.5.2 use the external representation,
  whose error handling stays implementer-specific. The standard text was
  unavailable on the authoring machine; the clause numbers mirror the
  citations already used in `docs/specs/07-standard-functions.md`.
- truST behavior and conflict: under a CODESYS `vendor_profile`
  (specification 14), truST accepts — matching the CODESYS toolchain —
  (a) `<ANY_INT>_TO_TIME`, the integer read as a millisecond count through
  its low-order 32 bits (the vendor TIME is a 32-bit unsigned count);
  (b) `REAL_TO_TIME`/`LREAL_TO_TIME`, the value read as milliseconds
  truncated toward zero, a negative value saturating to `T#0ms`;
  (c) `DWORD_TO_TOD`, the ms-of-day magnitude modulo 24 h; (d) string to an
  integer or a bit string, typed and overloaded, all with one parse rule:
  leading spaces, an optional sign, a decimal or `2#`/`8#`/`16#` literal,
  trailing characters ignored, no number yielding `0`, an out-of-range
  value keeping the low-order bits of the destination. Each of (a) to (d)
  conflicts with the tables' enumeration of the typed conversions; outside
  the profile the IEC dialect keeps rejecting them, and the strict
  representative parse of `STRING_TO_<int>` (specification 07 2.7) keeps
  faulting. The values are measured vendor results from a live e!COCKPIT
  runtime on a WAGO PFC200 (2026-11-06), recorded in specification 07 2.10:
  `REAL_TO_TIME(2.5) = T#2ms` (truncated, not the DEV-024 rounding of
  `REAL`/`LREAL` to an integer), `REAL_TO_TIME(-1.0) = T#0ms`,
  `LREAL_TO_TIME(2.5) = T#2ms`, `DINT_TO_TIME(DINT#-1) =
  T#49d17h2m47s295ms` and `INT_TO_TIME(INT#-1) = T#49d17h2m47s295ms` (the
  low-order 32 bits), `TO_BYTE('abc') = 0`, `TO_BYTE('') = 0`,
  `TO_BYTE('300') = 44`, `TO_BYTE('123abc') = 123`, `TO_BYTE('1_0') = 10`,
  `DWORD_TO_TOD(DWORD#86400000) = TOD#0:0:0`,
  `DWORD_TO_TOD(DWORD#16#FFFFFFFF) = TOD#17:02:47.295`.
- Impact: vendor-project call sites of these families compile clean in the
  vendor toolchain and now pass the compile gate. A program runs compiled
  (specification 44): the native generator lowers each family onto a
  `trust-plc-lib` function (specification 44 §6.8), and the runtime
  conversion dispatch in `trust-runtime-core` gives the same values to the
  evaluator (starting values and the harness), so executed conversions
  produce the measured values. Under the profile the strict and vendor parse
  rules collapse into one: `TO_BYTE('123abc')` and `STRING_TO_DINT('123abc')`
  are both `123`.
- Mitigation: the IEC dialect keeps the tables' reading and rejects every
  new pair, keeps the strict representative parse, and string to a bit
  string stays rejected; the extension set is deliberately bounded —
  `LTIME`/`LTOD` inverses and `WSTRING` stay out until a project needs
  them, and out-of-family pairs (`REAL_TO_LWORD` per DEV-025, an integer
  `TO_BYTE`) keep their existing rules. A non-finite `REAL`/`LREAL` source
  still returns `RuntimeError::Overflow`.

## 2026-11-12 - CODESYS language profile: a STRING's element is the BYTE at its offset

- ID: DEV-046
- Area: index access to a `STRING` or a `WSTRING`, `s[i]`, and `ADR(s[i])`,
  under a CODESYS `vendor_profile` (specification 14).
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.4.2.2: "Access to
  single characters of a string using elements of the data type CHAR or
  WCHAR shall be supported using square brackets and the position of the
  character in the string, starting with position 1."
- truST behavior and conflict: under the CODESYS profile `s[i]` of a
  `STRING` is the `BYTE` at offset `i` of the string's bytes, counted from
  0, and `s[i]` of a `WSTRING` the `WORD` at offset `i` of its code units,
  as CODESYS gives them (CODESYS help, "Data Type: POINTER TO", index access
  to a `STRING`: "you get the character at the offset of the index
  expression. The result is of type BYTE", and to a `WSTRING`: "The result
  is of type WORD"). It is read and written as that byte or word, and
  `ADR(s[i])` is a `POINTER TO BYTE` or a `POINTER TO WORD` that names it
  (contributor issue #453, `MemCopySecure(pDest := ADR(sJson[1]), ...)`). A
  `POINTER TO BYTE` does not bind the address of a `WSTRING`'s element, where
  CODESYS gives the word's low byte (specification 02 §4.4). A
  read gives the element whatever the text's length, as CODESYS reads the
  string's memory. A write sets the length that the elements give the text,
  as a write through a pointer to them does (DEV-039; specification 44
  §7.3). CODESYS lays a `STRING(n)` out in n + 1 bytes, its text and a 0, and
  a `WSTRING(n)` in n + 1 code units; truST's `STRING[n]` holds n bytes and
  its `WSTRING[n]` n code units (specification 44 §6.2). So `s[n]` reads 0,
  which CODESYS holds there after a full text, a 0 written there changes
  nothing, and another element written there is refused with
  `IndexOutOfBounds`, where CODESYS would overwrite the full text's 0. A
  statically known index is checked against 0 to n. This conflicts with the
  standard's `CHAR` and `WCHAR` elements at a position counted from 1. A
  truST `WSTRING` holds UTF-16, where CODESYS holds UCS-2 (CODESYS help,
  "Data Type: WSTRING"): a character outside UCS-2, which a CODESYS
  `WSTRING` cannot hold, is two code units, each its own `WORD`.
- Impact: CODESYS projects that read or write a string's bytes or a
  `WSTRING`'s code units by index, and pass `ADR(s[i])` to a vendor memory
  function, compile and run as in CODESYS. A project that relied on truST's
  `CHAR` or `WCHAR` element under the CODESYS profile reads the element one
  position earlier, as CODESYS does. A starting value computed from
  constants (specification 44 §6.7) reads the element as the program does:
  the text's UTF-8 bytes or UTF-16 code units, then the 0s of the string's
  starting memory. The debugger's expressions take no index of a string
  under any profile.
- Mitigation: the IEC dialect keeps the standard's `CHAR` and `WCHAR`
  elements at a position counted from 1, pinned by trust-hir and runtime
  tests; the profile applies only to projects whose `vendor_profile` is
  `codesys`, `beckhoff` or `twincat`.

## 2026-11-12 - CODESYS language profile: an interface may declare an inherited prototype again

- ID: DEV-047
- Area: interface inheritance (`INTERFACE ... EXTENDS ...`) under a CODESYS
  `vendor_profile` (specification 14).
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.6.6.2 error 1:
  "An interface defines an additional method prototype (according rule 3) with
  the same name of a method prototype of one of its base interfaces" shall be
  treated as an error, and "The OVERRIDE feature ... is not applicable for
  interfaces".
- truST behavior and conflict: under the IEC rules such an interface is an
  error (E208) at its own prototype, a method's or a property's (specification
  04, "Interface Inheritance"). Under the CODESYS profile truST accepts it: the
  interface's own prototype replaces the inherited one, for a value of the
  interface and for an implementation. The CODESYS help on interfaces and on
  extending them does not say what such a declaration gives
  (`_cds_obj_interface.html`, `_cds_extending_interface.html`), so the profile
  keeps what truST accepted before, rather than refuse a vendor project that
  CODESYS may compile. This conflicts with the requirement above.
- Impact: a CODESYS project that repeats a base interface's prototype in a
  derived interface compiles; a project under the IEC rules that does so gets
  the error (changelog).
- Mitigation: the acceptance applies only to projects whose
  `vendor_profile` is `codesys`, `beckhoff` or `twincat`; the IEC error is
  pinned by trust-hir tests, and the CODESYS acceptance by one more.

## 2026-11-15 - Rust programs

- ID: DEV-048
- Area: a `PROGRAM` whose body is Rust (specification 48 §7).
- Normative IEC requirement: IEC 61131-3 Ed.3 section 4.3 rule 4: "A program shall be declared
  using standard or user-defined data types, functions, function blocks and classes. This
  declaration shall use the mechanisms defined for the IL, ST, LD, or FBD language, and can include
  Sequential Function Chart (SFC) elements." The same section allows another language only for "a
  function, function block type and methods": "A programming language other than one of those
  defined in this standard may be used for programming of a function, function block type and
  methods."
- truST behavior and conflict: a Rust program's declaration is Structured Text that the build
  generates (a `PROGRAM` marked `{attribute 'rust'}` without a body, specification 48 RU-23,
  RU-35), so its interface, its variables and its place in a configuration are the standard's; its
  body is Rust, which the standard allows for functions, function blocks and methods but not for a
  program. This conflicts with rule 4.
- Impact: a project may run a Rust program on a task as it runs a Structured Text program; nothing
  changes for a project without Rust.
- Mitigation: the owner's decision of 15 November 2026 makes Rust programs part of truST
  (specification 48, "Owner requirements"); a Rust program keeps every rule of the scan of
  specification 48 §5, and its generated declaration lets every Structured Text tool treat it as a
  program. Status: specified (specification 48 0.1, approved by the owner on 15 November 2026) and
  built (milestone R2: `#[trust_program]`, whose declaration a configuration runs as any program's).

## 2026-11-15 - STEP as a variable name

- ID: DEV-049
- Area: Identifiers in every language profile: a variable named `STEP`.
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.1.3: keywords "shall not be used for any
  other purpose, for example, variable names or extensions"; `STEP`, `INITIAL_STEP` and `END_STEP`
  are the keywords of a step in a Sequential Function Chart's textual form (section 6.7.2).
- truST behavior and conflict: a variable, not a parameter, a member, a POU or a type, may be named
  `STEP` (specification 01 §3 rule 4). truST's Structured Text has no textual SFC (specification 01,
  the SFC profile note), so `STEP` stands in no body, and OpenOT's projects name a state machine's
  step variable `Step` (its reactor telemetry, June 2026). This contradicts section 6.1.3.
- Impact: a source with such a variable fails on a strictly conforming IEC 61131-3
  implementation.
- Mitigation: the exception is one name and one kind of declaration; every other use of `STEP`,
  and every other keyword, stays refused, and trust-hir's tests pin both
  (`test_reserved_words_a_name_holds_in_every_profile`).

## 2026-12-03 - CODESYS language profile: a derived function block may reuse a base's VAR_TEMP name

- ID: DEV-063
- Area: the names of a derived function block's variables (`FUNCTION_BLOCK ... EXTENDS ...`) under
  a CODESYS `vendor_profile` (`codesys`, `beckhoff` or `twincat`; specification 14).
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.7.2.9 item 3: "The names of the variables
  in the base and the derived function blocks shall be unique."
- truST behavior and conflict: under the IEC rules a derived block's variable named like one of its
  base's `VAR_TEMP` variables is an error (E202; specification 04, rule 6 of section 3). Under the
  CODESYS profile truST accepts it, as the CODESYS help does: the derived block "may define a
  variable with the same name" as a base's `VAR_TEMP` variable, and then "can no longer access the
  variable of the basic function block" ("Extension of a Function Block",
  `_cds_extending_function_block.html`, read on 3 December 2026). In the derived block the name is
  its own variable. This conflicts with the requirement above.
- Impact: a CODESYS project whose base and derived blocks each declare a temporary variable of one
  name, a loop counter for instance, compiles; under the IEC rules it gets the error.
- Mitigation: the exception is a base's `VAR_TEMP` alone, whose variables exist only during one
  call of the body that declares them (section 6.5.2.1: they are "allocated and initialized with a
  type specific default value at each call, and do not persist between calls"), so no instance
  holds both; every other name stays unique under both rules, and trust-hir's tests pin both
  profiles.

## 2026-12-05 - CODESYS language profile: a derived function block's method overrides by its name

- ID: DEV-064
- Area: a derived function block's methods (`FUNCTION_BLOCK ... EXTENDS ...`) under a CODESYS
  `vendor_profile` (`codesys`, `beckhoff` or `twincat`; specification 14).
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.5.5.3, which section 6.6.7.2.8 extends to
  function blocks ("The inheritance of function block is like the inheritance of classes"): "The
  method that overrides an inherited method shall have the following features: The keyword
  OVERRIDE follows the keyword METHOD."
- truST behavior and conflict: under the IEC rules a derived block's method named like an inherited
  method without `OVERRIDE` is an error (E202; specification 04, rule 10 of section 3). Under the
  CODESYS profile truST takes it as the override, as the CODESYS help describes one without a
  keyword: "The derived function block can overwrite the methods that you have defined in the base
  function block. This means that the inherited function block can define a method with the same
  name, the same inputs and the same output as is defined by the basic function block" ("Extension
  of a Function Block", `_cds_extending_function_block.html`, read on 5 December 2026). This
  conflicts with the requirement above.
- Impact: a CODESYS project whose derived blocks override their bases' methods compiles; under the
  IEC rules each such method gets the error until it says `OVERRIDE`.
- Mitigation: only the keyword is waived. The override keeps every other rule under both profiles:
  the inherited signature, which the help requires too, the same access specifier, and no override
  of a `FINAL` method. `FB_init` and `FB_exit` override nothing under the profile, since each part
  of an instance runs its own (specification 10 section 4.8). A class keeps the `OVERRIDE` rule
  under every profile, and trust-hir's tests pin both profiles.

## 2026-12-22 - CODESYS language profile: integers as operands of the bit operators

- ID: DEV-065
- Area: `AND`, `&`, `OR`, `XOR` and `NOT`, as operators and as functions, and `SHL`, `SHR`, `ROL`
  and `ROR`, under a CODESYS `vendor_profile`
- Normative IEC requirement: IEC 61131-3 Ed.3 Tables 30 and 31 define the bit shift functions and
  the bitwise Boolean functions for operands of `ANY_BIT`, and Table 71 the operators as these
  functions. An integer is no `ANY_BIT` (§6.4.3, Figure 5).
- truST behavior and conflict: under a CODESYS `vendor_profile` an integer is an operand too, by its
  two's-complement bits (specification 05 §4.3; specification 07 §4 and §5). A shift, a rotation
  and `NOT` give the operand's type. Two integers give their common type, and an integer with a bit
  string the wider of the two types, the bit string's when both have one width. CODESYS's compiler
  accepts integers there: its static analysis says that "the CODESYS compiler also permits bit
  shift operations with unsigned data types" (rule SA0147) and "permits shift operations on signed
  data types" (rule SA0052).
- Impact: CODESYS code that puts a number together from bytes, `SHL(BYTE_TO_UINT(hi), 8) OR
  BYTE_TO_UINT(lo)`, builds and gives the number it gives there. `SHR` of a signed integer shifts
  the sign in on every target; CODESYS's help says of a negative value that the result "will depend
  on the processor used", so a program that must give one number on both converts the value to a bit
  string first.
- Mitigation: the other profiles keep the error. An operator with two integers that have no common
  type (`INT OR UINT`) stays an error under CODESYS as well, because the bits of the result could be
  read as either: the message asks for the conversion.

## 2026-12-22 - CODESYS conversion profile: a signed integer to a wider bit string

- ID: DEV-066
- Area: `SINT_TO_WORD`, `SINT_TO_DWORD`, `SINT_TO_LWORD`, `INT_TO_DWORD`, `INT_TO_LWORD` and
  `DINT_TO_LWORD`, and their overloaded forms, under the CODESYS conversion profile
  (`vendor_profile` `codesys`, `beckhoff` or `twincat`)
- Normative IEC requirement: IEC 61131-3 Ed.3 section 6.6.2.5.5 and Table 25, whose rows for these
  functions transfer the source into "the rightmost bytes" of the target, "rest = 0".
- truST behavior and conflict: the default conversion rules fill the other bytes with zeros, as
  required: `INT_TO_DWORD(-1)` is `16#0000_FFFF`. Under the CODESYS conversion profile they hold the
  extended sign, `16#FFFF_FFFF`: the value taken modulo the target's width, which is the profile's
  rule for every integer conversion (specification 07 section 2.10). The CODESYS help says that "the more high-order bytes" are "filled with zeros"
  and gives positive examples only ("Integer Conversion", `_cds_operator_convert_integer.html`, read
  on 22 December 2026), so the value of a negative integer is not settled by it.
- Impact: a mask of the upper bytes of a converted negative integer sees ones under the CODESYS
  profile and zeros under the default rules.
- Mitigation: a program that must give one value under both converts within the width first,
  `WORD_TO_DWORD(INT_TO_WORD(i))` for zeros and `DINT_TO_DWORD(INT_TO_DINT(i))` for the sign.
  Specified in `docs/specs/07-standard-functions.md` sections 2.3 and 2.10.
