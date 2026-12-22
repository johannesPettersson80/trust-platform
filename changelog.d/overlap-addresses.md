### Added

- `ADR`, `REF`, `REF=` and a `VAR_IN_OUT` take a member of a `STRUCT OVERLAP`, and an element of an
  array in one, so that `SysSockInetAddr(ip, ADR(addr.sin_addr.ulAddr))` builds as CODESYS code
  writes it. A write through them is read through every member that shares the bytes. The member
  lies at a multiple of its alignment, as those of an IPv4 address do; the build refuses any other,
  such as a `BOOL` that is one bit of a byte, and says why.
- Under a CODESYS profile `ADR` of a structure binds a `POINTER TO BYTE`, as that of an array does,
  so that `SysSockSend(h, ADR(stTelegram), SIZEOF(stTelegram), 0, ADR(result))` sends the
  structure's bytes. A pointer to an integer or a bit string binds one of the same size, such as a
  `POINTER TO DWORD` the address of a `UDINT`. A `POINTER TO POINTER TO UDINT` given where a
  `POINTER TO UDINT` is wanted gives the pointer behind it, with a warning that names the missing
  `^`; CODESYS builds that too, and then reads the pointer's own bytes as the number.

### Fixed

- An array in a `STRUCT OVERLAP` can be the variable of a block's output and the argument of an
  `ARRAY[*]`. Before, the build stopped with an error of the Rust compiler.
- `ADR` of an array of strings, of unions or of structures whose pack mode or relative addresses
  move a field no longer binds a `POINTER TO BYTE`. Such a program built, and the pointer read and
  sent other bytes than `SIZEOF` counts: the texts' lengths, or the padding that
  `{attribute 'pack_mode' := '1'}` leaves out. To send a packed structure, give the address of an
  `ARRAY OF BYTE` that lies over it in a `STRUCT OVERLAP`.
- A `POINTER TO BYTE` given a pointer variable to a `STRING`, `p := ps`, points at the string's first
  byte, as one given `ADR(s)` does. It pointed at the length that truST keeps in front of the bytes,
  so that `p[0]` of `'AB'` was 2.
- A pointer to bytes taken from a row of an array of arrays, `ADR(rows[1])`, reaches the whole array.
  It ended with the row, so that `p[-1]` stopped the program.
