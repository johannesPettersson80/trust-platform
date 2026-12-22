### Added

- `ADR`, `REF`, `REF=` and a `VAR_IN_OUT` take a member of a `STRUCT OVERLAP`, and an element of an
  array in one, so that `SysSockInetAddr(ip, ADR(addr.sin_addr.ulAddr))` builds as CODESYS code
  writes it. A write through them is read through every member that shares the bytes. The member
  lies at a multiple of its alignment, as those of an IPv4 address do; the build refuses any other,
  such as a `BOOL` that is one bit of a byte, and says why.

### Fixed

- An array in a `STRUCT OVERLAP` can be the variable of a block's output and the argument of an
  `ARRAY[*]`. Before, the build stopped with an error of the Rust compiler.
- `ADR` of an array of strings, of unions or of structures whose pack mode or relative addresses
  move a field no longer binds a `POINTER TO BYTE`. Such a program built, and the pointer read and
  sent other bytes than `SIZEOF` counts: the texts' lengths, or the padding that
  `{attribute 'pack_mode' := '1'}` leaves out. To send a packed structure, give the address of an
  `ARRAY OF BYTE` that lies over it in a `STRUCT OVERLAP`.
