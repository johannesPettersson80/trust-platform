# Data Types

IEC 61131-3 Edition 3.0 (2013) - Section 6.4

This specification defines the type system for trust-hir.

## 1. Elementary Data Types (Table 10, Section 6.4.2)

### Boolean

| No. | Keyword | Description | Default Value | Bits | Range |
|-----|---------|-------------|---------------|------|-------|
| 1 | `BOOL` | Boolean | `FALSE` or `0` | 1 | `0` (FALSE), `1` (TRUE) |

### Signed Integers

| No. | Keyword | Description | Default Value | Bits | Range |
|-----|---------|-------------|---------------|------|-------|
| 2 | `SINT` | Short integer | `0` | 8 | -128 to 127 |
| 3 | `INT` | Integer | `0` | 16 | -32,768 to 32,767 |
| 4 | `DINT` | Double integer | `0` | 32 | -2,147,483,648 to 2,147,483,647 |
| 5 | `LINT` | Long integer | `0` | 64 | -2^63 to 2^63-1 |

### Unsigned Integers

| No. | Keyword | Description | Default Value | Bits | Range |
|-----|---------|-------------|---------------|------|-------|
| 6 | `USINT` | Unsigned short integer | `0` | 8 | 0 to 255 |
| 7 | `UINT` | Unsigned integer | `0` | 16 | 0 to 65,535 |
| 8 | `UDINT` | Unsigned double integer | `0` | 32 | 0 to 4,294,967,295 |
| 9 | `ULINT` | Unsigned long integer | `0` | 64 | 0 to 2^64-1 |

### Real Numbers

| No. | Keyword | Description | Default Value | Bits | Precision |
|-----|---------|-------------|---------------|------|-----------|
| 10 | `REAL` | Real numbers | `0.0` | 32 | IEEE 754 single precision |
| 11 | `LREAL` | Long reals | `0.0` | 64 | IEEE 754 double precision |

### Duration

| No. | Keyword | Description | Default Value | Bits | Notes |
|-----|---------|-------------|---------------|------|-------|
| 12a | `TIME` | Duration | `T#0s` | Impl. | Implementer specific |
| 12b | `LTIME` | Long duration | `LTIME#0s` | 64 | Signed, unit: nanoseconds |

### Date and Time

| No. | Keyword | Description | Default Value | Bits | Notes |
|-----|---------|-------------|---------------|------|-------|
| 13a | `DATE` | Date only | Impl. | Impl. | Implementer specific |
| 13b | `LDATE` | Long date | `LDATE#1970-01-01` | 64 | Signed ns since 1970-01-01 |
| 14a | `TIME_OF_DAY` / `TOD` | Time of day | `TOD#00:00:00` | Impl. | Implementer specific |
| 14b | `LTIME_OF_DAY` / `LTOD` | Long time of day | `LTOD#00:00:00` | 64 | Signed ns since midnight |
| 15a | `DATE_AND_TIME` / `DT` | Date and time | Impl. | Impl. | Implementer specific |
| 15b | `LDATE_AND_TIME` / `LDT` | Long date and time | `LDT#1970-01-01-00:00:00` | 64 | Signed ns since 1970-01-01-00:00:00 |

**truST temporal representation:** new applications use eight-byte signed
storage for TIME/DATE/TOD/DT as well as their long variants. TIME/LTIME retain
nanoseconds; short calendar types retain the configured profile ticks. This is
the implementer-specific choice permitted by IEC 61131-3 Ed.3 §6.4.2, Table 10,
footnote b. `SIZEOF`, array strides and relative field extents agree on every
platform; explicit external I/O codecs retain their separately checked encoding.

**`TIME` under a CODESYS `vendor_profile`:** CODESYS's `TIME` counts whole
milliseconds, so the `TIME`s that such a program measures do too: `TIME()`
(specification 07 §9) and the timers but the `*_LTIME` forms (specification 08
§5) read the task time cut to whole milliseconds. Their sums and differences
with each other and with literals in `ms` stay whole. A product, a quotient and
the conversion of an `LTIME` keep the part below a millisecond.

### Strings

| No. | Keyword | Description | Default Value | Bits/Char | Notes |
|-----|---------|-------------|---------------|-----------|-------|
| 16a | `STRING` | Single-byte string | `''` (empty) | 8 | Variable length; at most 80 bytes of UTF-8 without a declared length (§6) |
| 16b | `WSTRING` | Double-byte string | `""` (empty) | 16 | Variable length; at most 80 UTF-16 code units without a declared length (§6) |
| 17a | `CHAR` | Single-byte character | `'$00'` | 8 | Single character |
| 17b | `WCHAR` | Double-byte character | `"$0000"` | 16 | Single character |

### Bit Strings

| No. | Keyword | Description | Default Value | Bits |
|-----|---------|-------------|---------------|------|
| 18 | `BYTE` | Bit string of 8 | `16#00` | 8 |
| 19 | `WORD` | Bit string of 16 | `16#0000` | 16 |
| 20 | `DWORD` | Bit string of 32 | `16#0000_0000` | 32 |
| 21 | `LWORD` | Bit string of 64 | `16#0000_0000_0000_0000` | 64 |

### Address-Width Integers (Vendor Extension)

CODESYS's three pseudo data types are integers as wide as an address of the target the program is
built for (CODESYS help, "Data Type: __UXINT, __XINT, __XWORD"), and truST has them as CODESYS has
them:

| Keyword | Description | Default Value | Bits | On a 32-bit target | On a 64-bit target |
|---------|-------------|---------------|------|--------------------|--------------------|
| `__XINT` | Signed integer as wide as an address | `0` | 32 or 64 | `DINT` | `LINT` |
| `__UXINT` | Unsigned integer as wide as an address | `0` | 32 or 64 | `UDINT` | `ULINT` |
| `__XWORD` | Bit string as wide as an address | `16#0` | 32 or 64 | `DWORD` | `LWORD` |

An address takes 4 bytes on the 32-bit targets, the chips and ARMv7, and 8 on a 64-bit computer
(specification 44 §4.4 and §7.2): a value of these types has 32 bits on the former and 64 on the
latter, and `SIZEOF` gives 4 or 8, as it does for a pointer (specification 29 §1).

- **Checking.** The language server checks a program once for every target, so it checks a value of
  these types as the 64-bit type it is on a computer, as CODESYS checks it for a 64-bit device:
  `__XINT` as `LINT`, `__UXINT` as `ULINT`, `__XWORD` as `LWORD`. Each takes the values, the
  operators and the standard functions of that type, and is the same type as it for an assignment,
  a comparison and a reference's or a pointer's target. A hover and a diagnostic name it as it is
  declared.
- **On a 32-bit target.** A value stays within 32 bits. An integer value outside the 32-bit range,
  the result of an operator, an assignment of a wider value or a literal, is an overflow, the
  runtime error of an integer that leaves its type (specification 05 §3); an explicit conversion
  into the type converts as one into `DINT` or `UDINT` does under the project's conversion rules
  (specification 07 §2.10, §2.11). A `__XWORD` keeps the low-order 32 bits of a value, as a bit
  string cut to its width does, and `NOT`, `SHL`, `SHR`, `ROL` and `ROR` work in 32 bits:
  `ROL(16#8000_0001, 1)` is `16#0000_0003` there and `16#1_0000_0002` on a 64-bit target. The
  native compiler holds the three as `LINT`, `ULINT` and `LWORD` and writes the same code for every
  target; the library's checks `lib::address_int`, `lib::address_uint` and `lib::address_bits`
  decide by the width of the target the code is compiled for, and on a 64-bit target they leave the
  value as it is (specification 44 §6.2).
- **Where a value is checked.** The compiler checks a value of the type where the program makes it:
  - the result of `+`, `-`, `*`, `/`, `MOD` and the unary minus, and of `ADD`, `SUB`, `MUL`, `DIV`,
    `MOD` and `ABS`, when the operands are of the type, an untyped literal and an operand of a
    type of at most 32 bits that the type holds (`DINT` with an `__XINT`) joining them. An
    operation with a 64-bit type, `__XINT` with `LINT`, is a plain 64-bit operation, checked where
    its result is stored into a variable of the type. The result of `+ - * /` on `__XWORD` operands,
    which the CODESYS profile admits (specification 05, "CODESYS-parity exceptions"), wraps in 32
    bits as a bit string's does, where an `__XINT`'s or a `__UXINT`'s is an overflow;
  - an assignment, and the result of a function that returns the type, given by its name or by
    `RETURN`;
  - an argument for an input of the type, and an output copied into a variable of it, which are
    assignments like any other;
  - a literal outside the type's 32 bits, where it takes the type of a variable, a parameter or an
    operand: `a < 4294967296` is an overflow on a 32-bit target, not a comparison that is always
    true;
  - the bounds and the step of a `FOR` loop whose control variable is of the type, and its
    increment, an overflow past the type's last value (specification 10 §5.3);
  - an explicit conversion into the type: the conversion of the 64-bit type, then the cut into 32
    bits that is the range check of `DINT` or `UDINT` under the IEC rules and their low-order bits
    under the CODESYS rules. A bit string converts by its bits under both rules (specification 07
    §2.3): `LWORD_TO___XINT(16#1_8000_0000)` is -2^31 in 32 bits;
  - `NOT`, `SHL`, `SHR`, `ROL` and `ROR` of a `__XWORD`.

  A value that cannot leave 32 bits has no check: a value of the type itself, a value of `BOOL`,
  `SINT`, `INT`, `DINT`, `USINT` or `UINT` stored into an `__XINT`, of `BOOL`, `USINT`, `UINT` or
  `UDINT` stored into a `__UXINT`, of `BOOL`, `BYTE`, `WORD` or `DWORD` stored into a `__XWORD`,
  and a literal within 32 bits, so that a program that stays within them is compiled to the code
  that it had. An initial value and a `VAR_CONFIG` value are literals of their declarations and
  follow the rule of a literal, but the build works them out once for every target as 64-bit values
  and does not check them against 32 bits yet. Nor are checked yet a connection between a program's
  input or output and a global of a wider type in a configuration, a partial access past bit 31 of
  a `__XWORD`, and a value that a debugger or a protocol client writes.
- **Storage.** 8 bytes on every target, the value extended by its sign (`__XINT`) or by zeros, so
  that a program's layout is the same for every target (specification 44 §6.2).
- **Conversions.** The typed conversions name them as CODESYS does, `__XINT_TO_DINT`,
  `DINT_TO___XINT`, `__UXINT_TO_UDINT`, `__XWORD_TO_DWORD`, and the overloaded ones `TO___XINT`,
  `TO___UXINT` and `TO___XWORD` (specification 07 §2.11).
- **Profiles.** They hold under every profile. The three names are reserved words, and a
  conversion's name that holds one is an identifier (specification 01); IEC 61131-3 Ed.3 §6.1.2
  allows no identifier with two leading or embedded underscores, so no valid IEC program changes.

### Partial Access to ANY_BIT Variables (Table 17, Section 6.6.1.3)

Variables of type `BYTE`, `WORD`, `DWORD`, and `LWORD` support partial
bit/byte/word/double-word access. The access suffix is appended to the variable
name with dot notation:

```
VAR
  b : BYTE := BYTE#16#00;
  w : WORD := WORD#16#1234;
  d : DWORD := DWORD#16#89ABCDEF;
  l : LWORD := LWORD#16#0123_4567_89AB_CDEF;
END_VAR

b.%X3 := TRUE;          // write bit 3 of b
b.7 := FALSE;           // %X may be omitted for bit access
w.%B0 := BYTE#16#FF;    // write byte 0 of w
d.%W1;                  // word 1 of d
l.%D1;                  // double word 1 of l
```

| Target Type | Bit Access | Byte Access | Word Access | DWord Access |
|-------------|------------|-------------|-------------|--------------|
| `BYTE` | `%X0`..`%X7` or `0`..`7` -> `BOOL` | - | - | - |
| `WORD` | `%X0`..`%X15` or `0`..`15` -> `BOOL` | `%B0`..`%B1` -> `BYTE` | - | - |
| `DWORD` | `%X0`..`%X31` or `0`..`31` -> `BOOL` | `%B0`..`%B3` -> `BYTE` | `%W0`..`%W1` -> `WORD` | - |
| `LWORD` | `%X0`..`%X63` or `0`..`63` -> `BOOL` | `%B0`..`%B7` -> `BYTE` | `%W0`..`%W3` -> `WORD` | `%D0`..`%D1` -> `DWORD` |

The lower numbered suffix addresses the lower value part independently of
target-platform endian layout; bit offset `0` addresses the rightmost bit of
the value. Partial writes require a value of the selected part type (`BOOL` for
bit access, `BYTE` for byte access, `WORD` for word access, `DWORD` for dword
access).

Partial access applies to ordinary variables of the supported `ANY_BIT` types,
including structure elements, function block instance fields, and properly
mapped `VAR_IN_OUT` references whose selected element has type `BYTE`, `WORD`,
`DWORD`, or `LWORD`. It is not valid on directly represented variables
themselves, for example `%IB10.%X0`.

Directly derived aliases are transparent for this rule: an alias whose
ultimate target is `BYTE`, `WORD`, `DWORD`, or `LWORD` has the same selector
set and result types as that target. `BOOL`, signed and unsigned integer types,
enumerations, strings, arrays, and aggregates do not acquire partial access
merely because they have a binary representation.

The selector index is a non-negative decimal integer written directly in the
suffix. Decimal digit separators are accepted. A sign, radix prefix,
identifier, or general constant expression is not a selector index. `%X`,
`%B`, `%W`, and `%D` are case-insensitive; the prefix may be omitted only for
bit access. The selector must be within the closed range in the table above,
and invalid selector kinds or indexes are compile-time errors.

A partial access is an expression and, when its base is assignable, an lvalue.
Reads have the selected result type. Writes must be assignment-compatible with
that exact result type and update only the selected low-order value part,
leaving every other bit unchanged. Constants, inputs, and other read-only
bases remain read-only through partial access. A partial access through a
structure field, array element, object field, dereference, or `VAR_IN_OUT`
alias retains the lifetime and write permissions of its complete base path.
The numeric part ordering is defined by value significance, not host byte
order: `%B0`, `%W0`, and `%D0` select the least-significant part.

Source compilation must preserve partial access as a typed projection through
runtime and bytecode lowering. It must not lower the suffix as an ordinary
structure/object field, silently read a default value, or replace a partial
write with a whole-value assignment.

## 2. Generic Data Types (Figure 5, Section 6.4.3)

Generic data types are used in standard function/function block specifications. They are identified by the `ANY` prefix.

```
ANY
├── ANY_DERIVED          (user-defined types)
└── ANY_ELEMENTARY
    ├── ANY_MAGNITUDE
    │   ├── ANY_NUM
    │   │   ├── ANY_REAL     → REAL, LREAL
    │   │   └── ANY_INT
    │   │       ├── ANY_UNSIGNED → USINT, UINT, UDINT, ULINT
    │   │       └── ANY_SIGNED   → SINT, INT, DINT, LINT
    │   └── ANY_DURATION     → TIME, LTIME
    ├── ANY_BIT              → BOOL, BYTE, WORD, DWORD, LWORD
    ├── ANY_CHARS
    │   ├── ANY_STRING       → STRING, WSTRING
    │   └── ANY_CHAR         → CHAR, WCHAR
    └── ANY_DATE             → DATE_AND_TIME, LDT, DATE,
                               TIME_OF_DAY, LTOD
```

### Generic Type Rules

1. Generic types are formal signature categories used by standard
   functions/function blocks and semantic compatibility checks. They are not
   concrete runtime data types.
2. `ANY` contains every concrete elementary or derived data type. It does not
   contain `VOID`, the internal unknown/error type, the `NULL` literal type, or
   another generic category.
3. `ANY_ELEMENTARY` contains the concrete elementary leaves shown in Figure 5.
   `ANY_DERIVED` contains arrays, structures, unions, enumerations, references,
   pointers, function blocks, classes, and interfaces.
4. The generic type of a directly derived alias is the generic type of its
   ultimate base type. This rule is transitive through alias chains and must
   fail closed for an unresolved or cyclic chain; an alias to `INT` is
   `ANY_SIGNED`/`ANY_INT`/`ANY_NUM`, not `ANY_DERIVED`.
5. The generic type of a subrange is inherited from its integer base type. A
   signed-base subrange is `ANY_SIGNED`; an unsigned-base subrange is
   `ANY_UNSIGNED`; both are `ANY_INT`, `ANY_NUM`, and `ANY_MAGNITUDE`.
6. An enumeration and every other non-alias derived type belongs to
   `ANY_DERIVED`, even when it has an integer representation. Enum membership
   does not make the enum an `ANY_INT`.
7. `ANY_MAGNITUDE` contains `ANY_NUM` and `ANY_DURATION`. Duration types do not
   thereby become numeric types.
8. `BOOL` belongs to `ANY_BIT`, not `ANY_INT`. `ANY_CHARS` contains
   `ANY_STRING` and `ANY_CHAR`. `ANY_DATE` contains the short and long
   date/time-of-day/date-and-time families, but not `TIME` or `LTIME`.
9. A `STRING[n]` or `WSTRING[n]` retains the generic family of its elementary
   type `STRING` or `WSTRING`.
10. Generic membership authorizes a formal-parameter match; it does not itself
    authorize an implicit conversion between two concrete members of that
    family.

### Source declaration boundary

The `ANY*` keywords are parsed as type references so malformed or unsupported
source receives a semantic diagnostic at the type site. User source may not
declare storage, a derived type, an array element, a pointer/reference target,
a POU parameter, or a POU result with a generic type. truST does not expose a
user-defined generic/overload declaration facility. No runtime value, default,
layout, retain image, I/O binding, or bytecode type may be created for an
`ANY*` category.

## 3. User-Defined Data Types (Table 11, Section 6.4.4)

User-defined types are declared using `TYPE...END_TYPE`.

User-defined type formation is transactional at the public semantic-registry
boundary. An invalid dependency, bound, member or variant declaration,
initializer repetition, or type-level default may be retained internally only
as diagnostic recovery state; it must not be returned by
`lookup_registered_type_name` or become usable by downstream type queries.
Valid sibling declarations in the same source remain published. This
fail-closed publication rule prevents an incomplete declaration from acquiring
a layout, initializer, assignment identity, runtime storage, or bytecode type.

### 3.1 Enumerated Data Types (Section 6.4.4.2)

```
TYPE
  TrafficLight: (Red, Amber, Green);
  Colors: (Red, Yellow, Green, Blue) := Blue;  // With initialization
END_TYPE
```

**Rules**:
- First value is the default initial value (unless explicitly initialized)
- Different enums may use the same identifiers
- Qualified access: `TrafficLight#Red` resolves ambiguity
- Qualified member access (CODESYS parity, vendor extension): `TrafficLight.Red`
  resolves to the value in initializers, expressions, and CASE labels,
  and under the CODESYS profile also namespace-qualified to any depth
  (`Ns.TrafficLight.Red`); the IEC profile takes the two-part form only, and
  names a namespace's enumeration through `USING` (specification 05 §5.2). An
  unknown member is rejected. The base name resolves through the enclosing
  scope chain, so enums declared inside namespaces are reachable by their
  bare type name. The analysis records the member as the value, so a compiled
  program takes `TrafficLight.Red` exactly as `TrafficLight#Red`, with or
  without `{attribute 'qualified_only'}` (specification 44, NX-09)
- Value position (CODESYS parity, vendor extension, IEC_DEVIATIONS
  2026-10-26): an enumerated value converts to its declared integer base in
  assignments, comparisons, and call arguments — including base-less
  enums, whose base is `INT`. Integer assignment INTO an enum stays
  rejected for base-less ("closed") enums; explicit-base named-value types
  follow §3.2. Cross-enum assignment stays rejected
- `{attribute 'qualified_only'}` before the `TYPE` keyword (CODESYS, vendor extension; the
  vendor's attribute help: such names "are addressed only by specifying" their qualifier, and this
  "also applies to variables of the type Enumeration"): the enumeration's values are named only with
  their type, `TrafficLight.Red` or `TrafficLight#Red`, in expressions, initializers and `CASE`
  labels; a bare `Red` is an error (E105) whose message names the qualified form
- `{attribute 'strict'}` before the `TYPE` keyword (CODESYS, vendor extension; the vendor's
  "strict programming rules", which CODESYS writes into every new enumeration since V3.5 SP7):
  - arithmetic with the enumeration's values is an error (E202): a type with named values, whose
    arithmetic §3.2 otherwise allows, takes none, and a base-less enumeration takes none with or
    without the attribute;
  - assigning to a variable of the enumeration a constant that is none of its values, or a value of
    another type that is no constant, is an error (E203); a constant that is one of its values is
    taken, and a base-less enumeration takes no integer at all, by the rule above;
  - reading an enumerated value as its integer base, as the rule above allows it, stays valid, since
    the vendor's rules do not forbid it. A `FOR` loop takes no enumeration as its control variable, and
    a negation no enumerated value, with or without the attribute
- An attribute before `TYPE` applies to each enumeration of that `TYPE` block
- Error if enumerated literal cannot be unambiguously determined

### 3.2 Data Types with Named Values (Section 6.4.4.3)

```
TYPE
  TrafficLight: INT (Red := 1, Amber := 2, Green := 3) := Green;
  Colors: DWORD (
    Red   := 16#00FF0000,
    Green := 16#0000FF00,
    Blue  := 16#000000FF,
    White := Red OR Green OR Blue
  ) := Green;
END_TYPE
```

**Rules**:
- Named values do NOT limit the value range
- Arithmetic operations are allowed on these types
- Values can be compared with numeric literals
- An explicit named value is an integer constant expression evaluated in the
  declaration site's complete constant graph and namespace/`USING` context.
  Visible forward or cross-file constants are accepted independently of source
  order.
- Every explicit value and every implicit successor must be representable by
  the declared integer base type. Successor overflow is rejected; it must not
  saturate, wrap, or reuse the preceding value.
- An undefined, mutable, ambiguous, cyclic, non-integer, or overflowing
  expression rejects the declaration before any partial enumeration is
  published.

### 3.3 Subrange Data Types (Section 6.4.4.4, Table 11)

```
TYPE
  AnalogData: INT(-4095 .. 4095) := 0;
END_TYPE
```

**Rules**:
- Base type shall be an integer type (generic type `ANY_INT`) (IEC 61131-3 Ed.3, 6.3, 6.4.4.4, Table 11)
- Default initial value is the lower limit (unless explicitly initialized) (IEC 61131-3 Ed.3, 6.4.4.4.2)
- Limits must be literals or constant expressions (IEC 61131-3 Ed.3, 6.4.4.4.1)
- Constant bounds use the declaration site's complete constant dependency
  graph and namespace/`USING` context. They are independent of textual and
  project-source order, case-insensitive under normal identifier comparison,
  and must materialize as integer values representable by the runtime bound
  model.
- The lower bound must not exceed the upper bound. An undefined, mutable,
  ambiguous, cyclic, non-integer, overflowing, or reversed bound rejects the
  declaration rather than creating a partial or normalized subrange.
- Error if value goes outside the range (IEC 61131-3 Ed.3, 6.4.4.4.1)

### 3.4 Array Data Types (Section 6.4.4.5)

```
TYPE
  Analog16Input: ARRAY[1..16] OF INT;
  Matrix: ARRAY[1..10, 1..20] OF REAL;
  Timers: ARRAY[1..50] OF TON := [50(PT := T#100ms)];  // FB array
END_TYPE
```

**Initialization**:
```
ARRAY[0..5] OF INT := [2(1, 2, 3)]  // Results in: 1, 2, 3, 1, 2, 3
```

**Rules**:
- Array elements can be elementary types, user types, FBs, or classes
- Array limits may use integer literals or constant expressions whose resolved
  values are integers. This includes unique, unambiguous enumerated values:
  array limits may be constant expressions (IEC 61131-3 Ed.3 §6.4.4.5.1), and
  enumerated values are operands of constant expressions (IEC 61131-3 Ed.3
  §6.6.1.2.4).
- CODESYS profile (docs/IEC_DEVIATIONS.md DEV-033; specification 14): under a
  CODESYS `vendor_profile` a limit may also name a plain (non-`CONSTANT`)
  initializer-backed variable of any file of the project, including qualified
  names and bound expressions (`ARRAY[0..(GVLMqtt.udiLenMsgBuffer - 1)]`); the declared
  initial value fixes the bound at compile time. TEMP and interface-direction
  sections are excluded, and chains through other mutable variables stay
  rejected.
- Vendor extension (IEC_DEVIATIONS 2026-10-25): a dotted limit reference that
  fails strict container resolution — a library stub flattened the named GVL
  level into namespace-level constants — resolves through a unique-leaf match
  on the reference's last segment when exactly one constant or
  initializer-backed declared value carries it table-wide. Ambiguous leaves
  and references rooted at a scope-local value stay rejected; bare
  (non-dotted) names never take this tolerance.
- Every dimension uses the same declaration-site constant graph and namespace
  rules as subranges. Multidimensional bounds retain source dimension order,
  and project-source reordering cannot alter any resolved lower or upper bound.
- Each fixed dimension must have a lower bound no greater than its upper
  bound. Invalid dependencies, non-integer values, bound overflow, and reversed
  dimensions reject the type before array storage is allocated.
- Subscripts in ST must yield ANY_INT value (IEC 61131-3 Ed.3, Table 11)
- Error if subscript is outside declared range (IEC 61131-3 Ed.3, Table 11)
- The initializer list is fully expanded before its values are assigned.
  Values fill the declared array in row-major order with the rightmost
  subscript varying fastest.
- Excess rightmost initial values are ignored and produce a preparation
  warning. They are still parsed and constant-validated; an invalid excess
  expression is not hidden merely because its value would be ignored.
- Missing rightmost values use the recursive element-type default and produce
  a preparation warning.
- Repetition count zero contributes no values. A negative, non-integer,
  non-constant, cyclic, or overflowing repetition count is an error.
- An array of function block or class instances holds one independent
  instance per element (IEC 61131-3 Ed.3 Table 11 feature 5). Each element is
  called, read, and assigned through its subscript like a scalar instance, and
  an element's nested instances belong to that element alone.
- An array of function block instances may be initialized element by element
  with aggregate initializers, `[(PT := T#100ms), (PT := T#300ms)]`, following
  the rules above. A repeated element initializer is written either
  `50((PT := T#100ms))` (Annex A grammar) or `50(PT := T#100ms)` (Table 11
  feature 5b); both repeat one aggregate initializer (see
  `docs/IEC_DECISIONS.md`). An array type declared with an initializer gives it
  to every variable of the type; a variable's own initializer then applies per
  element. Class elements, like class instances, accept no initializer.

### 3.5 Structured Data Types (Section 6.4.4.6)

```
TYPE
  AnalogChannel: STRUCT
    Range:     AnalogSignalRange;
    MinScale:  AnalogData := -4095;
    MaxScale:  AnalogData := 4095;
  END_STRUCT;
END_TYPE
```

**Initialization**:
```
VAR
  Config: AnalogChannel := (Range := Bipolar, MinScale := 0);
END_VAR
```

**Rules**:
- Elements accessed with dot notation: `Config.MinScale`
- FBs and classes can be structure elements
- Two structured variables are assignment-compatible only if same type
- Whole-structure assignment copies the complete value. Subsequent mutation of
  either ordinary structure variable does not mutate the other. Reference,
  pointer, class, and function-block identities stored in fields retain their
  identity according to their own value-family rules.
- Named aggregate initialization uses `field := value` entries. Missing fields
  are materialized from member defaults or type defaults; unknown and duplicate
  field names are diagnostics rather than runtime fallback.
- A type-level or member-level default that names a constant uses the constant
  visible at the declaration site. The dependency is resolved independently of
  source-unit and textual declaration order, while lexical namespace and
  `USING` visibility remain in force. Qualified names select the exact
  namespace member; an unqualified name is rejected when it is not imported or
  when multiple imports match.
- Runtime materialization preserves IEC initialization precedence: the
  underlying elementary or assigned data-type default is the base value, a
  structure member default overrides that member's type default, a type-level
  aggregate default overrides the listed members, a variable-specific
  initializer overrides the assigned type default, and an eligible
  instance-specific `VAR_CONFIG` initializer overrides the exact configured
  variable or component. Omitted aggregate members continue from the preceding
  applicable default rather than being reset to the elementary default.

### 3.5.1 STRUCT inheritance (`EXTENDS`, vendor extension)
```
TYPE
  BaseEntity : STRUCT
    sID : STRING;
  END_STRUCT;
  EntityBinSen EXTENDS BaseEntity : STRUCT
    bSen : BOOL;
  END_STRUCT;
END_TYPE
```

CODESYS-style DUT inheritance is accepted as a vendor extension (the e!COCKPIT
import projects it as addData `datatypeinheritance`). It follows the
function-block inheritance model restricted to field structure:

**Rules**:
- `EXTENDS` is only valid on STRUCT-based type declarations; enum, union,
  array, and alias declarations with `EXTENDS` are rejected.
- The base must name a `STRUCT` type. Field access on a derived variable
  resolves against the full base chain; a derived value is assignment-
  compatible with its base type (`base := derived`), but not the reverse.
- The base's name is looked up as every type name is (specification 04 §9,
  rules 5 and 6), from where the derived structure is declared: a one-part
  name names its nearest declaration, so a structure in a namespace extends
  its own or an enclosing namespace's structure of that name before a global
  one, and a structure that a `USING` directive brings in; a qualified name
  such as `Lib.Shape` names the declaration of that name. A one-part name that
  two declarations brought in by one scope's `USING` directives make ambiguous
  is an error. (4 December 2026, checklist G443: the analysis looked a base up
  as a global name first, and the runtime under the derived structure's own
  namespace and then as a global name, so a structure in a nested namespace
  got a global structure of the name in place of its enclosing namespace's,
  and a base that only a `USING` directive brought in was not found.)
- Redeclaring an inherited field name in a derived struct is a duplicate-
  declaration diagnostic; an inheritance cycle is a cyclic-dependency
  diagnostic.
- Only the field structure is inherited: DUTs have no methods, and method
  override rules do not apply. EXTENDS on DUTs is not an IEC 61131-3
  feature; it is documented vendor parity, not a deviation from a cited IEC
  requirement.

### 3.5.2 Packed structures (`pack_mode`, vendor extension)
```
{attribute 'pack_mode' := '1'}
TYPE Telegram :
STRUCT
  Flag  : BOOL;  // byte 0
  Value : INT;   // bytes 1 and 2
  Ready : BOOL;  // byte 3
  Done  : BOOL;  // byte 4
END_STRUCT
END_TYPE
```

The attribute `pack_mode` before the `TYPE` keyword of a block that declares a structure gives the
addresses of its members, as CODESYS packs a structure (its online help, "Attribute 'pack_mode'").
IEC 61131-3 leaves a pragma's effect to the implementer (§6.2), so it applies under every profile.

**Rules**:
- The pack mode is `0`, `1`, `2`, `4` or `8`; any other value is an error (E304).
- Each member lies at the first address after the member before it that its alignment divides:
  the smaller of the member's own alignment and the pack mode's, which is 1 for `0` and `1` and
  the pack mode otherwise. A member's own alignment is its size for an elementary type, an
  enumeration or a subrange, 1 for a `STRING`, 2 for a `WSTRING`, the address width for a
  reference or a pointer, its element's for an array, and the structure's alignment for a
  structure. A structure without the attribute is aligned to the largest alignment of its members.
- The packed structure's alignment is the largest alignment its members lie at, and its size is the
  end of its last member rounded up to that alignment, so that each element of an array of it
  starts at that alignment.
- CODESYS's examples: with `1`, `Telegram` above takes bytes 0, 1 to 2, 3 and 4, 5 bytes; with `2`,
  bytes 0, 2 to 3, 4 and 5, 6 bytes. `BOOL`, `BYTE`, `WORD`, `BYTE`, `DWORD`, `BYTE`, `BYTE`,
  `DWORD` start at bytes 0, 1, 2, 4, 5, 9, 10, 11 (15 bytes) with `0` or `1`; at 0, 1, 2, 4, 6, 10,
  11, 12 (16 bytes) with `2`; and at 0, 1, 2, 4, 8, 12, 13, 16 (20 bytes) with `4` or `8`.
- The layout is what a program sees of the structure. `SIZEOF` gives its size (specification 29
  §1), counting a `STRING[n]` as `n` bytes, where CODESYS counts `n + 1`. In a `STRUCT OVERLAP`'s
  backing (§3.6) and at a direct address (specification 10, relative structured-field addresses)
  its members lie at these addresses, a `BOOL` at bit 0 of its byte, and its extent is its size.
  The structure's storage in a running program keeps the natural layout (specification 44 §7.2),
  which no program observes, since truST has no pointer arithmetic (§4.2).
- A structure without the attribute keeps its rules: `SIZEOF` lays it out at natural alignment, as
  pack mode 8 does, its padding included (specification 29 §1), and it lies in a backing and at a
  direct address as §3.6 and specification 10 say.
- The members of a `STRUCT OVERLAP` and the relatively addressed members of a structure (§3.6) lie
  at their relative addresses; the attribute does not move them.
- A packed structure may hold a structure without the attribute, which keeps its own layout inside
  it, its end padding included, aligned to the smaller of its alignment and the pack mode's: packed
  by 1, a `DINT, BOOL` structure (8 bytes) and then a `BYTE` put the `BYTE` at byte 8, and `SIZEOF`
  gives 9. CODESYS's help says "A packed structure must not contain an unpacked structure"; truST
  accepts one, whose layout is defined.
- A structure derived with `EXTENDS` (§3.5.1) is packed by its own attribute, the members of its
  base, which lie first, included.

### 3.6 Structures with Relative Addressing (Section 6.4.4.7)

```
TYPE
  ComData: STRUCT
    head   AT %B0:  INT;
    length AT %B2:  USINT := 26;
    flag1  AT %X3.0: BOOL;
    end    AT %B25: BYTE;
  END_STRUCT;
END_TYPE
```

**With Overlap**:
```
TYPE
  UnionLike: STRUCT OVERLAP
    data1 AT %B0: BYTE;
    data2 AT %B0: REAL;  // Overlaps with data1
  END_STRUCT;
END_TYPE
```

**Rules**:
- `%B<n>` = byte offset n
- `%X<n>.<m>` = byte n, bit m (0-7)
- Components shall not overlap unless `OVERLAP` keyword is used
- In a non-`OVERLAP` structure, two relative fields whose complete bit ranges
  intersect are a declaration error. Gaps are valid. A field that is a structure
  without relative addresses spans its `SIZEOF`, its padding included
  (specification 29 §1), so no other field may lie in that padding.
- In an `OVERLAP` structure, intersecting relative fields share the same
  backing bits. A write through one field is observed through every overlapping
  field according to its declared type and target byte order.
- An `OVERLAP` structure is aligned to 1: it is held as the bytes of its
  backing, so `SIZEOF` counts it from the next byte wherever it is held, as a
  member of another structure too, and its own `SIZEOF` is the end of its last
  field (specification 29 §1).
- A field of an `OVERLAP` structure has an address as any variable has: `ADR`,
  `REF` and `REF=` take it, and a `VAR_IN_OUT` takes the field, so that
  `SysSockInetAddr(ip, ADR(addr.sin_addr.ulAddr))` works as in CODESYS. A write
  through it is a write of the field, read through every field that shares its
  bits. This holds for a field, and for an element of an array in one, that
  - is a value of an elementary type, an enumeration, a subrange or an `OVERLAP`
    structure, or an array of such values; and
  - lies at a multiple of its alignment wherever the structure is held. A
    running program holds an `OVERLAP` structure at a multiple of the largest
    power of two, 8 at most, that divides its `SIZEOF` (specification 34
    MEM-12), and that is the alignment of a field of such a type too; the
    alignment of any other field is that of specification 29 §1.

  An IPv4 address laid out as a `UDINT`, two `UINT`s and four `BYTE`s over 4
  bytes meets this for each of its fields. A `UDINT` at `%B2` does not, nor does
  a `UDINT` at `%B0` of a structure of 5 bytes.
- The build refuses the address of any other field and says why: a `BOOL` field
  is one bit of a byte whose other bits are not its own, not every processor
  reads a value that lies at another address, and a structure without `OVERLAP`
  lies in the backing in the layout of its `SIZEOF`, which a variable of its
  type need not have.
- A field of an `OVERLAP` structure may be a structure, another `OVERLAP`
  structure or an array (IEC 61131-3 Ed.3 §6.4.4.7.1, whose example `Com_data`
  overlaps two structures). It lies in the backing as the bytes of its own
  layout: a structure's fields at their relative addresses; a packed
  structure's at the addresses its pack mode gives (§3.5.2); and the fields of a
  structure that declares neither where its `SIZEOF` lays them out, over its
  `SIZEOF` bytes, its padding included (specification 29 §1), a `BOOL` without a
  relative address taking its whole byte. An array of a structure therefore
  strides by the structure's `SIZEOF`, as in CODESYS and TwinCAT at pack mode 8.
  Its fields and elements read and write those bytes, an
  index outside an array faults as any index does, and assigning the whole field
  copies it field by field from or into a value of its type. A string is no
  field of an `OVERLAP` structure: "Overlapping of strings is beyond the scope of
  this standard" (§6.4.4.7.1).
- Overlapped structures cannot have an explicit type, member, aggregate, or
  variable initializer. Their backing storage starts from zero/default storage
  only. (IEC 61131-3 Ed.3 §6.4.4.7.2)

### 3.7 UNION aggregate (truST extension)

```
TYPE
  Choice: UNION
    count: INT := 1;
    ready: BOOL := TRUE;
  END_UNION;
  DefaultChoice: Choice := (count := 7);
END_TYPE
```

`UNION ... END_UNION` is a truST aggregate extension. IEC 61131-3 Ed.3 does
not define this declaration form, so its behavior is a product contract rather
than an IEC deviation.

- Variants are ordered, named, independently addressable logical members.
  Declaring a `UNION` does not select one active variant and does not make
  variant writes alias one another.
- Every variant is materialized. Its recursive type default is overridden by a
  variant initializer when present.
- A named aggregate initializer may override zero or more variants. Omitted
  variants retain their preceding applicable variant or recursive type default.
  Names are matched case-insensitively; unknown or duplicate names are errors.
- Reading or writing one variant does not change, invalidate, or select another
  variant. Use an IEC `STRUCT OVERLAP` declaration when fields must share
  backing bits.
- Whole-value assignment requires the same declared union type and copies all
  variants independently.
- `SIZEOF` a union reserves the maximum storage size of any one variant even
  though the runtime value retains all logical variants.

### 3.8 Directly Derived Data Types (Section 6.4.4.1)

```
TYPE
  Counter: UINT;
  Frequency: REAL := 50.0;
  MyAnalog: AnalogChannel := (MinScale := 0, MaxScale := 4000);
  Channels: ARRAY[1..2] OF AnalogChannel := [
    (Range := Bipolar, MinScale := 0),
    (Range := Bipolar, MaxScale := 1023)
  ];
END_TYPE
```

Directly derived TYPE-level defaults use the same initializer grammar as VAR
declarations: scalar defaults, array defaults, and named aggregate defaults are
preserved for runtime materialization. A scalar or aggregate default may use a
visible constant expression under the dependency and namespace rules above.
Self-referential or cyclic constant dependencies, references to mutable
variables, and invalid constant operations reject the type/default declaration
before a runtime is returned.

IEC 61131-3 Ed.3 sections 6.4.4.1.2, 6.4.4.5.2, 6.4.4.6.2, and 6.4.4.9.2
define compatible type defaults and their precedence. Repository source order,
cross-file discovery, and vendor-style namespaced GVL constants are truST
project/compiler behavior rather than IEC deviations.

## 4. Reference Types (Section 6.4.4.10 and Table 12)

### REF_TO Declaration

```
TYPE
  RefInt: REF_TO INT;
  RefFB:  REF_TO TON;
END_TYPE
```

### Reference Operations

| No. | Operation | Syntax | Description |
|-----|-----------|--------|-------------|
| 1 | Reference | `REF(variable)` | Get reference to variable |
| 2 | Dereference | `ref^` | Access referenced value |
| 3 | Null check | `ref = NULL` | Check if reference is null |
| 4 | Assignment | `ref := REF(var)` | Assign reference |
| 5 | Assignment attempt | `ref ?= other_ref` | Attempt to assign reference; result may be `NULL` |
| 6 | Rebinding | `ref REF= value` (vendor extension) | Rebind reference to `value`'s storage; see `06-statements.md` |
| 7 | Bound check | `__ISVALIDREF(ref)` (vendor extension) | `TRUE` when the reference is bound, `FALSE` when it is `NULL` |

**Example**:
```
VAR
  myInt: INT := 42;
  refInt: REF_TO INT;
END_VAR

refInt := REF(myInt);
refInt^ := 100;  // myInt is now 100
```

**Rules**:
- Initial value of a reference is `NULL` (IEC 61131-3 Ed.3, 6.4.4.10.2).
- `REF` and dereference (`^`) are the standard reference operations (IEC
  61131-3 Ed.3, 6.4.4.10.3).
- Ordinary assignment accepts the same target type and the standard
  derived-to-base reference direction; it makes the destination reference the
  same storage or instance while retaining the destination's declared
  reference type (IEC 61131-3 Ed.3, 6.4.4.10.3). Under a CODESYS
  `vendor_profile` (specification 14), `:=` into a `REFERENCE TO` copies the
  value the source names instead, and the two must name values of one type
  (specification 06 §2, rule 5).
- `REF_TO` and `POINTER TO` are distinct type families. `REF(...)` produces
  `REF_TO T`; `ADR(...)` produces `POINTER TO T`. Neither ordinary assignment
  nor assignment attempt implicitly converts one family to the other.
- The CODESYS-style spelling `REFERENCE TO T` is accepted as a vendor-style
  spelling of `REF_TO T`. A `REFERENCE TO` declaration follows every `REF_TO`
  rule in this section, including the required target type, and a reference of
  one spelling is assignable to a reference of the other with the same target
  type. The type keeps its spelling: a diagnostic or a hover names it
  `REFERENCE TO T`, as it is declared. Under a CODESYS `vendor_profile` the
  spelling decides what `:=` does: it copies a value into a `REFERENCE TO`, as
  CODESYS does, and rebinds a `REF_TO` (specification 06 §2, rule 5).
- Assignment attempt `target ?= source` performs the dynamic interface or
  downcast compatibility check. It overwrites `target` with the compatible
  reference on success and with `NULL` on failure, irrespective of the
  target's previous value. The result must be checked against `NULL` before
  dereference (IEC 61131-3 Ed.3, 6.6.6.7 and Table 52).
- For an elementary or aggregate `REF_TO` with no dynamic class/interface
  relation, `?=` is accepted only for the same resolved target type (including
  direct aliases) or `NULL`; it is a checked-copy extension and cannot be used
  to reinterpret storage.
- References are not valid `VAR_IN_OUT` variables or parameters (IEC
  61131-3 Ed.3, 6.4.4.10.3).
- Dereferencing `NULL` is a runtime error (IEC 61131-3 Ed.3, 6.4.4.10.3).
- `__ISVALIDREF(ref)` (CODESYS vendor extension) is `ref <> NULL`: `TRUE` when the
  reference is bound, `FALSE` when it is `NULL`. It takes one positional `REF_TO` or
  `REFERENCE TO` value; a `POINTER TO` (which `ptr <> 0` tests), any other value and
  more arguments are refused. It holds under every profile: `__ISVALIDREF` is a reserved
  word (specification 01), and IEC forbids `__` in a name, so no valid IEC program changes.

### 4.2 POINTER TO (Non-IEC Extension)

truST supports `POINTER TO` as a documented vendor-style extension alongside
IEC `REF_TO`.

```text
VAR
  ValuePtr : POINTER TO INT;
END_VAR

ValuePtr := ADR(SomeInt);
ValuePtr^ := 42;
IF ValuePtr = NULL THEN
  ValuePtr ?= ADR(FallbackInt);
END_IF;
```

**Rules**:

- `ADR(...)` produces a typed `POINTER TO <target>`
- Dereference (`^`) is a valid lvalue/rvalue on compatible pointer targets
- `NULL` is allowed for `POINTER TO` and `REF_TO`
- The truST pointer form of `?=` is a checked-copy extension: the source must
  be `NULL` or a `POINTER TO` the same compatible target type. It overwrites
  the destination with that value and is not conditional on the destination's
  previous value. An incompatible typed pointer is a compile-time error rather
  than a reinterpretation or dynamic cast.
- **Indexing a pointer**, as CODESYS indexes one: for `p : POINTER TO T` and an integer `i`,
  `p[i]` is the `T` that lies `i` places on, as an array's elements lie, from the one `p` points at, or
  back from it when `i` is negative, so `p[0]` is `p^`. It is an implicit dereference: `p[i]`
  reads and writes as `p^` does, `p[i][j]` indexes a `POINTER TO ARRAY`, and `p[i].x` selects a
  member. It takes one index of any integer type; `p[i, j]` is refused.
- **Bounded to the object.** A pointer reaches the whole object it points into, from the object's
  first byte to its last: the variable `ADR` named, and for an element of an array (`ADR(a[k])`)
  the whole array, the elements before the one it points at as well as those after it, as CODESYS
  code reads a buffer from the middle. `ADR(p[i])` points into the same object as `p`, at its
  element `i`, and reaches the same object. An index that reaches outside the object, before its
  first element or past its last, is the runtime error `IndexOutOfBounds` (specification 44 §6.5),
  raised before any read or write: never a read or a write beside the object. Its details are the
  index, the first index the pointer reaches (0 or below) and the last. Indexing a `NULL` pointer
  is the runtime error of a `NULL` dereference.
  Example: with `a : ARRAY[0..9] OF INT` and `p := ADR(a[5])`, `p[0]` is `a[5]`, `p[-1]` is `a[4]`,
  `p[-5]` is `a[0]` and `p[4]` is `a[9]`, and `p[-6]` and `p[5]` stop the program with
  `IndexOutOfBounds`; with `q := ADR(x)` of a variable `x` that is no element of an array, `q[0]`
  is `x` and `q[-1]` and `q[1]` stop the program.
- **A pointer and `0`.** A pointer compared with `0` (`p = 0`, `p <> 0`, `0 <> p`) is compared with
  `NULL`, and `0` assigned to a pointer, by `:=`, as a declaration's initial value or as a call's
  argument, assigns `NULL`, as CODESYS code tests and clears a pointer. The `0` is an integer
  literal of value zero without a type prefix. Any other number, and `0` for a `REF_TO` or a
  `REFERENCE TO`, whose null is IEC's `NULL` (§6.4.4.10.2), stays a type error.
- **Two pointers.** `p = q` and `p <> q` compare the addresses the pointers hold: equal when both
  point at the same place, whatever object each reaches (specification 44 §7.3), and not equal
  when they point at two places that hold the same value. A `NULL` pointer equals `NULL` alone.
  CODESYS code tests a handle so, `hSocket = RTS_INVALID_HANDLE`. DEV-031 reads a `REF_TO` or a
  `REFERENCE TO` as the value it names, never a `POINTER TO`, which only `^` dereferences, so the
  rule holds under every profile.
- Pointer arithmetic (`p + 1`) is not supported: `p[i]` reaches the elements before and after `p`.
- These rules hold under every profile: `POINTER TO` is no IEC type, and IEC 61131-3 Ed.3
  §6.4.4.10.3, NOTE 2, leaves reference arithmetic outside the standard, so no valid IEC program
  changes. Under a CODESYS profile a pointer also binds some pointers to another type, such as a
  `POINTER TO BYTE` the address of an array or a structure (section 4.4).
- Because `POINTER TO` accepts any supported type reference, the parser accepts
  compositions such as `POINTER TO ARRAY[*] OF BYTE`. This is a syntax
  composition rule for the truST pointer extension; the semantic legality of
  the variable-length array still follows the declaration-location rules in
  `03-variables.md`.

### 4.3 IEC reference operations and lifetime
IEC 61131-3 Ed.3 §6.4.4.10.3 defines `REF(variable-or-instance)` and forbids
applying `REF(...)` to temporary storage, explicitly including `VAR_TEMP` and
variables inside functions. It also specifies that a dereferenced reference is
used like the referenced variable and that dereferencing `NULL` is an error.

truST therefore rejects `REF(...)` for literals, calls, computed values,
`VAR_TEMP`, function-local automatic storage, and function result variables.
Method-result storage is also rejected because its lifetime ends with the
invocation; this method-specific lifetime rule is a truST product constraint
where the IEC text is not explicit.

truST additionally rejects `REF(...)` for CONSTANT-qualified variables. IEC
does not exclude those variables from `REF(...)`, so this stricter behavior is
recorded as
`docs/IEC_DEVIATIONS.md#2026-07-26---ref-rejects-constant-qualified-variables`.

### 4.4 truST pointer and indirect-write policy

The following rules define the separate truST `POINTER TO` and `ADR(...)`
extension boundary. They are product behavior, not IEC reference requirements:

- `ADR(...)` requires a variable or a part of one; literals, calls, and
  computed values are rejected.
- `ADR(...)` also takes the address of a call's own variable: the result, an
  input, an output or a `VAR` of a function or a method, and a `VAR_TEMP`. The
  address holds as long as that call runs, in it and in every call it makes, as
  CODESYS has it (help, "Method": a method's variables are "valid only during
  the execution of the method"). A pointer that the program keeps after the call
  has ended names nothing any more: its dereference is the runtime error
  `ReferenceLifetime` (specification 44 §7.3), where CODESYS reaches "undefined
  memory" (help, static analysis rule SA0021). `REF=` and a `REFERENCE TO`
  input (specification 06) bind a call's own variable under the same rule.
- `ADR(...)` and `REF(...)` reject `CONSTANT` storage. `REF(...)` additionally
  enforces the IEC temporary/function-local lifetime restrictions in section
  4.3. A pointer or reference to an array element or structure member retains
  that exact selected storage identity.
- Assignment to a `VAR_INPUT` pointer slot is rejected because the parameter
  itself is read-only.
- Under a CODESYS `vendor_profile` (specification 14) a value assigned to a
  `VAR_INPUT` reference in its own POU writes the variable the reference names,
  as `input^ := value` does (`docs/IEC_DEVIATIONS.md` DEV-031), so it is
  accepted: the input is not assigned. A `REFERENCE TO` input is so written
  through for any value but `NULL`, a reference and an instance included
  (specification 06 §2, rule 5). `NULL` assigned to it, and `REF=` or `?=`
  applied to it, would rebind the input and stay rejected, as do a reference,
  `NULL` and, for a reference to a function block or class, an instance
  assigned to a `REF_TO` input.
- Dereferencing a valid `VAR_INPUT` pointer produces the pointed-to storage,
  which remains writable unless the pointed-to declaration is independently
  constant. This applies through array indexes, structure fields, and nested
  selections.
- For `VAR_IN_OUT CONSTANT PT : POINTER TO T`, the pointer slot is constant but
  `PT^` denotes separate target storage. Rebinding `PT` is rejected; writing
  `PT^` is accepted unless `T` itself is constant.
- A non-pointer `VAR_INPUT` function-block instance remains read-only through
  its fields; the writable-pointee rule does not turn an input aggregate into
  indirect storage.
- Dereference reads and writes follow the declared target type recursively.
  A `NULL` dereference fails before any read or write; a failed indirect write
  leaves all storage unchanged.
- Under a CODESYS `vendor_profile` a pointer also binds a pointer to another type, in an assignment
  and as a call's argument, in the forms below, in which CODESYS code passes a buffer or an address
  (`docs/IEC_DEVIATIONS.md` DEV-039, which has the forms for texts and characters too). A binding is
  silent from an `ADR` and a warning from another pointer. Under the other profiles, and in every
  other form, a pointer to another type stays a type error.
  - **The bytes of a value.** A `POINTER TO BYTE` binds the address of a value that a running program
    holds in the bytes that `SIZEOF` counts (specification 34 MEM-12): `ADR(telegram)` of a structure
    and `ADR(a)` of an array. The pointer points at the value's first byte and reaches its bytes,
    `SIZEOF` of them, so `p[i]` is the value's byte `i`; from an element of an array, a row of an
    array of arrays too, it reaches the whole array, as every pointer does (section 4.2). Such a value
    is one of an elementary type but a text, of an enumeration, a subrange or an `OVERLAP` structure,
    or an array or a structure of such values that lie in it where `SIZEOF` counts them. Any other
    stays a type error: a value that holds a reference, a pointer, an interface or an instance, which
    no program may forge; a text in an array or a structure, whose length lies beside its characters;
    a union, in an `OVERLAP` structure too, of which every variant is held; an element of a
    `WSTRING`, `ADR(ws[i])`, which names a character of the text and no bytes (a pointer variable
    that holds such an address, taken as a `POINTER TO BYTE`, ends the scan with `TypeMismatch` at its
    first use); and a structure whose fields the program holds elsewhere than its pack mode or their
    relative addresses put them. The bytes of a packed or relatively addressed structure are those of
    an array of `BYTE` over it in an `OVERLAP` structure (section 3.6), whose address binds a
    `POINTER TO BYTE`.
  - **A whole number as another.** A pointer to an integer or a bit string binds a pointer to another
    integer or bit string of the same size, as `POINTER TO DWORD := ADR(udint_var)`: the bits of the
    one are read and written as the other. Of a text's element, `POINTER TO USINT := ADR(s[0])`, a
    write gives the text its length as one through the element's own type does.
  - **The pointer behind a pointer.** Where a `POINTER TO T` is wanted, a `POINTER TO POINTER TO T`
    gives the pointer it points at, as `pp^` does, and `NULL` when it is `NULL`; so does one whose
    inner pointer binds a `POINTER TO T` by the two forms above. It is always a warning, which names
    the missing `^`, and `ADR` of a pointer stays a type error. CODESYS builds such code, for example
    `pAddr := host.pAddrList` with a `POINTER TO UDINT` where `host.pAddrList[0]` was meant, and then
    reads the bytes of the inner pointer as the `T`, which is never what the program's types say.

## 5. Type Conversion Rules (Figures 11-12, Section 6.4.2)

### Implicit Conversions

IEC 61131-3 Ed.3 section 6.6.1.6 requires implicit conversion to preserve both
value and accuracy. truST therefore permits only this closed widening matrix,
the numeric and bit-string part of Figures 11 and 12:

```
SINT → INT → DINT → LINT
USINT → UINT → UDINT → ULINT
USINT → INT, DINT, LINT
UINT → DINT, LINT
UDINT → LINT
BYTE → WORD → DWORD → LWORD
SINT, INT, USINT, UINT → REAL
SINT, INT, DINT, USINT, UINT, UDINT → LREAL
REAL → LREAL
```

Typed `DINT -> REAL` and `LINT -> LREAL` are not implicit conversions because
not every source value is exactly representable by the floating target. They
require an explicit conversion function, as do the conversions of a signed
integer to an unsigned one, of an unsigned integer to a signed one that is no
wider, numeric/`BOOL`, and `STRING`/`WSTRING` cross-family conversions. Contextual
untyped numeric literals remain assignable when the literal is representable by
the target. No implicit conversion is applied to `VAR_IN_OUT`, to an array's
elements (`ARRAY[0..1] OF DINT := ARRAY[0..1] OF INT`) or to what a pointer points
at (`POINTER TO DINT := ADR(int_var)`): both are compile-time errors.

The implicit-conversion warning names only these elementary conversions. An
instance assigned or passed to an interface it implements (section 6.6.6), or a
reference to a compatible one, is passed as it is: no conversion takes place and
no warning is given.

### Explicit Conversions

Use `<TYPE>_TO_<TYPE>` functions:
- `INT_TO_REAL(x)`
- `REAL_TO_INT(x)`
- `DINT_TO_STRING(x)`
- etc.

### Conversion Categories

1. **Numeric to Numeric**: Truncation/rounding may occur
2. **Bit to Numeric**: Binary transfer
3. **Numeric to Bit**: Binary transfer
4. **Date/Time conversions**: Various standard functions
5. **String conversions**: Various standard functions

## 6. String Types and Character Access

### String Length Declaration

```
VAR
  s1: STRING[10] := 'ABCD';      // At most 10 bytes, initial length 4
  s2: STRING;                    // STRING[80]: at most 80 bytes
  s3: WSTRING;                   // WSTRING[80]: at most 80 UTF-16 code units
END_VAR
```

The declared length may also be a compile-time constant expression:

```
VAR_GLOBAL CONSTANT
  MaxLen: INT := 12;
END_VAR

VAR
  s4: STRING[MaxLen + 2];
END_VAR
```

For vendor compatibility, truST also accepts a parenthesized spelling:

```
VAR
  s5: STRING(MaxLen + 2);
  s6: WSTRING(MaxLen);
END_VAR
```

**Rules** (`docs/IEC_DECISIONS.md` 2026-10-17):
- `STRING[n]` holds at most `n` bytes of UTF-8 and `WSTRING[n]` at most `n`
  UTF-16 code units; `n` must be an integer constant expression from 1 to
  65,535, the implementer maximum of IEC 61131-3 Ed.3 §6.4.2.2 (Table 10 note
  k). A larger length is rejected with `E304`.
- `STRING` and `WSTRING` without a length are `STRING[80]` and `WSTRING[80]`,
  as in TwinCAT 3 and CODESYS. They are one type with `STRING[80]` and
  `WSTRING[80]` for assignment, `VAR_IN_OUT`, `REF_TO` and `SIZEOF`.
- `LEN`, indexing and the string functions count characters (DEV-017), so a
  text with characters outside ASCII holds fewer than `n` characters in
  `STRING[n]` (each takes two to four bytes), and a text with characters
  outside the Basic Multilingual Plane holds fewer than `n` in `WSTRING[n]`
  (each takes two code units). For ASCII text, `n` bytes are `n` characters.
- The capacity expression uses the declaration site's complete constant graph
  and namespace/`USING` context. Forward and cross-file constants are valid
  when visible; source order does not change the capacity.
- CODESYS profile (docs/IEC_DEVIATIONS.md DEV-033; specification 14): under a
  CODESYS `vendor_profile` the capacity expression may also name a plain
  (non-`CONSTANT`) variable of any file of the project whose own initializer
  is a literal or constant expression, including qualified names
  (`STRING(GVLMqtt.uiLenMsgState)`). The declared initial value fixes the
  capacity at compile time; runtime writes never resize anything. TEMP and
  interface-direction sections are excluded, and a chain through another
  mutable variable stays undecidable and is rejected as before. The same
  leniency applies to array dimension bounds.
- Vendor extension (IEC_DEVIATIONS 2026-10-25): a dotted capacity reference
  that fails strict container resolution — a library stub flattened the
  named GVL level into namespace-level constants — resolves through a
  unique-leaf match on the reference's last segment when exactly one
  constant or initializer-backed declared value carries it table-wide
  (`STRING(WagoTypesLog.LogParameter.MAX_LOG_MSG_LEN)` over namespace-level
  stub constants). Ambiguous leaves and references rooted at a scope-local
  value stay rejected; bare (non-dotted) names never take this tolerance.
- A zero, negative, non-integer, undefined, mutable, ambiguous, cyclic, or
  overflowing capacity, or one above 65,535, is rejected before the bounded type
  is registered.
- `STRING(n)`/`WSTRING(n)` are truST vendor-compatible aliases of the bracketed
  form. The parser preserves the enclosed expression and semantic validation
  applies the same constant-integer, positivity, and implementation-bound
  requirements as the bracketed form. IEC Table 10 defines the bracketed form;
  the parenthesized spelling is product behavior, not an IEC requirement.
- Default initial value of `STRING`/`WSTRING` is the empty string (`''` / `""`). (IEC 61131-3 Ed.3, Table 10)
- String literals used for initialization must be compatible with `ANY_STRING` and shall not exceed the declared maximum length, counted in bytes of UTF-8 (`STRING`) or UTF-16 code units (`WSTRING`); a longer literal is rejected with `E304`. (IEC 61131-3 Ed.3, Figure 6)
- Callable string-library functions (`LEN`, `LEFT`, `RIGHT`, `MID`, `CONCAT`, `INSERT`, `DELETE`, `REPLACE`, `FIND`) are specified in `07-standard-functions.md`.

### Assignment and parameter-binding bounds

IEC 61131-3 Ed.3 section 6.6.1.2.2 permits an implementation-specific result
when a source string is longer than its assignment target. Every `STRING[n]` and
`WSTRING[n]`, including `STRING` and `WSTRING` without a length (`STRING[80]` and
`WSTRING[80]`), follows these rules:

- Ordinary assignment truncates an overlong value to the target's declared
  capacity: `n` bytes of UTF-8 for `STRING[n]`, `n` UTF-16 code units for
  `WSTRING[n]`.
- `VAR_INPUT` copy-in truncates to the formal parameter's declared capacity
  without modifying the caller.
- A function result is first bounded by its declared return capacity. Ordinary
  assignment of that result, and function or function-block `VAR_OUTPUT`
  copy-back, truncate to the receiving target's declared capacity.
- `VAR_IN_OUT` requires the actual and formal to have the same string family
  under every profile. Under the default rules the actual and formal also
  have the same effective capacity after alias and constant-expression
  resolution (`STRING` and `STRING[80]` have the same capacity); a width
  mismatch is rejected with invalid-argument diagnostic category `E205`
  instead of performing an implicit truncating copy-in/copy-back conversion.
  Under `[project] vendor_profile = "codesys"` declared capacities need not
  match, matching CODESYS and the vendor buffer idiom of a `STRING(1)` formal
  whose real capacity arrives in a separate size argument (e.g.
  `WagoAppString.StrAppend(sBuffer, SIZEOF(sBuffer), …)`): capacity is not
  enforced at the call boundary — the callee bounds its writes through its
  own formal capacity or size argument, and the caller's variable keeps its
  own storage (IEC_DEVIATIONS 2026-10-28). Binding across families (`STRING`
  vs `WSTRING`) is rejected with `E205` under every profile.
- Literal bounds and truncation count bytes of UTF-8 (`STRING`) or UTF-16 code
  units (`WSTRING`). Truncation keeps the longest prefix of whole characters
  that fits, so it never splits a character.

These rules apply at function and function-block call boundaries. They prevent
call copy-back from storing a value longer than the receiving declaration on
the by-value paths and prevent a no-op `VAR_IN_OUT` call from silently
changing caller state; for `VAR_IN_OUT` strings the callee owns the capacity
contract through its formal declaration or size argument.

`STRING` and `WSTRING` remain distinct assignment families. Use the explicit
standard conversion functions when crossing between them.

This focused contract covers ordinary assignment, literal bounds, and direct
function/function-block parameter boundaries. Cross-family conversion and
storage-specific HMI, retain, I/O, and reference-write policies remain governed
by their own contracts and gaps.

### Character Access

```
VAR
  str: STRING[10] := 'ABCD';
  ch: CHAR;
END_VAR

ch := str[2];      // ch = 'B' (1-indexed)
str[3] := 'X';     // str = 'ABXD'
```

**Rules**:
- Character indexing is 1-based.
- Character indexing takes exactly one `ANY_INT` subscript.
- Indexing a string yields or updates a compatible `CHAR`/`WCHAR` element.
- String library calls are specified in `07-standard-functions.md` §8.
- A source expression supplies exactly one signed or unsigned integer index;
  REAL, BOOL, bit-string, character, and multi-index forms are rejected.
- A statically known index below 1, or above a bounded declaration's capacity,
  is a compile-time range error. An index within declared capacity may still be
  beyond the value's current length and is checked at runtime.
- Position 1 is the first character. Reads and writes beyond the current
  string length fail with `runtime_index_out_of_bounds`; a failed write leaves
  the complete string and unrelated state unchanged.
- A character write replaces exactly one existing element. It does not extend
  the string or change its declared capacity. It is the `REPLACE` of IEC
  61131-3 Ed.3 §6.4.2.2 Example 1 d) followed by an assignment, so when the new
  character needs more bytes than the one it replaces (a `CHAR` outside ASCII
  over an ASCII character) and the text no longer fits its capacity, the text is
  cut at its capacity like any other store, losing its last character.
- `STRING` indexing reads/writes `CHAR`; `WSTRING` indexing reads/writes
  `WCHAR`. Mixing the narrow and wide families is a compile-time type error.
- A character read as a `CHAR` must be at most U+00FF, and one read as a
  `WCHAR` at most U+FFFF (DEV-017); a character above that, such as `€` of a
  `STRING`, ends the scan with an arithmetic overflow, as the string library's
  element read gives it. (The bytecode engine reports it as a null-reference
  dereference; compiled programs follow this rule, specification 44 §14.2.)
- Aliases retain the indexed family and declared capacity. Indexed lvalues
  through structure fields, array elements, dereferences, and `VAR_IN_OUT`
  aliases retain the lifetime and write permissions of the complete base path.
  Constants, inputs, and other read-only bases remain read-only.
- Indexed `STRING` / `WSTRING` access follows the documented runtime element
  model in `DEV-017`; both VM reference access and the shipped string stdlib
  select Unicode scalar elements rather than raw UTF-8 bytes or raw 16-bit
  code units. The capacity of §6 counts bytes or code units; a statically known
  index above the declared length is still a range error, because no text of
  `n` bytes or code units has more than `n` characters.
- Under the CODESYS profile (specification 14; `docs/IEC_DEVIATIONS.md`
  DEV-046) `s[i]` of a `STRING` is the `BYTE` at offset `i` of its bytes,
  counted from 0, as CODESYS gives it, in place of the rules above. A read
  gives the byte whatever the text's length. A write sets the length that the
  bytes give the text, which ends at its first 0 byte, as a write through a
  pointer to them does (specification 44 §7.3). `ADR(s[i])` is a
  `POINTER TO BYTE` that names the byte. A statically known index outside 0 to
  the declared capacity `n` is a compile-time range error. CODESYS lays a
  `STRING(n)` out in `n + 1` bytes, so `s[n]` reads 0, the 0 that CODESYS
  holds after a full text, and a 0 written there changes nothing; another
  byte written there, `s[n]` as a place (`ADR`, an in-out), and an index
  outside 0 to `n` fail with `runtime_index_out_of_bounds`. `s[i]` of a
  `WSTRING` is likewise the `WORD` at offset `i` of its UTF-16 code units, read,
  written and addressed as a `POINTER TO WORD` with the same rules, its text
  ending at its first 0 unit (CODESYS lays a `WSTRING(n)` out in `n + 1` code
  units). A character outside UCS-2, which a CODESYS `WSTRING` cannot hold, is
  two code units there, each its own `WORD`.

## 7. Parser acceptance and recovery boundaries

The following rules close the syntax-only boundary shared by the type and
selector forms above. Parser acceptance preserves a lossless syntax shape for
semantic analysis; it does not authorize a generic storage type, prove type
compatibility, establish reference lifetime, or validate a constant value.

- Every `ANY*` keyword is case-insensitive and is retained as a generic type
  reference wherever a type reference can occur, including derived-type shapes
  and POU signature positions. An `ANY*` keyword cannot be used as a
  declaration name. `ARRAY ... OF` and `POINTER TO` still require their element
  or target type after a generic context.
- A partial-access suffix accepts case-insensitive `%X`, `%B`, `%W`, and `%D`
  prefixes with a non-negative decimal index whose digits may contain legal
  separators; only `%X` may omit the prefix. The base may be a selected,
  indexed, or dereferenced expression and may remain an assignment target.
  A missing, signed, radix-prefixed, identifier, parenthesized, or otherwise
  general-expression selector is a syntax error rather than an ordinary field.
- `REF_TO T` and `POINTER TO T` require a complete target type. `REF(expr)` and
  `ADR(expr)` require a complete parenthesized argument; an empty `REF()` is
  retained as a complete call node for the semantic missing-argument
  diagnostic. Dereference is postfix (`expr^`) and composes with further field,
  index, read, and assignment syntax; prefix `^expr` is rejected.
  Assignment-attempt syntax requires both target and source. `NULL` remains a
  primary expression usable in assignment and equality/inequality syntax,
  with compatibility deferred to semantic analysis.
- String indexing retains exactly one complete expression between `[` and `]`
  and composes with selected, indexed, and dereferenced bases in both read and
  assignment-target positions. A missing index, empty second index, trailing
  comma, or missing closing bracket is rejected at the bounded postfix
  boundary.
- Enumerations and integer named-value types retain members, explicit values,
  and optional defaults; subranges retain signed or constant-expression bounds;
  arrays retain every dimension and nested/repetition initializer; structures,
  relative structures, overlap structures, and unions retain members and
  defaults. A missing array upper or element type, empty or unclosed
  enumeration, missing subrange upper bound, repetition without a value,
  missing relative-field type, or missing structure/union terminator produces
  a visible bounded parse failure.

These parser recovery choices are truST product behavior. The accepted source
forms cite IEC 61131-3 Ed.3 Tables 10-12 and 17 and sections 6.4.3, 6.4.4, and
6.6.1.3; IEC does not prescribe the lossless-node or bounded-recovery
representation.

## Implementation Notes for trust-hir

### Type Representation

Each type needs:
1. **Size**: Number of bits/bytes
2. **Default value**: For initialization
3. **Operations**: Valid operators for this type
4. **Compatibility**: Which types can be converted to/from

### Type Checking Requirements

1. Assignment compatibility
2. Operator type requirements
3. Function parameter matching
4. Implicit conversion detection
5. Range validation for subranges
6. Array bounds checking
7. Reference validity

### Error Conditions

1. Type mismatch in assignment
2. Type mismatch in operation
3. Range violation (subrange)
4. Array index out of bounds
5. Null pointer dereference
6. Invalid type conversion
7. Ambiguous enumerated value
