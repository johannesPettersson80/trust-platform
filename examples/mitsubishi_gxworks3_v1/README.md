# Mitsubishi GX Works3 edge detection in truST

Run a program that detects edges with GX Works3's `DIFU` and `DIFD`, write its input from the
command line and watch it count every edge once. You learn what `DIFU` and `DIFD` are in truST, why
an edge pulse lasts one scan, and what a cold start does to a falling-edge detector.

## What you learn

- `DIFU` and `DIFD`, GX Works3's rising- and falling-edge blocks, are built into truST under every
  vendor profile and run as IEC 61131-3's `R_TRIG` and `F_TRIG` (specification 08).
- An edge detector's output `Q` is TRUE for the one scan in which its input `CLK` changed, however
  long the input then stays, so a program counts or latches the pulse to keep it.
- `F_TRIG`, and so `DIFD`, pulses in the first scan after a cold start when its input is FALSE.

## What you need

- This repository, whose `examples/mitsubishi_gxworks3_v1` you copy, and `trust-runtime` and
  `trust-lsp`, from the truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- Linux or macOS, whose shell runs the commands below, and two terminals. About 15 minutes.

## Step by step

1. From the root of the repository, copy the example into a folder of its own:

    ```bash
    rm -rf /tmp/trust-mitsubishi
    mkdir /tmp/trust-mitsubishi
    cp -R examples/mitsubishi_gxworks3_v1 /tmp/trust-mitsubishi/example
    cd /tmp/trust-mitsubishi/example
    ```

    `src/Main.st` holds the program, `src/Configuration.st` its task and its I/O, and
    `trust-lsp.toml` the profile, `vendor_profile = "mitsubishi"`.

2. Read `src/Main.st`. The function block `FB_EdgeBridge` declares a `DIFU` and a `DIFD` and calls
    them as `R_TRIG` and `F_TRIG` are called, with the input `CLK` and the output `Q`:

    ```st
    UpEdge(CLK := Signal, Q => Rising);
    DownEdge(CLK := Signal, Q => Falling);
    ```

    The program `Main` calls it with `Pulse`, copies its outputs to `RiseSeen` and `FallSeen`, and
    counts their pulses in `Rises` and `Falls`. `src/Configuration.st` runs `Main` as `P1` every
    50 ms, with `Pulse` at the input `%IX0.0` and `RiseSeen` and `FallSeen` at the outputs `%QX0.0`
    and `%QX0.1`.

3. Check the project and build it:

    ```bash
    trust-lsp check --project .
    ```

    ```text
    trust-lsp check: 0 error(s), 0 warning(s) in 2 file(s)
    ```

    ```bash
    trust-runtime build --project . --sources src
    ```

    ```text
    Wrote ./program.tpi
    Wrote ./build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 4404 bytes: code 1558, read-only data 0, starting memory 20
    ```

    The build writes the program's image, here on an x86-64 Linux computer, and then names its
    memory figure, the key that signed it and its two sources.

4. Start the runtime in this terminal:

    ```bash
    trust-runtime run --project .
    ```

    It runs `Main` every 50 ms with the simulated I/O driver of `io.toml`, which leaves the inputs
    to you, and keeps running. Open a second terminal in `/tmp/trust-mitsubishi/example` and read
    the input and the two counts. The first line names the scan the values come from, the runtime's
    time then in nanoseconds, its state and the quality of the values:

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Rises P1.Falls
    ```

    ```text
    scan=100 time_ns=5000164302 state=running quality=good
    P1.Pulse : BOOL = false
    P1.Rises : DINT = 0
    P1.Falls : DINT = 1
    ```

    No edge has happened, yet `Falls` is 1. `DIFD` counted a fall in the very first scan: `F_TRIG`
    treats its input as TRUE before the first scan after a cold start, so a FALSE input in that scan
    is a fall (specification 08, "Cold Restart Behavior").

5. Switch the input on and read again, with `RiseSeen` too:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    ```

    The runtime answers `"ok":true` with the status `queued`: it writes the input at the start of
    the next scan.

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Rises P1.Falls P1.RiseSeen
    ```

    ```text
    scan=182 time_ns=9100148373 state=running quality=good
    P1.Pulse : BOOL = true
    P1.Rises : DINT = 1
    P1.Falls : DINT = 1
    P1.RiseSeen : BOOL = false
    ```

    The rise added one to `Rises`, but `RiseSeen` reads FALSE: `DIFU`'s output was TRUE for the one
    scan in which `Pulse` rose, 50 ms, and the read came later. That is why `Main` counts the
    pulses.

6. Switch the input off:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 false
    ```

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Rises P1.Falls
    ```

    ```text
    scan=264 time_ns=13200169530 state=running quality=good
    P1.Pulse : BOOL = false
    P1.Rises : DINT = 1
    P1.Falls : DINT = 2
    ```

    The fall added one to `Falls`. While the input stayed on, scan after scan, `Rises` stayed at 1:
    an edge detector pulses once an edge.

7. Restart the program cold:

    ```bash
    trust-runtime ctl --project . restart cold
    ```

    The runtime answers `"ok":true` with the status `restart queued`. Read the counts again:

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Rises P1.Falls
    ```

    ```text
    scan=40 time_ns=17300459113 state=running quality=good
    P1.Pulse : BOOL = false
    P1.Rises : DINT = 0
    P1.Falls : DINT = 1
    ```

    The cold restart gave every variable its initial value again, the counts and the edge
    detectors' memory alike, and the scans count from the restart. So `Rises` is 0, and `Falls` is 1
    once more: `DIFD` took the FALSE input of the first scan for a fall, as at the first start.

8. Stop the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime answers `"ok":true` with the status `stopping`, writes the safe state of `io.toml`,
    `%QX0.0` FALSE, and its process ends.

9. Check the project without the Mitsubishi profile, and with the CODESYS one:

    ```bash
    printf '[project]\ninclude_paths = ["src"]\n' > trust-lsp.toml
    trust-lsp check --project .
    printf '[project]\ninclude_paths = ["src"]\nvendor_profile = "codesys"\n' > trust-lsp.toml
    trust-lsp check --project .
    printf '[project]\ninclude_paths = ["src"]\nvendor_profile = "mitsubishi"\n' > trust-lsp.toml
    ```

    Both checks answer `trust-lsp check: 0 error(s), 0 warning(s) in 2 file(s)`: without a profile
    and under `codesys`, `DIFU` and `DIFD` are the same built-in function blocks. The last command
    puts the example's profile back.

## What happened

**`DIFU` and `DIFD`.** GX Works3 names its rising- and falling-edge blocks `DIFU` and `DIFD`.
truST runs them as the standard function blocks `R_TRIG` and `F_TRIG`, with the same input `CLK`
and output `Q` (specification 08). They are built in, like the timers and counters, under every
vendor profile, so a GX Works3 program that uses them needs no edit and no profile.

**One scan wide.** An edge detector remembers its input from its previous call. `R_TRIG` sets `Q`
in the call where `CLK` is TRUE after a FALSE, `F_TRIG` where it is FALSE after a TRUE, and `Q` is
FALSE again at the next call. Calls are scans here, so a pulse lasts 50 ms, and a read between
scans almost never sees it. A program keeps an edge by counting it, as `Main` does, or by setting a
latch.

**The cold start.** A cold start gives every variable its initial value, the edge detectors'
memory too. For `R_TRIG` that memory says the input was FALSE, so an input that is TRUE in the first
scan is a rise; for `F_TRIG` it says the input was TRUE, so an input that is FALSE in the first scan
is a fall. That fall is the 1 in `Falls` at every cold start. A program that must not count it can
ignore the triggers' outputs in the first scan.

**The profile.** `vendor_profile = "mitsubishi"` keeps the IEC rules and conversions and every
warning, and sets the formatter's defaults for Format Document in VS Code: an indent of four spaces
and spaces around operators. It does not enable `DIFU` and `DIFD`, which every profile has.

## Try it yourself

- Hold the input on longer: write `true` to `%IX0.0`, wait a few seconds and read. `Rises` grows by
  one, however long you wait.
- Replace `DIFU` by `R_TRIG` and `DIFD` by `F_TRIG` in `src/Main.st`, build and run again: the
  counts come out the same, including the `Falls` of 1 at the start.
- Keep a rise in a latch: add `Latched : BOOL;` to `Main`'s variables and
  `IF RiseSeen THEN Latched := TRUE; END_IF;` to its body. After a rise, `P1.Latched` reads TRUE
  until the next cold start.

## Reference

- Specification 08: `R_TRIG` and `F_TRIG`, their cold restart behaviour, and `DIFU` and `DIFD`
  among the built-in function blocks.
- `docs/guides/MITSUBISHI_GXWORKS3_COMPATIBILITY.md`: the GX Works3 forms truST accepts and the
  `mitsubishi` profile's defaults.
- `docs/public/reference/config/vendor-profiles.md`: what each vendor profile changes.
