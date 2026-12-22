# HIR SIZEOF and Allocation Contract

This specification defines truST-specific HIR semantics for `SIZEOF`, `NEW`,
and `__DELETE`. IEC 61131-3 reserves or defines related language vocabulary but
does not define this complete product contract. These rules are not IEC
deviations.

## 1. SIZEOF result and accepted operands

`SIZEOF(operand)` is a compile-time DINT-compatible byte count. It accepts:

- an explicit complete type;
- a resolved variable or field with a statically known storage size;
- `THIS.field` inside the owning method;
- a pointer or reference value, whose size is the platform pointer width;
- `__XINT`, `__UXINT` and `__XWORD` and their values, whose size is the same address width
  (specification 02 §1, "Address-Width Integers").

The result may participate in another constant expression, including an array
bound. A bare name that resolves both as a local value and as a top-level type
selects the in-scope value; an explicit type operand remains available through
type syntax.

On a 32-bit target the pointer/reference handle size is 4 bytes; on a 64-bit
target it is 8 bytes.

A structure lies at natural alignment, its padding included: each member at the
first address after the member before it that its alignment divides, and the
structure's size the end of its last member rounded up to the largest of those
alignments, so that each element of an array of it starts at that alignment. A
member's alignment is its size for an elementary type, an enumeration or a
subrange, 1 for a `STRING`, 2 for a `WSTRING`, the address width for a reference,
a pointer or an address-width integer, its element's for an array, the largest of its members' for a
structure or of its variants' for a union, and 1 for a `STRUCT OVERLAP`: an
overlap is held as the bytes of its backing, where its members' relative
addresses place them (specification 02 §3.6, specification 34 MEM-12), so it
lies at the next byte wherever it is held. No alignment exceeds 8 bytes, so this
is the layout of pack mode 8 (specification 02 §3.5.2). It is the PLC practice
at that pack mode: CODESYS lays a structure without `pack_mode` out by pack mode
4 or 8, as the device describes ("Attribute 'pack_mode'", "Behavior without
'pack-mode'": "natural alignment"), and TwinCAT 3 aligns at 8 bytes, a
structure's storage being "a multiple of" its largest member's size (Beckhoff
Information System, "Alignment"). So `SIZEOF(STRUCT b : BOOL; i : INT;
END_STRUCT)` is 4, and `SIZEOF(STRUCT f : LREAL; d : DINT; s : SINT;
END_STRUCT)` is 16, of which 3 bytes pad its end. A `BYTE` and then a `STRUCT
OVERLAP` whose one member is a `DINT` at `%B0` take 5 bytes, the overlap at byte
1, where a `DINT` member would lie at byte 4 of 8. A structure whose members are
elementary values, enumerations, subranges, or arrays and structures of those
keeps this layout in a running program's storage too (specification 34 MEM-12),
which stores a text's length and a reference's target besides and holds an
overlap at a multiple of up to 8 bytes, so that its fields have addresses
(specification 02 §3.6).

A union's size is its largest variant's. A structure whose members have relative
addresses spans to the end of its last member, its gaps included (specification
02 §3.6), and a structure with `{attribute 'pack_mode'}` is laid out by its own
pack mode (specification 02 §3.5.2).

A structure takes its `SIZEOF` bytes wherever a program lays it out: as an
element of an array, which strides by it; as a member of another structure, a
packed one among them (specification 02 §3.5.2); in a `STRUCT OVERLAP`'s backing
(specification 02 §3.6); and as a field of a relatively addressed structure,
whose other fields must not lie in it, its padding included. A located
variable's process image is laid out by its I/O codecs instead (specification
10, external aggregate I/O strides): there the members of a structure without
relative addresses or `pack_mode` follow one another without padding, so its
`SIZEOF` counts padding that its image does not hold, and `{attribute
'pack_mode' := '1'}` makes a frame whose `SIZEOF` is its image.

`SIZEOF(STRING[n])` is `n` and `SIZEOF(WSTRING[n])` is `2n`. A `STRING` or
`WSTRING` declared without a length is `STRING[80]` or `WSTRING[80]`, so its
size is 80 or 160 (`docs/IEC_DECISIONS.md` 2026-10-17).

## 2. SIZEOF rejected operands

`SIZEOF` rejects:

- a call result;
- an arithmetic or other non-lvalue expression;
- an unknown or ambiguous value;
- `ARRAY[*]`, whose concrete storage size is caller-dependent;
- a FUNCTION_BLOCK instance whose runtime storage layout is not part of the
  HIR size contract;
- bare `THIS`, whose receiver storage layout is not part of the contract.

A failed nested constant expression, unknown name, or ambiguous `USING`
candidate emits its primary diagnostic once. `SIZEOF` must not add an
invalid-operation cascade that assumes an arbitrary operand.

## 3. Allocation and deletion

`NEW(Type)` accepts one resolved allocatable type operand and returns a
reference compatible with that type. A value expression in type position is
rejected as an invalid argument type. An ambiguous type reports ambiguity
rather than selecting a candidate.

`__DELETE(reference)` accepts a resolved reference produced for dynamically
allocated storage. An unresolved operand reports its primary resolution error
without a secondary argument-type diagnostic.

This section specifies HIR acceptance and diagnostics only. Allocation
lifetime, allocator failure, ownership, and runtime reclamation remain outside
this HIR invariant until separately specified.
