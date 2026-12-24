# IEC Decisions Log

Authoritative location:
- This tracked file is the repository source of truth for IEC interpretation decisions.
- Do not point tracked docs or code comments at legacy internal IEC decision-log paths.

This file tracks implementation decisions made where IEC 61131-3 leaves room for interpretation.

## 2026-11-21 - Incomplete formal calls of the standard functions

- Area: calls of the standard functions of fixed inputs (specification 07 §1, "Calls")
- IEC context: IEC 61131-3 Ed.3 §6.6.1.4.2: "The formal parameter list may be complete or
  incomplete. Any variable to which no value is assigned in the list shall have the initial value,
  if any, assigned in the declaration of the called entity, or the default value for the associated
  data type." Its EXAMPLE 1 is `A:= LIMIT(IN:= B, MX:= 5); // Incomplete`. The standard does not say
  which type an omitted input of a generic or an overloaded function has, nor how a formal call
  names the inputs of an extensible function.
- Decision:
  - An omitted input takes the default value of the type its call gives it: the common type of the
    inputs given with it where one generic types them, or the input's own type (the selector of
    `SEL`, the count of a shift, the exponent of `EXPT`).
  - A formal call is refused when no input it gives types an omitted one: every input of the
    generic omitted, the value of a shift, the base of `EXPT`; and `SUB` or `DIV` given a time with
    the other input omitted, as the omitted input's type depends on the overload (Table 37).
  - An extensible function numbers its inputs `IN1` to `INn` by their places, so a formal call
    names them without a gap.
- Reason:
  - A default value exists only for a known type. Choosing a type the call does not give, such as
    `INT` for `LIMIT()`, would invent one, and an error that names the needed inputs says what to
    write.
  - An extensible function's inputs have no declaration beyond their count; a gap would leave an
    input without a place.

## 2026-11-19 - Standard functions and function blocks take no EN and ENO

- Area: calls of the standard functions and function blocks (specification 04, "EN/ENO
  Mechanism"; specifications 07 and 08)
- IEC context: IEC 61131-3 Ed.3 §6.6.1.5: an EN input or ENO output "can be provided by the
  Implementer or the user according to the declarations". Table 18, note b: "The Implementer shall
  specify in which of the languages the feature is supported; i.e. in an implementation it may be
  prohibited to use EN and/or ENO." §6.6.1.4.2, EXAMPLE 1, writes the complete formal call
  `LIMIT(EN:= COND, IN:= B, MN:= 0, MX:= 5, ENO => TEMPL)`.
- Decision:
  - truST adds no EN or ENO to a POU: a POU has them only when it declares them (specification 04).
    The standard functions and function blocks declare neither, so a call that connects one of
    them is refused.
  - In Structured Text an `IF` statement guards a standard call:
    `IF cond THEN a := LIMIT(MN := 0, IN := b, MX := 5); END_IF;`.
- Reason:
  - The owner's rule of 25 October 2026 compares with CODESYS and TwinCAT and follows IEC. IEC
    allows an implementation to leave the feature out. CODESYS documents EN and ENO only in its
    graphical editors (LD, FBD and CFC: "Command: EN/ENO", "Command: Insert Box with EN/ENO"). Its
    pages on calling functions and function blocks in ST name neither.
  - PLCnext Engineer, logi.cals and matiec do give standard functions EN and ENO in ST formal calls.
    A program from them that connects EN or ENO to a standard call needs the `IF` above. No user has
    asked for the feature. Adding it later (§6.6.1.5's external implementation, EXAMPLE 2) would
    change no program that compiles today.
  - The external conformance suite (github.com/s-celles/iec61131-conformance) tests EN on a user
    function block that declares none (`pou/fb_en_eno`) and lists it as an optional feature;
    truST refuses that call for the same reason.

## 2026-11-19 - An untyped literal where a bit string goes without a typed partner

- Area: ST expression typing; the input of `SHL`, `SHR`, `ROL`, `ROR`, the operand of `NOT`, and
  both operands of `AND`, `OR`, `XOR`, `&`
- IEC context: IEC 61131-3 Ed.3 §6.3.2: based numbers "are interpreted as bit string literals",
  and "numeric literals which represent a positive integer may be used as bit string literals";
  Table 5 gives such a literal no width. §6.6.1.7.2: "the data type of the variable to store the
  result of the overloaded function does not influence the data type of the result", and the
  conversion of inputs of the same kind that differ is implementer specific.
- Decision:
  - There a based literal, or a decimal one that is not negative, is a bit string literal; a
    negative literal is not, and stays refused.
  - The expression takes the bit string type where it goes (an assignment's target, a return, a typed
    parameter, the other operand), as an untyped literal does there (specification 05 §5.2.1),
    when every literal's value fits it; otherwise the smallest of `BYTE`, `WORD`, `DWORD`, `LWORD`
    that holds its literals, never `BOOL`. Beside a literal operand both take the wider type.
  - A typed input keeps its own type whatever the result is stored in: `SHL(BYTE#16#01, 8)` is a
    `BYTE` shift, `0`, also when stored in a `WORD`.
- Reason:
  - §6.3.2 makes these literals bit strings, so refusing them refused standard code (the external
    IEC 61131-3 conformance suite, github.com/s-celles/iec61131-conformance, `ops/bit_literals`).
  - §6.6.1.7.2 forbids a stored-in type widening a TYPED input; an untyped literal has no type of
    its own, and truST already gives it the type where it goes (specification 05 §5.2.1).
  - The suite's evidence of 18 November 2026 has matiec, OpenPLC, STruC++, RuSTy and 4diac pass
    `w := SHL(16#0001, 15)` as `16#8000` in a `WORD`, which this decision gives too.

## 2026-10-30 - Standard timers start at the edge call; a running TP pulse ignores edges

- Area: TP, TON, TOF and their TIME and LTIME forms (`crates/trust-plc-lib/src/timers.rs`,
  `docs/specs/08-standard-function-blocks.md` section 5)
- IEC context: IEC 61131-3 Ed.3 section 6.6.3.5.5 defines the timers by the continuous-time
  diagrams of Figure 15: TON's Q rises PT after IN rises, TOF's Q falls PT after IN falls, and
  TP's Q is TRUE for PT from a rising edge of IN, unaffected by IN changing while the pulse runs
  (Figure 15 a, IN toggling between t2 and t2+PT). The standard does not say which call of a
  cyclic program is the instant of the edge.
- Decision (owner, 26 October 2026: TON, TP and TOF time as CODESYS and TwinCAT do; supersedes
  the edge-call part of 2026-07-12):
  - The executed call that samples the starting edge (TON and TP: IN FALSE to TRUE; TOF: IN TRUE
    to FALSE) starts timing at that call's task time and returns ET = T#0s. Each later executed
    call while timing adds the task time since the previous executed call, so ET is the task time
    since the starting call, at most PT.
  - Q changes on the first executed call whose ET reaches PT. With PT zero or below, that is the
    starting call: TON's Q is TRUE and TOF's Q FALSE at once, and TP's zero-length pulse leaves Q
    FALSE.
  - A TP pulse runs PT from its starting call. A FALSE-to-TRUE call while it runs neither restarts
    nor extends it; after it ends, the first FALSE-to-TRUE call that follows a call sampling IN
    FALSE starts the next pulse.
  - The rest of 2026-07-12 holds: the first call contributes no time, PT is sampled on every call,
    a skipped call's interval counts at the next executed call, a clock that does not advance or
    moves back contributes nothing, restarts reinitialize non-retained instances, and TIME and
    LTIME share one state machine.
  - A library block kept over a warm restart or a power loss (a `RETAIN` instance's tree,
    specification 10 §4.8) keeps its edge memory (`__PREV_IN`) with its inputs, and a `TOF`'s
    running delay and a `TP`'s running pulse; only the time baseline starts over. A retained `TON`
    with IN held TRUE therefore keeps counting instead of seeing a new edge.
- Reason:
  - Measured from the call before its edge, a TON reached PT one call earlier than in CODESYS and
    TwinCAT, so a program moved from them changed its timing by one task interval.
  - A restarted TP lengthened a pulse that Figure 15 a and specification 08 keep at PT.

## 2026-10-26 - Action control of the visual SFC companion

- Area: the Structured Text companion of a visual SFC (`docs/specs/sfc-profile.md`, "Execution
  of a visual SFC")
- IEC context:
  - IEC 61131-3 Ed.3 §6.7.4.6 and Table 60: the implementer supports action control with final
    scan (Figures 22 a and 23 a) or without it (Figures 22 b and 23 b).
  - Figure 23 a) detects the final scan with an `F_TRIG` on `Q` and the `P0` pulse with an
    `F_TRIG` on the `P0` input; Table 44 defines `F_TRIG` so that its first call with `CLK`
    `FALSE` after a cold restart answers `TRUE`. NOTE 3 of §6.7.4.6 says `A` is `TRUE` for one
    execution "following the falling edge of Q".
  - §6.7.4.6 sets the `T` input to the duration of an active time-related association and to
    `t#0s` when there is none; Table 46 NOTE leaves the effect of a change of `PT` during timing
    to the implementer. A stored and delayed (`SD`) or stored and limited (`SL`) action times on
    after its step ends.
- Decision:
  - Action control with final scan (Table 60 feature 1), as CODESYS and TwinCAT run IEC actions.
  - A falling edge (the final scan, `P0`) is a change from `TRUE` in the previous scan to
    `FALSE`; the previous value at a start is `FALSE`, so no action runs at start-up.
  - Each timer of an action times with the duration of its own association and keeps that
    duration after the association ends; with several associations of one qualifier and
    different durations, the first active one in chart order sets it.
  - The errors of §6.7.4.6 that depend on which steps are active together (more than one active
    time-related association, `SD` with `SL_FF.Q1`, `SL` with `SD_FF.Q1`) are not detected while
    the program runs; two time-related associations of one action in one step are refused by
    Validate.
- Reason:
  - A start-up execution of every action and every `P0` action would contradict NOTE 3 and the
    pulse "on the falling edge" of Table 59, and would switch outputs at power-up.
  - With `T` at `t#0s` after its step ends, `SD` would act at once and `SL` would end with its
    step, which contradicts "stored" in Table 59.

## 2026-10-23 - Unqualified variables of a nested instance in a RETAIN instance

- Area: warm restart and the retain store (function-block and class instances)
- IEC context:
  - IEC 61131-3 Ed.3 §6.5.6.2: declaring an instance `RETAIN` treats all its
    variables as `RETAIN`, except one its type qualifies itself, and except a
    variable that is itself an instance, for which "the retain declaration of
    the used function block type or class is applied".
  - §6.5.6.1 (Figure 9): on a warm restart a variable with neither `RETAIN`
    nor `NON_RETAIN` gets an implementer-specific value.
- Decision:
  - An unqualified variable of a nested instance inside an instance kept as a
    whole keeps its value: the nested instance is kept as a whole unless it is
    declared `NON_RETAIN`. A `RETAIN` or `NON_RETAIN` in the nested instance's
    own type still decides its variables (specification 10 §4.8).
- Reason:
  - A standard counter or timer inside a retained block (`CTU`, `TON`) has no
    qualifiers of its own; keeping the block's whole tree is what an engineer
    who declares the block `RETAIN` expects, and it matches the retained-object
    transfer of a warm restart of the running runtime.

## 2026-10-23 - A derived instance with additional inputs or outputs in a base's VAR_IN_OUT

- Area: calls of function blocks, methods and functions whose `VAR_IN_OUT` is of a function block
  or class type
- IEC context:
  - IEC 61131-3 Ed.3 §6.6.8.3: "An in-out variable of a type may be assigned an instance of a
    derived function block type, if the derived function block type has no additional in-out
    variables. Whether or not an instance of a derived function block type with additional input
    and output variables can be assigned is Implementer specific."
- Decision:
  - A `VAR_IN_OUT` of a function block or class type takes an instance of a type derived from it,
    directly or through several bases, when neither that type nor any type between them declares
    a `VAR_IN_OUT` of its own. Additional inputs, outputs and other variables are allowed: an
    instance of a derived type holds its base's variables first on every runtime, and the call
    reaches the instance's own methods (dynamic binding, §6.6.8.3).
  - A derived type that declares an in-out of its own is refused for the base's `VAR_IN_OUT`
    (`E205`), as the standard says.
- Tests: `crates/trust-runtime/tests/native_objects.rs`
  (`a_base_in_out_takes_a_derived_instance_in_both_engines`).

## 2026-10-18 - Program-scoped METHOD declarations (e!COCKPIT dialect)

- Area: Program organization unit declarations
- IEC context:
  - IEC 61131-3 Ed.3 scopes method declarations to classes (6.6.5.4) and
    function blocks (6.6.7.2); Table 47 (PROGRAM declaration) defines no
    method member for programs.
  - e!COCKPIT/CODESYS export programs with attached methods (plcopen
    `addData` methods under the program POU), and the program body calls
    them by bare name without a `THIS` qualifier.
- Decision:
  - truST accepts `METHOD ... END_METHOD` declarations inside the program
    body of the textual file grammar and collects them as program-owned
    methods. Bare-name self-calls resolve in call position after scope
    variables; qualified `ProgramName.method()` is program-singleton member
    access, which only the CODESYS profile provides
    (`docs/IEC_DEVIATIONS.md` DEV-030). `PROPERTY` declarations remain
    rejected in program bodies.
  - SFC action control remains out of scope per `sfc-profile.md`.
- Reason:
  - The plcopen importer and the ST mirror already carry these constructs
    faithfully; a front-end/file-grammar rejection diverges from the vendor
    dialect without adding IEC conformance, because IEC has no competing
    program-method requirement to conflict with.

## 2026-10-17 - STRING and WSTRING default length, maximum and capacity unit

- Area: STRING/WSTRING declarations, stores, literals and string functions
- IEC context:
  - IEC 61131-3 Ed.3 §6.4.2.2: "The supported maximum length of elements of type
    STRING and WSTRING shall be Implementer specific values"; a declared maximum
    length shall not exceed that value.
  - Table 10 note k: "The maximum allowed length of STRING and WSTRING variables
    is Implementer specific."
  - §6.6.2.5.11 and Table 34: it shall be an error if a string function would
    "produce a string longer than the Implementer specific maximum string
    length".
  - §6.6.1.2.2 leaves the result of assigning a longer string to the
    implementer. The standard gives no length for a declaration without one and
    no unit for a length stored as UTF-8 or UTF-16.
- Decision:
  - `STRING` and `WSTRING` declared without a length are `STRING[80]` and
    `WSTRING[80]`, the same on every runtime. They are one type with
    `STRING[80]` and `WSTRING[80]` for assignment, `VAR_IN_OUT` and `REF_TO`,
    `SIZEOF` gives 80 and 160, and a `STRING` at a direct address occupies 80
    bytes.
  - The implementer maximum is 65,535. A declared length of zero or less, or
    above 65,535, is a compile-time error (`E304`).
  - `STRING[n]` holds at most n bytes of UTF-8 and `WSTRING[n]` at most n UTF-16
    code units. A literal that needs more is a compile-time error; a longer value
    is cut at assignment, as 2026-07-13 decides, and a cut never splits a
    character.
  - `LEN`, indexing, and the positions and lengths of `LEFT`, `RIGHT`, `MID`,
    `INSERT`, `DELETE`, `REPLACE` and `FIND` still count characters (DEV-017). A
    text with characters outside ASCII therefore holds fewer than n characters
    in `STRING[n]`, and a text with characters outside the Basic Multilingual
    Plane fewer than n in `WSTRING[n]`.
  - A character write that leaves a text longer than its capacity (a `CHAR`
    outside ASCII over an ASCII character of a full `STRING[n]`) cuts the text
    at its capacity, as the `REPLACE` and assignment of §6.4.2.2 Example 1 d)
    would.
  - A string function, or a conversion to `STRING` or `WSTRING`, whose result
    would be longer than 65,535 bytes (`STRING`) or code units (`WSTRING`) fails
    with `runtime_string_capacity_exceeded` instead of returning it.
  - This supersedes the unit of 2026-07-13 ("Literal bounds and truncation count
    Unicode scalar values").
- Reason:
  - TwinCAT 3 and CODESYS, the IEC 61131-3 environments truST imports from, give
    a `STRING` without a size 80 characters and count a string's size in bytes
    (CODESYS also in its UTF-8 mode, where a character outside ASCII takes more
    than one byte), and both cut a longer value. Imported programs keep their
    capacities.
  - A capacity in storage units is what the runtime stores and transfers:
    specification 10's direct I/O layout ("A bounded STRING occupies exactly its
    declared byte capacity") and `SIZEOF(STRING[n]) = n`,
    `SIZEOF(WSTRING[n]) = 2n` already count it, and a `STRING[n]` needs exactly
    n bytes of memory on every target.
  - 65,535 is the largest capacity the 16-bit `max_length` of an STBC type
    records (specification 12).

## 2026-10-11 - RETAIN PERSISTENT combination (vendor extension)

- Area: Variable-section retention qualifiers
- IEC context:
  - IEC 61131-3 Ed.3 Figure 7 and section 6.5.6 define `RETAIN` and
    `NON_RETAIN` as alternative storage specifiers and do not define a
    `PERSISTENT` keyword for ST variable sections; IEC warm-restart semantics
    (6.5.6.2) attach retention, while persistent behavior is a vendor
    cold-restart concept. IEC therefore specifies no meaning for a combined
    `RETAIN PERSISTENT` section.
  - The 2026-07-30 decision below recorded the stricter reading: at most one
    of `CONSTANT`, `RETAIN`, `NON_RETAIN`, or `PERSISTENT` per section.
- Decision:
  - truST accepts `RETAIN PERSISTENT` in state-owning sections as a
    WAGO/CODESYS vendor extension: persistent storage implies retention, so
    the combined section is preserved by restart paths that honor either
    policy.
  - Duplicates of a qualifier, `NON_RETAIN` combined with `RETAIN` or
    `PERSISTENT`, and retention on sections that do not own state remain
    errors per the 2026-07-30 placement rules.
- Reason:
  - WAGO PFC projects (e!COCKPIT/CODESYS dialect) legitimately declare
    `VAR_GLOBAL RETAIN PERSISTENT`; front-end rejection diverges from the
    dialect without adding IEC conformance, because IEC has no competing
    normative requirement for the combination.

## 2026-09-28 - Repeated aggregate element initializers

- Area: array initializers, including arrays of function block instances
- IEC context:
  - IEC 61131-3 Ed.3 Table 11 feature 5b initializes an array of `TON`
    instances with `[50(PT:=T#100ms)]`.
  - The Annex A productions `Array_Elem_Init : Array_Elem_Init_Value |
    Unsigned_Int '(' Array_Elem_Init_Value? ')'` and `Struct_Init : '('
    Struct_Elem_Init (',' Struct_Elem_Init)* ')'` write the same repeated
    element as `50((PT:=T#100ms))`.
- Decision:
  - truST accepts both spellings. A repetition whose parentheses begin with
    `name :=` repeats one aggregate initializer made of the elements inside
    them, exactly as the parenthesized Annex A form does. Any other repetition
    content remains a list of repeated element values.
- Reason:
  - The table example and the grammar disagree; accepting both keeps the
    standard's example and every grammatical program valid, and both spellings
    denote the same repeated element.

## 2026-07-30 - POU call evaluation, execution control, and output transfer

- Area: Function, function-block, and method calls
- IEC context:
  - IEC 61131-3 Ed.3 sections 6.6.1.4.1-6.6.1.4.2 require a
    `VAR_IN_OUT` actual to be properly mapped, define complete and incomplete
    formal lists, and make formal binding order insignificant.
  - Section 6.6.1.5 defines `EN`/`ENO`, but makes it
    implementer-specific whether other actuals are evaluated or bound when
    `EN` is false and what happens to outputs when `ENO` is false.
  - Section 7.3.2 requires the left operand of an expression to be evaluated
    first, but does not completely order a list of call actuals or define
    overlapping output targets.
- Decision:
  - Actuals are evaluated exactly once from left to right in source order.
    Formal names affect binding only; reordering formal assignments does not
    reorder their evaluation. A writable target is resolved once at its source
    position.
  - `EN`, when supplied, is evaluated first even if it is not the first written
    formal actual. If it is false, no other actual expression or writable
    target is evaluated or resolved, the POU body is not entered, and `ENO`
    alone is copied as false when connected.
  - When `EN` is true or omitted, `ENO` is initialized to true before body
    execution. The body may set it false. A runtime execution error aborts the
    call, reports the error, and performs no result, output, in-out, or instance
    state commit visible through the call boundary.
  - A normally returning call first captures every connected `VAR_OUTPUT`,
    `VAR_IN_OUT`, and `ENO` value, validates every destination, and then commits
    the complete transfer. If `ENO` is false on normal return, the function
    result is still returned and ordinary connected outputs/in-outs are still
    transferred; `ENO` reports application status rather than rolling back a
    successful call.
  - Mapping the same caller storage, including overlapping aggregate
    projections, to more than one writable formal in one call is rejected as
    ambiguous when the source shows it: the same variable, a variable and one
    of its members or elements, or elements whose index expressions are
    written identically. This applies to any pair of `VAR_OUTPUT`,
    `VAR_IN_OUT`, or `ENO` connections. A read-only input may read storage
    that is also mapped once as writable.
  - Writable connections that coincide only at run time, such as `A[i]` and
    `A[j]` with `i = j`, or a dereferenced reference and the variable it
    designates, are not an error. The validated transfer commits in formal
    declaration order, so the value of the last declared formal remains.
    (Decided 14 October 2026.)
  - Function and value-returning method results use the declared type default
    when `EN` is false. A skipped function-block or void-method call preserves
    its instance state and connected caller targets except for connected
    `ENO := FALSE`.
  - Amended 24 October 2026 with the native execution the owner approved on 22
    October 2026 (specification 44 §6.4): a `VAR_IN_OUT` is the caller's
    variable itself, as IEC 61131-3 Ed.3 §6.6.1.2.2 passes it, not a snapshot
    copied back. A runtime execution error transfers no result, output or
    `ENO`, but what the body wrote before the error to an in-out, its instance
    or receiver, or a global remains, as every completed statement's writes
    do; outputs still commit in formal declaration order, and in-outs that
    designate the same storage at run time are one variable.
- Reason:
  - A source-order, evaluate-once rule makes side effects auditable. Early
    execution-control gating prevents disabled calls from faulting through
    unused arguments. Rejecting the multiple writers that the source shows,
    and committing a validated transfer as one unit, removes ambiguous caller
    state. Index values and reference targets are known only at run time; a
    fixed declaration-order commit keeps those aliases deterministic without
    an overlap check on every call.

## 2026-07-30 - Boolean short-circuit extent

- Area: Structured Text Boolean expression evaluation
- IEC context:
  - IEC 61131-3 Ed.3 section 7.3.2 requires the left operand of a binary
    operator to be evaluated first and makes the extent of Boolean-expression
    evaluation implementer-specific, including possible side effects.
- Decision:
  - For `BOOL` operands, `AND` and `&` do not evaluate the right operand after
    a false left operand. `OR` does not evaluate the right operand after a true
    left operand.
  - `BOOL XOR` evaluates both operands.
  - `AND`, `&`, `OR`, and `XOR` on bit strings evaluate both operands and then
    apply the eager width-preserving bitwise operation.
  - Every evaluated binary operand is evaluated left first. An operand skipped
    by the Boolean rule produces no call, fault, read, write, or other side
    effect.
- Reason:
  - A closed source-level rule makes function-call side effects and fault
    suppression deterministic while retaining eager value semantics for bit
    strings.

## 2026-07-30 - CASE label ordering, ranges, and unmatched values

- Area: Structured Text `CASE` selection
- IEC context:
  - IEC 61131-3 Ed.3 section 7.3.3.3.3 requires a selector of elementary type,
    labels of a comparable type, and at most one selected statement group, but
    it does not prescribe a diagnostic policy for duplicate labels,
    overlapping subranges, or a subrange written with its upper bound first.
  - The same section states that a selector matching no label executes the
    `ELSE` group when present and otherwise executes no statement.
- Decision:
  - truST rejects duplicate scalar labels, a scalar contained in a range,
    overlapping ranges, and a range whose lower bound is greater than its
    upper bound. It never normalizes or reorders a reversed range.
  - Labels are compared in source order after constant evaluation. Accepted
    source therefore has at most one matching branch; runtime still selects the
    first matching branch as a fail-safe rule for an independently constructed
    program model.
  - A selector matching no label and no `ELSE` branch completes as a no-op.
- Reason:
  - Rejecting ambiguous or visually reversed partitions makes the reviewed
    selection domain explicit and prevents source order from hiding
    overlapping safety logic.

## 2026-07-30 - FOR evaluation, step, and post-loop state

- Area: Structured Text `FOR` iteration
- IEC context:
  - IEC 61131-3 Ed.3 section 7.3.3.4.2 requires the control variable, initial
    value, and final value to have the same integer type, defines the
    start-of-iteration test, and makes the control variable's value after
    termination implementer-specific.
  - The section permits a `BY` expression but does not fully prescribe operand
    evaluation timing, a zero increment result, overflow behavior, or the
    post-loop value for normal completion, zero iterations, and `EXIT`.
- Decision:
  - The control variable, initial expression, final expression, and explicit
    `BY` expression have one exact integer type. An omitted `BY` is the value
    one in that type.
  - Initial, final, and step expressions are each evaluated exactly once, in
    that source order, before the first termination test. Their values are
    captured; later body assignments to variables used by those expressions
    do not change the iteration bounds or step.
  - A zero step reports `RuntimeError::ForStepZero` before the control variable
    or loop body is mutated. Advancing beyond the integer type's representable
    range reports `RuntimeError::Overflow` before storing a wrapped value.
  - Positive and negative loops include a final value that is reached exactly.
    A direction that cannot approach the bound executes zero iterations.
  - On normal completion the control variable contains the first value beyond
    the bound. A zero-iteration loop leaves it at the evaluated initial value.
    `EXIT` leaves it at the value for the iteration that executed `EXIT`.
    `CONTINUE` performs the normal increment before the next termination test.
  - IEC's prohibition on modifying the control variable and variables used for
    initial and final values is enforced statically. A variable used only by
    the step expression may be modified in the body because the step has
    already been captured.
- Reason:
  - One-time ordered evaluation and checked mutation provide deterministic
    scan-cycle behavior. The explicit post-loop contract removes a known
    implementer-specific portability hazard without permitting wraparound or
    partial mutation on a rejected loop.

## 2026-07-30 - Variable-section qualifier placement and retention ownership

- Area: Structured Text variable-section qualifiers
- IEC context:
  - IEC 61131-3 Ed.3 Figure 7 summarizes `CONSTANT` as a qualifier that may
    follow the variable-section keywords, while Tables 19, 40, 47, and 48
    explicitly illustrate only ordinary constant declarations and
    `VAR_EXTERNAL CONSTANT`.
  - Sections 6.5.6.1-6.5.6.2 permit `RETAIN` and `NON_RETAIN` for stored
    variables of function blocks and programs and name static `VAR`,
    `VAR_INPUT`, `VAR_OUTPUT`, and `VAR_GLOBAL` as eligible locations; they
    exclude `VAR_IN_OUT`.
- Decision:
  - truST accepts `CONSTANT` on every legal storage-declaration section:
    `VAR`, `VAR_STAT`, `VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT`, `VAR_TEMP`,
    `VAR_GLOBAL`, and `VAR_EXTERNAL`. The declaration remains read-only even
    when the section normally denotes writable or aliased storage.
    `VAR_ACCESS` and `VAR_CONFIG` do not accept `CONSTANT`.
  - `RETAIN` and `NON_RETAIN` are accepted only where the declaration owns
    state across calls or cycles: ordinary `VAR` in function blocks, programs,
    and classes; truST `VAR_STAT`; function-block/program inputs and outputs;
    and `VAR_GLOBAL`. Function and method ordinary variables, inputs, and
    outputs are call-local and therefore do not accept a retention policy.
  - `VAR_IN_OUT`, `VAR_TEMP`, `VAR_EXTERNAL`, `VAR_ACCESS`, and `VAR_CONFIG`
    never own a retention policy.
  - truST `PERSISTENT` follows exactly the same placement rules as `RETAIN`.
    A variable section accepts at most one occurrence of one of `CONSTANT`,
    `RETAIN`, `NON_RETAIN`, or `PERSISTENT`; duplicates and combinations are
    errors.
- Reason:
  - A qualifier must not be accepted and then discarded by lowering.
    Separating immutable access from restart ownership preserves the broad
    Figure 7 constant interpretation while limiting retention metadata to
    storage that can actually survive an invocation boundary.

## 2026-07-30 - Function-block ordinary-member default access

- Area: Object-oriented function-block member visibility
- IEC context:
  - IEC 61131-3 Ed.3 Table 40 describes the non-object-oriented
    function-block declaration and gives ordinary static `VAR` declarations a
    `PRIVATE` default.
  - Table 53 and sections 6.6.7.6-6.6.7.7 add the object-oriented
    function-block profile, define method and ordinary-variable access by
    reference to the class rules in sections 6.6.5.9-6.6.5.10, and make
    `PROTECTED` the default for those members.
- Decision:
  - truST implements the Edition 3 object-oriented function-block profile
    uniformly. An ordinary `VAR` member, method, or truST `PROPERTY` without
    an explicit access specifier is therefore `PROTECTED`, whether or not that
    particular function block declares `EXTENDS`, `IMPLEMENTS`, or a method.
  - `VAR_INPUT` and `VAR_OUTPUT` keep their separate IEC-mandated implicit
    `PUBLIC` access, `VAR_EXTERNAL` keeps its implicit `PROTECTED` access, and
    `VAR_IN_OUT` remains limited to the function-block body and call
    statement. The ordinary-member default does not override those
    direction-specific rules.
- Reason:
  - Selecting the object-oriented profile is necessary for a language that
    supports function-block inheritance, methods, interfaces, `THIS`, and
    `SUPER`. One uniform default also prevents the visibility of an existing
    member from changing merely because a method or base clause is later added.

## 2026-07-22 - Non-finite REAL result and explicit-conversion policy

- Area: `REAL` arithmetic, numerical functions, and explicit conversions
- IEC context:
  - IEC 61131-3 Ed.3 section 6.4.2.1 and Table 10 footnote e make
    exceptional basic-single floating-point results implementer-specific.
  - Sections 6.6.2.5.2-6.6.2.5.3 make conversion accuracy effects,
    conversion execution errors, and the result of an out-of-range
    `LREAL_TO_REAL` conversion implementer-specific.
  - Section 6.6.2.5.5 and Table 25 define `DWORD_TO_REAL` and
    `LWORD_TO_LREAL` as binary transfers but do not prescribe a stored
    non-finite-value policy.
- Decision:
  - For finite `REAL` operands, binary `+`, `-`, `*`, `/`, and `**` report
    `RuntimeError::Overflow` when the basic-single result is not finite.
  - For finite `REAL` operands, `EXP` and `EXPT` report
    `RuntimeError::Overflow` when the basic-single result is not finite.
  - Every explicit conversion targeting `REAL` or `LREAL` reports
    `RuntimeError::Overflow` when parsing, narrowing, or binary transfer would
    produce NaN, positive infinity, or negative infinity. Finite binary-transfer
    values preserve their IEC-defined bit transfer.
  - Each rejection occurs before assignment storage. The target remains
    unchanged; the runtime does not clamp, normalize, or substitute a value.
- Reason:
  - A visible no-write fault prevents an exceptional IEEE value from silently
    becoming ordinary process state while preserving every finite result and
    binary transfer required by the standard.

## 2026-07-15 - Accuracy-preserving implicit conversion and common-type matrix

- Area: Assignment, initialization, function results, POU parameter transfer,
  expressions, operators, and overloaded standard functions
- IEC context: IEC 61131-3 Ed.3 section 6.6.1.6 permits implicit conversion in
  assignments and input/output parameter transfer only when it keeps the value
  and accuracy of the source type, and forbids implicit conversion for
  `VAR_IN_OUT`. Section 6.6.1.6 rule 7 permits conversion to make operator or
  overloaded-function operands and results the same type. Section 6.6.1.7.2
  leaves mixed same-kind input conversion implementer-specific.
- Decision:
  - Signed integers widen only within `SINT -> INT -> DINT -> LINT`.
  - Unsigned integers widen within `USINT -> UINT -> UDINT -> ULINT` and, since the decision
    of 2026-12-22 below, to a wider signed integer and to a real that holds their values.
  - Bit strings widen only within `BYTE -> WORD -> DWORD -> LWORD`.
  - Integer-to-real implicit conversion is limited to ranges that are exactly
    representable for every source value: `SINT` and `INT` may widen to
    `REAL`; `SINT`, `INT`, and `DINT` may widen to `LREAL`.
  - `REAL` may widen to `LREAL`. Typed `DINT -> REAL` and `LINT -> LREAL`
    require an explicit conversion because some source values require
    rounding. Signed/unsigned cross-family, numeric/`BOOL`, and other
    incompatible conversions also require an explicit conversion where one
    exists.
  - Contextual untyped numeric literals may initialize or assign directly to a
    target type when the literal is representable by that target.
  - Typed operands of an operator or overloaded standard function have a
    common type only when they are already identical or one operand can use the
    closed accuracy-preserving widening matrix above to reach the other
    operand's type. If neither direction is permitted, semantic analysis and
    runtime evaluation reject the operation instead of selecting a type by
    total numeric rank.
  - A representable untyped numeric literal is contextualized to the other
    typed operand or to the common typed argument of an overloaded standard
    function. Explicitly typed literals remain governed by the strict matrix.
  - A value that reaches a declared VM primitive with an incompatible runtime
    tag is rejected with `TypeMismatch` before storage. Stable public error-code
    mapping remains governed by `SPEC_GAP_VM_ERROR_MODEL_001`.
- Reason:
  - Type width alone is not sufficient for integer-to-floating conversion:
    binary32 cannot represent every `DINT`, and binary64 cannot represent every
    `LINT`. Requiring explicit conversion makes possible rounding visible in
    source while retaining the exact IEC-permitted widenings.

## 2026-07-14 - Malformed Structured Text parser recovery policy

- Area: Structured Text control-flow and expression parsing
- IEC context: IEC 61131-3 Ed.3 section 7.3.3.3 and Table 72 define the
  required `THEN`, `OF`, label colon, `:=`, `TO`, `DO`, and terminator tokens
  for selection and iteration statements; sections 7.3.3.4.2 through
  7.3.3.4.4 define the `FOR`, `WHILE`, and `REPEAT` forms. The standard defines
  valid syntax but does not prescribe an editor-oriented partial-tree recovery
  algorithm for malformed source.
- Decision:
  - Missing required control-flow tokens always produce a parse diagnostic and
    make the parse result unsuccessful. A retained partial syntax tree is for
    tooling recovery only and cannot make the malformed construct valid.
  - Recovery must advance over an offending token or stop at a known statement,
    block, POU, or end-of-file synchronization boundary; it must not retry the
    same token indefinitely.
  - A missing inner terminator stops before an outer terminator, reports the
    inner error, and leaves the outer boundary available to its owning
    construct. Statements following that outer construct remain parseable.
  - Missing POU and expression delimiters diagnose at the nearest bounded
    boundary. Expression nesting and recovery scans remain explicitly bounded.
  - A bounded expression-recovery scan treats commas and closing delimiters as
    top-level synchronization tokens only outside nested parentheses and
    brackets. Balanced nested delimiters do not hide the owning closer, while
    an unclosed nested bracket prevents a parenthesis from closing the outer
    construct and makes recovery stop before the next configured statement
    boundary.
- Reason:
  - Silent acceptance can turn malformed control flow into a different valid
    program, which is unsafe for both compilation and editor diagnostics.
  - Preserving a partial tree is useful to IDE features only when the parse
    remains visibly failed and recovery does not consume unrelated constructs.

## 2026-07-12 - Standard timer scan-step and lifecycle policy

- Area: TP, TON, TOF, and their LTIME variants
- IEC context: IEC 61131-3 Ed.3 section 6.6.3.5.5 requires Table 46 and Figure 15 timer behavior, supports TIME and LTIME variants, and states that the effect of changing `PT` during timing is implementer-specific. Restart retention is governed separately by section 6.5.6.2.
- Decision:
  - Timer inputs and outputs are observed at executed function-block call boundaries. The first call initializes the elapsed-time baseline and contributes zero elapsed time. No background or continuous-time transition is implied.
  - `PT` is sampled on every executed call while timing is active. Changing it immediately changes the active threshold; elapsed time is compared with the new non-negative value. After TOF expires, its `ET` holds the `PT` value used at expiry until the instance is rearmed.
  - Spelled out on 19 November 2026 in specification 08 §5, with worked examples and native tests, and unchanged: a call takes `ET` no further than its own `PT`; TP and TOF hold `ET` at the `PT` that ended their timing; TON times on while `IN` stays TRUE, so a larger `PT` after `Q` rose turns `Q` FALSE again until `ET`, which stood at the old `PT`, reaches the new one. Practice differs, as Table 46 NOTE allows: matiec's TON keeps `Q` and `ET` from the call that reached `PT` until `IN` falls, and RuSTy's compares the time since `IN` rose with the current `PT`. CODESYS's Standard library is closed source and its TON page does not describe a change of `PT`, so the owner's rule of 26 October 2026 (time as CODESYS and TwinCAT do) does not decide this case.
  - `PT <= T#0s` is treated as zero for TP, TON, and TOF.
  - A skipped or conditional call performs no state transition. On the next executed call, elapsed time is measured from the preceding executed call, so the skipped interval is included.
  - If the runtime clock does not advance or moves backward, that call contributes zero elapsed time and establishes the new clock baseline for the next call.
  - Warm and cold restart reinitialize non-retained timer instances, including `Q`, `ET`, edge state, and the elapsed-time baseline. An in-process restart preserves the runtime's current monotonic time and establishes each new timer and task baseline at that value; only construction of a new runtime starts a new zero-based time epoch. The first executed timer call after restart therefore contributes zero elapsed time without rewinding the runtime clock. Retained function-block instance storage is a separate runtime-retention concern and is neither asserted nor changed by this timer vertical.
  - A TP pulse is not cancelled by a sampled falling input. A new sampled FALSE-to-TRUE edge starts a new PT interval; the first timer proof keeps IN high through expiry and makes no retrigger or short-input assertion.
  - Superseded in part by 2026-10-30: the call that samples the starting edge returns ET = T#0s
    instead of the time since the previous call, and a FALSE-to-TRUE call while a TP pulse runs
    does not restart it.
  - TIME and LTIME variants use the same state transitions and clock source; `PT` and `ET` retain the variant's duration type.
- Reason:
  - Scan-boundary observation makes the IEC timing diagrams deterministic in a cyclic runtime while exposing implementation-owned boundaries explicitly.
  - The first proof vertical asserted Figure 15's basic TP/TON behavior and TOF post-expiry plateau. Later traces may assert the reviewed restart, clock-step, PT-change, and short-input decisions independently.

## 2026-07-13 - STRING and WSTRING binding-capacity policy

- Area: STRING/WSTRING assignment and POU parameter binding
- IEC context: IEC 61131-3 Ed.3 Table 10 defines declared string maxima, and section 6.6.1.2.2 makes the result of assigning a longer source string implementation-specific.
- Decision:
  - Ordinary assignment, `VAR_INPUT` copy-in, function result assignment, and `VAR_OUTPUT` copy-back truncate by Unicode scalar value to the receiving declaration's capacity.
  - ~~`VAR_IN_OUT` requires identical string family and identical effective capacity after alias and constant-expression resolution. Width-changing and bounded-to-unbounded `VAR_IN_OUT` bindings are rejected with diagnostic category `E205` rather than converted.~~
    SUPERSEDED 2026-10-28 (IEC_DEVIATIONS 2026-10-28): `VAR_IN_OUT` now requires the same string family only; capacities need not match (CODESYS parity, vendor `STRING(1)`-buffer-plus-size-argument idiom). Cross-family `VAR_IN_OUT` binding is still rejected with `E205`.
  - A rejected `VAR_IN_OUT` binding cannot mutate caller state.
  - Literal bounds and truncation count Unicode scalar values. The same rules apply to bounded `STRING[n]` and `WSTRING[n]`.
  - `STRING` and `WSTRING` are separate families. Cross-family assignment or
    parameter transfer requires an explicit standard conversion function.
  - Superseded in part by 2026-10-17: capacities, literal bounds and truncation
    count UTF-8 bytes (`STRING`) and UTF-16 code units (`WSTRING`), not Unicode
    scalar values, and a declaration without a length is `STRING[80]` or
    `WSTRING[80]`, so no string is unbounded.
- Reason:
  - Truncation preserves the product's established ordinary-assignment behavior while enforcing every receiving declaration's maximum.
  - ~~Exact-capacity `VAR_IN_OUT` avoids an implicit round trip that can change a caller even when the called POU performs no write.~~ The capacity-equality half of this decision predated the vendor-library evidence (CODESYS accepts the idiom; the downstream project's calls failed only under truST); superseded as recorded above.

## 2026-07-05 - Subrange runtime write enforcement

- Area: ST subrange data types and runtime writes
- IEC context: IEC 61131-3 Ed.3 §6.4.4.4.1 defines subrange values by inclusive lower/upper limits and treats values outside that range as errors; Table 11 defines user-defined subrange declarations.
- Decision:
  - Constant initializers outside the inclusive declared bounds are rejected at
    compile time.
  - Runtime writes into subrange-typed storage are checked against the declared bounds.
  - Out-of-range execution-time assignment, function/FB parameter copy-in, dynamic-reference writes, HMI/control writes, and retain reload surface a deterministic runtime error.
  - The runtime must not silently clamp, wrap, or store an out-of-range value.
  - A rejected write is not committed: the target retains the exact value it held before the attempted write.
  - A source with the wrong base type is rejected at compile time with `E203`.
    Crafted bytecode presenting the wrong runtime value tag is rejected with
    `TypeMismatch` before storage; stable public error-code mapping remains a
    separate contract.
- Reason:
  - Existing specs already describe subrange range violations as errors; Phase 11 proof showed the runtime currently stores out-of-range values silently.
  - A visible runtime error is safer and more auditable than silently changing the value.

## 2026-02-25 - LD deterministic network traversal

- Area: Ladder Diagram (LD) execution ordering
- IEC context: LD network scan/evaluation ordering requirements and deterministic scan-cycle behavior (IEC 61131-3 Ed.3, LD semantics and standard FB timing tables)
- Decision:
  - Networks are evaluated strictly by ascending `network.order`.
  - Within a network, node processing order is deterministic (`x`, then `y`, then `id`) after topology expansion.
  - Parallel branch merge power is resolved as logical OR over incoming branch legs.
- Reason:
  - Guarantees reproducible behavior across platforms and editor layout variance.

## 2026-02-25 - Invalid topology handling

- Superseded 26 October 2026: the TypeScript Ladder engine this entry described was removed. A Ladder
  program runs as its Structured Text companion (specification 17 §3, specification 25 §11.4), and
  the Rust check of the `.ladder.json` file (`trust-visual` `ladder::schema`) reports a malformed
  graph.

- Area: LD graph integrity
- IEC context: Implementations must provide deterministic behavior and reject malformed programs.
- Decision:
  - Ladder engine validates graph integrity before execution.
  - Unknown edge endpoints, disconnected nodes, and cycles are rejected with actionable diagnostics.
- Reason:
  - Prevents non-deterministic execution and hidden runtime faults.

## 2026-02-25 - Buffered write commit boundary

- Superseded 26 October 2026: the TypeScript Ladder engine this entry described was removed. A Ladder
  program runs as its Structured Text companion, so its writes take effect in rung order within
  the scan as Structured Text assignments do, and outputs reach the process image at the end of the
  scan (specification 10).

- Area: scan-cycle write semantics
- IEC context: PLC scan-cycle model (read -> evaluate -> update outputs)
- Decision:
  - Writes are buffered during network evaluation and committed only at end-of-scan.
- Reason:
  - Preserves scan determinism and avoids same-scan cascade side effects.

## 2026-02-27 - LD variable modeling policy (symbolic-first)

- Area: LD operand naming and address binding
- IEC context: IEC variable section/scope rules (Section 6.5.2.2, Figure 7) and LD operand usage in Section 8.2
- Decision:
  - The normative LD spec is symbolic-first: users SHOULD model LD with declared variables.
  - Direct addresses (`%I/%Q/%M`) remain allowed as an implementation form for hardware binding.
  - Local vs global separation follows IEC declarations (`VAR*`, `VAR_GLOBAL`, `VAR_EXTERNAL`) instead of editor-only heuristics.
- Reason:
  - Aligns LD with IEC declaration semantics and improves portability across targets.

## 2026-02-27 - Edition baseline and compatibility statement for LD

- Area: LD standard baseline
- IEC context: IEC 61131-3 Edition 3.0 (2013-02) superseding Edition 2 (2003)
- Decision:
  - Edition 3.0 is authoritative for LD conformance in this repository.
  - Core LD semantics are specified to remain compatible with common Edition 2 usage patterns.
- Reason:
  - Keeps a single normative baseline while avoiding unnecessary migration breakage for existing LD logic.

## 2026-04-11 - Mixed-width infix bitwise result typing

- Area: ST expression typing
- IEC context: IEC 61131-3 Ed.3 expression semantics allow `AND`/`OR`/`XOR`/`NOT` on bit strings, but mixed-width infix result typing is not stated concretely enough for interoperable implementation behavior.
- Decision:
  - Infix `AND`, `&`, `OR`, and `XOR` on `ANY_BIT` operands widen to the wider operand type.
  - Infix `NOT` preserves the operand type.
- Reason:
  - This keeps infix operators aligned with the existing standard-function `ANY_BIT` behavior and avoids divergent typing between `a AND b` and `AND(a, b)`.

## 2026-04-11 - `VAR_GLOBAL` inside `PROGRAM`

- Area: ST variable declarations
- IEC context: IEC 61131-3 Ed.3 Table 47 feature 8a and §6.5.2.2 permit `VAR_GLOBAL ... END_VAR` within a `PROGRAM`, and allow `VAR_EXTERNAL` to match the associated `program`, `configuration`, or `resource`.
- Decision:
  - truST accepts `VAR_GLOBAL ... END_VAR` inside `PROGRAM`.
  - `VAR_EXTERNAL` may link to a `PROGRAM`-scoped `VAR_GLOBAL`.
- Reason:
  - This aligns the implementation with the checked-in IEC interpretation used by the project and removes an internal contradiction between HIR/runtime behavior and the older variables spec table.

## 2026-04-11 - Duplicate global-name policy across file/program/configuration scope

- Area: ST global-variable naming
- IEC context: IEC 61131-3 Ed.3 does not give a repository-level collision policy for vendor-style file-scope GVLs mixed with `PROGRAM`/`CONFIGURATION` globals.
- Decision:
  - truST rejects duplicate global names within the same effective namespace, even when they are declared in different global-host scopes such as file-scope GVL, `PROGRAM`, `CONFIGURATION`, or `RESOURCE`.
- Reason:
  - Bare global access and `VAR_EXTERNAL` linkage become ambiguous if multiple globals with the same effective name coexist.
  - Rejecting duplicates matches the chosen vendor-parity direction more closely than silently preferring one declaration.

## 2026-07-05 - Unqualified variable warm-restart policy

- Area: runtime restart and retain behavior
- IEC context: IEC 61131-3 Ed.3 §6.5.6 / Figure 9 specifies warm-restart behavior for `RETAIN` and `NON_RETAIN`, while unqualified warm-restart initialization is implementation-specific.
- Decision:
  - truST preserves only `RETAIN` and `PERSISTENT` values across warm restart.
  - `NON_RETAIN` and unqualified variables are initialized from their declared/default initial values on warm restart.
  - Cold restart initializes `RETAIN`, `PERSISTENT`, `NON_RETAIN`, and unqualified variables.
- Reason:
  - This keeps warm-restart retention explicit in source and prevents unqualified variables from accidentally behaving as retained state.

## 2026-11-11 - Copy of a function block instance

- Area: ST assignment and output binding of function block and class instances
- IEC context: IEC 61131-3 Ed.3 §7.3.3.2.1 defines the assignment of a multi-element variable, an `ARRAY` or a `STRUCT`: "the elements of the variable A get the values of the elements of variable B". It does not say what an assignment of a function block or class instance copies, nor an output of such a type bound with `=>` (§6.6.1.4), although a structure may hold an instance (Table 11 feature 7a).
- Decision:
  - An assignment of a value that holds an instance (an instance, or a structure or an array that holds one) from a variable of its type, and an output of such a type bound with `=>`, give every variable of the target the value of the same variable of the source: its inputs, outputs and internal variables, the instances it holds, and a standard block's hidden state (a timer's start, an edge's previous input).
  - The target stays an instance of its own: a later call of either changes that one only, and a reference or an interface that named the source still names the source.
- Reason:
  - It applies §7.3.3.2.1's rule for multi-element variables to the variables of an instance, and it is what CODESYS does, which copies an instance's memory: e!COCKPIT builds WAGO's `fbDevice(oStatus => fbResult)` without a message (contributor issue #451).

## 2026-11-11 - Two base interfaces with prototypes of one name

- Area: ST interface inheritance
- IEC context: IEC 61131-3 Ed.3 §6.6.6.6 lets an interface extend several base interfaces and inherit all their method prototypes, and §6.6.6.6.2 makes it an error only for an interface to declare a prototype with the name of one of its bases' prototypes. It does not say what an interface gives when two of its bases each have a prototype of one name. Figure 19 shows the common case, a class implementing `A1, A2`, which both extend `A`, with one method `ma`.
- Decision:
  - Prototypes of one name with the same signature, from one common base or from two bases, are one prototype of the derived interface, which an implementing function block or class implements with one method.
  - Prototypes of one name with different signatures make the derived interface an error (E208).
- Reason:
  - No method can match two different signatures, so every implementation of such an interface would fail, and a call through a value of one base would pass arguments that the method does not take. Reporting it at the interface names the cause once, where it is written.

## 2026-11-20 - Direct variables that share storage

- Area: located variables (`AT`) and `VAR_CONFIG`
- IEC context: IEC 61131-3 Ed.3 §6.5.5 (Table 16) defines direct variables by area, size and address, and does not say whether two of them may take storage that overlaps, as `%IX0.0` inside `%IW0` does.
- Decision:
  - Overlapping located declarations stay legal. truST warns about them (W017, specification 28 §11), on each declaration, unless the two are the same item (the same area, offset and size).
  - A flat address is a byte offset of its area (specification 11 §6.4), so `%IW0` and `%IW1` share byte 1.
  - They hold one value in the bits that they share (specification 03 §5): a write of one is read in the others by the next statement. Until this was added (checklist G947) each kept its own value until the end of the scan, and the one declared last decided the output.
- Reason:
  - Writing one changes the other, which examples did by mistake (checklist G235), while a status word read whole and by its bits can be meant. CODESYS Static Analysis reports the same case as "Overlapping memory areas" (rule SA0028) and does not refuse it.

## 2026-11-28 - INTERNAL elements of a namespace

- Area: namespaces (`NAMESPACE`), access specifier `INTERNAL`
- IEC context: IEC 61131-3 Ed.3 §6.9.2 says that a namespace's elements, "user-defined data types - using keyword TYPE, functions, programs, function block types and their variables and methods, classes and their variables and methods, interfaces, namespaces", may each be followed by the access specifier `INTERNAL` "for an access only within the namespace itself", and its Examples 1 and 2 write `FUNCTION INTERNAL TimeTick: DWORD` and `CLASS INTERNAL B`. Annex A's grammar has `INTERNAL` only in `Namespace_Decl` and in `Access_Spec`, which members take, so it does not admit those examples. The text does not say where the specifier stands beside `FINAL` or `ABSTRACT`, what it means in a `TYPE` block of several types, or whether a namespace nested in the declaring one is "within" it.
- Decision:
  - The text and the examples hold: `INTERNAL` follows the keyword of a `TYPE`, `FUNCTION`, `FUNCTION_BLOCK`, `PROGRAM`, `CLASS` or `INTERFACE` declaration of a namespace, before `FINAL` or `ABSTRACT`.
  - `TYPE INTERNAL` makes every type of its block INTERNAL.
  - An INTERNAL element is named only inside its exact declaring namespace, as an INTERNAL member is (specification 04): a call, a reference to it by name through `USING`, or a declaration of a variable of its type outside that namespace, a nested one included, is an error.
  - `INTERNAL` on an element outside any namespace is an error, since there is no namespace to limit it to.
- Reason:
  - The examples are the standard's own use of the feature, and its grammar would refuse its own Example 1. One rule for elements and members, the exact declaring namespace, keeps a nested namespace from reaching what its parent kept to itself, which is the conservative reading of "within the namespace itself".

## 2026-11-28 - The parent of an INTERNAL namespace

- Area: namespaces (`NAMESPACE INTERNAL`)
- IEC context: IEC 61131-3 Ed.3 Figure 29 ("Accessibility using namespaces (Rules)") gives, for a namespace with the specifier `INTERNAL`, separate columns for access from "All Namespaces except parent namespace" and from the "Parent namespace": a `PUBLIC` element is reached from the parent and from inside the namespace, and from no other namespace; an `INTERNAL` element only from inside. truST had reached an `INTERNAL` namespace's elements only from inside it, which refused the parent's access that the figure allows; the figure does not say whether a namespace nested in the parent counts as the parent.
- Decision:
  - An `INTERNAL` namespace's elements are reached from inside it and from its exact parent namespace, the global namespace for one at the top, and from no other namespace: a namespace nested in the parent beside it is not the parent.
  - Completion offers what an `INTERNAL` namespace holds where code may name it, the parent included.
- Reason:
  - The figure is the standard's rule, and its separate column for the parent says that an `INTERNAL` namespace is internal to its parent, as a nested module that only its owner uses. Keeping a sibling out follows the figure's "All Namespaces except parent namespace" column literally.

## 2026-12-03 - Unique names along a base chain

- Area: class and function block inheritance (`EXTENDS`): the names of the derived type's
  variables, methods and properties
- IEC context:
  - For a class, IEC 61131-3 Ed.3 §6.6.5.5.5 item 1 makes an error of a variable "with the name of
    a variable already contained in its base class, whether defined there or inherited", and adds
    "This rule does not apply on PRIVATE variables"; item 2 makes an error of "a method with the
    name of a variable already contained in its base class", without the exception.
  - For a function block, §6.6.7.2.9 item 3 says that "The names of the variables in the base and
    the derived function blocks shall be unique", without the exception, and §6.6.7.2.8 that "The
    inheritance of function block is like the inheritance of classes".
  - The standard has no properties; truST's are the CODESYS kind (specification 04).
- Decision:
  - A derived function block may not declare a variable named like a variable of its base chain,
    whatever that variable's access specifier, nor a method or property named like one
    (specification 04, rule 6 of section 3).
  - A derived class may not either (rule 6 of section 5), with item 1's exception: a derived
    class's variable may take the name of a `PRIVATE` variable of the base chain. A method or
    property may not.
  - "Contained in its base class" covers each variable of the base chain, whether the derived type
    inherits it or not: an `INTERNAL` variable of a base in another namespace reserves its name.
  - A property counts as its `GET` and `SET` methods, so item 2 applies to it. A variable may not
    be named like a property of the base chain either; a derived class's variable may take a
    `PRIVATE` property's name, as it may a `PRIVATE` variable's.
  - Item 3's "variables" include a base's `VAR_TEMP` variables under the IEC rules; the CODESYS
    profile leaves their names free (`docs/IEC_DEVIATIONS.md` DEV-063).
- Reason:
  - Each rule is read as written: item 1's exception is for a class's variables, and neither item 2
    nor §6.6.7.2.9 item 3 has one. §6.6.7.2.8 describes how function blocks inherit; it does not
    lift item 3's rule, which is the one written for them. CODESYS refuses every repeated variable
    name in a block and its base except a `VAR_TEMP` one (compiler error C0097, "Duplicate
    definition of variable").
  - An `INTERNAL` variable is named as `instance.name` inside its namespace, so a derived variable
    of that name would give the access two meanings there; item 1 exempts only `PRIVATE`.
  - A property is read and written as `instance.name`, as a variable is, so a variable of the same
    name would give that access two meanings.
- Until 3 December 2026 a function block got none of these checks, and a class accepted a method
  or property named like a `PRIVATE` base variable.

## 2026-12-04 - The declaration a type name names

- Area: namespaces (`NAMESPACE`, `USING`), type names
- IEC context: IEC 61131-3 Ed.3 §6.9.1 puts a namespace's members "in the local scope of the namespace" and makes "all standard functions and function blocks" elements of the global namespace. §6.9.3 lets code inside a namespace name its elements without qualification. §6.9.4 lets a `USING` directive follow the name of a namespace or a POU, or stand in the global namespace: in its Example 1 a block of `Infeed` with `USING Standard.Timers;` declares `Ton1 : TON`, and Table 66, feature 1, does the same in the global namespace. The NOTE of Table 65 makes the declarations of one namespace in several files one namespace. The standard does not say which declaration a name names when a scope's own declarations, its `USING` directives, the enclosing scopes and the standard blocks offer several.
- Decision:
  - A one-part type name names its nearest declaration: from the scope that names it outward, each scope's own declarations of the name, then those that the scope's `USING` directives bring in (specification 04 §9, rule 5).
  - Every file of the project counts alike, so the result does not depend on how the files split the project.
  - Two different declarations that one scope's directives bring in make the name ambiguous, an error, even when an outer scope declares the name.
  - The standard function blocks come after every scope, so a `USING` in the global namespace brings in a block named like a standard one before the standard block.
- Reason:
  - Example 1's `TON` names `Standard.Timers.TON` only if the block's own directive comes before the standard `TON` of the global namespace, and Table 66, feature 1, means the same in the global namespace only if the standard blocks come after its directives, as a language's built-in names come after a module's imports in Python.
  - C# orders the lookup the same way (ECMA-334, namespace and type names): each namespace's own types, from any file, before the types its `using` directives import, then the enclosing namespace, and two imported types of the name are an error rather than a choice. A choice could be silently wrong, while an error is fixed by qualifying the name.

## 2026-12-06 - Where a file's USING directives apply

- Area: namespaces (`USING`)
- IEC context: IEC 61131-3 Ed.3 §6.9.4 lets a `USING` directive follow the name of a namespace or a POU, or stand in the global namespace, and says that it "enables the use of the language elements contained in the specified namespaces immediately in the enclosing namespace resp. POU. The enclosing namespace might be the global namespace, too." Annex A puts the directives first: `Namespace_Decl` has them after the namespace's name, before its elements, and `POU_Decl` has them before its declarations. The standard has no source files, so it does not say whether a file is one `POU_Decl`, nor what a directive that a file holds after a declaration applies to.
- Decision:
  - A namespace's directives follow its name; a directive after a declaration of the namespace is a syntax error (specification 04 §9, rule 2).
  - A file's directives apply to every declaration of the file, wherever they are written, so a directive that a file holds after a declaration is accepted and applies to that declaration too, in the file itself as in every file that reads one of its types (rule 5).
- Reason:
  - §6.9.4 makes a directive enable its namespaces in the enclosing namespace, the whole of it, not in the declarations that follow it. The compiler, the constant expressions and the reading of a type from another file (checklist G440) already apply each block's directives to the whole block.
  - Refusing a file's late directive would refuse a form that truST's own tests use in dozens of places: a file declares a namespace, then says `USING` for it, then declares the program that uses it. Such a file reads the same under the decision.
  - C# applies a compilation unit's `using` directives to the whole unit (ECMA-334), though it requires them first; Rust's `use` and ECMAScript's `import` apply to their whole module wherever they are written.
- Until 6 December 2026 (checklist G461), the checks of the file itself applied such a directive only to some of the declarations before it: a structure's base before it could not be resolved, and a variable of a type named like a standard block, `TON`, before it named the standard block, while the compiler and another file that used one of the file's types read the directive.

## 2026-12-13 - Constants of a structure type

- Area: `CONSTANT` declarations of a structure, a union or an array of either, and the constant
  expressions that name them (specification 03 §3, the constant qualifier; specification 44 §6.7)
- IEC context: IEC 61131-3 Ed.3 §6.5.2.1 (Figure 7) qualifies any variable section `CONSTANT` and
  excludes only function block instances from it; §6.5.4 and Table 14 feature 4 declare and
  initialize constants; a structure is initialized by its members' values (§6.4.4.6, Table 11);
  and §6.6.1.2.4 says that a constant expression "consists of a defined combination of operands
  like literals, constant variables, enumerated values and operators" and "yields one value which
  may be multi-valued". The standard does not say whether a member or an element of a structured
  constant is itself an operand of a constant expression where a value is needed before the
  program runs, such as an array's bound (§6.4.4.5) or a subrange's limits (§6.4.4.4).
- Decision:
  - A constant may be of a structure, a union, or an array of either; it is read-only storage
    that starts at its initial value, which other initial values may name, as specification 03 §3
    and specification 44 §6.7 describe.
  - Such a constant has no value at compile time: its members are not operands of the constant
    expressions that an array's bounds, a subrange's limits, a string's length, a `CASE` label or
    an elementary initial value need. The editor and the build refuse them there alike.
- Reason:
  - "Multi-valued" names the value of a whole structured constant, which is what an initial
    value of a structured variable takes; a bound, a limit or a length needs one integer, which
    the standard describes as a literal or a constant expression (§6.4.4.4, §6.4.4.5.1) without
    naming members of constants among its operands.
  - Compile-time values are folded into the generated code; a structure's value stays one value in
    the program's storage, so every reader sees the same, read-only, starting value.
  - The vendors fold only scalar constants. CODESYS's help on arrays says that "the index limits
    are integers", and its compile option "Replace constants" loads "every scalar constant (not
    for STRING, ARRAY, or structures)"; its attribute `const_replaced` "has an effect for
    variables of scalar types only, but not for compound types like arrays and structures".
    TwinCAT's arrays of fixed length take scalar `VAR CONSTANT` values as bounds. Neither names
    a member of a structured constant as a bound.

## 2026-12-22 - Unsigned integers widen to wider signed integers and to reals

- Area: Implicit conversion and common types (specification 02 §5; specification 05, Rule 6)
- IEC context: IEC 61131-3 Ed.3 §6.6.1.6 lets an implicit conversion "keep the value and accuracy
  of the data types". Figure 11 marks as implicit, besides the conversions within each family,
  `USINT` to `INT`, `DINT` and `LINT`, `UINT` to `DINT` and `LINT`, `UDINT` to `LINT`, `USINT` and
  `UINT` to `REAL`, and `USINT`, `UINT` and `UDINT` to `LREAL`; Figure 12 draws the same arrows.
- Decision:
  - The matrix of the decision of 2026-07-15 takes these conversions in. `count : LINT :=
    size : UDINT` needs no conversion function, and an operator or an overloaded function of a
    `UINT` and a `DINT` works in `DINT`.
  - Two integers whose types are of one width, or a signed one and a wider unsigned one, still have
    no common type.
- Reason:
  - Every value of the source type is a value of the target type, which is the condition of
    §6.6.1.6. The matrix had left these pairs out, so that truST refused programs that the
    standard calls valid.

## 2026-12-24 - Which declarations take an address

- Area: located variables (`AT`)
- IEC context: IEC 61131-3 Ed.3 §6.5.5.3 lets a variable of every section of Table 13 be declared `AT` a directly represented variable, and has an implementer who does not support it in a section say so. Annex A admits a complete address only for a global and for a variable of a program's `VAR`, and an incomplete one (`%Q*`) also in a function block and a class. The text does not say what an address means where a declaration has no storage of its own, or none that lasts longer than a call.
- Decision (specification 03 §5, "Symbolic Mapping with AT"):
  - Taken: `VAR_GLOBAL`; `VAR`, `VAR_INPUT`, `VAR_OUTPUT` and `VAR_STAT` of a program, a function block and a class, as far as each has the section; `VAR_STAT` of a function and a method; the components of a structure or a union. The variable lies at the address in every instance and in every variable of the type.
  - Taken with the storage that the address is: `VAR` of a function and a method, and `VAR_TEMP`. The variable is the one at the address, for all calls.
  - Refused: `VAR_EXTERNAL`, `VAR_IN_OUT`, and the inputs and outputs of a function and a method.
- Reason:
  - Until this was decided truST built all of them and gave most of them no address: an output that a function block declares was dead when the block was a global, an element of an array, a component of a structure or derived from the block that declares it, and so was one of a function.
  - CODESYS takes `AT` for local and global variables, not for the input and output variables of its POUs, and says that all instances of a function block with such a variable use the same memory.
  - A section that is refused names a variable that is declared elsewhere, whose own declaration gives the address, or takes its value from the call, which leaves nothing at an address.
