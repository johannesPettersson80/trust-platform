### Added

- Under the CODESYS profile the bit operators and functions take integers, as CODESYS does: `AND`, `OR`, `XOR`, `NOT`,
  `SHL`, `SHR`, `ROL` and `ROR` work on an integer's two's-complement bits, so `len := SHL(BYTE_TO_UINT(hi), 8) OR
  BYTE_TO_UINT(lo)` builds. Under the IEC profile an integer operand stays an error.
- Under the CODESYS profile a value goes into a wider integer or bit string without a conversion function (`UINT :=
  BYTE`, `DWORD := INT`), in a statement and in a declaration: the check had let it through with a warning, and the
  build refused it. A literal of the other family, `INT := WORD#16#FFFE`, stopped the build with an error of the Rust
  compiler; it is -2, as the variable of that value gives.
- An unsigned integer goes into a wider signed integer, and into a real that holds every value of its type, without a
  conversion function (`DINT := UINT`, `LREAL := UDINT`), as IEC 61131-3 Figure 11 allows. Both were refused.

### Fixed

- Under the IEC profile a signed integer converted to a wider bit string fills the other bytes with zeros, as IEC
  61131-3 Table 25 says: `INT_TO_DWORD(-1)` is `16#0000_FFFF` and was `16#FFFF_FFFF`. A program that needs the sign in
  the upper bytes widens the integer first, `DINT_TO_DWORD(INT_TO_DINT(i))`. The CODESYS profile keeps the sign.
- `AND(SHL(16#01, n), w)` with a `WORD` `w` shifted a `BYTE` and gave 0 for `n` from 8 on; it now works in a `WORD`, as
  `SHL(16#01, n) AND w` does.
- A shift of an untyped literal beside a `REFERENCE TO` a bit string works in that type: `SHL(1, 8) = r` with a
  `REFERENCE TO WORD` was FALSE for 256, as it shifted a `BYTE`.
- A bit operator joins bit strings of two widths in an initial value, `DWORD := WORD#16#F000 OR 16#FFFF_0000`, as in a
  statement.
- A pointer or an array of another element type is an error at the check: `POINTER TO DINT := <POINTER TO INT>` built
  and stopped the PLC at the first use, and an `ARRAY[*] OF DINT` input given an `ARRAY OF INT` failed the build with
  an internal message.
