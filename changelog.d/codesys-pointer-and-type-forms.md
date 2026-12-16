### Added

- CODESYS's pointer and type forms compile and run unchanged, so that existing CODESYS socket and
  messaging code needs no rewrite (specification 02 §1, §4.2 and §4.4; specification 08 §1):
  - `p[i]` indexes a `POINTER TO T` and gives the `i`-th `T` on from where the pointer points, or
    back from it when `i` is negative. The index is bounded to the whole object the pointer points
    into: an index outside it ends the cycle with the runtime error `IndexOutOfBounds`, and nothing
    beside the object is read or written. The pointer of `ADR(a[k])` reaches the whole array, so
    that `p[-1]` is the element before `a[k]`, and an online change keeps that reach.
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
- `examples/codesys_frame_reader`: a frame reader in the style of a CODESYS program, which reads a
  received byte frame through a `POINTER TO BYTE` and uses all five forms, with a README whose
  values a test checks.

### Changed

- Compiled programs use kernel interface 9, whose reference gives a pointer the place of its
  object's first byte, so that a pointer reaches the whole object it points into (specification 44
  §7.3 and §8.2). Update the runtime and the board firmware together with the extension, then build
  the project again and install it. A runtime or firmware of an earlier release refuses a program
  that this release builds, with `kernel interface 9 required, this runtime has 8: rebuild the
  project`; rebuilding does not help there, only the update does. This release's runtime refuses a
  program that an earlier release built in the same way, and there rebuilding is the answer. Update
  a computer by installing this release on it, a chip that runs truST with
  `trust-runtime ctl --endpoint <endpoint> firmware <image>`, and a chip without truST with
  `trust-runtime firmware install`.
