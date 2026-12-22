# Statements

IEC 61131-3 Edition 3.0 (2013) - Section 7.3.3

This specification defines statement syntax for trust-syntax parser.

## 1. Statement Overview (Table 72)

The ST language statements are:

| Category | Statements |
|----------|------------|
| Assignment | `:=`, `?=`, `REF=` (vendor extension) |
| Call | Function, Function Block, Method |
| Control | `RETURN` |
| Selection | `IF...THEN...END_IF`, `CASE...OF...END_CASE` |
| Iteration | `FOR...END_FOR`, `WHILE...END_WHILE`, `REPEAT...END_REPEAT` |
| Jump | `EXIT`, `CONTINUE`, `JMP` |
| Empty | `;` |

**Implementation note**:
- `JMP` statements are parsed and labels are resolved/validated. The current
  diagnostics pass already reports unreachable statements after terminators and
  constant-`IF` branches, but truST does not yet build a full control-flow
  graph for whole-body reachability analysis. IEC 61131-3 Ed.3 Table 72 defines
  the statement forms but does not require a particular unreachable-code
  diagnostic algorithm.

### Statement Termination

All statements are terminated with a semicolon `;`.

### Maximum Length

The maximum allowed length of statements is Implementer specific.

Multiple statements form a sequence and execute in the order written:

```text
A := 1;
B := A + 2;
C := B * 3;
```

## 2. Assignment Statement (Section 7.3.3.2)

### Syntax

```
variable := expression;
```

### Examples (Table 72)

| No. | Description | Example |
|-----|-------------|---------|
| 1a | Elementary type | `A := B;` |
| 1b | With implicit conversion | `A_Real := B_Int;` |
| 1c | User-defined type | `A_Struct1 := B_Struct1;` |
| 1d | Array assignment | `C_Array1 := D_Array1;` |
| 1e | FB instance | `A_Instance1 := B_Instance1;` |
| 1f | With expression | `CV := CV + 1;`, `C := SIN(X);` |

### Rules

1. Left side must be a modifiable variable (not CONSTANT, not VAR_INPUT)
2. Right side expression type must be compatible with left side type
3. For structured types, both sides must be the same type
4. Implicit type conversion follows defined rules (e.g., INT to REAL)
5. Under a CODESYS `vendor_profile` (specification 14), `:=` into a
   `REFERENCE TO` writes the variable the reference names, as `target^ :=
   value` does, for any value but `NULL`: a value of the referenced type; an
   instance given to a reference to a function block or class, which is copied
   into the instance the reference names, `THIS` and a call whose result is of
   a function block's type (specification 44 §6.4) among them; and another
   reference of either spelling, `REF(x)` and a call whose result is a
   reference among them, whose value is copied, so `ra := rb` is `ra^ :=
   rb^`. CODESYS copies a value whenever references are assigned with `:=`,
   "no matter whether the reference is on the left, on the right, or on both
   sides" (CODESYS help, Data Type: REFERENCE). The two references must name
   values of one type, as CODESYS checks "whether their base types match":
   one type, its aliases followed, or two `STRING`s or two `WSTRING`s, the
   copy cutting the text to the target's length. Any other pair is an error,
   `cannot assign 'REFERENCE TO SINT' to 'REFERENCE TO INT'`: `rInt := rSint`,
   a reference to a derived function block, class or structure given to a
   reference to its base, and a reference to a block given to a reference to
   an interface; `REF=` binds such a reference instead. `NULL` clears the
   reference, and `REF=` and an argument for a `REFERENCE TO` input (§3.1)
   bind it. A write through a reference that names nothing fails with a null
   reference at run time. A `REF_TO` keeps the IEC meaning in every profile:
   a reference or `NULL` assigned to it rebinds it, an instance binds it, and
   any other value of the type it references is written through it. A
   reference or `NULL` assigned to a `REFERENCE TO` an array of variable
   length (specification 03), which names no array of a size to copy into,
   rebinds it as it rebinds a `REF_TO`. `RETURN expression` (§4) gives a
   result that is a reference as an assignment to a `REF_TO` does. Under
   the IEC rules `:=` rebinds a reference of either spelling
   ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md)
   DEV-031).

### Assignment Attempt (Section 6.6.6.7)

```
interface1 ?= interface2;
```

Checks if assignment is valid (for interface references). If the instance implements the interface, assigns; otherwise, assigns NULL.

**Rules**:
- For IEC object-oriented references, `?=` accepts a writable `REF_TO` class or
  interface target and a class/interface reference source (or `NULL`). Runtime
  compatibility is checked against inheritance and implemented interfaces.
  Success stores the compatible identity; failure stores `NULL`. (IEC
  61131-3 Ed.3, 6.6.6.7.2, Table 52)
- With an interface on one side and a class, function block or interface on the
  other, no relation between the two types is needed: a class may implement
  both, and the class of the instance decides at run time. The standard's own
  example takes `interf2 ?= interf1` between two interfaces that a class
  implements, and `interf3 ?= interf1` gives `NULL` (IEC 61131-3 Ed.3,
  6.6.6.7.3, EXAMPLE 2). Between two class or function block types, one must
  derive from the other, since no instance is of two unrelated classes (E201).
- For elementary, aggregate, and truST `POINTER TO` values, `?=` is a
  product-defined checked copy: the source must be `NULL` or have the exact
  same reference family and referenced type. Cross-family `REF_TO` /
  `POINTER TO` attempts are invalid.
- Assignment attempt may store `NULL`; callers must test before dereference.
  A null dereference reports a runtime error before the target statement makes
  any write.

### Reference Rebinding (`REF=` vendor extension)

```
refInt REF= someInt;
refA REF= refB;
refInt REF= NULL;
```

CODESYS-style reference rebinding is accepted as a vendor extension. `REF=`
rebinds which storage a `REFERENCE TO` variable denotes; it never copies the
pointed-to value and never performs the `?=` checked-copy fallback.

**Rules**:
- The left side of `REF=` must be a `REFERENCE TO` variable. Applying `REF=`
  to a value or to a `POINTER TO` target is a compile-time error.
- `ref REF= variable` rebinds `ref` to the storage of `variable`; the source
  must be a valid assignment lvalue and must not be `CONSTANT`-qualified.
  Under the CODESYS profile the source may be any place the profile's
  program-name access reaches (`docs/IEC_DEVIATIONS.md` DEV-030): another
  program's variable, through members and indexed function-block array
  elements included, and the target may be a reference-typed member of a
  global. The source's type must match the reference target exactly, or bind
  under the vendor rules: strings of any declared size are mutually
  bindable, and a derived `STRUCT` variable binds behind a base-`STRUCT`
  reference. Numeric widening never aliases — a `WORD` variable cannot bind
  behind an `INT` reference. Pointer notation: `ref := REF(variable)` binds a
  `REF_TO`, and a `REFERENCE TO` under the IEC rules; under a CODESYS
  `vendor_profile` it copies into a `REFERENCE TO` (§2, rule 5).
- `ref1 REF= ref2` rebinds `ref1` to the same storage as `ref2`; the two
  reference target types must be compatible in either direction.
- `ref REF= NULL` (or the integer literal `0`) clears the reference; the
  variable is invalid until it is rebound.
- `REF=` follows the ordinary assignment-statement guards for its target
  (constant and accessibility checks); it is not accepted as a declaration
  initializer in this profile.
- Lexical form: `REF=` is a single fused operator lexeme, matched
  case-insensitively and by longest match (`ref=1` lexes as the operator
  followed by `1`, never as an identifier followed by `=`; `REF` is a
  reserved word, so no identifier can collide). `REF` and `=` separated by
  whitespace are two tokens and do not form the operator.

## 3. Call Statements (Section 7.3.3.2.4)

Call statements share one syntax skeleton and then refine the callable target:
function name, function-block instance, or method receiver.

### 3.1 Shared Call Syntax

```text
callable(arguments);
```

| Call style | Syntax | Example |
|------------|--------|---------|
| Formal | `param := value`, `param => target` | `ADD(IN1 := A, IN2 := B)` |
| Non-formal | positional | `ADD(A, B)` |

Shared rules:

- Formal calls assign inputs/in-outs with `:=` and outputs with `=>`; ordering
  is not significant for binding. (IEC 61131-3 Ed.3, 6.6.1.4.2)
- Actuals are evaluated exactly once, left to right in source order. Formal
  names do not reorder evaluation. An input takes the value that its actual has
  at its source position, also when the call of a later actual changes the
  variable, or, for a function block's or a program's input, the input itself.
  An `ARRAY[*]` input takes no value: it is the caller's array (specification 03
  §6). A writable actual is resolved once at its source position: with
  `k = 0`, `Read(first => k, second => a[k])` writes `second` to `a[0]`,
  whatever it writes to `k`.
- Formal calls may omit inputs and outputs. A function or method input then
  uses its declaration initializer or type default for that call. An omitted
  function-block input uses the instance's stored input, initialized from its
  declaration initializer or type default when the instance is created. An
  omitted output has no caller copy target. (IEC 61131-3 Ed.3, 6.6.1.4.2)
- `VAR_IN_OUT` is never optional. Its actual must be a writable, non-constant
  variable of the exact compatible type; no implicit conversion and no value of
  an expression is permitted. The variable may be one of a call: a `VAR_TEMP`,
  or a `VAR`, an output, an in-out or the result of a function or a method.
  Its inputs are no such variable, as the list of 6.6.1.4.1 has no `VAR_INPUT`.
  (IEC 61131-3 Ed.3, 6.6.1.4.1 and 6.6.1.6)
- Under a CODESYS `vendor_profile` (specification 14) an actual for a
  `REFERENCE TO` input that is a value binds the input to the variable the
  actual names, as `input REF= variable` binds it: CODESYS's
  `fbDoIt(riInput := iValue)` is the reference form of
  `fbDoIt_1(piInput := ADR(iValue))`. The actual must be a variable that
  `REF=` could bind: writable, not `CONSTANT`, and of the referenced type, with
  no implicit conversion; a value that names no variable is an error. A
  reference given to such an input binds it to the variable the reference
  names, `NULL` clears it and an instance binds it to that instance, as each
  binds a `REF_TO`; any actual for a `REF_TO` input, and every actual under the
  IEC rules, are taken as an assignment to a `REF_TO` takes them. The copy of
  `:=` into a `REFERENCE TO` (§2, rule 5) is the assignment statement's alone.
  A function block's input keeps its binding for a later call that leaves the
  input out
  ([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md)
  DEV-031).
- A complete non-formal call supplies every declared input, output, and in-out
  in declaration order, excluding execution-control parameters `EN` and
  `ENO`. Positional outputs and in-outs therefore require writable actuals.
  (IEC 61131-3 Ed.3, 6.6.1.4.2)
- IEC calls do not mix formal and non-formal styles. truST intentionally also
  accepts a positional prefix followed by formal assignments, but rejects any
  positional argument after the first formal assignment. This non-portable
  extension is recorded as
  [`DEV-018`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md#2026-07-26---mixed-positional-prefix-and-formal-suffix-calls).
- In that extension, the positional prefix occupies consecutive eligible
  parameters in declaration order, excluding `EN` and `ENO`. The formal suffix
  may be written in any order but cannot bind a parameter already occupied by
  the prefix.
- `=>` is only valid for `VAR_OUTPUT` / `ENO` bindings and is invalid for
  non-output parameters. `:=` is valid only for `VAR_INPUT`, `VAR_IN_OUT`, and
  `EN`. (IEC 61131-3 Ed.3, 6.6.1.4.2)
- An empty binding — `output =>` or `input :=` with no target, at the end of
  the argument list or before a comma — is an error under the IEC rules
  ("expected expression" at the delimiter after the operator; IEC 61131-3
  Ed.3, 6.6.1.4.2). Under a CODESYS `vendor_profile` (specification 14) it
  skips that parameter: an output stays unconnected and an input keeps its
  held value; no missing-binding diagnostic fires (`IEC_DEVIATIONS.md`
  DEV-032). `?=` still requires a target under both — a dangling `?=` remains
  a parse error.
- A named parameter may appear at most once and must belong to the selected
  callable.
- The same caller storage, including overlapping aggregate projections, cannot
  be connected to more than one writable `VAR_OUTPUT`, `VAR_IN_OUT`, or `ENO`
  parameter in one call. Such a call is ambiguous and rejected. Reading a
  storage location as an input while mapping it once as writable is valid.
- On normal return, all output/in-out values are captured, all targets are
  validated, and the transfer commits as a unit. A target failure cannot leave
  an earlier target written.
- `EN` is evaluated first even when written later. `EN := FALSE` skips every
  other actual, target resolution, and the body, preserves caller targets and
  function-block/receiver state, copies only `FALSE` to a connected `ENO`, and
  returns the declared type default for a value-producing callable. See
  [`IEC_DECISIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DECISIONS.md#2026-07-30---pou-call-evaluation-execution-control-and-output-transfer).

At the parser boundary, an empty argument list and complete positional or
formal argument lists are accepted without claiming callable resolution or
type compatibility. A positional prefix followed by a formal suffix is
retained for the documented truST extension. A positional actual after the
first formal actual is also retained as a complete call node so semantic
analysis can issue the binding diagnostic; parser acceptance does not make
that ordering valid. Named `:=` and `=>` forms preserve their operator and
target syntax, including selected, indexed, and dereferenced output targets.

The parser rejects a leading comma, a doubled trailing comma, a missing comma
between actuals, an unclosed argument list, or a call statement without its
required terminator. Recovery stops at the bounded call or statement boundary
and must not reinterpret a malformed actual as a sibling statement.

A named actual without a value (`Value := )`, `Done =>,`) parses, so that a
CODESYS project reads (IEC 61131-3 Ed.3 §6.6.1.4.2 assigns a value with `:=`
and a variable with `=>`). Semantic analysis reports it as "expected
expression" at the delimiter after the operator, unless the project's
`vendor_profile` selects the CODESYS rules, which leave such an input unbound
(it takes its initial value) and discard such an output
([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md)
DEV-032; specification 14). `?=` always needs its target.

### 3.2 Function Calls

Functions may appear as standalone call statements or inside expressions:

```text
function_name(parameters);
variable := function_name(parameters);
```

Examples:

```
Y := SIN(X);
Z := MAX(A, B, C);
Distance := SQRT(X**2 + Y**2);
LogMessage('System started');
Result := SafeDivide(EN := Enabled, A := Num, B := Den, ENO => Success);
```

### 3.3 Function Block Calls

Function-block calls execute an instance and may update or read retained state:

```text
fb_instance(parameters);
```

Examples:

```
MyTimer(IN := Start, PT := T#5s);
Elapsed := MyTimer.ET;
TimerDone := MyTimer.Q;
MyFB(EN := Condition, Input := X, ENO => WasExecuted);
```

Input assignment may happen inline or through the instance fields before the
call:

```
MyTimer.IN := Start;
MyTimer.PT := T#5s;
MyTimer();

MyTimer(PT := T#10s);
```

### 3.4 Method Calls

Methods are invoked on an instance receiver:

```text
instance.method_name(parameters);
```

Examples:

```
Motor1.Start();
Motor1.SetSpeed(NewSpeed := 1000);
Status := Motor1.GetStatus();
```

A method of the enclosing POU is additionally callable by bare name without a
receiver (implicit self) — program-scoped methods (e!COCKPIT dialect, spec 04
§4) and methods of the enclosing function block. From other POUs a
program-scoped method resolves through the program-singleton member access
(`ProgramName.method_name(parameters)`, spec 04 §4), which only the CODESYS
profile provides (`docs/IEC_DEVIATIONS.md` DEV-030). Scope variables keep
precedence over the enclosing-POU member scan, and arguments and the return
value follow the shared call rules above.

### 3.5 Textual Action Calls (CODESYS vendor extension; spec 04 §8)

An action declared inside a `FUNCTION_BLOCK` or `PROGRAM` is invoked by its
bare name inside the owning POU body, or through a function-block instance
(`instance.action_name()`). An action call takes no arguments, returns no
value, and is invalid in value position. In call position a scope variable
with the same spelling shadows the action; otherwise the callee resolves as a
function first and then as an owner-scoped action or method, and an
unresolved name keeps the ordinary undefined-function diagnostic. Calling a
program's action through the program's name (`ProgramName.action_name()`) is
program-singleton access, which only the CODESYS profile provides (DEV-030).

## 4. RETURN Statement (Section 7.3.3.2.4; truST DEV-022)

### Syntax

```
RETURN;
// or
RETURN expression;  // truST extension for functions/value-returning methods
```

### Examples

```
FUNCTION Max : INT
VAR_INPUT A, B: INT; END_VAR
  IF A > B THEN
    RETURN A;
  END_IF;
  RETURN B;
END_FUNCTION

// In FB/Program (early exit)
IF Error THEN
  RETURN;
END_IF;
```

### Rules

1. IEC 61131-3 Ed.3 section 7.3.3.2.4 defines bare `RETURN`. The
   value-bearing `RETURN expression;` form is the truST extension recorded as
   `DEV-022`.
2. `RETURN expression;` is valid only for functions and methods with a return
   value, and the expression must be compatible with that declared type.
3. `RETURN;` is also valid for functions and methods when the implicit return
   variable has already been assigned on that control-flow path.
4. In programs, function blocks, and procedures, `RETURN;` performs an early
   exit. A value-bearing return is rejected there.
5. In a function or method whose result is a reference, `RETURN expression;`
   gives the result as an assignment to a `REF_TO` does, whatever the
   result's spelling (§2, rule 5): a reference binds the result to the
   variable it names, and a value of the referenced type is written through
   it. So `RETURN r;` returns the reference `r`, where `F := r` copies under
   a CODESYS `vendor_profile` into the variable that `F` names.

## 5. IF Statement (Section 7.3.3.3.2)

### Syntax

```
IF condition THEN
  statements
END_IF;

IF condition THEN
  statements
ELSE
  statements
END_IF;

IF condition1 THEN
  statements
ELSIF condition2 THEN
  statements
ELSIF condition3 THEN
  statements
ELSE
  statements
END_IF;
```

### Examples

```
// Simple IF
IF Temperature > MaxTemp THEN
  Alarm := TRUE;
END_IF;

// IF-ELSE
IF Sensor THEN
  Output := TRUE;
ELSE
  Output := FALSE;
END_IF;

// IF-ELSIF-ELSE (quadratic formula)
D := B*B - 4.0*A*C;
IF D < 0.0 THEN
  NROOTS := 0;
ELSIF D = 0.0 THEN
  NROOTS := 1;
  X1 := -B / (2.0*A);
ELSE
  NROOTS := 2;
  X1 := (-B + SQRT(D)) / (2.0*A);
  X2 := (-B - SQRT(D)) / (2.0*A);
END_IF;
```

### Rules

1. Conditions must evaluate to BOOL
2. ELSIF can appear multiple times
3. ELSE is optional
4. First TRUE condition's block executes; rest skipped

## 6. CASE Statement (Section 7.3.3.3.3)

### Syntax

```
CASE selector OF
  value1: statements
  value2, value3: statements
  value4..value5: statements
  ELSE statements
END_CASE;
```

### Examples

```
// With integer selector
CASE Mode OF
  0: Output := 'Idle';
  1: Output := 'Running';
  2: Output := 'Paused';
  ELSE Output := 'Unknown';
END_CASE;

// Multiple values and ranges
TW := WORD_BCD_TO_INT(THUMBWHEEL);
TW_ERROR := 0;
CASE TW OF
  1, 5:     DISPLAY := OVEN_TEMP;
  2:        DISPLAY := MOTOR_SPEED;
  3:        DISPLAY := GROSS - TARE;
  4, 6..10: DISPLAY := STATUS(TW - 4);
  ELSE
    DISPLAY := 0;
    TW_ERROR := 1;
END_CASE;

// With enumeration
CASE TrafficLight OF
  Green:  AllowPass := TRUE;
  Amber:  AllowPass := FALSE; PrepareStop := TRUE;
  Red:    AllowPass := FALSE; PrepareStop := FALSE;
END_CASE;
```

### Rules

1. Selector must be an elementary data type. (IEC 61131-3 Ed.3, 7.3.3.3.3)
2. Case labels are literals, enumerated values, constants, or subranges; label types must
   match the selector. A constant is named alone or with its namespaces in front
   (`Errors.ERR_OK`; IEC 61131-3 Annex A, `Case_List_Elem : Subrange | Constant_Expr`); one
   without an initial value has its type's, such as 0.
   Unqualified enum members, typed enum literals
   (`Type#Value`), and the reviewed truST qualified enum-member spelling
   (`Type.Member`) are accepted. Parsing the qualified spelling does not bypass
   semantic enum resolution or selector compatibility. (IEC 61131-3 Ed.3,
   7.3.3.3.3; Table 72)
3. Ranges use `..` syntax (e.g., `1..10`); multiple values are comma-separated.
   Integer range bounds are inclusive constant expressions of the selector
   type. The lower bound must not exceed the upper bound; a range whose bounds the check
   does not work out (rule 6) and whose lower one is the greater matches no value.
4. ELSE executes when the selector matches no label; otherwise no statements execute (ELSE optional). (IEC 61131-3 Ed.3, 7.3.3.3.3)
5. trust-hir warns when ELSE is omitted unless the selector is an enum and the labels cover all enum values.
6. Duplicate scalar labels, scalar/range collisions, and overlapping ranges are
   compile-time errors after constant evaluation. The closed truST policy is
   recorded in `docs/IEC_DECISIONS.md`. A constant whose number the check does not
   work out, such as one whose initial value is a conversion or one without an initial
   value, is compared with no other label; rule 7 says which branch runs when two match.
7. The selector is evaluated exactly once. Accepted source has disjoint labels, except as rule 6 says;
   the selected branch is the first matching branch in source order.

## 7. FOR Statement (Section 7.3.3.4.2)

### Syntax

```
FOR control_var := initial TO final DO
  statements
END_FOR;

FOR control_var := initial TO final BY increment DO
  statements
END_FOR;
```

### Examples

```
// Simple FOR loop
FOR I := 1 TO 10 DO
  Sum := Sum + I;
END_FOR;

// With step value
FOR I := 0 TO 100 BY 10 DO
  Values[I / 10] := GetSample(I);
END_FOR;

// Counting down
FOR I := 10 TO 1 BY -1 DO
  Countdown[I] := I;
END_FOR;

// Search with EXIT
J := 101;
FOR I := 1 TO 100 BY 2 DO
  IF WORDS[I] = 'KEY' THEN
    J := I;
    EXIT;
  END_IF;
END_FOR;
```

### Rules

1. Control variable, initial, and final must be expressions of the same integer
   type (ANY_INT).
2. Increment must be an expression of the same integer type.
3. If BY is omitted, increment defaults to 1 in the control variable's type.
4. Initial, final, and increment are evaluated exactly once, in that order,
   before the first termination test. Their values are captured for the loop.
5. The control variable and variables used by the initial and final
   expressions must NOT be modified in the loop body. A variable used only by
   the captured increment may be modified.
6. Test is performed at the start of each iteration.
7. A zero increment is `RuntimeError::ForStepZero` before any control-variable
   or body mutation. Increment overflow is `RuntimeError::Overflow` before a
   wrapped value can be stored.
8. On normal completion the control variable holds the first value beyond the
   bound. A zero-iteration loop leaves it at the initial value. `EXIT` leaves
   the current iteration value, and `CONTINUE` performs the normal increment.
   These closed implementer-specific choices are recorded in
   `docs/IEC_DECISIONS.md`.

### Termination Test

- Positive increment: terminates when `control_var > final`
- Negative increment: terminates when `control_var < final`
- A positive increment with `initial > final`, or a negative increment with
  `initial < final`, executes zero iterations.

## 8. WHILE Statement (Section 7.3.3.4.3)

### Syntax

```
WHILE condition DO
  statements
END_WHILE;
```

### Examples

```
// Basic WHILE
J := 1;
WHILE J <= 100 AND WORDS[J] <> 'KEY' DO
  J := J + 2;
END_WHILE;

// Processing until complete
WHILE NOT ProcessComplete DO
  ProcessNextItem();
END_WHILE;
```

### Rules

1. Condition must evaluate to BOOL
2. Condition tested BEFORE each iteration
3. If condition is initially FALSE, body never executes
4. Error if termination cannot be guaranteed (infinite loop)
5. Should NOT be used for inter-process synchronization

Implementation note (trust-hir): termination-guarantee analysis is not implemented; see `docs/IEC_DEVIATIONS.md`.

## 9. REPEAT Statement (Section 7.3.3.4.4)

### Syntax

```
REPEAT
  statements
UNTIL condition
END_REPEAT;
```

### Examples

```
// Basic REPEAT
J := -1;
REPEAT
  J := J + 2;
UNTIL J = 101 OR WORDS[J] = 'KEY'
END_REPEAT;

// Read until valid
REPEAT
  Value := ReadInput();
UNTIL Value >= 0 AND Value <= 100
END_REPEAT;
```

### Rules

1. Condition must evaluate to BOOL
2. Condition tested AFTER each iteration
3. Body executes AT LEAST ONCE
4. Loop terminates when condition becomes TRUE
5. Error if termination cannot be guaranteed

Implementation note (trust-hir): termination-guarantee analysis is not implemented; see `docs/IEC_DEVIATIONS.md`.

## 10. EXIT Statement (Section 7.3.3.4.6)

### Syntax

```
EXIT;
```

### Behavior

Exits the innermost enclosing loop (FOR, WHILE, or REPEAT).

### Example

```
SUM := 0;
FOR I := 1 TO 3 DO
  FOR J := 1 TO 2 DO
    SUM := SUM + 1;
    IF FLAG THEN
      EXIT;           // Exits inner FOR loop only
    END_IF;
    SUM := SUM + 1;
  END_FOR;
  SUM := SUM + 1;
END_FOR;
// If FLAG=FALSE: SUM=15
// If FLAG=TRUE:  SUM=6
```

### Rules

1. Must be inside a loop
2. Only exits innermost loop
3. If EXIT supported, it must work for all loop types (FOR, WHILE, REPEAT)

## 11. CONTINUE Statement (Section 7.3.3.4.5)

### Syntax

```
CONTINUE;
```

### Behavior

Jumps to the end of the current iteration, proceeding to the next iteration.

### Example

```
SUM := 0;
FOR I := 1 TO 3 DO
  FOR J := 1 TO 2 DO
    SUM := SUM + 1;
    IF FLAG THEN
      CONTINUE;       // Skip rest of inner loop body
    END_IF;
    SUM := SUM + 1;
  END_FOR;
  SUM := SUM + 1;
END_FOR;
// If FLAG=FALSE: SUM=15
// If FLAG=TRUE:  SUM=9
```

### Rules

1. Must be inside a loop
2. Affects only innermost loop
3. If CONTINUE supported, it must work for all loop types

## 12. Label Statement (Section 7.3.3, Table 72)

### Syntax

```
label: statement
```

### Examples

```
Start: X := 1;
JMP Start;
```

### Rules

1. Labels are identifiers and are case-insensitive
2. Labels are scoped to the enclosing POU or ACTION body; every ACTION has its
   own label scope
3. Labels must be unique within the same label scope
4. JMP targets must resolve to a label in the same scope (Table 72)
5. A jump cannot enter or leave an `ACTION...END_ACTION` construct (IEC
   61131-3 Ed.3 §8.1.6)

## 13. JMP Statement

### Syntax

```text
JMP label;
```

### Rules

1. `label` must resolve to a declared label in the same POU or ACTION body
2. Forward and backward jumps are both allowed after label resolution
3. A target in an enclosing POU is not visible from an ACTION, and a target in
   an ACTION is not visible from the enclosing POU or another ACTION
4. Reachability diagnostics currently cover terminator-following statements and
   constant-branch dead code; full CFG-based jump analysis is still pending

### Example

```text
Start: X := 1;
JMP Start;
```

## 14. Empty Statement

### Syntax

```
;
```

### Use Case

Placeholder where statement is syntactically required but no action needed.

```
CASE Mode OF
  0: ;                    // Do nothing for mode 0
  1: ProcessMode1();
  2: ProcessMode2();
END_CASE;
```

## 15. Exception Handling: `__TRY` (CODESYS vendor extension)

CODESYS's exception handling, `__TRY`, `__CATCH`, `__FINALLY` and `__ENDTRY` (CODESYS help, "Operator:
__TRY, __CATCH, __FINALLY, __ENDTRY"), under every profile: the four words are reserved
(specification 01), and IEC 61131-3 forbids `__` in an identifier (§6.1.2), so no IEC program
changes. IEC 61131-3 has no exception handling, so a program that uses it is not portable to other
IEC implementations.

### Syntax

```
__TRY
    <statements>
__CATCH(<variable>)
    <statements>
__FINALLY
    <statements>
__ENDTRY
```

`__CATCH` and `__FINALLY` are each optional, but one of them is required. The catch variable is a
variable of the type `__SYSTEM.ExceptionCode`.

### `__SYSTEM.ExceptionCode`

A built-in enumeration with the base type `UDINT` and CODESYS's values. A variable is declared
`exc : __SYSTEM.ExceptionCode;`, and a value is written `__SYSTEM.ExceptionCode.RTSEXCPT_DIVIDEBYZERO`.

| Value | Code | Value | Code |
|---|---|---|---|
| `RTSEXCPT_UNKNOWN` | `16#FFFFFFFF` | `RTSEXCPT_NOEXCEPTION` | `16#00000000` |
| `RTSEXCPT_WATCHDOG` | `16#00000010` | `RTSEXCPT_HARDWAREWATCHDOG` | `16#00000011` |
| `RTSEXCPT_IO_CONFIG_ERROR` | `16#00000012` | `RTSEXCPT_PROGRAMCHECKSUM` | `16#00000013` |
| `RTSEXCPT_FIELDBUS_ERROR` | `16#00000014` | `RTSEXCPT_IOUPDATE_ERROR` | `16#00000015` |
| `RTSEXCPT_CYCLE_TIME_EXCEED` | `16#00000016` | `RTSEXCPT_ONLCHANGE_PROGRAM_EXCEEDED` | `16#00000017` |
| `RTSEXCPT_UNRESOLVED_EXTREFS` | `16#00000018` | `RTSEXCPT_DOWNLOAD_REJECTED` | `16#00000019` |
| `RTSEXCPT_BOOTPROJECT_REJECTED_DUE_RETAIN_ERROR` | `16#0000001A` | `RTSEXCPT_LOADBOOTPROJECT_FAILED` | `16#0000001B` |
| `RTSEXCPT_OUT_OF_MEMORY` | `16#0000001C` | `RTSEXCPT_RETAIN_MEMORY_ERROR` | `16#0000001D` |
| `RTSEXCPT_BOOTPROJECT_CRASH` | `16#0000001E` | `RTSEXCPT_BOOTPROJECTTARGETMISMATCH` | `16#00000021` |
| `RTSEXCPT_SCHEDULEERROR` | `16#00000022` | `RTSEXCPT_FILE_CHECKSUM_ERR` | `16#00000023` |
| `RTSEXCPT_RETAIN_IDENTITY_MISMATCH` | `16#00000024` | `RTSEXCPT_IEC_TASK_CONFIG_ERROR` | `16#00000025` |
| `RTSEXCPT_APP_TARGET_MISMATCH` | `16#00000026` | `RTSEXCPT_ILLEGAL_INSTRUCTION` | `16#00000050` |
| `RTSEXCPT_ACCESS_VIOLATION` | `16#00000051` | `RTSEXCPT_PRIV_INSTRUCTION` | `16#00000052` |
| `RTSEXCPT_IN_PAGE_ERROR` | `16#00000053` | `RTSEXCPT_STACK_OVERFLOW` | `16#00000054` |
| `RTSEXCPT_INVALID_DISPOSITION` | `16#00000055` | `RTSEXCPT_INVALID_HANDLE` | `16#00000056` |
| `RTSEXCPT_GUARD_PAGE` | `16#00000057` | `RTSEXCPT_DOUBLE_FAULT` | `16#00000058` |
| `RTSEXCPT_INVALID_OPCODE` | `16#00000059` | `RTSEXCPT_MISALIGNMENT` | `16#00000100` |
| `RTSEXCPT_ARRAYBOUNDS` | `16#00000101` | `RTSEXCPT_DIVIDEBYZERO` | `16#00000102` |
| `RTSEXCPT_OVERFLOW` | `16#00000103` | `RTSEXCPT_NONCONTINUABLE` | `16#00000104` |
| `RTSEXCPT_PROCESSORLOAD_WATCHDOG` | `16#00000105` | `RTSEXCPT_FPU_ERROR` | `16#00000150` |
| `RTSEXCPT_FPU_DENORMAL_OPERAND` | `16#00000151` | `RTSEXCPT_FPU_DIVIDEBYZERO` | `16#00000152` |
| `RTSEXCPT_FPU_INEXACT_RESULT` | `16#00000153` | `RTSEXCPT_FPU_INVALID_OPERATION` | `16#00000154` |
| `RTSEXCPT_FPU_OVERFLOW` | `16#00000155` | `RTSEXCPT_FPU_STACK_CHECK` | `16#00000156` |
| `RTSEXCPT_FPU_UNDERFLOW` | `16#00000157` | `RTSEXCPT_VENDOR_EXCEPTION_BASE` | `16#00002000` |
| `RTSEXCPT_USER_EXCEPTION_BASE` | `16#00010000` | | |

### Behavior

1. The statements after `__TRY` run. When one of them raises a runtime error that the table below
   handles, the rest of them are skipped, the catch variable takes the error's code, the
   statements after `__CATCH` run, then those after `__FINALLY`, and execution continues after
   `__ENDTRY`. The error is handled, so the scan does not fault.
2. Without an error, the statements after `__FINALLY` run after those after `__TRY`.
3. Without `__CATCH`, an error runs the statements after `__FINALLY`, then faults the scan as it
   would without `__TRY`.
4. An error in the statements after `__CATCH` runs those after `__FINALLY`, then goes on as an
   error of the statement that holds the `__TRY`: an enclosing `__TRY` handles it, else it faults
   the scan. An error in the statements after `__FINALLY` goes on the same way.
5. `RETURN`, and an `EXIT` or a `CONTINUE` of a loop around the `__TRY`, in the statements after
   `__TRY` or `__CATCH`, leave the construct after the statements after `__FINALLY` have run, as
   they would have left without it. They are refused in the statements after `__FINALLY` (E206), and
   so is a `JMP` into or out of the construct.
6. The runtime errors that `__TRY` handles, and their codes (specification 10 §10.2):

    | Runtime error | Code |
    |---|---|
    | integer division by zero, `MOD` by zero | `RTSEXCPT_DIVIDEBYZERO` |
    | overflow of an integer, a duration, a date or a time | `RTSEXCPT_OVERFLOW` |
    | array or character index outside its bounds | `RTSEXCPT_ARRAYBOUNDS` |
    | dereference of `NULL`, a reference whose target is gone | `RTSEXCPT_ACCESS_VIOLATION` |
    | call depth exceeded | `RTSEXCPT_STACK_OVERFLOW` |
    | a non-finite real where a finite one is required | `RTSEXCPT_FPU_INVALID_OPERATION` |
    | a value outside its subrange, a `FOR` step of zero, an integer that is no value of its enumeration, a text over 65,535 characters, a Rust POU's own fault (specification 48 RU-14) | `RTSEXCPT_UNKNOWN` |

    It never handles the statement budget (specification 44 §8.4), the task stack's margin (§8.5),
    the CPU's memory protection (§10.5), a module's internal fault (§8.6) or a test's failed
    assertion: they end the scan whatever `__TRY` says, so that a looping, exhausted or damaged
    program cannot hide behind it, and a test still fails.

### Example (the CODESYS help's, Example 154)

```
FUNCTION Tester : UDINT
VAR_INPUT
    count : UDINT;
END_VAR
VAR_OUTPUT
    strExceptionText : STRING;
END_VAR
VAR
    exc : __SYSTEM.ExceptionCode;
END_VAR
__TRY
    Tester := tryFun(count := count, testcase := g_testcase);
__CATCH(exc)
    HandleException(exc, strExceptionText => strExceptionText);
__FINALLY
    GVL.g_count := GVL.g_count + 2;
__ENDTRY
```

## Implementation Notes for trust-syntax Parser

### AST Node Types

```
Statement
├── Assignment (variable: LValue, expression: Expression)
├── AssignmentAttempt (variable: LValue, expression: Expression)
├── FunctionCall (name: String, arguments: [Argument])
├── FBCall (instance: String, arguments: [Argument])
├── MethodCall (object: Expression, method: String, arguments: [Argument])
├── Return (expression: Option<Expression>)
├── If (condition: Expression, then_branch: [Statement],
│       elsif_branches: [(Expression, [Statement])], else_branch: Option<[Statement]>)
├── Case (selector: Expression, cases: [(CaseLabel, [Statement])], else_branch: Option<[Statement]>)
├── For (control_var: String, initial: Expression, final: Expression,
│        step: Option<Expression>, body: [Statement])
├── While (condition: Expression, body: [Statement])
├── Repeat (body: [Statement], condition: Expression)
├── Exit
├── Continue
├── Label (name: String, statement: Statement)
└── Empty
```

### Parsing Considerations

1. Simple statements end with `;`; block statements end with their matching
   `END_xxx;` terminator.
2. IF/CASE/FOR/WHILE/REPEAT are block statements
3. Nested blocks must match correctly
4. CASE labels can be values, ranges, or comma-separated lists
5. FOR increment can be negative

#### Malformed-source recovery

IEC 61131-3 Ed.3 section 7.3.3.3, sections 7.3.3.4.2 through
7.3.3.4.4, and Table 72 define the required selection and iteration syntax;
section 6.3.2 and Table 5 define numeric and typed-literal syntax. The
documented `#identifier` extension is governed by
`docs/specs/01-lexical-elements.md`, and test-POU terminators are governed by
`docs/specs/04-pou-declarations.md`. truST applies the following fail-closed
product recovery contract whenever these accepted source forms are malformed:

- missing `THEN` after `ELSIF`, `OF` after a `CASE` selector, or `:` after a
  CASE label produces a parse diagnostic;
- a `FOR` statement diagnoses a missing control variable, `:=`, `TO`, or `DO`;
- `WHILE` diagnoses a missing `DO`, and `REPEAT` diagnoses a missing `UNTIL`;
- missing block or POU terminators diagnose before an outer terminator or
  end-of-file is consumed;
- a missing statement semicolon diagnoses at the following statement boundary,
  and a missing `THEN` after an `IF` condition diagnoses before its body;
- a typed based numeric literal with a leading sign remains represented in the
  partial tree but produces the stable invalid-leading-sign diagnostic;
- the truST `#identifier` extension diagnoses a number sign without its
  required following identifier;
- unknown tokens are diagnosed and recovery advances or stops at a known
  statement/block synchronization boundary; and
- unclosed expression delimiters and excessive nesting terminate through
  bounded recovery with a diagnostic.

Within a bounded expression-recovery scan, a comma or closing delimiter is a
top-level synchronization token only when no nested parenthesis or bracket is
open. Balanced nested parentheses and brackets therefore leave the owning
closing delimiter available to close the outer construct. If a nested bracket
remains open, an encountered parenthesis cannot close the outer construct; the
scan stops at the next configured statement boundary and leaves that boundary
available to its owner.

Recovery may retain an incomplete syntax node so editor features can continue,
but any such diagnostic makes the parse unsuccessful. The partial tree is not
an accepted program and cannot be compiled as one.

### Semantic Analysis

1. Type check all expressions
2. Verify control variable constraints in FOR
3. Ensure EXIT/CONTINUE are inside loops
4. Check CASE label uniqueness and type compatibility
5. Verify assignment target is modifiable

## Error Conditions

### Compile-time Errors

1. Type mismatch in assignment
2. Assignment to CONSTANT or VAR_INPUT
3. EXIT/CONTINUE outside loop
4. Duplicate CASE labels
5. CASE label type mismatch
6. Non-boolean condition in IF/WHILE/REPEAT
7. FOR control variable not integer type
8. JMP target label not declared in scope
9. Duplicate label declaration

### Runtime Errors

1. FOR increment evaluates to zero
2. FOR increment overflows the control variable type
3. Division by zero in expression
4. Array index out of bounds
5. Null reference dereference

An unmatched `CASE` without `ELSE` completes without executing a branch; it is
not a runtime error (IEC 61131-3 Ed.3 section 7.3.3.3.3).
