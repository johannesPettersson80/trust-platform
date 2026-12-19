# Program Organization Unit Declarations

IEC 61131-3 Edition 3.0 (2013) - Section 6.6

This specification defines POU declarations for trust-hir.

## 1. Overview

Program Organization Units (POUs) are the building blocks of IEC 61131-3 programs:

| POU Type | Keyword | Instances | State | Return Value |
|----------|---------|-----------|-------|--------------|
| Function | `FUNCTION` | N/A (call) | No | Optional |
| Function Block | `FUNCTION_BLOCK` | Yes | Yes | Via outputs |
| Program | `PROGRAM` | Yes | Yes | Via outputs |
| Class | `CLASS` | Yes | Yes | N/A |
| Interface | `INTERFACE` | N/A | N/A | N/A |
| Method | `METHOD` | N/A | No | Optional |

### Parser acceptance contract

The parser accepts an empty source buffer without parse diagnostics. This
editor-oriented acceptance does not claim a syntax-tree shape or that an empty
project is runnable.

The canonical minimal `PROGRAM name END_PROGRAM` form and a
`FUNCTION_BLOCK` containing a complete `VAR_INPUT ... END_VAR` section and no
body statements parse successfully when their required names and matching
terminators are present. Semantic declaration and project validation remain
separate.

For a POU with top-level executable statements, the parser preserves those
statements under one `StmtList` child of the owning POU. Nested methods,
properties, and actions own their own bodies; their statements are not folded
into the enclosing function-block statement list.

### Implementation Extension: Test POUs

truST accepts `TEST_PROGRAM` and `TEST_FUNCTION_BLOCK` as documented
test-oriented, non-IEC declaration forms.

```
TEST_PROGRAM name
  ...
END_TEST_PROGRAM

TEST_FUNCTION_BLOCK name
  ...
END_TEST_FUNCTION_BLOCK
```

Current parser/HIR behavior:
- `TEST_PROGRAM` is parsed with PROGRAM structure and collected as `SymbolKind::Program`.
- `TEST_FUNCTION_BLOCK` is parsed with FUNCTION_BLOCK structure and collected as `SymbolKind::FunctionBlock`.
- An ordinary `PROGRAM` whose declaration carries `{attribute 'test'}` is parsed and collected as
  any `PROGRAM`, and is a test program as a `TEST_PROGRAM` is: the form a CODESYS project can
  hold (specification 22, "Test POU discovery").
- Mismatched end markers produce actionable diagnostics (`expected END_TEST_PROGRAM` / `expected END_TEST_FUNCTION_BLOCK`).
- End-of-file before the matching test-POU terminator produces the same
  actionable required-terminator diagnostic; an unterminated `TEST_PROGRAM`
  reports `expected END_TEST_PROGRAM`.

## 2. FUNCTION Declaration (Table 19, Section 6.6.2)

### Syntax

```
FUNCTION function_name : return_type
  // Variable declarations
  VAR_INPUT ... END_VAR
  VAR_OUTPUT ... END_VAR
  VAR_IN_OUT ... END_VAR
  VAR_EXTERNAL ... END_VAR
  VAR_EXTERNAL CONSTANT ... END_VAR
  VAR ... END_VAR
  VAR_TEMP ... END_VAR
  // Statements
END_FUNCTION
```

### Examples

```
// Function with return value
FUNCTION Square : INT
VAR_INPUT
  X: INT;
END_VAR
  Square := X * X;
END_FUNCTION

// Function without return value (procedure-like)
FUNCTION LogMessage
VAR_INPUT
  Message: STRING;
END_VAR
  // Implementation
END_FUNCTION
```

### Rules (Section 6.6.1.2)

1. **No state retention**: Variables in VAR/VAR_TEMP are re-initialized each call (VAR and VAR_TEMP are equivalent in functions/methods)
2. **Return value**: Assigned through the IEC function-name result variable or
   through the truST value-bearing RETURN extension recorded as `DEV-022`.
   The IEC profile requires the assignment (`E206`); IEC 61131-3 Ed.3 §6.6.2.2
   does not, so this is truST's own rule. It does not apply to an `ABSTRACT`
   method, which has no implementation to assign its result in: the classes
   and function blocks that derive from its owner implement it (§6.6.5.8.3),
   and a call on an instance reaches the implementation of the instance's own
   class or block. Under the CODESYS profiles a function
   or method whose body leaves its result unassigned, or reaches a bare `RETURN`
   before assigning it, returns the default value of its result type, without a
   diagnostic, as CODESYS does with the methods it scaffolds.
3. **VAR_IN_OUT and VAR_EXTERNAL**: May be modified inside the function; VAR_EXTERNAL CONSTANT shall not be modified
4. **CONSTANT restriction**: Function block instances shall not be declared in variable sections with CONSTANT qualifier
5. **Return type**: the declared type names a data type of specification 02.
   The IEC dialect rejects a `VOID` return declaration (`E207`): IEC 61131-3
   knows no `VOID` data type. Under the CODESYS profile (`DEV-043` in
   `docs/IEC_DEVIATIONS.md`) `FUNCTION name : VOID` declares a function
   without a result: the function carries no return slot, a call captures no
   result, the body may exit early with a value-less `RETURN;`, and a
   `RETURN` with a value stays `E207`.

### POU initializer contract

The variable-initialization rules in IEC 61131-3 Ed.3 §6.5.1.3 and Annex A
apply independently of POU declaration order:

- function and method inputs, outputs, ordinary locals, temporary locals, and
  static locals may carry compatible literal or constant-expression
  initializers;
- function and method ordinary and temporary locals, plus outputs, are
  reinitialized for every call;
- function and method static locals are initialized once and persist, with
  method static storage isolated by receiver;
- function-block inputs, outputs, ordinary variables, and static variables are
  initialized with their instance, while temporary variables are initialized
  for each invocation;
- program inputs, outputs, ordinary variables, and static variables are
  initialized with their program instance, while temporary variables are
  initialized for each cycle; and
- in-out and external declarations do not accept initializers.

Every accepted initializer is resolved from the declaration site's complete
constant graph before POU storage is exposed. Textual section order and project
source order do not change the selected constant, but lexical POU scope,
namespace qualification, and `USING` ambiguity remain binding. Detailed
eligibility, omitted-input, output-copy, and failure rules are specified in
`03-variables.md`; runtime materialization is specified in
`10-runtime-semantics.md` §7.9.

### Variable-section legality

IEC 61131-3 Ed.3 Table 19 and the Annex A function production permit
`VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT`, `VAR_EXTERNAL`, `VAR`, and
`VAR_TEMP` in a function. A method has the same variable-section set under the
Annex A method production. truST additionally accepts `VAR_STAT` in both as
the documented persistent-static extension. A method also accepts CODESYS's
`VAR_INST`, which is the method's `VAR_STAT` under CODESYS's name: one variable
per instance and method, kept between calls, initialized with the instance,
reachable only inside the method, with `VAR_STAT`'s qualifiers. A `VAR_INST`
section anywhere else, in a function, a body or an interface, is refused
(E202), as CODESYS allows it only in a method.

Neither owner accepts `VAR_GLOBAL`, `VAR_ACCESS`, or `VAR_CONFIG`. Encountering
one of those sections rejects the complete function or method declaration;
the compiler must not silently discard the section and return a partial POU.

Variable-section ownership and qualifier placement are independent closed
checks. The matrix in `03-variables.md` permits `CONSTANT` on each legal
function/method storage section, but permits restart policy only on truST
`VAR_STAT`; ordinary variables and parameters are reinitialized per call and
cannot own `RETAIN`, `NON_RETAIN`, or `PERSISTENT`. A qualifier never makes an
otherwise forbidden section legal.

### Function Call (Section 6.6.1.7)

| No. | Call Type | Example |
|-----|-----------|---------|
| 1 | Formal call | `Y := Square(X := 5);` |
| 2 | Non-formal call | `Y := Square(5);` |
| 3 | Procedure call | `LogMessage('Hello');` |

IEC 61131-3 Ed.3 section 6.6.1.4.2 defines formal and non-formal parameter
lists as separate call forms. truST also accepts a mixed convenience form when
all positional arguments precede all formal arguments, for example
`Add(1, b := 2)`. This is the intentional extension recorded as
[`DEV-018`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md#2026-07-26---mixed-positional-prefix-and-formal-suffix-calls);
portable source should use one IEC call form throughout.

### EN/ENO Mechanism (Section 6.6.1.6)

`EN` and `ENO` are optional parameters on FUNCTION/FUNCTION_BLOCK declarations and calls:

- `EN`: `BOOL` input with an effective default of `TRUE`
- `ENO`: `BOOL` output initialized to `TRUE` for an enabled call

| EN | Execution | ENO |
|----|-----------|-----|
| FALSE | No other actual or writable target is evaluated; POU body is not executed | FALSE |
| TRUE | POU body executes normally | TRUE unless the POU sets it FALSE |
| TRUE | POU body encounters an execution error | FALSE; call transfer is not committed |

`EN` and `ENO` are execution-control parameters, not ordinary positional
parameters. They may be connected only by name. `EN` uses `:=`; `ENO` uses
`=>`. A POU has them only when it declares them, `EN : BOOL` among its inputs
and `ENO : BOOL` among its outputs, as `SafeDiv` below (IEC 61131-3 Ed.3
§6.6.1.5 lets the user provide them). A call that connects one its POU does not
declare is refused, and the refusal names that declaration. The standard
functions and function blocks declare neither (Table 18, note b, lets an
implementation leave them out), so `LIMIT(EN := cond, IN := x, MN := 0, MX := 5)`
is refused; an `IF` statement guards such a call (`docs/IEC_DECISIONS.md`,
2026-11-19). `EN` is evaluated before every other actual even if written later in the
formal list. A false value short-circuits evaluation and binding of every other
actual. The only caller write made by the skipped call is `FALSE` to a
connected `ENO` target. A skipped function or value-returning method produces
its declared type default; a skipped function block or void method preserves
its instance state.

For an enabled call, `ENO` is set to `TRUE` before the body and may be assigned
only inside that POU. A normally returning body commits its result and connected
outputs even when it explicitly leaves `ENO` false. A runtime execution error
reports the error and commits no result/output/in-out/instance-state transfer.
`REF(EN)` and `REF(ENO)` are invalid. These implementer-specific choices are
recorded in
[`IEC_DECISIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DECISIONS.md#2026-07-30---pou-call-evaluation-execution-control-and-output-transfer).

```
FUNCTION SafeDiv : REAL
VAR_INPUT
  EN: BOOL := TRUE;
  Num, Den: REAL;
END_VAR
VAR_OUTPUT
  ENO: BOOL;
END_VAR
  IF Den = 0.0 THEN
    ENO := FALSE;
    SafeDiv := 0.0;
  ELSE
    SafeDiv := Num / Den;
  END_IF;
END_FUNCTION

Result := SafeDiv(EN := Cond, Num := A, Den := B, ENO => Valid);
```

### Return Value (Table 20)

```
FUNCTION Max : INT
VAR_INPUT
  A, B: INT;
END_VAR
  IF A > B THEN
    Max := A;     // Assign to function name
  ELSE
    Max := B;
  END_IF;
END_FUNCTION
```

Or using RETURN:

```
FUNCTION Max : INT
VAR_INPUT
  A, B: INT;
END_VAR
  IF A > B THEN
    RETURN A;
  ELSE
    RETURN B;
  END_IF;
END_FUNCTION
```

## 3. FUNCTION_BLOCK Declaration (Table 40, Section 6.6.3)

### Syntax

```
FUNCTION_BLOCK fb_name
  // Variable declarations
  VAR_INPUT ... END_VAR
  VAR_OUTPUT ... END_VAR
  VAR_IN_OUT ... END_VAR
  VAR ... END_VAR
  VAR_TEMP ... END_VAR
  VAR_EXTERNAL ... END_VAR
  // Methods (optional)
  METHOD ... END_METHOD
  // Statements
END_FUNCTION_BLOCK
```

### Example

```
FUNCTION_BLOCK Counter
VAR_INPUT
  Reset: BOOL;
  CountUp: BOOL R_EDGE;
END_VAR
VAR_OUTPUT
  Count: INT;
  Overflow: BOOL;
END_VAR
VAR
  InternalCount: INT := 0;
END_VAR

IF Reset THEN
  InternalCount := 0;
ELSIF CountUp THEN
  IF InternalCount < 32767 THEN
    InternalCount := InternalCount + 1;
  ELSE
    Overflow := TRUE;
  END_IF;
END_IF;
Count := InternalCount;
END_FUNCTION_BLOCK
```

### Rules

1. **State retention**: Internal variables persist across calls
2. **Instantiation required**: Must be declared as instance to use
3. **Instance isolation**: Each instance has independent state
4. **Can contain methods**: OOP-style methods allowed
5. **Can inherit**: Using EXTENDS (if supported)
6. **EXTENDS targets**: Function blocks may EXTENDS a FUNCTION_BLOCK or CLASS; extending an INTERFACE is invalid (Table 40, IEC 61131-3 Ed.3 §6.6.3.4)
    - **Inherited parameters**: a derived function block inherits its base's input,
      output and in-out variables (IEC 61131-3 Ed.3 §6.6.5.3), so a call of the derived
      block binds them like its own, for example `Block(Value := 7, Gain := 3,
      Result => R)` where `Gain` and `Result` are declared in the base. The base's
      parameters come first in positional order, then the derived block's, each in
      declaration order; under the CODESYS profile the positional association covers
      the input and in-out formals only, and an output formal binds only by name
      with `=>` ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md) DEV-044).
    - A base in a namespace is written qualified (`EXTENDS Lib.Base`) or found
      through `USING`; both give the same inheritance (IEC 61131-3 Ed.3 Tables 64–66),
      wherever the derived block is used (rule 8 of "USING Directive").
    - Calling a derived function block runs only its own body; the base's body does not
      run.
    - **Inherited names** (IEC 61131-3 Ed.3 §6.6.7.2.9 item 3: "The names of the variables in
      the base and the derived function blocks shall be unique", and §6.6.5.5.5 item 2, which
      §6.6.7.2.8 extends to function blocks: their inheritance "is like the inheritance of
      classes"). A derived function block may not declare a variable, in any section, named
      like a variable of its base chain, whatever that variable's access specifier, nor a
      method or property named like one; the names compare without case. The base chain's
      variables are those of each block or class above it, whether the derived block inherits
      them or not, so a `PRIVATE` variable, and an `INTERNAL` variable of a base in another
      namespace, reserve their names ([`IEC_DECISIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DECISIONS.md), "Unique names along a base chain"). Under a
      CODESYS `vendor_profile` (specification 14) a base's `VAR_TEMP` leaves its name free, and
      the derived block's own variable of that name hides it ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md) DEV-063). Each such
      declaration is an error (`E202`) at the derived block's member.
7. **Can implement interfaces**: A function block declaration may use
   `IMPLEMENTS` with one or more interface names; the parser preserves the
   complete ordered interface list for semantic validation (IEC 61131-3 Ed.3
   §6.6.7.1, Table 52).
8. **Who assigns an input**: the caller assigns a function block's input, in
   the call or separately before it (`fbInst.input := value`; IEC 61131-3 Ed.3
   Figure 13 rule 2b). Under the IEC rules the block's own body does not assign
   its input (rule 2a). Under a CODESYS `vendor_profile` (specification 14) the
   body of a function block or program may assign its own `VAR_INPUT` members
   between calls, as CODESYS does ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md) DEV-029).
   Function and method parameters remain call-local and read-only under both,
   and pointer/reference input slots stay read-only per the truST
   indirect-write policy (`02-data-types.md` section 4.4). Assignments through
   an input-parameter slot (`fbInput.field := value` where `fbInput` is a
   `VAR_INPUT` function-block instance) remain rejected.
9. **Default access of a function block's members**: under the IEC rules
   plain `VAR`, `VAR_STAT`, methods, and properties of a function block without
   an access specifier are PROTECTED: reachable inside the block and the blocks
   derived from it, not through an instance from outside (IEC 61131-3 Ed.3
   §6.6.3.2 item 11 makes them private; §6.6.5.9-6.6.5.10). Under a CODESYS
   `vendor_profile` they are PUBLIC and reachable through the instance name
   (`fbInst.member`), as CODESYS does ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md) DEV-028); an explicit access
   specifier keeps its meaning, and `VAR_IN_OUT`, `VAR_TEMP`, and
   `VAR_EXTERNAL` members stay restricted because they only mean something
   inside the POU. CLASS members keep the PROTECTED default under both rules.
10. **FINAL, ABSTRACT and overrides**: a function block's inheritance "is like
    the inheritance of classes" (IEC 61131-3 Ed.3 §6.6.7.2.8), so a block's
    methods follow a class's override rules (§6.6.5.5.3-§6.6.5.5.5,
    §6.6.7.2.10-§6.6.7.2.11; section 7, "Method Modifiers"). Each breach is an
    error (`E202`) at the method, or at the `EXTENDS` clause for a base:
    - a method that overrides an inherited method writes `OVERRIDE` after its
      access specifier (`METHOD PUBLIC OVERRIDE Run`), keeps the inherited
      method's signature and repeats its access specifier; it may add `FINAL`.
      An inherited `PRIVATE` method, or an `INTERNAL` one of a base in another
      namespace, is not inherited, so a method of its name is a new method;
    - `OVERRIDE` on a method that overrides none is an error (§6.6.5.5.5 item 4);
    - a `FINAL` method is not overridden, and a `FINAL` function block is no
      base: "A function block with the specifier FINAL cannot be a base function
      block" (§6.6.7.2.11);
    - `ABSTRACT`: the standard leaves an abstract block's features to the
      implementer (§6.6.7.5), and truST gives it those of an abstract class
      (§6.6.5.8), as CODESYS does. An `ABSTRACT` function block cannot be
      instantiated, also not as an array's element, a structure's member or a
      result (section 5, rule 7); it may be the type of an input or in-out parameter,
      or the target type of a reference or pointer. An `ABSTRACT` method is declared
      only in an `ABSTRACT` block, without `OVERRIDE` or `FINAL`, and a block
      that is not `ABSTRACT` implements every `ABSTRACT` method it inherits
      (`E208` at the block's name). Unlike an abstract class, an abstract block
      need not declare an abstract method: it may implement every method and be
      a base that is not instantiated, as `FB_Device` in `libraries/plant` is;
    - an `ABSTRACT` method "is abstract" (Table 48, row 8): it has no
      implementation, and the classes and blocks that derive from its owner
      implement it (§6.6.5.8.3). Its body therefore holds no statement, an
      empty statement (`;`) and comments being none, and no call through
      `SUPER` or `SUPER^` reaches it, as `SUPER` "offers access to methods of
      the base class implementation" by static name binding (§6.6.5.7.3): an
      error (`E202`) at the statements or at the method's name, in a class as
      in a block.

    Under a CODESYS `vendor_profile` (specification 14) a block's method
    overrides an inherited method of the same name without `OVERRIDE`, as
    CODESYS has no such keyword ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md) DEV-064); the other rules
    hold, so it keeps the inherited signature and access specifier. There
    `FB_init` and `FB_exit` override nothing, since each part of an instance
    runs its own (specification 10 §4.8), and a derived `FB_init` may add inputs
    to its base's. A class keeps the `OVERRIDE` rule under every profile.

Table 40 permits input, output, in-out, external, ordinary, and temporary
sections. truST also accepts `VAR_STAT` as ordinary persistent instance
storage. A function block rejects `VAR_GLOBAL`, `VAR_ACCESS`, and
`VAR_CONFIG`; those owners belong to program/configuration assembly and cannot
be ignored inside the function-block declaration.

Function-block ordinary/static variables, inputs, and outputs may own one
restart policy. In-outs, temporaries, and external aliases may not. The same
sections may be `CONSTANT` where allowed by `03-variables.md`, but a constant
section cannot also declare a restart policy.

Table 40 edge-qualified `BOOL` inputs are a function-block-body surface, not
ordinary parameters visible to methods. Each `R_EDGE` or `F_EDGE` declaration
creates independent hidden trigger state and exposes its one-invocation pulse
to the body. The complete declaration, qualifier, restart, and rejection
contract is in `03-variables.md`.

### Function Block Instance Declaration (Table 41)

```
VAR
  MyCounter: Counter;                           // Simple instance
  Timers: ARRAY[1..10] OF TON;                  // Array of instances
  HeaterPID: PID := (Kp := 2.5, Ti := T#10s);  // With initialization
END_VAR
```

### Function Block Call (Table 42)

| No. | Call Type | Example |
|-----|-----------|---------|
| 1 | Complete formal | `MyCounter(Reset := FALSE, CountUp := TRUE);` |
| 2 | Incomplete formal | `MyCounter(CountUp := Trigger);` |
| 3 | Output access | `Value := MyCounter.Count;` |
| 4 | With EN/ENO | `MyFB(EN := Cond, ENO => Success);` |
| 5 | Separate input assignment | `MyCounter.CountUp := Trigger; MyCounter();` |
| 6 | Call on an instance array element | `Timers[i](IN := Start, PT := T#5s);` |

An element of an instance array is called and read through its subscript and
runs its own instance (IEC 61131-3 Ed.3 §6.6.3.4.1, example e). Outside an
instance, an input may be assigned through the instance and takes effect with
the next call; inside the function block, the block does not assign its own
inputs (IEC 61131-3 Ed.3 §6.6.3.4.2, Figure 13 row 2).

A positional actual associates with the block's formal parameters in their
declaration order, an output formal included (IEC 61131-3 Ed.3 §6.6.3.4,
Table 42). Under the CODESYS profile a function block invocation instead
binds positionally to its input and in-out formals only, in declaration order
base-first through the EXTENDS chain; an output formal binds only by name
with `=>` and positional actuals beyond the input and in-out formals are
rejected ([`DEV-044`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md#2026-11-03---codesys-language-profile-function-block-positional-association-excludes-output-formals)).
Functions and methods keep the full positional association.

## 4. PROGRAM Declaration (Table 47, Section 6.6.4)

### Syntax

```
PROGRAM program_name
  // Variable declarations
  VAR_INPUT ... END_VAR
  VAR_OUTPUT ... END_VAR
  VAR ... END_VAR
  VAR_EXTERNAL ... END_VAR
  VAR_TEMP ... END_VAR
  VAR_ACCESS ... END_VAR
  // Statements
END_PROGRAM
```

### Example

```
PROGRAM MainControl
VAR_INPUT
  EmergencyStop: BOOL;
END_VAR
VAR_OUTPUT
  SystemRunning: BOOL;
END_VAR
VAR
  StartupSequence: INT := 0;
  ProcessTimer: TON;
END_VAR
VAR_EXTERNAL
  GlobalConfig: Configuration;
END_VAR

IF EmergencyStop THEN
  SystemRunning := FALSE;
  StartupSequence := 0;
ELSE
  // Main control logic
END_IF;
END_PROGRAM
```

### Rules

1. Similar to FUNCTION_BLOCK but with additional capabilities
2. Can be associated with TASKs
3. Can have VAR_ACCESS declarations
4. Typically represents a complete control application
5. Instantiated in CONFIGURATION/RESOURCE

IEC Table 47 permits the function-block-like input, output, in-out, external,
ordinary, and temporary sections and additionally permits program-local
`VAR_GLOBAL` and `VAR_ACCESS`. truST accepts `VAR_STAT` as ordinary persistent
program-instance storage. `VAR_CONFIG` remains configuration-owned and is
rejected inside a program declaration.

Program ordinary/static variables, inputs, outputs, and globals may own one
restart policy. In-outs, temporaries, external aliases, and access
declarations may not. Qualifier conflicts and duplicate qualifier tokens reject
the complete program declaration.

Table 47 adopts the Table 40 textual edge-input form for programs. A program
samples each edge-qualified `BOOL` input once per executed program cycle and
the program body observes only the resulting one-cycle pulse.

**Program methods (e!COCKPIT dialect)**: a program may declare methods, and
the program body calls them by bare name without a `THIS` qualifier. truST
imports vendor method metadata attached to program POUs exactly like
function-block methods and resolves the self-calls against them. The textual
file grammar accepts `METHOD ... END_METHOD` declarations inside the program
body — like `ACTION ... END_ACTION`, at any position between the var sections
and `END_PROGRAM` — with access modifiers, return type, and var sections per
the §7 method grammar. `PROPERTY` declarations remain rejected in program
bodies. The runtime build compiles a program's method as a function on the
variables of the program instance it is called on: a bare-name call in the
program's body runs it on the instance that runs the body, and
`ProgramName.method_name(...)` on the program instance of that name, which
only the CODESYS profile provides (`docs/IEC_DEVIATIONS.md` DEV-030). Its
`VAR_STAT` variables lie in the program instance, one of each per instance
and method, as a function-block method's lie in its instance (specification
01 §3); they are retained as a variable of the program is.

### Program-singleton access (CODESYS profile)

```
PROGRAM Main
  seen := Producer.counter;   // read another program's member
  Consumer.setpoint := 5;     // write another program's member
  I18nConfig();               // invoke another program body
END_PROGRAM
```

CODESYS treats task programs as implicit singletons: a program's name is its
one instance. Under a CODESYS `vendor_profile` truST accepts the same access
shape. Under the IEC rules both forms are errors: programs are instantiated
only in resources and their variables are reached through access paths (IEC
61131-3 Ed.3 §6.6.4 items 2 and 3; [`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md) DEV-030).

- A program name used as the qualifier of a field expression resolves the
  member (variable, function-block instance, or action) among that program's
  own declarations, including across files. The program name alone in value
  position remains rejected ("program cannot be used as a value").
- A program name invoked as a statement (`Name();`) invokes the program body.
  A program call produces no value; using the call result is rejected like a
  void call. `VAR_INPUT` arguments are accepted and checked like
  function-block input bindings (positional or named), matching the CODESYS
  calling convention; arguments against a program without matching inputs are
  an argument diagnostic.
- The runtime build reaches the program's instance of the same name: its
  variables, its function block instances, and its body run on it, with the
  arguments bound as a function block call binds them. A project without a
  CONFIGURATION has one instance of each program's name (specification 18
  §2.2); a project whose CONFIGURATION gives the program no instance of its
  name is refused with that reason.

## 5. CLASS Declaration (Table 48, Section 6.6.5)

### Syntax

```
CLASS class_name
  // Variable declarations
  VAR ... END_VAR
  // Methods
  METHOD ... END_METHOD
END_CLASS
```

### With Inheritance and Interface

```
CLASS class_name EXTENDS base_class IMPLEMENTS interface1, interface2
  // ...
END_CLASS
```

### Example

```
CLASS Motor
VAR PUBLIC
  Speed: INT;
  Running: BOOL;
END_VAR
VAR PRIVATE
  InternalState: INT;
END_VAR

METHOD PUBLIC Start
  Running := TRUE;
  InternalState := 1;
END_METHOD

METHOD PUBLIC Stop
  Running := FALSE;
  Speed := 0;
  InternalState := 0;
END_METHOD

METHOD PUBLIC SetSpeed
VAR_INPUT
  NewSpeed: INT;
END_VAR
  IF Running THEN
    Speed := NewSpeed;
  END_IF;
END_METHOD
END_CLASS
```

### Class Modifiers

| Modifier | Description |
|----------|-------------|
| `FINAL` | Cannot be extended |
| `ABSTRACT` | Cannot be instantiated, must be extended |

```
CLASS ABSTRACT BaseController
  METHOD PUBLIC ABSTRACT Execute
  END_METHOD
END_CLASS

CLASS FINAL SpecificController EXTENDS BaseController
  METHOD PUBLIC OVERRIDE Execute
    // Implementation
  END_METHOD
END_CLASS
```

### Rules

1. Classes cannot have VAR_INPUT, VAR_OUTPUT, VAR_IN_OUT
2. External member access is through methods, truST properties, or `PUBLIC`
   variables; `PROTECTED`, `PRIVATE`, and `INTERNAL` access follows the closed
   matrix in `03-variables.md`
3. Instantiation: `VAR MyMotor: Motor; END_VAR`
4. Cannot be associated with TASKs directly
5. EXTENDS must reference a CLASS type; FINAL classes cannot be extended (Table 48, IEC 61131-3 Ed.3 §6.6.5.5.4)
6. A derived class may not declare a variable named like a variable of its base chain, nor
   a method or property named like one (IEC 61131-3 Ed.3 §6.6.5.5.5 items 1 and 2), as rule 6
   of section 3 states for a function block, with one exception: a derived class's variable
   may take the name of a `PRIVATE` variable of the base chain (item 1: "This rule does not
   apply on PRIVATE variables"). A method or property may not, as item 2 makes no exception,
   and an `INTERNAL` variable of a base in another namespace reserves its name.
7. **Abstract instances**: an `ABSTRACT` class "cannot be instantiated" and "may be used as a
   type of an input or in-out parameter" (IEC 61131-3 Ed.3 §6.6.5.8.2); an `ABSTRACT` function
   block has the same features (section 3, rule 10). A declaration instantiates the abstract
   type, an error (`E202`) at its name, when its type is:
    - the abstract type itself, except for an input or in-out parameter;
    - an array of it, at any depth and in every section, inputs and in-outs included, also
      behind a reference or pointer to the array: the array's elements are instances, and
      CODESYS refuses a `REFERENCE TO ARRAY` of an abstract function block too (C0434).

    The same holds for a structure's or union's member, an error at the member in the type's
    declaration whether a variable has the type or not, and for a function's or method's result
    and a property's value, an error at the type in the header, an interface's methods and
    properties included, as every implementation has the result. A `TYPE` that names such an
    array instantiates nothing until a declaration has it, and a `VAR_EXTERNAL` instantiates
    nothing: it names a global, which is checked at its own declaration. A reference or pointer to
    the abstract type itself (`REF_TO Shape`) holds an instance of a derived class or block, and is
    allowed.

8. **Copies into an abstract type**: an in-out of an `ABSTRACT` class or function block, and a
   reference or pointer to one dereferenced, name an instance of a type derived from it (rule 7),
   and two such instances may be of different types, so a value is not copied into one by the
   abstract type; nor into an input of the abstract type, which holds a copy of its argument
   (specification 44 §6.2). An assignment whose target has the abstract type, and an argument for
   an input of it, are errors (`E202`) at the target or the argument, under both profiles, where
   the types would otherwise allow the copy: `cannot copy a value into ABSTRACT function block
   'Device': the instances may be of different derived types`. CODESYS refuses such an assignment
   in the same way (C0511: "The concrete function blocks may have different types and therefore
   cannot be copied"). Under the CODESYS profile a reference in value position names the variable
   it references (DEV-031), so `held := r` copies as well, and `:=` into a `REFERENCE TO` copies
   an instance or the value another reference names (specification 06 §2, rule 5), so `r := held`
   and `r := r2` do. A `REF_TO` assigned a reference or an instance, `REF=` and an argument for an
   in-out bind and copy nothing, and a copy between variables of a concrete class or block is
   unchanged. An input of the abstract type thus takes
   no argument (`...; declare it VAR_IN_OUT or a reference instead`): an in-out, a reference or an
   interface passes an instance of a derived class or block.

Table 48 and §6.6.5.2 permit ordinary `VAR` and `VAR_EXTERNAL` class
declarations and explicitly forbid `VAR_INPUT`, `VAR_OUTPUT`, `VAR_IN_OUT`,
and `VAR_TEMP`. truST accepts `VAR_STAT` only as its documented ordinary
instance-storage extension. Classes also reject `VAR_GLOBAL`, `VAR_ACCESS`,
and `VAR_CONFIG`. Rejection occurs before a class type or field set is exposed
to runtime assembly.

Class `VAR` and truST `VAR_STAT` may own one restart policy; class
`VAR_EXTERNAL` may be `CONSTANT` but cannot own one. A qualifier does not
expand the class section set.

Class ordinary variables, methods, and truST properties default to
`PROTECTED`. `PRIVATE` members are not inherited. `INTERNAL` members are
inherited only within the exact declaring namespace. An overriding method must
be accessible to the derived class and repeat the inherited method's exact
access specifier (IEC §6.6.5.5.2-6.6.5.5.3).

## 6. INTERFACE Declaration (Table 51, Section 6.6.6)

### Syntax

```
INTERFACE interface_name
  METHOD method_name
    // Parameter declarations only, no body
  END_METHOD
END_INTERFACE
```

An interface declaration owns method prototypes, not storage. No `VAR`,
`VAR_STAT`, `VAR_TEMP`, directional parameter, external, global, access, or
configuration variable section is legal directly under `INTERFACE`. The
input/output/in-out declarations of each method prototype remain children of
that prototype and follow the method signature grammar.

### Example

```
INTERFACE IControllable
  METHOD Start
  END_METHOD

  METHOD Stop
  END_METHOD

  METHOD GetStatus : INT
  END_METHOD
END_INTERFACE

CLASS Pump IMPLEMENTS IControllable
VAR PRIVATE
  IsRunning: BOOL;
END_VAR

METHOD PUBLIC Start
  IsRunning := TRUE;
END_METHOD

METHOD PUBLIC Stop
  IsRunning := FALSE;
END_METHOD

METHOD PUBLIC GetStatus : INT
  IF IsRunning THEN
    GetStatus := 1;
  ELSE
    GetStatus := 0;
  END_IF;
END_METHOD
END_CLASS
```

### Interface Inheritance

```
INTERFACE IAdvancedControl EXTENDS IControllable
  METHOD Pause
  END_METHOD

  METHOD Resume
  END_METHOD
END_INTERFACE

INTERFACE IMaintenance
  METHOD Service
  END_METHOD
END_INTERFACE

INTERFACE IServicedControl EXTENDS IAdvancedControl, IMaintenance
  METHOD Inspect
  END_METHOD
END_INTERFACE
```

An interface extends one or more interfaces, its bases, named in a comma list after
`EXTENDS` (IEC 61131-3 Ed.3 §6.6.6.6, `Interface_Name_List`; the CODESYS help,
`_cds_obj_interface.html`: "Multiple inheritance is supported for interfaces"). Only an
interface's `EXTENDS` takes a list: a function block or class extends one base (Tables
40 and 48). The interface inherits every method and property prototype of each base,
and of the bases' own bases, without declaring them again (§6.6.6.6.1 rules 1 to 4).
A base reached on two paths, such as a common base of two bases, gives its prototypes
once. Two bases may also give prototypes of one name. When they have the same signature,
they are one prototype, which a function block or class implements with one method. When
they differ, the interface is an error (E208), since no method can match both. IEC
61131-3 does not say what two such prototypes give (`docs/IEC_DECISIONS.md`). An
interface that declares a method or property prototype of the name of one it inherits
is an error (E208), whatever its signature, reported at its own prototype: IEC 61131-3
Ed.3 §6.6.6.6.2 error 1, since "the OVERRIDE feature ... is not applicable for
interfaces". The CODESYS help does not say what such a declaration gives
(`_cds_obj_interface.html`, `_cds_extending_interface.html`), so under the CODESYS
profile truST accepts it, and the interface's own prototype is the one that a value of
it calls and that a function block or class implements (`docs/IEC_DEVIATIONS.md`
DEV-047). A
value of the interface converts to each of its bases and to theirs (§6.6.6.5). A
function block or class that implements the interface owes every prototype that the
interface inherits (§6.6.6.4).

CODESYS lets an interface extend its system interface `__SYSTEM.IQueryInterface`, which
there allows `__QUERYINTERFACE` on it, and lets a function block or class name the
system interface among the interfaces it implements. Under every profile truST accepts
`__SYSTEM.IQueryInterface` after an interface's `EXTENDS` and in an `IMPLEMENTS` list,
where it has no effect: it adds no method, and the other names of the list keep their
meaning. Any other `__SYSTEM` name is refused (E102), and so is
`__SYSTEM.IQueryInterface` after a function block's or class's `EXTENDS`.
`__SYSTEM` is a reserved word (specification 01); IEC forbids `__` in a name, so no
valid IEC program changes.

### Interface as Variable Type

```
VAR
  MyPump: Pump;
  Controller: IControllable;   // Reference to any implementing class
END_VAR

Controller := MyPump;          // Assign implementing instance
Controller.Start();            // Call through interface
```

CODESYS's `__QUERYINTERFACE(source, target)` asks whether the instance the interface
`source` names implements the interface of the variable `target`. It is
`target ?= source` followed by `target <> NULL`: when the instance implements the
target's interface, the target names it and the call is `TRUE`; otherwise the target
is `NULL`, whatever it held, and the call is `FALSE`, also for a `NULL` source
(IEC 61131-3 Ed.3 §6.6.6.7, Table 52). Both arguments are positional and of interface
types, and the target is a variable. Every interface may be queried: CODESYS requires
both to extend `__SYSTEM.IQueryInterface`, which adds nothing in truST. It holds under
every profile: `__QUERYINTERFACE` is a reserved word (specification 01), and IEC
forbids `__` in a name, so no valid IEC program changes.

### Rules

1. Interfaces contain only method prototypes (no implementation) per IEC 61131-3 Ed.3 §6.6.6.1. Property signatures are accepted as a documented truST extension.
2. Every method prototype is implicitly `PUBLIC`; writing an explicit access
   specifier on a prototype is an error (IEC §6.6.5.9 and §6.6.6.3)
3. Classes implementing interface MUST implement all methods
4. An interface can extend one or more interfaces (IEC 61131-3 Ed.3 §6.6.6.6)
5. A class can implement multiple interfaces
6. Interface variables are references and shall be assigned before use; they shall not be VAR_IN_OUT
7. Interface variables can be assigned NULL (default) and compared for equality
   (IEC 61131-3 Ed.3 §6.6.6.5.1)
8. Each name after an interface's EXTENDS must be an INTERFACE; an interface that is its own base, directly or through any of its bases, is invalid (Table 51, IEC 61131-3 Ed.3 §6.6.6.6.2)

## 7. METHOD Declaration (Sections 6.6.5.4 and 6.6.7.2)

IEC 61131-3 scopes method declarations to classes (6.6.5.4) and function
blocks (6.6.7.2). truST additionally accepts program-scoped methods as the
e!COCKPIT dialect extension defined in §4; all §7 rules apply unchanged.

### Syntax

```
METHOD access_specifier method_name : return_type
  VAR_INPUT ... END_VAR
  VAR_OUTPUT ... END_VAR
  VAR_IN_OUT ... END_VAR
  VAR ... END_VAR
  VAR_TEMP ... END_VAR
  // Statements
END_METHOD
```

### Example

```
METHOD PUBLIC Calculate : REAL
VAR_INPUT
  A, B: REAL;
END_VAR
VAR_TEMP
  Temp: REAL;
END_VAR
  Temp := A * A + B * B;
  Calculate := SQRT(Temp);
END_METHOD
```

### Method Modifiers

| Modifier | Description |
|----------|-------------|
| `OVERRIDE` | Overrides an inherited method of a base class or function block |
| `FINAL` | Cannot be overridden in derived classes or function blocks |
| `ABSTRACT` | No implementation, must be overridden; holds no statement, and `SUPER` does not call it (section 3, rule 10) |

```
CLASS Base
  METHOD PUBLIC Process
    // Default implementation
  END_METHOD
END_CLASS

CLASS Derived EXTENDS Base
  METHOD PUBLIC OVERRIDE Process
    SUPER.Process();  // Call base implementation
    // Additional processing
  END_METHOD
END_CLASS
```

### Access Specifiers for Methods

| Specifier | Permitted call sites |
|-----------|----------------------|
| `PUBLIC` | Anywhere the containing type is accessible |
| `PROTECTED` | The defining class/FB and derived classes/FBs (default) |
| `PRIVATE` | The defining class/FB only; not inherited |
| `INTERNAL` | POUs in the exact declaring namespace |

The matrix is normative for class methods under IEC §6.6.5.9 and is adopted
for function-block methods by §§6.6.7.2.5 and 6.6.7.6. Improper use is an
error. The following inheritance rules are part of the same contract:

- a derived POU may override only an inherited `PUBLIC`, `PROTECTED`, or
  same-namespace `INTERNAL` method;
- an override repeats the exact access specifier of the inherited method;
- `PRIVATE` methods are not inherited, so a same-named derived method is a new
  method and must not carry `OVERRIDE`;
- an `INTERNAL` method is neither inherited nor overrideable across a
  namespace boundary; and
- a containing `INTERNAL` namespace or type restriction may prevent an
  otherwise `PUBLIC` call.

### What a Function Block's Method May Name

A method of a function block has no access to the block's `VAR_TEMP` and
`VAR_IN_OUT` variables (IEC 61131-3 Ed.3 §6.6.7.2.3, rule 4): they belong to
the block's body, and naming one in a method is an error (`InvalidOperation`,
"function-block method cannot access body-only member"). The rule covers the
variables a block inherits: a method of a block that extends another may not
name the base block's `VAR_TEMP` or `VAR_IN_OUT` variables either, as they are
the derived block's own. A method's own parameters, its `VAR_IN_OUT` among
them, are its own and are not affected. Until 27 November 2026 the analysis
rejected only the variables of the method's own block.

### THIS and SUPER Keywords

```
METHOD PUBLIC Example
  THIS.Speed := 100;          // Access own member
  SUPER.Initialize();         // Call base class method
END_METHOD
```

CODESYS declares `THIS` and `SUPER` as pointers and writes `THIS^.Speed`,
`SUPER^.Initialize()` and, in a body, `SUPER^()`. Under every profile `THIS^` is
`THIS` and `SUPER^` is `SUPER`: the same member access, the same direct call of
the base's method, and `SUPER^()` calls the base's body as `SUPER()` does. No
valid IEC program changes, as no other value of an instance's type can be
dereferenced.

### truST PROPERTY access extension

`PROPERTY`, `GET`, and `SET` are a documented truST language extension; IEC
61131-3 Ed.3 does not define those keywords. A class/FB property uses the same
`PUBLIC`/`PROTECTED`/`PRIVATE`/`INTERNAL` access matrix and `PROTECTED`
default as a method. The access check occurs before the getter/setter
capability check: an inaccessible getter or setter remains inaccessible even
when that accessor exists.

A property declares both accessors, only `GET` (read-only), or only `SET`
(write-only), as CODESYS allows (online help, "Object: Property"). Inside its
`SET`, the property's name is the setter's input, the value being written,
whether or not the property declares a `GET`; it is not a read of the property.
Elsewhere, a read of a property runs the `GET` of the nearest block of the
inheritance chain that declares the property with a `GET`, and a write runs the
`SET` of the nearest block that declares it with a `SET`, as a call of a method
runs the nearest declaration of the method. A block that declares a base's
property again with one accessor thus keeps the other from its base. Only a base
declaration of the same name and type counts: a nearer base that declares the
name as another kind of member, or with another type, ends the search. An
inherited accessor is accessible as its own declaration is. A read that reaches
no `GET` is rejected with "property '<name>' has no getter", and a write that
reaches no `SET` with "property '<name>' has no setter" (3 December 2026,
G418).

For the inherited-name rules (rule 6 of sections 3 and 5) a property counts as
its `GET` and `SET` methods, so a derived class or function block may not
declare a property named like a variable of its base chain (IEC 61131-3 Ed.3
§6.6.5.5.5 item 2). A property is read and written as a variable is, so a
derived class or function block may not declare a variable named like a
property of its base chain either, which would give `instance.name` two
meanings; as for a variable, a derived class's variable alone may take the name
of a `PRIVATE` property.

An interface property signature is implicitly `PUBLIC`, matching an IEC
interface method prototype. An explicit access token on an interface property
signature is rejected. An implementing property must be `PUBLIC` or
`INTERNAL`, must match the declared type, and must provide every accessor
required by the interface signature. An accessor that the implementing property
keeps from a base declaration, as described above, provides it as well, since a
call through the interface reaches it. That accessor must then be `PUBLIC` or
`INTERNAL` in the base's declaration, or the property is rejected with
"property '<name>' implementing interface '<interface>' takes its GET from
'<base>', where it must be PUBLIC or INTERNAL" (`SET` for a setter) (5 December
2026, G432).

## 8. ACTION Declaration (Table 56, Table 72; Section 6.7.4)

truST compiles textual `ACTION ... END_ACTION` declarations as same-instance
sub-bodies of their owning `PROGRAM` or `FUNCTION_BLOCK` (CODESYS semantics):
the body runs against the owner's own variables when invoked, with no
parameters, no return value, and no storage of its own. IEC step/action
association, action control, and action qualifiers remain outside the
textual profile; see `sfc-profile.md`.

### Syntax

```
ACTION action_name:
  // Statements
END_ACTION
```

### Rules

1. The colon after `action_name` is required by the IEC grammar for `Action`
   (IEC 61131-3 Ed.3 Annex A, Tables 54-64).
2. A textual action declaration may be a direct child of a `PROGRAM` or
   `FUNCTION_BLOCK`. It is rejected at file/namespace scope and inside a
   `FUNCTION`, `CLASS`, `METHOD`, `PROPERTY`, another `ACTION`, or any statement
   block.
3. An action name is an identifier and is case-insensitive. Two textual action
   declarations in the same owner may not have the same name. Actions with the
   same name in different owners are independent.
4. IEC permits a Boolean variable to act as an action name. Consequently, a
   textual action declaration does not reserve the ordinary variable namespace:
   an enclosing `BOOL` variable may have the same spelling. That variable and
   the textual action declaration remain distinct semantic facts.
5. An action body is an ST statement list. It does not declare its own
   `VAR...END_VAR` sections and it cannot contain another action declaration.
6. The action body shares the enclosing POU's variable, type, function, and
   function-block visibility. An action in a function block also has the
   enclosing receiver context, including valid `THIS` and `SUPER` access.
7. Semantic analysis checks every action body exactly like the owner body.
   Invalid assignments, unresolved names, invalid calls, invalid loop
   control, and other statement errors must not be hidden merely because the
   body only runs on invocation.
8. Labels and `JMP` targets form a scope for each action body. A jump cannot
   enter or leave an action body, matching IEC 61131-3 Ed.3 §8.1.6.
9. A bare `RETURN;` in an action body has the containing program or function
   block as its IEC control context. A return value is invalid because neither
   kind of owner returns a value.
10. Textual action invocation (CODESYS vendor extension): an action is
    callable by its bare name inside its owning POU's body, or through a
    function-block instance (`instance.action_name()`). An action call takes
    no arguments, returns no value, and is invalid in value position. An
    action name does not participate in ordinary variable resolution: a
    variable with the same spelling keeps shadowing the action for value and
    assignment contexts, and the action remains invocable by name in call
    position. SFC action association and qualifiers remain in the
    unsupported textual-SFC profile, and the runtime compiler still does not
    implement action control. Calling a program's action through the
    program's name (`POU.action_name()`) is program-singleton access, which
    only the CODESYS profile provides (`docs/IEC_DEVIATIONS.md` DEV-030).

### Parser acceptance and recovery boundary

The parser recognizes `ACTION`, `END_ACTION`, and the required punctuation
case-insensitively. It requires exactly one identifier followed by exactly one
colon, accepts an empty body or a complete ST statement list, and retains each
action body in its own syntax node even when one owner declares several
actions. Ordinary owner statements before and after an action remain in the
owner's statement list. An ordinary owner variable may use the same spelling
as an action, and the same action spelling may be used independently by two
different owners.

The parser emits a visible error for a missing or reserved-keyword name, a
missing, doubled, or semicolon-substituted colon, a missing `END_ACTION`, a
local `VAR...END_VAR` section, a nested action, or an action in an owner/scope
not permitted by rule 2. Textual `STEP` and `TRANSITION` forms are not accepted
as ST statements inside an action body under the current front-end analysis
profile. These failures may retain a bounded partial syntax tree for tooling;
they do not create a valid action declaration or authorize execution.

### Compilation boundary

1. The runtime build compiles each textual action of a `PROGRAM` or
   `FUNCTION_BLOCK` as a method of its owner without parameters, result,
   locals or statics (specification 44 §6.4). It shares the owner's
   variables, receiver, and visibility: a call by the bare name inside the
   owner's body runs the action on the instance that runs the body,
   `instance.action_name()` on that function block instance, and
   `POU.action_name()` on the program instance of that name (rule 10).
2. Action bodies must not be appended to, interleaved with, or executed as
   part of the owner's ordinary statement list: the owner body runs exactly
   its own statements, those before and after an action declaration in
   source order, and action statements run only on invocation.
3. `RETURN` in an action body ends the action; its caller continues after
   the call.
4. No action-local state, scheduling, qualifier, step association, activation,
   or scan-cycle semantics are defined. The runtime implements invocation
   only; SFC action control remains unsupported in the textual profile.
5. Visual-SFC artifacts remain executable through their generated companion
   function block and wrapper `PROGRAM` described by
   `17-visual-editors-runtime-unification.md`; they do not gain execution
   semantics by embedding textual action declarations.

## 9. NAMESPACE Declaration (Tables 64-66, Section 6.9)

### Syntax

```
NAMESPACE namespace_name
  // Type declarations
  // POU declarations
END_NAMESPACE
```

### Nested Namespaces

```
NAMESPACE Company
  NAMESPACE Project
    NAMESPACE Module
      FUNCTION_BLOCK MyFB
        // ...
      END_FUNCTION_BLOCK
    END_NAMESPACE
  END_NAMESPACE
END_NAMESPACE
```

A nested namespace may also be declared by its qualified name, or by a qualified name around
lexically nested declarations. Every declaration of one qualified name adds to the same namespace, in
one file or in several, and its elements are named alike whichever form declared them (IEC 61131-3
Ed.3 §6.9.2, Table 65 and its NOTE). The three declarations below add `TimeTick`, `TimeResolution`
and `TimeLimit` to the one namespace `Company.Project.Module`, so the first is named
`Company.Project.Module.TimeTick` from outside and `TimeTick` inside the namespace:

```
NAMESPACE Company
  NAMESPACE Project
    NAMESPACE Module
      FUNCTION TimeTick : DWORD
        // ...
      END_FUNCTION
    END_NAMESPACE
  END_NAMESPACE
END_NAMESPACE

NAMESPACE Company.Project.Module
  FUNCTION TimeResolution : DWORD
    // ...
  END_FUNCTION
END_NAMESPACE

NAMESPACE Company.Project
  NAMESPACE Module
    FUNCTION TimeLimit : DWORD
      // ...
    END_FUNCTION
  END_NAMESPACE
END_NAMESPACE
```

### USING Directive

```
USING Company.Project.Module;
USING Standard.Timers, Standard.Counters;

VAR
  FB1: MyFB;  // Can use without full qualification
END_VAR
```

### Qualified Access

```
VAR
  FB1: Company.Project.Module.MyFB;  // Full qualification
END_VAR
```

### Rules

1. Namespaces can be nested
2. USING may appear in the global namespace, inside a namespace, or immediately after a POU header (IEC 61131-3 Ed.3, Section 6.9.4, Table 66).
   A directive enables the namespaces it names "in the enclosing namespace resp. POU" (§6.9.4), so it
   applies to the whole of the namespace, POU or file that holds it. A namespace's directives follow
   its name, before its declarations (Annex A, `Namespace_Decl`), and a directive after one of them is
   a syntax error. A file's directives stand before its declarations too (Annex A, `POU_Decl`), but a
   directive that a file holds after a declaration is accepted, and it applies to every declaration
   of the file all the same, in the file itself as in every file that reads one of its types
   (rule 5), as the compiler reads it (docs/IEC_DECISIONS.md, 2026-12-06). (Until 6 December 2026,
   checklist G461, the checks of the file itself applied such a directive only to some of the
   declarations before it: a structure's base written before it could not be resolved, and a
   variable of a type named like a standard block, `TON`, written before it named the standard
   block, where the compiler built the block that the directive brings in.)
3. USING brings names from the referenced namespace into scope (direct members only)
4. Qualified names can always be used
5. A one-part type name names its nearest declaration (IEC 61131-3 Ed.3 §6.9.1, §6.9.3, §6.9.4, Table 65
   NOTE, Table 66; docs/IEC_DECISIONS.md, 2026-12-04). The lookup starts at the scope that names the type
   and goes outward: the POU (a method's or property's own scope, then its block's or class's), each
   enclosing namespace from the innermost, and the global namespace. At each scope, the scope's own
   declarations of the name come first, then those that the scope's `USING` directives bring in. A
   namespace's own declarations are those under its path, the global namespace's those outside every
   namespace, and a POU has none. A declaration counts the same whichever file of the project holds it: a
   namespace declared in several files is one namespace. Two different declarations that one scope's
   directives bring in make the name ambiguous, an error even when an outer scope declares the name;
   qualification resolves it. A variable or function of the name does not end the lookup. The standard
   function blocks come after every scope, so `USING Standard.Timers;` in the global namespace makes `TON`
   name `Standard.Timers.TON` (Table 66, feature 1). A qualified name always names the declaration of that
   name. A data type's member types and a structure's base (`EXTENDS`, specification 02 §3.5.1) are
   named where the data type is declared, through its own file's `USING` directives, so another file that uses the type reads them
   as the type's own file does. (Until 5 December 2026, checklist G440, another file named a member's
   type as if it were written where that file used the data type: through its own scopes and `USING`
   directives first, then as the global declaration, then as the data type's namespace's, and never
   through the data type's file's directives.)
6. INTERNAL access specifier limits scope to namespace. Besides a namespace and a member, a namespace's
   `TYPE`, `FUNCTION`, `FUNCTION_BLOCK`, `PROGRAM`, `CLASS` and `INTERFACE` declaration may be INTERNAL, the
   keyword directly after the declaring keyword (`FUNCTION INTERNAL TimeTick : DWORD`, IEC 61131-3 Ed.3
   §6.9.2, Examples 1 and 2; `TYPE INTERNAL` covers every type of its block). Such an element is named only
   inside its exact declaring namespace: a call of it, a name of it that a `USING` brings in, or a variable of
   its type outside that namespace, a nested one included, is an error (E202). `INTERNAL` on an element outside
   any namespace is an error (docs/IEC_DECISIONS.md, 2026-11-28)
7. A namespace's `VAR_GLOBAL` list preceded by `{attribute 'qualified_only'}` (CODESYS, vendor
   extension; the vendor's attribute help: the variables of such a global variable list "are
   addressed only by specifying the global variable name", `GVL.iVar`, and an unqualified `iVar`
   "will create an error") is named with its namespace: a bare name that reaches one of its globals
   through a `USING` from outside the namespace is an error (E105) whose message names the qualified
   form (`GVL_IO.lrLevel`). Inside the namespace, where its names are in scope without a `USING`, the
   bare name stays valid. The attribute before the innermost namespace that holds the list counts as
   the attribute before the list: the PLCopen import writes a CODESYS list's attributes there
   (specification 22). A list outside any namespace has no name to qualify with, and the attribute
   requires nothing there
8. The names after a function block's, class's or interface's `EXTENDS` and `IMPLEMENTS` are read
   where that type is declared: in the namespace that holds it, with the `USING` directives in force
   there, which are its file's at the top, its namespace's and its own. The type's own directive
   follows its name and so comes before `EXTENDS` (IEC 61131-3 Ed.3 §6.9.4: within a function
   block or class it "shall immediately follow the type name"; Annex A, `FB_Decl`, `Class_Decl`
   and `Interface_Decl`). The type's own members do not hide these names: a member named like the
   base leaves `EXTENDS Base` naming the type. Each such name is looked up as a name in the type's
   body is, without the type's members: through the type's own `USING` directives first, then in
   the namespace that holds the type, its declarations before its directives, and so outward to the
   global namespace. So with `USING Lib` on a class in namespace `Mid`, `IMPLEMENTS IThing` names
   `Lib.IThing` even where `Mid` declares an `IThing` too. Another file that extends or uses the type reads its
   bases through the type's own file's `USING` directives, not its own, as an imported type keeps
   the context of its initializers (specification 09 §3.5.2). So a block in one file that extends
   `Base` through `USING Lib` has `Lib.Base` as its base for every file of the project (checklist
   G436).

### Namespace implementation notes

- USING directives are parsed and resolved for global, namespace, and POU scopes; only direct members of the imported namespace are made available. (IEC 61131-3 Ed.3, Section 6.9.4, Table 66)
- INTERNAL access specifier is enforced at namespace boundaries. (IEC 61131-3 Ed.3, Tables 64-66)

## Implementation Notes for trust-hir

### Syntax-tree POU semantic owners

The POU-like semantic-owner classifier contains `Program`, `Function`,
`FunctionBlock`, `Class`, `Method`, `Property`, and `Interface`.
`PropertyGet`, `PropertySet`, `ProgramConfig`, `Namespace`, `Configuration`,
and `Resource` are not independent owners in this classifier. The listed order
is the canonical iteration order of the shared classifier constant. This is an
internal truST syntax/HIR ownership boundary, and “POU-like” here does not
redefine the IEC POU taxonomy.

### POU Symbol Requirements

1. **Name**: Unique identifier
2. **Kind**: Function, FB, Program, Class, Interface, Method
3. **Parameters**: Input, output, in-out lists
4. **Return type**: For functions and methods
5. **Body**: Statement list
6. **Scope**: Containing namespace/POU
7. **Modifiers**: FINAL, ABSTRACT, access specifiers

### Semantic Checks

1. **Duplicate definition**: Same POU name in scope
2. **Missing implementation**: ABSTRACT method not overridden
3. **Interface compliance**: All methods implemented
4. **Override without base**: OVERRIDE on non-virtual method
5. **FINAL violation**: Extending a FINAL class or function block, overriding a FINAL method
6. **Access violation**: Calling PRIVATE/PROTECTED inappropriately
7. **Return value**: Function/method must assign return value (IEC profile; see rule 2 of
   section 6.6.1.2's rules for the CODESYS profiles)
8. **Parameter matching**: Call arguments match declaration

### Error Conditions

1. Undefined POU reference
2. Missing return value assignment
3. Type mismatch in call
4. Invalid inheritance (circular, FINAL violation)
5. Interface method not implemented
6. Abstract class or function block instantiation
7. Invalid use of THIS/SUPER
8. OVERRIDE without matching base method

## Offline Siemens external sources

The explicit external-source parser recognizes the FB and OB headers, TITLE, AUTHOR, VERSION, BEGIN, balanced regions and data block forms in addition to the shared FB declaration grammar (IEC §6.6.3.1). See [53 §10](53-siemens-scl-target.md).
