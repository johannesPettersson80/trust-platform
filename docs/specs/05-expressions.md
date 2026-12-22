# Expressions

IEC 61131-3 Edition 3.0 (2013) - Section 7.3.2

This specification defines expression syntax and operator precedence for trust-syntax parser and trust-hir type checking.

## 1. Expression Overview

An expression is a construct which, when evaluated, yields a value corresponding to one of the data types.

### Expression Components

Expressions are composed of:
1. **Operands**: Literals, enumerated values, variables, function calls, method calls
2. **Operators**: Arithmetic, logical, comparison, etc.
3. **Parentheses**: For grouping and precedence control

### Maximum Length

The maximum allowed length of expressions is Implementer specific.

## 2. Operators (Table 71, Section 7.3.2)

### Complete Operator Table with Precedence

| Precedence | Operation | Symbol | Example | Associativity |
|------------|-----------|--------|---------|---------------|
| 11 (highest) | Parentheses | `(expr)` | `(A+B)/C` | N/A |
| 10 | Function/Method call | `name(args)` | `SIN(X)`, `obj.method(Y)` | Left-to-right |
| 9 | Dereference ([§4.4](#44-reference-operators)) | `^` | `ptr^` | Left-to-right |
| 8 | Unary operators ([§4.1](#41-arithmetic-operators), [§4.3](#43-logicalboolean-operators)) | `-`, `+`, `NOT` | `-A`, `+B`, `NOT C` | Right-to-left |
| 7 | Exponentiation ([§4.1](#41-arithmetic-operators)) | `**` | `A**B` | Left-to-right |
| 6 | Multiplicative ([§4.1](#41-arithmetic-operators)) | `*`, `/`, `MOD` | `A*B`, `A/B`, `A MOD B` | Left-to-right |
| 5 | Additive ([§4.1](#41-arithmetic-operators)) | `+`, `-` | `A+B`, `A-B` | Left-to-right |
| 4 | Comparison ([§4.2](#42-comparison-operators)) | `<`, `>`, `<=`, `>=`, `=`, `<>` | `A<B`, `A=B` | Left-to-right |
| 3 | Boolean AND ([§4.3](#43-logicalboolean-operators)) | `&`, `AND` | `A&B`, `A AND B` | Left-to-right |
| 2 | Boolean XOR ([§4.3](#43-logicalboolean-operators)) | `XOR` | `A XOR B` | Left-to-right |
| 1 (lowest) | Boolean OR ([§4.3](#43-logicalboolean-operators)) | `OR` | `A OR B` | Left-to-right |

## 3. Evaluation Rules

### Operator precedence

Operators with higher precedence are applied first.

```
A + B - C * ABS(D)
// Evaluated as: A + B - (C * ABS(D))
// With A=1, B=2, C=3, D=4: 1 + 2 - 12 = -9

(A + B - C) * ABS(D)
// Evaluated as: ((A + B) - C) * ABS(D)
// With A=1, B=2, C=3, D=4: (1 + 2 - 3) * 4 = 0
```

### Rule 2: Left-to-Right for Equal Precedence

```
A + B + C
// Evaluated as: (A + B) + C

A / B / C
// Evaluated as: (A / B) / C
```

### Rule 3: Left Operand First

When an operator has two operands, the leftmost operand is evaluated first.

```
SIN(A) * COS(B)
// 1. Evaluate SIN(A)
// 2. Evaluate COS(B)
// 3. Multiply results
```

An operand keeps the value that it has when it is evaluated. A function, a
method or a property that the right operand calls may change a variable that the
left operand names; the operator still takes the value that the left operand had
before the call:

```
x := 2;
sum := x + SetToFive(v := x);  // SetToFive writes 5 to its in-out v and gives 1
// sum is 2 + 1 = 3, and x is 5
```

The inputs of a standard function follow the same rule from left to right.

### Rule 4: Short-Circuit Evaluation (closed truST choice)

IEC 61131-3 Ed.3 section 7.3.2 makes the extent of Boolean evaluation
implementer-specific. truST uses this closed policy:

```
(A > B) & (C < D)
// If A <= B, the result is FALSE and (C < D) is not evaluated
```

- `BOOL AND` and `BOOL &` stop after a false left operand.
- `BOOL OR` stops after a true left operand.
- `BOOL XOR` evaluates both operands.
- Bit-string `AND`, `&`, `OR`, and `XOR` evaluate both operands.
- A skipped operand produces no call, fault, read, write, or other side effect.

This implementer choice is recorded in `docs/IEC_DECISIONS.md`.

### Rule 5: Function/Method in Expressions

Functions and methods with return values can be elements of expressions.

```
Result := SIN(X) + COS(Y) * 2.0;
Distance := obj.GetLength() + offset;
```

### Rule 5a: Debug/Watch Expressions (IEC-Aligned)

Debugger expressions (watch conditions, breakpoint conditions, hover) are parsed using the standard
expression grammar and operator precedence in Table 71. Only expression forms are permitted; no
statement constructs are allowed, and evaluation must be side-effect free. (IEC 61131-3 Ed.3,
§7.3.2, Table 71)

**Rules**:
- Use the same operator precedence and associativity as Table 71. (IEC 61131-3 Ed.3, Table 71)
- Disallow assignments, control-flow statements, and function block/method invocations.
- Allow only the explicit whitelist of pure standard functions defined by the
  debugger-evaluation product contract.

### Rule 6: Type Conversion

When operands require conversion, implicit conversion rules apply.

```
// Accuracy-preserving implicit widening
RealVar := IntVar + 5;        // INT can widen exactly to REAL

// Explicit required for narrowing
IntVar := REAL_TO_INT(RealVar);
```

Typed operands do not promote by a total “widest type” ordering. They must be
identical or have one accuracy-preserving widening direction defined by the
matrix in `docs/IEC_DECISIONS.md`. Arithmetic and comparisons add two
CODESYS-parity exceptions (`docs/IEC_DEVIATIONS.md` 2026-10-28): integer pairs
without a common type (`INT` with `UINT`) and integer/bit-string pairs compare through a common
magnitude, and two bit-string operands participate in `+ - * /` as unsigned
magnitudes whose result carries the wider operand's width (wrapping like the
vendor toolchain). Integer/real combinations that can lose accuracy, mixed
integer/bit-string *arithmetic* (`INT + UINT`, `WORD + INT`), and MOD on
bit-strings still require explicit conversion. A store of an integer as a bit string of its width,
or of a bit string as an integer of its width (`UINT := WORD`, `WORD := INT`), in an assignment or as
a call's argument, keeps the bits, as the explicit conversion does (DEV-037). A store into a wider
type extends the value first, a signed integer by its sign and any other by zeros (`UINT := BYTE`,
`DWORD := INT`); a store into a narrower type is a warning that the build does not compile yet
(specification 44, NX-09). Representable untyped numeric
literals are contextualized to the other typed operand.

## 4. Operator Categories

### 4.1 Arithmetic Operators

| Operator | Symbol | Left Operand | Right Operand | Result | Notes |
|----------|--------|--------------|---------------|--------|-------|
| Add | `+` | ANY_NUM | ANY_NUM | ANY_NUM | Also the temporal combinations in section 6.1 |
| Subtract | `-` | ANY_NUM | ANY_NUM | ANY_NUM | Also the temporal combinations in section 6.1 |
| Multiply | `*` | ANY_NUM or duration | ANY_NUM | Numeric result or the left duration type |
| Divide | `/` | ANY_NUM or duration | ANY_NUM | Numeric result or the left duration type |
| Modulo | `MOD` | ANY_INT | ANY_INT | ANY_INT | |
| Exponent | `**` | ANY_REAL | ANY_NUM | ANY_REAL | See deviation note below |
| Negate | `-` | - | ANY_NUM | ANY_NUM | Unary |
| Plus | `+` | - | ANY_NUM | ANY_NUM | Unary (identity) |

IEC 61131-3 Ed.3 section 6.6.2.5.8 and Table 29 require the exponentiation
base to be `ANY_REAL`. The reviewed host evaluator additionally returns
`INT#8` for `INT#2 ** INT#3`; that exact integer-base form is an intentional
extension recorded in
[`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md#2026-07-27---integer-base-exponentiation).
Other integer forms require separate specification behavior and proof.

### 4.2 Comparison Operators

| Operator | Symbol | Left Operand | Right Operand | Result |
|----------|--------|--------------|---------------|--------|
| Less than | `<` | ANY_ELEMENTARY | ANY_ELEMENTARY | BOOL |
| Greater than | `>` | ANY_ELEMENTARY | ANY_ELEMENTARY | BOOL |
| Less or equal | `<=` | ANY_ELEMENTARY | ANY_ELEMENTARY | BOOL |
| Greater or equal | `>=` | ANY_ELEMENTARY | ANY_ELEMENTARY | BOOL |
| Equal | `=` | ANY_ELEMENTARY | ANY_ELEMENTARY | BOOL |
| Not equal | `<>` | ANY_ELEMENTARY | ANY_ELEMENTARY | BOOL |

**Notes**:
- Operands must be identical or have one accuracy-preserving common type.
- String and wide-string comparison is lexicographic within the same string
  family.
- Each comparison produces `BOOL`. Consequently, a numeric chain such as
  `A < B < C` is rejected because its second comparison receives `BOOL` and a
  numeric operand; authors must write `(A < B) AND (B < C)`.

### 4.3 Logical/Boolean Operators

| Operator | Symbol | Left Operand | Right Operand | Result | Notes |
|----------|--------|--------------|---------------|--------|-------|
| AND | `AND`, `&` | BOOL | BOOL | BOOL | Bitwise for ANY_BIT |
| OR | `OR` | BOOL | BOOL | BOOL | Bitwise for ANY_BIT |
| XOR | `XOR` | BOOL | BOOL | BOOL | Bitwise for ANY_BIT |
| NOT | `NOT` | - | BOOL | BOOL | Bitwise for ANY_BIT |

**Bitwise Operations** (when applied to ANY_BIT types):

- `AND`, `&`, `OR`, and `XOR` operate on bit strings and produce the wider operand type when widths differ.
- `NOT` preserves the operand bit-string type.
- BOOL short-circuit and eager bit-string evaluation follow section 3.
- Under a CODESYS `vendor_profile` the operators take integers too, and work on their
  two's-complement bits (`docs/IEC_DEVIATIONS.md` DEV-065): `len := SHL(BYTE_TO_UINT(hi), 8) OR
  BYTE_TO_UINT(lo)`. `NOT` of an integer has the integer's type. Two integers give their common
  type (Rule 6), so `INT OR UINT`, which have none, is an error. An integer and a bit string give
  the wider of the two types, and the bit string's when both have one width. An operand of a
  narrower type is extended first, a signed integer by its sign and any other by zeros. An untyped
  literal takes the other operand's type (section 5.2.1); one that this type does not hold counts
  as the smallest bit string that holds it, so `i AND 16#FFFF` of an `INT` `i` is a `WORD`. In a
  constant expression, such as an initial value, the operators give what they give in a statement:
  `INT#-1 AND INT#6` is 6, `NOT INT#1` is -2, and `NOT 1` is 254 for a `UINT` and 16#FFFE for a
  `WORD`; operands that a statement refuses are refused there too. A string's length, a subrange's bound and an
  array's repetition count take no `NOT` and no negative operand of these operators, whose value
  depends on the operand's type. Under every other profile an integer operand is an error.

```
// BYTE operations
B1 := 16#F0;
B2 := 16#0F;
Result := B1 AND B2;  // Result = 16#00
Result := B1 OR B2;   // Result = 16#FF
Result := B1 XOR B2;  // Result = 16#FF
Result := NOT B1;     // Result = 16#0F
```

### 4.4 Reference Operators

| Operator | Symbol | Operand | Result | Notes |
|----------|--------|---------|--------|-------|
| Dereference | `^` | REF_TO T | T | Access referenced value |
| Reference | `REF(x)` | T | REF_TO T | Function, get reference |

```
VAR
  myInt: INT := 42;
  pInt: REF_TO INT;
END_VAR

pInt := REF(myInt);    // Get reference
pInt^ := 100;          // Dereference and assign
```

**Reference auto-dereference (CODESYS profile)**: under a CODESYS
`vendor_profile` (specification 14) a reference operand (`REF_TO T` or its
spelling `REFERENCE TO T`) in value position denotes the referenced value, as
CODESYS's `REFERENCE TO` does. Member access, indexing, arithmetic, and
assignment copy through the reference without `^`; `^` remains valid on
references. Assigned with `:=`, a `REFERENCE TO` is itself written through for
any value but `NULL`, another reference to a value of the same type included
(specification 06 §2, rule 5). Equality comparisons (`=`, `<>`) of a reference with a value or
with another reference compare the denoted values, and with `NULL` they test
whether the reference names nothing; ordering comparisons (`<`, `<=`, `>`,
`>=`) still require an explicit `^` dereference. `POINTER TO` operands keep requiring explicit `^` and
never participate in arithmetic. Under the IEC rules a reference is
dereferenced only with `^` (IEC 61131-3 Ed.3 §6.4.4.10.3): each of these uses
is an error, and `=`/`<>` of two references compares whether they name the same
variable
([`IEC_DEVIATIONS.md`](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/IEC_DEVIATIONS.md)
DEV-031).

## 5. Expression Types

### 5.1 Constant Expressions

Expressions that can be evaluated at compile time:

```
CONST_VAL := 3.14159 * 2.0;     // Compile-time constant
ARRAY_SIZE := 10 + 5;            // Used in declarations
```

Integer constant arithmetic folds exactly (`IEC_DEVIATIONS.md` DEV-038):
mixed signed×unsigned pairs and narrow-typed same-sign pairs evaluate in
exact wide math, so a representable magnitude — including values beyond
the operands' own width, such as `16 * 8` over narrow-fitting untyped
literals — does not fault at compile time and materializes as `LINT`
(negative) or `ULINT` (non-negative) before declaration-type coercion.
Typed `DINT`/`LINT` operands keep their fault-on-overflow contract, and
the runtime execution path keeps its stricter per-type semantics.

### 5.2 Primary Expressions

Basic building blocks:

```
42                  // Integer literal
3.14                // Real literal
TRUE                // Boolean literal
'Hello'             // String literal
T#1s500ms           // Duration literal
MyVar               // Variable reference
MyEnum#Value        // Enumerated value
#LocalVar           // Siemens SCL local reference (vendor extension)
```

An enumerated value names its type by a plain type name (IEC 61131-3 Ed.3 Annex A:
`Enum_Value : (Enum_Type_Name '#')? Identifier`), so a type declared in a namespace is named as the
namespace makes it visible: after `USING Control;` a program writes `PIDMode#Auto` for the Control
library's mode. `Control.PIDMode#Auto` is not an expression. Under the CODESYS profile the value can
also be named with dots, `Control.PIDMode.Auto`, the namespace-qualified member access of
specification 02 §3.1, as CODESYS names an enumeration value.

#### 5.2.1 Literal typing (implementer-specific)

- Untyped integer literals default to the **smallest integer type** that can represent the value.
  - Decimal literals prefer signed types (SINT → INT → DINT → LINT).
  - Based literals (`2#`, `8#`, `16#`) prefer unsigned types (USINT → UINT → UDINT → ULINT).
- Untyped real literals default to `LREAL`.
- Typed literal prefixes (e.g., `INT#`, `REAL#`, `WORD#`) always override.
- In assignments, returns, call arguments, initializers, CASE labels, and the operands of
  comparison, arithmetic and `AND`/`OR`/`XOR` operators, an untyped integer literal takes
  the expected or other operand's integer, bit-string (`BYTE`/`WORD`/`DWORD`/`LWORD`) or
  real type when its value is representable by that type (`d := 16#FFFF_FFFF` for a
  `DWORD`, `b := 256` stays an error for a `BYTE`). IEC 61131-3 Ed.3 §6.3.2 lets numeric
  literals that represent a positive integer be used as bit string literals.
- Where a bit string goes without a typed partner, an untyped integer literal is a bit string
  literal when it is a based number or a decimal one that is not negative (IEC 61131-3 Ed.3
  §6.3.2): the input of `SHL`, `SHR`, `ROL` and `ROR`, the operand of `NOT`, and both operands of
  `AND`, `OR`, `XOR` and `&`. The expression then takes the bit-string type where it goes,
  in the same places as above (an assignment's target, a return, a typed parameter, the other
  operand), when every literal's value fits that type; elsewhere it takes the smallest of `BYTE`,
  `WORD`, `DWORD` and `LWORD` that holds its literals, never `BOOL`. Beside a literal operand the
  expression and the literal take the wider of their two types. `w := SHL(16#0001, n)` for a `WORD`
  `w` shifts 16 bits, `SHL(16#01, n) = 16#8000` compares two `WORD`s, and `w := NOT 16#00FF` is
  `16#FF00`. A typed input keeps its own type whatever the result is stored in (IEC 61131-3 Ed.3
  §6.6.1.7.2): `w := SHL(BYTE#16#01, 8)` shifts a `BYTE` and stores `0`. A negative literal is no
  bit string literal and stays refused (`SHL(-1, n)`); see `docs/IEC_DECISIONS.md`,
  2026-11-19. Among the operands of a function of several inputs the expression counts with that
  smallest type, so `AND(SHL(16#01, n), w)` works in the `WORD` of `w`.
- An integer is no bit string, so under a CODESYS `vendor_profile`, where one stands beside such an
  expression or receives it, the expression keeps its smallest type: `u := SHL(1, 8)` for a `UINT`
  `u` shifts a `BYTE` and stores 0, and `u := SHL(UINT#1, 8)` stores 256. A negative literal beside
  an integer takes the integer's type (`i AND -2`).
- In the same places an untyped real literal takes the expected `REAL` or `LREAL` type, and
  the input of a typed conversion function is a call argument like any other:
  `REAL_TO_INT(2.5)` passes `2.5` as a `REAL`, and `SINT_TO_INT(5)` passes `5` as a `SINT`.
- The untyped integer literals `0` and `1` (and `BOOL#0`, `BOOL#1`) are Boolean data
  where a `BOOL` is expected: IEC 61131-3 Ed.3 §6.3.2 and Table 5 features 7 and 9.
  Another value, a typed integer such as `INT#1`, or an expression such as `1 + 0` is not.

IEC 61131-3 Ed.3 §6.3.3 and Tables 5–9 define literal forms but do not mandate a single default integer type; this project follows the smallest‑fit policy (see IEC‑DEC‑014).

#### 5.2.2 Siemens SCL local-reference prefix (extension)

`#identifier` is accepted as a `NameRef` in expression and statement contexts
as a documented Siemens SCL compatibility extension.
In the existing IEC and CODESYS language rules, including the `siemens`
preset, the prefix leaves name resolution unchanged (IEC §6.5.2.2 and
[09 §§1.2–1.3](09-semantic-rules.md)). A local declaration wins over
a same-named global. Without a local, an accessible global can resolve the
reference. Without either, the reference is undefined (E101).

### 5.3 Postfix Expressions

```
arr[5]              // Array subscript
struct.field        // Member access
func(a, b)          // Function call
fb.method(x)        // Method call
ptr^                // Dereference
```

A dereference is a valid assignment target at parse time, and its right-hand
side may be any syntactically valid expression. In particular,
`ptr^ := INT#16#FF;` combines the postfix dereference form with a typed based
numeric literal and parses successfully. Type resolution, reference validity,
and assignment compatibility remain semantic checks.

#### 5.3.1 Parser classification for product call forms

An ordinary positional call such as `F(1, 2)` and a formal call such as
`F(A := 1, B := 2)` are both represented as a `CallExpr` with an `ArgList` and
distinct `Arg` children. Formal `:=` tokens remain argument connections; they
are not declaration aggregate initializers. Call binding and argument-type
validation remain semantic checks.

A named binding with an empty right-hand side (`F(A := 1, RST := , Q => )`)
parses to an `Arg` with a name but no expression operand: the argument is
omitted (input retains its value or takes the declared default; an
untargeted output stays unconnected) per `IEC_DEVIATIONS.md` DEV-041. A
`?=` reference assignment always requires its target, and a positional
empty slot stays rejected.

The parser recognizes `ADR(...)` and `SIZEOF(...)` as documented truST product
expression forms. `SIZEOF` has a deliberately wider syntactic operand surface
than its semantic acceptance surface:

- an explicit builtin or array type is represented as a type-reference
  operand;
- a name, field access, array index, dereference, or call is represented as an
  expression operand; and
- parsing an expression operand does not make it semantically valid.

The semantic `SIZEOF` contract in
`docs/specs/29-hir-sizeof-and-allocation.md` accepts only operands with the
documented statically known storage meaning and rejects call results and other
non-lvalue expressions. This parser/HIR split lets diagnostics operate on the
correct source shape without treating parse acceptance as semantic acceptance.

For source compatibility, the type keyword spelling `TIME()` is also retained
as a zero-argument call expression. This is a parser-shape contract only: name
binding and runtime meaning remain semantic concerns, and the parser does not
invent a callable declaration.

### 5.4 Parenthesized Expressions

```
(A + B) * C         // Grouping
((A > B) AND (C < D)) OR E
```

## 6. Type Checking Rules

### 6.1 Arithmetic Operations

| Left Type | Operator | Right Type | Result Type |
|-----------|----------|------------|-------------|
| Same integer type | +, -, *, / | Same integer type | That integer type |
| Widenable integer types | +, -, *, / | Widenable integer types | Accuracy-preserving common type |
| Same real type | +, -, *, / | Same real type | That real type |
| Widenable numeric types | +, -, *, / | Widenable numeric types | Accuracy-preserving common type |
| TIME | +, - | TIME | TIME |
| LTIME | +, - | LTIME | LTIME |
| TOD | + | TIME | TOD |
| LTOD | + | LTIME | LTOD |
| DT | + | TIME | DT |
| LDT | + | LTIME | LDT |
| DATE | - | DATE | TIME |
| LDATE | - | LDATE | LTIME |
| TOD | - | TIME | TOD |
| LTOD | - | LTIME | LTOD |
| TOD | - | TOD | TIME |
| LTOD | - | LTOD | LTIME |
| DT | - | TIME | DT |
| LDT | - | LTIME | LDT |
| DT | - | DT | TIME |
| LDT | - | LDT | LTIME |
| TIME | *, / | ANY_NUM | TIME |
| LTIME | *, / | ANY_NUM | LTIME |
| Same/widenable integer type | MOD | Same/widenable integer type | Accuracy-preserving common type |
| REAL/LREAL | ** | ANY_NUM | Base type after permitted conversion |

The temporal rows are the Structured Text operator forms of IEC 61131-3 Ed.3
section 6.6.2.5.12, Table 35. Operand order is part of the contract: duration
addition to `TOD`, `LTOD`, `DT`, or `LDT` uses the civil/date-time value on the
left, and multiplication or division uses `TIME` or `LTIME` on the left.
Short-family and long-family operands are not mixed implicitly. Swapped,
cross-family, date-addition, civil-time multiplication/division, and every
other unlisted temporal combination are compile-time type errors. Result-range
overflow remains the runtime error required by section 6.6.2.5.12.

The complete conversion matrix is the 2026-07-15 decision in
`docs/IEC_DECISIONS.md`. Integer division truncates toward zero as required by
IEC 61131-3 Ed.3 section 6.6.2.5.7. `MOD` has the corresponding signed
remainder, so `a = (a / b) * b + (a MOD b)` for nonzero `b`. Arithmetic and
unary negation are checked in the result type; overflow is a runtime error and
never wraps.

### 6.2 Comparison Operations

| Left Type | Right Type | Valid |
|-----------|------------|-------|
| ANY_NUM | ANY_NUM | Yes only with an accuracy-preserving common type |
| STRING | STRING | Yes (lexicographic) |
| TIME | TIME | Yes |
| DATE | DATE | Yes |
| BOOL | BOOL | Yes (`=` and `<>`; reviewed host extension: `TRUE >= FALSE` returns `TRUE`) |
| STRUCT | STRUCT | No (not an elementary type) |

### 6.3 Boolean Operations

| Operation | Operand Types | Result |
|-----------|---------------|--------|
| AND, OR, XOR | BOOL | BOOL |
| AND, OR, XOR | ANY_BIT | Wider of operands |
| NOT | BOOL | BOOL |
| NOT | ANY_BIT | Same bit width |
| AND, OR, XOR, NOT | an integer, under a CODESYS `vendor_profile` | section 4.3 |

## 7. Error Conditions

### 7.1 Runtime Errors

1. **Division by zero**: Attempt to divide by zero
2. **Modulo by zero**: Attempt to apply `MOD` with a zero divisor
3. **Overflow**: Result or unary negation exceeds the operation's result type
4. **Invalid exponentiation domain**: Result cannot be represented by the
   declared numeric result contract
5. **Null dereference**: Dereferencing NULL reference

Operands are evaluated left first. A runtime expression error aborts the
containing assignment before its store, so the target retains its previous
value. The only skipped right operands are those covered by the BOOL
short-circuit policy in section 3.

### 7.2 Compile-time Errors

1. **Type mismatch**: Operands not compatible
2. **Invalid operand**: Wrong type for operator
3. **Undefined identifier**: Variable not declared
4. **Invalid call**: Function signature mismatch

## 8. Complex Expression Examples

### Arithmetic

```
// Quadratic formula discriminant
D := B * B - 4.0 * A * C;

// Distance calculation
Distance := SQRT(DX**2 + DY**2);

// Time calculation
TotalTime := BaseTime + T#1s * COUNT;
```

### Logical

```
// Complex condition
Valid := (Temp > MinTemp) AND (Temp < MaxTemp)
         AND NOT Error
         AND (Mode = Auto OR Override);

// Bit manipulation
Flags := (Flags AND NOT Mask) OR NewBits;
```

### Mixed

```
// Conditional with function calls
Result := SEL(Condition, ValueIfFalse, ValueIfTrue);

// Bounded value
Output := MIN(MAX(Input, LowLimit), HighLimit);

// String comparison
Match := (Name = 'ADMIN') OR (Name = 'ROOT');
```

## Implementation Notes

### Parser Requirements

1. Use precedence climbing or Pratt parsing for operator precedence.
2. Handle both symbols (`&`) and keywords (`AND`) for the same operator family.
3. Keep unary operators (`-`, `+`, `NOT`) right-associative.
4. Support chained comparisons such as `A < B < C` with left-to-right evaluation.
5. Treat function/method calls as primary expressions.

Parser support for a chained comparison preserves the left-associative source
shape; it is not semantic acceptance. Since the first comparison yields
`BOOL`, numeric `A < B < C` is rejected by type checking.

### AST Node Types

```
Expression
├── Literal (integer, real, string, bool, time, date)
├── Identifier
├── BinaryOp (operator, left: Expression, right: Expression)
├── UnaryOp (operator, operand: Expression)
├── FunctionCall (name, arguments: [Expression])
├── MethodCall (object: Expression, method, arguments: [Expression])
├── ArrayAccess (array: Expression, index: Expression)
├── FieldAccess (object: Expression, field)
├── Dereference (operand: Expression)
└── Parenthesized (inner: Expression)
```

### Type Checker Requirements

1. Determine the type of each operand.
2. Apply only the accuracy-preserving common-type matrix before evaluating
   operator compatibility.
3. Verify operator compatibility and determine the result type.
4. Report the specific operator, operand types, and precise source location.
