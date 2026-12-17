### Added

- A 32-bit target, a chip or a Linux ARMv7 computer, now keeps `__XINT`, `__UXINT` and `__XWORD`,
  CODESYS's integers as wide as an address, within 32 bits, the width CODESYS gives them there (specification 02 §1,
  "Address-Width Integers"; specification 07 §2.11; specification 44 §6.2). They held 64 bits on
  every target before.
  - An `__XINT` or a `__UXINT` that would leave 32 bits ends the cycle with the runtime error
    `Overflow`: the result of `+`, `-`, `*`, `/`, `MOD`, a unary minus, `ADD` and `ABS`, a wider
    value assigned, passed as an argument or copied from an output, a literal such as
    `x < 4294967296`, and a `FOR` loop's bounds and increment.
  - A `__XWORD` keeps the low-order 32 bits of a value, and `NOT`, `SHL`, `SHR`, `ROL` and `ROR` of
    it work in 32 bits: `ROL(16#8000_0001, 1)` is `16#0000_0003`.
  - A conversion into one of them goes into 32 bits as a conversion into `DINT`, `UDINT` or
    `DWORD` does: under the IEC rules `LINT_TO___XINT(LINT#16#1_0000_0000)` is `Overflow`, under the
    CODESYS rules it is 0, and `LWORD_TO___XWORD(16#1_0000_00FF)` is `16#FF` under both.
  - A 64-bit computer is unchanged, the storage of the three stays 8 bytes on every target, and the
    compiler writes the same code for every target: the library's checks decide by the address width
    of the target the code is built for. The initial values and the `VAR_CONFIG` values of these
    types are not checked against 32 bits yet.
