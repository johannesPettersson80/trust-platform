### Added

- CODESYS's pointer and type forms compile and run unchanged, so that existing CODESYS socket and
  messaging code needs no rewrite (specification 02 §1, §4.2 and §4.4; specification 08 §1):
  - `p[i]` indexes a `POINTER TO T` and gives the `i`-th `T` from where the pointer points. The
    index is bounded to the object the pointer points into: an index outside it ends the cycle with
    the runtime error `IndexOutOfBounds`, and nothing beside the object is read or written. The
    pointer of `ADR(a[k])` reaches from element `k` to the end of the array, and an online change
    keeps that reach.
  - `__XINT`, `__UXINT` and `__XWORD` are CODESYS's integers as wide as an address, with its
    conversions `DINT_TO___XINT`, `__XINT_TO_DINT`, `TO___UXINT` and the others. They compute as
    `LINT`, `ULINT` and `LWORD`, and `SIZEOF` gives the address width. On a 32-bit target they
    still hold 64 bits; their wrap-around at 32 bits is not built yet.
  - A `POINTER TO T` compared with `0` (`p = 0`, `p <> 0`), assigned `0` or given `0` as an
    argument or initial value is `NULL`.
  - `Standard.TON`, `Standard.CTU` and the other standard function blocks resolve through CODESYS's
    library namespace `Standard`, in any case, unless the project declares its own `Standard`.
  - Under the CODESYS profile, the address of an array binds a `POINTER TO BYTE` and reaches the
    array's bytes (specification 02 §4.4, DEV-039).
