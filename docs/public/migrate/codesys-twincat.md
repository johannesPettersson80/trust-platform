# CODESYS And TwinCAT

This is the day-to-day authoring path for the most important vendor-family
surface in truST.

## Fits

- `vendor_profile = "codesys"`
- `vendor_profile = "twincat"`
- authoring style and formatting expectations
- PLCopen/CODESYS interchange
- TwinCAT-adjacent authoring expectations
- library stub strategy

## What truST is good at here

- authoring ST in a CODESYS/TwinCAT-adjacent style
- formatting and diagnostics under the vendor profile
- PLCopen interchange and migration workflows
- keeping editor productivity when vendor-specific libraries are not fully
  implemented yet

## Day-to-day workflow

1. Set `vendor_profile` in `trust-lsp.toml`. `codesys`, `twincat` and `beckhoff`
   also make the conversion functions follow the CODESYS rules when the project runs
   (for example `REAL_TO_INT(2.5)` is 3); see
   [Vendor Profiles](../reference/config/vendor-profiles.md).
2. Keep application code in normal `src/` folders.
3. Add `[[libraries]]` stub folders for vendor-only symbols you still need for
   completion, hover, and navigation.
4. Use PLCopen import/export when moving source in or out of vendor tooling.

## Library stub pattern

For symbols from vendor libraries that truST does not ship, use the stub
pattern shown in `examples/vendor_library_stubs`:

- declare the symbols locally in ST
- wire the folder through `[[libraries]]`
- keep expectations clear: symbol/type contracts, not vendor runtime semantics

## Best starting points

- [PLCopen interoperability](plcopen.md)
- [Vendor libraries](vendor-libraries.md)
- [Vendor profile reference](../reference/config/vendor-profiles.md)
- `examples/vendor_library_stubs`
- `examples/codesys_frame_reader`: a frame reader in the style of a CODESYS program, which builds
  and runs unchanged under the CODESYS profile

## CODESYS forms that compile unchanged

Existing CODESYS socket and messaging code scans buffers through pointers. truST reads these forms as
CODESYS does (specification 02 §1, §4.2 and §4.4; specification 08 §1):

| Form | What it does | Where it holds |
| --- | --- | --- |
| `p[i]` on a `POINTER TO T` | The `i`-th `T` on from where `p` points, or back from it when `i` is negative, bounded to the whole object `p` points into. An index outside it ends the cycle with `IndexOutOfBounds`; nothing beside the object is read or written. `ADR(a[k])` reaches the whole array: with `p := ADR(a[5])`, `p[-1]` is `a[4]` and `p[-5]` is `a[0]`. | every profile |
| `__XINT`, `__UXINT`, `__XWORD` | Integers as wide as an address, with CODESYS's conversions `DINT_TO___XINT`, `__XINT_TO_DINT`, `TO___UXINT` and the others. They compute as `LINT`, `ULINT` and `LWORD`; `SIZEOF` gives the address width. On a 32-bit target they stay within 32 bits: an `__XINT` or `__UXINT` that leaves 32 bits is the runtime error `Overflow`, as any integer that leaves its type is, and a `__XWORD` keeps its low-order 32 bits. Their initial values and `VAR_CONFIG` values are not checked against 32 bits yet. | every profile |
| `p = 0`, `p <> 0`, `p := 0` | `0` is `NULL` for a `POINTER TO`: compared, assigned, given as an argument or as an initial value. | every profile |
| `Standard.TON` | The standard function block, as CODESYS names it through its library namespace. Any case; every IEC block. A `Standard` namespace of your own comes first. | every profile |
| `ADR(array)` as a `POINTER TO BYTE` | The array's first byte; the pointer reaches the array's bytes, `p[0]` to `p[n-1]`. | `vendor_profile = "codesys"` only |

This program uses all five. With the CODESYS profile it sums the eight bytes of `buffer` to 360 and
stops, in the cycle where `pick` is 8, with `IndexOutOfBounds` for the index 8 and the bounds 0 and
7; `last` keeps 80, since no byte beside the buffer is read:

```st
PROGRAM Main
VAR
    delay : Standard.TON;
    start : BOOL;
    ready : BOOL;
    buffer : ARRAY[0..7] OF BYTE := [10, 20, 30, 40, 50, 60, 70, 80];
    p : POINTER TO BYTE;
    unset : POINTER TO BYTE;
    i : __XINT;
    total : __UXINT;
    bits : __XWORD;
    pick : DINT := 7;
    named : BOOL;
    unnamed : BOOL;
    last : BYTE;
END_VAR
delay(IN := start, PT := T#10ms);
ready := delay.Q;
p := ADR(buffer);
unset := 0;
named := p <> 0;
unnamed := unset = 0;
total := 0;
FOR i := 0 TO 7 DO
    total := total + TO___UXINT(BYTE_TO_USINT(p[i]));
END_FOR;
bits := TO___XWORD(total);
last := p[pick];
END_PROGRAM
```

The program is the end-to-end test
`a_program_that_uses_all_five_forms_runs_and_stops_at_the_end_of_its_buffer` in
`crates/trust-runtime/tests/codesys_forms.rs`.

Under the CODESYS profile a timer's `ET` and `TIME()` count whole milliseconds, as CODESYS's `TIME` does (specification 02
§1): one of `ET <= T#4999ms` and `ET >= T#5000ms` holds in every scan. Under the other profiles both count nanoseconds.

## CODESYS socket code

A project under the CODESYS profile keeps the socket code it has. The `SysSocket` library of this
repository (`libraries/syssocket`) gives `SysSockCreate`, `SysSockConnect`, `SysSockSend`,
`SysSockRecv`, `SysSockSendTo`, `SysSockRecvFrom`, `SysSockAccept`, `SysSockGetHostByName` and the
other calls of CODESYS's library of that name, with CODESYS's types, constants and result codes, and
each with its namespace or without it, `SysSocket.SysSockSend` or `SysSockSend`. Each socket that a
program creates with them is one of truST's socket blocks, a `TcpClient`, a `TcpServer` or a
`UdpSocket`, so `[runtime.sockets]` in `runtime.toml` lists what it may reach, and its link shows its
events and its traffic like any other.

Sockets never wait. A program makes a socket non-blocking with `SysSockIoctl` and `SOCKET_FIONBIO`,
makes each call once a scan, and acts on `ERR_SOCK_WOULDBLOCK`, "not yet". A call that would wait on
a blocking socket does nothing on the network and answers `ERR_NOT_SUPPORTED`, with the reason in the
socket's `SysSocket.Info[n].LastError`. So code that keeps its sockets blocking, in a task of its
own for example, has to be changed. The chapter
[SysSocket (CODESYS)](../develop/libraries/comm.md#syssocket-codesys) of the Comm library's manual
shows the code of a TCP client, a TCP server and a UDP socket that builds unchanged, with the limits,
and `examples/communication/syssocket` runs a CODESYS weighing station against a simulated scale.

## Limits

truST is strongest on authoring and interchange, not on reproducing every
vendor project package behavior.
