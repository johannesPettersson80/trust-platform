# CODESYS frame reader in truST

Read a frame that a serial line delivered, as a CODESYS program reads it: through a `POINTER TO BYTE`
into the receive buffer, with `p[i]`, the address-width integers and a `Standard.TON` that times out
a silent line. You learn which of CODESYS's pointer and type forms truST builds and runs as they are,
how far a pointer reaches, and what truST does where plain CODESYS code reads on beyond the buffer.

## What you learn

- Five CODESYS forms build and run unchanged (specification 02 §1, §4.2 and §4.4; specification 08
  §1): `p[i]` on a `POINTER TO T`, the integers `__XINT`, `__UXINT` and `__XWORD`, `p = 0` and
  `p := 0` on a pointer, `Standard.TON`, and `ADR(array)` given to a `POINTER TO BYTE`.
- A pointer reaches the whole object it points into, the bytes before its target as well as those
  after it: `pCheck[-1]` is the byte before the one that `pCheck` points at. An index outside the
  object ends the cycle with the runtime error `IndexOutOfBounds`, where plain CODESYS code reads on
  into whatever lies there.
- `ADR(array)` given to a `POINTER TO BYTE` is what the `codesys` vendor profile adds
  (`vendor_profile = "codesys"` in `trust-lsp.toml`; `docs/IEC_DEVIATIONS.md` DEV-039). Under the
  IEC rules the same project does not build.

## What you need

- This repository, whose `examples/codesys_frame_reader` you copy, and `trust-runtime` and
  `trust-lsp`, from the truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the program in step 5: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- Linux or macOS, whose shell runs the commands below, and two terminals. About 15 minutes.

## Step by step

1. From the root of the repository, copy the example into a folder of its own:

    ```bash
    rm -rf /tmp/trust-codesys
    mkdir /tmp/trust-codesys
    cp -R examples/codesys_frame_reader /tmp/trust-codesys/example
    cd /tmp/trust-codesys/example
    ```

    `src/Receive.st`, `src/FrameReader.st` and `src/Main.st` hold the program, `src/Configuration.st`
    its task and its I/O, and `trust-lsp.toml` the profile, `vendor_profile = "codesys"`.

2. Read `src/Receive.st`. The example has no serial line, so the function `Receive` stands for the
    call that a serial library makes: it puts the bytes that the line delivered into the caller's
    buffer, through the pointer `pBuffer`, and returns how many it put there. The input `iLine` says
    what the simulated line delivers: `0` nothing, `1` the frame as the device sent it, `2` the
    frame with one bit changed on the line, `3` the frame cut short. Its loop is `p[i]` with a
    counter of the type `__XINT`, the integer as wide as an address:

    ```st
    FOR xiIndex := 0 TO TO___XINT(uxCount) - 1 DO
        pBuffer[xiIndex] := abySent[xiIndex];
    END_FOR;
    ```

    The frame that the device sends is `16#02, 3, 10, 20, 30, 63`: the start byte, the number of data
    bytes, the three data bytes and the check byte, which is the length byte and the data bytes added
    up, modulo 256.

3. Read `src/FrameReader.st`. The function block `FB_FrameReader` reads the frame through `pData`, a
    `POINTER TO BYTE`, and reports what it finds as the bits of `xwErrors`, an `__XWORD`: bit 0 for
    no frame, bit 1 for a wrong start byte, bit 2 for a frame that the line cut short and bit 3 for
    a wrong check byte. A pointer that is `0` is no frame:

    ```st
    IF pData = 0 THEN
        xwErrors := 16#01;
        RETURN;
    END_IF;
    ```

    It then points `pCheck` at the check byte and reads back from there. `pCheck[-1]` is the last
    data byte, and the loop adds the data bytes and the length byte, which lies `uxCount + 1`
    places before the check byte:

    ```st
    pCheck := ADR(pData[uxCount + 2]);
    byLast := pCheck[-1];
    FOR xiBack := 1 TO TO___XINT(uxCount) + 1 DO
        uxChecksum := uxChecksum + TO___UXINT(BYTE_TO_USINT(pCheck[-xiBack]));
    END_FOR;
    ```

4. Read `src/Main.st`. The program `Main` gives `Receive` the address of its 16-byte buffer `abyRx`,
    points `pFrame` at the buffer when bytes came and at `0` when none did, and runs the reader on
    it:

    ```st
    uxReceived := Receive(iLine := iLine, pBuffer := ADR(abyRx), uxSize := TO___UXINT(SIZEOF(abyRx)));
    IF uxReceived > 0 THEN
        pFrame := ADR(abyRx);
    ELSE
        pFrame := 0;
    END_IF;
    ```

    A `Standard.TON`, the standard timer as CODESYS names it through its library `Standard`, raises
    `xLineLost` when the line has been silent for 2 s:

    ```st
    xSilent := uxReceived = 0;
    silence(IN := xSilent, PT := T#2s);
    xLineLost := silence.Q;
    ```

    `src/Configuration.st` runs `Main` as `P1` every 50 ms, with `iLine` at the input word `%IW0`,
    `xFrameOk` at the output `%QX0.0` and `xLineLost` at `%QX0.1`.

5. Check the project and build it:

    ```bash
    trust-lsp check --project .
    ```

    ```text
    trust-lsp check: 0 error(s), 0 warning(s) in 4 file(s)
    ```

    ```bash
    trust-runtime build --project . --sources src
    ```

    It writes the program's image, here on an x86-64 Linux computer, and names the install file and
    the size of the debug image. The image's memory figure, the key that signed it and its four
    sources follow these three lines:

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 20652 bytes: code 10166, read-only data 0, starting memory 224
    ```

6. Start the runtime in this terminal:

    ```bash
    trust-runtime run --project .
    ```

    It runs `Main` every 50 ms with the simulated I/O driver of `io.toml`, which leaves the inputs to
    you, and keeps running. The line delivers nothing yet. Open a second terminal in
    `/tmp/trust-codesys/example`, wait three seconds, and read the variables of `P1`:

    ```bash
    trust-runtime ctl --project . read P1.iLine P1.xFramePresent P1.xwErrors P1.uxCount \
        P1.uxChecksum P1.byLast P1.xFrameOk P1.xLineLost
    ```

    The first line names the scan the values come from, the runtime's time then in nanoseconds, its
    state and the quality of the values:

    ```text
    scan=60 time_ns=3000068451 state=running quality=good
    P1.iLine : INT = 0
    P1.xFramePresent : BOOL = false
    P1.xwErrors : LWORD = 1
    P1.uxCount : ULINT = 0
    P1.uxChecksum : ULINT = 0
    P1.byLast : BYTE = 0
    P1.xFrameOk : BOOL = false
    P1.xLineLost : BOOL = true
    ```

    `Receive` returned 0 bytes, so `pFrame` is `0`, `xFramePresent` is FALSE, the reader reports
    bit 0 of `xwErrors`, and the timer has run its 2 s: `xLineLost` is TRUE. Read within two seconds
    of the start, it is still FALSE. `read` names the types that the address-width integers
    compute as: `xwErrors`, an `__XWORD`, is an `LWORD`, and `uxCount` and `uxChecksum`, which are
    `__UXINT`, are `ULINT`.

7. Let the frame arrive. Write 1 to the input word, which makes the line deliver the frame:

    ```bash
    trust-runtime ctl --project . io-write %IW0 1
    ```

    The runtime answers `"ok":true` with the status `queued`: it writes the input at the start of
    the next scan. Give each write a moment before you read, since the program sees a value only at
    its next scan, and read:

    ```bash
    trust-runtime ctl --project . read P1.iLine P1.xFramePresent P1.xwErrors P1.uxCount \
        P1.uxChecksum P1.byLast P1.xFrameOk P1.xLineLost
    ```

    ```text
    scan=82 time_ns=4101063945 state=running quality=good
    P1.iLine : INT = 1
    P1.xFramePresent : BOOL = true
    P1.xwErrors : LWORD = 0
    P1.uxCount : ULINT = 3
    P1.uxChecksum : ULINT = 63
    P1.byLast : BYTE = 30
    P1.xFrameOk : BOOL = true
    P1.xLineLost : BOOL = false
    ```

    The reader found no fault: `xwErrors` is 0, `uxCount` is 3 and `byLast` is 30, the last data
    byte. `uxChecksum` is 63, the length byte and the data bytes, 3 + 10 + 20 + 30, which is the
    check byte: `xFrameOk` is TRUE, and `xLineLost` is FALSE again.

8. Let one bit change on the line, `iLine` 2, and read:

    ```bash
    trust-runtime ctl --project . io-write %IW0 2
    ```

    ```bash
    trust-runtime ctl --project . read P1.iLine P1.xFramePresent P1.xwErrors P1.uxCount \
        P1.uxChecksum P1.byLast P1.xFrameOk P1.xLineLost
    ```

    ```text
    scan=104 time_ns=5200083062 state=running quality=good
    P1.iLine : INT = 2
    P1.xFramePresent : BOOL = true
    P1.xwErrors : LWORD = 8
    P1.uxCount : ULINT = 3
    P1.uxChecksum : ULINT = 64
    P1.byLast : BYTE = 30
    P1.xFrameOk : BOOL = false
    P1.xLineLost : BOOL = false
    ```

    The second data byte arrived as 21 instead of 20, so the bytes add up to 64, not to the check
    byte 63: `xwErrors` is 8, bit 3.

9. Cut the frame short, `iLine` 3: the line delivers 5 of its 6 bytes.

    ```bash
    trust-runtime ctl --project . io-write %IW0 3
    ```

    ```bash
    trust-runtime ctl --project . read P1.iLine P1.xFramePresent P1.xwErrors P1.uxCount \
        P1.uxChecksum P1.byLast P1.xFrameOk P1.xLineLost
    ```

    ```text
    scan=125 time_ns=6250073470 state=running quality=good
    P1.iLine : INT = 3
    P1.xFramePresent : BOOL = true
    P1.xwErrors : LWORD = 4
    P1.uxCount : ULINT = 3
    P1.uxChecksum : ULINT = 0
    P1.byLast : BYTE = 0
    P1.xFrameOk : BOOL = false
    P1.xLineLost : BOOL = false
    ```

    The frame says that it holds 3 data bytes, which need 3 + 3 = 6 bytes with the start byte, the
    length byte and the check byte, and the line delivered 5: `xwErrors` is 4, bit 2, and the reader
    stops before it reads the check byte, so `uxChecksum` and `byLast` stay 0.

10. Silence the line again, and read at once and a few seconds later:

    ```bash
    trust-runtime ctl --project . io-write %IW0 0
    ```

    ```bash
    trust-runtime ctl --project . read P1.iLine P1.xFramePresent P1.xwErrors P1.uxCount \
        P1.uxChecksum P1.byLast P1.xFrameOk P1.xLineLost
    ```

    ```text
    scan=136 time_ns=6800066053 state=running quality=good
    P1.iLine : INT = 0
    P1.xFramePresent : BOOL = false
    P1.xwErrors : LWORD = 1
    P1.uxCount : ULINT = 0
    P1.uxChecksum : ULINT = 0
    P1.byLast : BYTE = 0
    P1.xFrameOk : BOOL = false
    P1.xLineLost : BOOL = false
    ```

    ```bash
    trust-runtime ctl --project . read P1.iLine P1.xFramePresent P1.xwErrors P1.uxCount \
        P1.uxChecksum P1.byLast P1.xFrameOk P1.xLineLost
    ```

    ```text
    scan=187 time_ns=9350076656 state=running quality=good
    P1.iLine : INT = 0
    P1.xFramePresent : BOOL = false
    P1.xwErrors : LWORD = 1
    P1.uxCount : ULINT = 0
    P1.uxChecksum : ULINT = 0
    P1.byLast : BYTE = 0
    P1.xFrameOk : BOOL = false
    P1.xLineLost : BOOL = true
    ```

    The timer starts at the first scan of the silent line, so `xLineLost` is FALSE at once and
    TRUE after 2 s.

11. Stop the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime answers `"ok":true` with the status `stopping`. It writes the safe state of
    `io.toml` to its outputs, `%QX0.0` and `%QX0.1` FALSE, which the first terminal logs as
    `runtime_safe_state_applied`, and its process ends.

12. See what the profile adds. Take its line out of `trust-lsp.toml` and check the project again:

    ```bash
    sed -i.bak '/^vendor_profile/d' trust-lsp.toml
    trust-lsp check --project .
    ```

    ```text
    src/Main.st:22:39: error[E205]: pointer target mismatch for parameter 'pBuffer': expected pointer to 'BYTE', got pointer to 'ARRAY[0..15] OF BYTE'
    src/Main.st:24:5: error[E203]: cannot assign 'POINTER TO ARRAY[0..15] OF BYTE' to 'POINTER TO BYTE'
    trust-lsp check: 2 error(s), 0 warning(s) in 4 file(s)
    ```

    The call `Receive(..., pBuffer := ADR(abyRx), ...)` and the assignment `pFrame := ADR(abyRx)`
    are refused: under the IEC rules `ADR(abyRx)` is a pointer to the array, not to a byte, and a
    `POINTER TO BYTE` takes no other. Put the profile back:

    ```bash
    mv trust-lsp.toml.bak trust-lsp.toml
    ```

## What happened

**`p[i]` and how far a pointer reaches.** `pBuffer[xiIndex]` in `Receive` and `pData[1]` and
`pCheck[-1]` in the reader are `p[i]` on a `POINTER TO BYTE`: the byte `i` places on from the one the
pointer points at, or back from it when `i` is negative. It reads and writes as `p^` does
(specification 02 §4.2). A pointer reaches the whole object it points into (specification 44 §7.3).
`pData` points at `abyRx[0]` and reaches all 16 bytes of the buffer.
`pCheck := ADR(pData[uxCount + 2])` points at the check byte, `abyRx[5]` for a frame of 3 data
bytes, and reaches the same 16 bytes, as the indices -5 to 10. So `pCheck[-1]` to `pCheck[-5]` are
`abyRx[4]` down to `abyRx[0]`, of which the loop reads the first four, the data bytes and the
length byte, and the check byte is `pCheck[0]`. An index outside the buffer, before its first byte
or past its last, ends the cycle with the runtime error `IndexOutOfBounds` before anything is read
or written: the second of "Try it yourself" shows it. Plain CODESYS code does not bound a pointer,
so the same code there reads or writes whatever lies beside the buffer.

**`p = 0` and `p := 0`.** `pFrame := 0` makes `pFrame` the null pointer, and `pFrame <> 0` and
`pData = 0` compare with it, as CODESYS code tests a pointer. The `0` is an integer literal that a
pointer takes as `NULL`; any other number stays a type error (specification 02 §4.2). That is why the
reader returns before it indexes `pData` when no frame came: indexing a null pointer ends the cycle
with the runtime error of a null dereference.

**`ADR` of an array as a `POINTER TO BYTE`.** `Receive` takes its buffer as a `POINTER TO BYTE` and
`Main` gives it `ADR(abyRx)`, the address of the whole array. IEC makes that a pointer to the array.
CODESYS code passes it where a byte pointer is expected, and so does truST under the `codesys`
profile: the pointer points at the array's first byte and reaches its 16 bytes (specification 02 §4.4,
`docs/IEC_DEVIATIONS.md` DEV-039). Without `vendor_profile = "codesys"` the same line is a type error,
as step 12 shows, so a project that needs this form selects the profile.

**`__XINT`, `__UXINT` and `__XWORD`.** They are CODESYS's integers as wide as an address: `xiIndex`
and `xiBack` count bytes, `uxLen`, `uxCount` and `uxChecksum` hold unsigned sizes and sums, and
`xwErrors` holds the bits of the faults. truST computes them as `LINT`, `ULINT` and `LWORD` and
converts to and from them with CODESYS's names: `TO___XINT` and `TO___UXINT` in the reader, and
`TO___UXINT(SIZEOF(abyRx))` in `Main`, which turns the 16 bytes of the buffer into the type of
`Receive`'s `uxSize` (specification 02 §1). On a 32-bit target they still hold 64 bits for now, so a
program that relies on their wrap-around at 32 bits differs there.

**`Standard.TON`.** `silence : Standard.TON` names the standard timer through CODESYS's library
`Standard` (specification 08 §1). It starts when the line falls silent, at the first scan that
delivers nothing, and `silence.Q` rises when `ET` reaches `PT`, 2 s later: not at 1.95 s, at 2 s.
The first frame resets it.

## Try it yourself

1. Take the length check out of the reader and send the frame that the line cut short. Copy the
    example into a new folder, make the check never run and check the project:

    ```bash
    rm -rf /tmp/trust-codesys-try
    mkdir /tmp/trust-codesys-try
    cp -R examples/codesys_frame_reader /tmp/trust-codesys-try/example
    cd /tmp/trust-codesys-try/example
    sed -i.bak 's/IF uxCount + 3 > uxLen THEN/IF FALSE THEN/' src/FrameReader.st
    trust-lsp check --project .
    ```

    ```text
    src/FrameReader.st:37:5: warning[W003]: unreachable statement
    src/FrameReader.st:38:5: warning[W003]: unreachable statement
    trust-lsp check: 0 error(s), 2 warning(s) in 4 file(s)
    ```

    The language server already says that the two statements of the check can never run. Build, start
    the runtime as in steps 5 and 6, send the whole frame (`io-write %IW0 1`) and then the cut one
    (`io-write %IW0 3`), and read after the second as in step 9:

    ```text
    scan=62 time_ns=3100228367 state=running quality=good
    P1.iLine : INT = 3
    P1.xFramePresent : BOOL = true
    P1.xwErrors : LWORD = 0
    P1.uxCount : ULINT = 3
    P1.uxChecksum : ULINT = 63
    P1.byLast : BYTE = 30
    P1.xFrameOk : BOOL = true
    P1.xLineLost : BOOL = false
    ```

    The cut frame reads as whole: `xwErrors` is 0 and `xFrameOk` is TRUE. The line delivered 5
    bytes, and the reader no longer asks whether it needs 6, so it reads the check byte from
    `abyRx[5]`, where the frame before left its 63. A buffer that is not cleared between frames
    keeps the last frame's tail, and the check in the reader is what stops the reader from taking
    that tail for its own. Stop the runtime with `shutdown --exit` as in step 11.

2. Let a frame claim more data than the buffer holds. With the length check still out, make the
    frame say that it holds 20 data bytes, and build again:

    ```bash
    sed -i.bak 's/\[16#02, 3, 10, 20, 30, 63\]/[16#02, 20, 10, 20, 30, 63]/' src/Receive.st
    trust-runtime build --project . --sources src
    ```

    Start the runtime again, send the frame, and ask for the status:

    ```bash
    trust-runtime ctl --project . io-write %IW0 1
    trust-runtime ctl --project . status
    ```

    ```text
    state=faulted fault=array index 22 out of bounds [0..15] rt_profile=disabled rt_active=false
    ```

    The runtime has stopped the resource at the first scan with the frame, and its first terminal
    logs the fault, with the place of the statement that caused it (the fault policy of
    `runtime.toml` is `halt`):

    ```text
    {"data":{"error":"array index 22 out of bounds [0..15]","event_id":"TRUST-RT-FAULT-001","file":"src/FrameReader.st","line":43,"pou":"FB_FrameReader","time_ms":1050},"event":"runtime_fault","level":"error","ts":1797417273205}
    ```

    The check byte of that frame would lie at `abyRx[22]`, and `pData` reaches the indices 0 to 15.
    `pCheck := ADR(pData[uxCount + 2])` is refused before anything is read, with the index and the
    bounds. Plain CODESYS code reads the bytes after the buffer instead and checks the frame
    against whatever it finds there. Stop the runtime with `shutdown --exit` as in step 11.

## Reference

- Specification 02 §1, the address-width integers; §4.2, pointers: `p[i]`, the object a pointer
  reaches and `p = 0`; §4.4, `ADR` of an array.
- Specification 08 §1: the library namespace `Standard`.
- Specification 44 §7.3: a reference, and what a pointer reaches.
- `docs/IEC_DEVIATIONS.md` DEV-039: `ADR` of an array given to a `POINTER TO BYTE`, under the CODESYS
  profile.
- `docs/public/migrate/codesys-twincat.md`: the CODESYS forms that compile unchanged, and where each
  holds; `docs/public/examples/vendor-profiles.md`: the other vendor examples.
