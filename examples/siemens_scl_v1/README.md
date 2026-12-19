# Siemens SCL in truST

Run a program written as Siemens SCL writes it, with `#` before the block's own names, count pulses
through it, and export it as SCL sources for TIA Portal. You learn what truST accepts from SCL,
what the `siemens` vendor profile changes, and what the Siemens export writes and leaves to you.

## What you learn

- truST reads SCL's `#Count`, a reference to the block's own variable `Count`, under every vendor
  profile as a documented extension (specification 05 §5.2.2). This example
  does not establish support for arbitrary STEP 7 sources.
- `vendor_profile = "siemens"` in `trust-lsp.toml` keeps the IEC rules and turns two warnings off
  by default: `W004` for a `CASE` without `ELSE` and `W005` for an implicit conversion.
- `trust-runtime plcopen export --target siemens` writes one `.scl` source a POU for TIA Portal's
  external sources, a `PROGRAM` as an `ORGANIZATION_BLOCK`, and names what is left to map by hand.

## What you need

- This repository, whose `examples/siemens_scl_v1` you copy, and `trust-runtime` and `trust-lsp`,
  from the truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the program in step 3: the extension installs it on its first
  build, and beside the tools of a release archive `trust-runtime toolchain install` installs it
  once.
- Linux or macOS, whose shell runs the commands below, and two terminals. About 15 minutes.

## Step by step

1. From the root of the repository, copy the example into a folder of its own:

    ```bash
    rm -rf /tmp/trust-siemens
    mkdir /tmp/trust-siemens
    cp -R examples/siemens_scl_v1 /tmp/trust-siemens/example
    cd /tmp/trust-siemens/example
    ```

    `src/Main.st` holds the program, `src/Configuration.st` its task and its I/O, and
    `trust-lsp.toml` the profile, `vendor_profile = "siemens"`.

    To check the declarations before exporting, run this from the example folder.

    ```bash
    trust-runtime siemens plan --project . --json
    ```

    Look for `P1` of `Main` on `Cycle` every 50,000,000 ns (50 ms) at priority 1.
    `P1.Pulse` reads `%IX0.0` and `P1.CountNonZero` writes `%QX0.0`.
    Look for `%I0.0` and `%Q0.0` in `bit_mappings`. They refer to distinct
    input and output areas even though both use bit zero of byte zero.
    In `application.function_blocks` find `FB_EdgeCounter`. Its input is
    `Enable`, its output is `Count` and its instance state is `LastEnable`.
    The conditional write to `Count` precedes the write to `LastEnable`.
    Reversing those writes would hide every rising edge.
    In `application.programs` check that `Main` calls the instance `Counter`
    before it copies `Counter.Count` to `Total` and updates `CountNonZero`.
    In `instance_layout.definitions`, find `P1.Counter` under `FB_EdgeCounter`
    and `P1` under `Main`. A second call would use the same counter.
    The preview writes no files. The expected `incomplete` status and `missing_target`
    issue mean that the command has checked the source without assessing a TIA project.

    To inspect a draft in a fresh sibling directory, run the following commands.

    ```bash
    trust-runtime siemens export --draft --project . --out ../counter-draft
    trust-runtime siemens check ../counter-draft/scl/FB_EdgeCounter.scl --json
    ```

    Expect `ok` to be true and `qualified` to be false. The offline checks do
    not establish that TIA compiled a block or that a controller ran it.
    The PLCopen tutorial below uses the existing migration adapter.

2. Read `src/Main.st`. The function block `FB_EdgeCounter` counts the rising edges of its input
    `Enable`, and names its own variables as SCL does, with `#`:

    ```st
    IF #Enable AND NOT #LastEnable THEN
        #Count := #Count + 1;
    END_IF;
    #LastEnable := #Enable;
    ```

    The program `Main` calls it with `Pulse`, copies its count to `Total` and sets `CountNonZero`
    once it has counted. `src/Configuration.st` runs `Main` as `P1` every 50 ms, with `Pulse` at the
    input `%IX0.0` and `CountNonZero` at the output `%QX0.0`.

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
    Debug image 3228 bytes: code 1242, read-only data 0, starting memory 20
    ```

    The build writes the program's image, here on an x86-64 Linux computer, and then names its
    memory figure, the key that signed it and its two sources.

4. Start the runtime in this terminal:

    ```bash
    trust-runtime run --project .
    ```

    It runs `Main` every 50 ms with the simulated I/O driver of `io.toml`, which leaves the inputs
    to you, and keeps running. Open a second terminal in `/tmp/trust-siemens/example` and read the
    three variables of `P1`:

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Total P1.CountNonZero
    ```

    The first line names the scan the values come from, the runtime's time then in nanoseconds,
    its state and the quality of the values:

    ```text
    scan=98 time_ns=4950145641 state=running quality=good
    P1.Pulse : BOOL = false
    P1.Total : DINT = 0
    P1.CountNonZero : BOOL = false
    ```

5. Switch the input on:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    ```

    The runtime answers `"ok":true` with the status `queued`: it writes the input at the start of
    the next scan. Read again:

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Total P1.CountNonZero
    ```

    ```text
    scan=180 time_ns=9050129249 state=running quality=good
    P1.Pulse : BOOL = true
    P1.Total : DINT = 1
    P1.CountNonZero : BOOL = true
    ```

    `FB_EdgeCounter` saw `Enable` rise and counted it, and `CountNonZero` switched the output
    `%QX0.0` on.

6. Switch the input off, read, and switch it on again:

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 false
    ```

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Total P1.CountNonZero
    ```

    ```text
    scan=262 time_ns=13150091012 state=running quality=good
    P1.Pulse : BOOL = false
    P1.Total : DINT = 1
    P1.CountNonZero : BOOL = true
    ```

    ```bash
    trust-runtime ctl --project . io-write %IX0.0 true
    ```

    ```bash
    trust-runtime ctl --project . read P1.Pulse P1.Total P1.CountNonZero
    ```

    ```text
    scan=344 time_ns=17250172215 state=running quality=good
    P1.Pulse : BOOL = true
    P1.Total : DINT = 2
    P1.CountNonZero : BOOL = true
    ```

    The count stayed at 1 while the input fell, and the second rise made it 2: only a rising edge
    counts. Give each write a moment before the next, since the program sees a value only at its
    next scan.

7. Stop the runtime:

    ```bash
    trust-runtime ctl --project . shutdown --exit
    ```

    The runtime answers `"ok":true` with the status `stopping`. It writes the safe state of
    `io.toml` to its outputs, `%QX0.0` FALSE, which the first terminal logs as
    `runtime_safe_state_applied`, and its process ends. Without `--exit`, `shutdown` stops the
    program but keeps the process for a restart.

8. Export the project as SCL sources for TIA Portal:

    ```bash
    trust-runtime plcopen export --project . --target siemens
    ```

    ```text
    Wrote ./interop/plcopen.siemens.xml
    Target adapter: siemens-tia
    Exported 2 POU(s), 0 data type(s), 0 global list(s), 1 configuration(s), 1 resource(s), 1 task(s), 1 program instance(s) from 2 source file(s)
    CODESYS project structure: 3 object node(s), 1 folder path(s)
    Source map: ./interop/plcopen.siemens.source-map.json
    Siemens SCL bundle: ./interop/plcopen.siemens.xml.scl
    Siemens SCL files: 2
    Adapter report: ./interop/plcopen.siemens.xml.adapter-report.json
    Target diagnostics:
     - info PLCO7SI0: Generated Siemens adapter artifact from 2 source file(s) and 2 ST declaration(s). (Use the adapter report as the import checklist for TIA Portal migration.)
     - warning PLCO7SI1: Configuration/resource/task/program bindings require manual OB/task mapping in TIA Portal. (Map PLCopen tasks to cyclic/event OBs and bind program instances explicitly.)
     - warning PLCO7SI2: Detected direct `%I/%Q/%M` addressing markers. (Reconcile address markers with TIA memory areas and hardware configuration manually.)
    Manual steps:
     - Import generated `.scl` files from the Siemens SCL sidecar bundle via TIA Portal: External source files -> Add new external file.
     - Generate blocks from each imported source file in TIA Portal.
     - Map tasks/program instances to OB scheduling and call hierarchy in TIA Portal.
     - Validate memory-marker and retentive data behavior against PLC commissioning tests.
     - Run conformance plus project-specific smoke tests after migration.
    Adapter limitations:
     - v1 generates PLCopen XML + `.scl` source bundle + adapter diagnostics, not native .apXX project archives.
     - Hardware topology, technology objects, and safety project metadata are not generated.
     - Vendor library semantics beyond symbol-level mapping remain manual migration work.
    2 warning(s):
     - PLCO7SI1 [siemens-tia]: Configuration/resource/task/program bindings require manual OB/task mapping in TIA Portal.
     - PLCO7SI2 [siemens-tia]: Detected direct `%I/%Q/%M` addressing markers.
    ```

    The SCL sources are numbered in the order TIA Portal generates their blocks, the function block
    before the organization block that calls it:

    ```bash
    ls interop/plcopen.siemens.xml.scl
    cat interop/plcopen.siemens.xml.scl/002_ob_Main.scl
    ```

    ```text
    001_fb_FB_EdgeCounter.scl
    002_ob_Main.scl
    900_tia_mapping_notes.txt
    ```

    ```text
    // Generated by trust-runtime plcopen export --target siemens
    // Source: src/Main.st:18

    ORGANIZATION_BLOCK "Main"
    VAR
        Counter : FB_EdgeCounter;
        Total : DINT;
        Pulse : BOOL;
        CountNonZero : BOOL;
    END_VAR

    #Counter(Enable := #Pulse);
    #Total := #Counter.Count;
    #CountNonZero := #Total > 0;
    END_ORGANIZATION_BLOCK
    ```

9. See what the profile changes. Add a file with a `CASE` that has no `ELSE` and a function that
    returns an `INT` product as a `DINT`, and check the project:

    ```bash
    cat > src/Checks.st <<'ST'
    FUNCTION StateText : STRING
    VAR_INPUT
        Count : DINT;
    END_VAR
    StateText := 'many';
    CASE Count OF
        0: StateText := 'none';
        1: StateText := 'one';
    END_CASE;
    END_FUNCTION

    FUNCTION Doubled : DINT
    VAR_INPUT
        Value : INT;
    END_VAR
    Doubled := Value * 2;
    END_FUNCTION
    ST
    trust-lsp check --project .
    ```

    ```text
    src/Checks.st:1:10: warning[W009]: unused function 'StateText'
    src/Checks.st:12:10: warning[W009]: unused function 'Doubled'
    trust-lsp check: 0 error(s), 2 warning(s) in 3 file(s)
    ```

    Now give the project the CODESYS profile and check it again:

    ```bash
    printf '[project]\ninclude_paths = ["src"]\nvendor_profile = "codesys"\n' > trust-lsp.toml
    trust-lsp check --project .
    ```

    ```text
    src/Checks.st:1:10: warning[W009]: unused function 'StateText'
    src/Checks.st:6:1: warning[W004]: CASE statement has no ELSE branch
    src/Checks.st:12:10: warning[W009]: unused function 'Doubled'
    src/Checks.st:16:1: warning[W005]: implicit conversion from 'INT' to 'DINT'
    trust-lsp check: 0 error(s), 4 warning(s) in 3 file(s)
    ```

    Both profiles report the two unused functions (`W009`), but only `codesys` reports the `CASE`
    without `ELSE` (`W004`) and the `INT` product returned as a `DINT` (`W005`): every profile
    reports these two except `siemens`, which turns them off. Put the example back as it was:

    ```bash
    printf '[project]\ninclude_paths = ["src"]\nvendor_profile = "siemens"\n' > trust-lsp.toml
    rm src/Checks.st
    ```

## What happened

**The `#` prefix.** In SCL, `#` marks a name as the block's own variable, a parameter or a local,
so that it is never taken for a global tag of the same name. truST reads `#Count` as the name
`Count` and resolves it as any name in the block (specification 05 §5.2.2). It does so under every
profile, `codesys` included: in step 9, every warning under `codesys` was in `src/Checks.st`, none
in the `#` references of `src/Main.st`.

**The profile.** `vendor_profile` in `trust-lsp.toml` selects the language rules that the language
server, `trust-lsp check`, the build and the debugger apply (specification 14). `siemens` keeps the
IEC rules and conversions. `codesys` follows CODESYS where it departs from them: under it,
`REAL_TO_INT(2.5)` is 3 and `DINT_TO_SINT(128)` is -128 instead of an overflow fault
(specification 07 §2.10), and function block members are public by default. The `siemens` profile
turns off two warnings by default: `W004`, a `CASE` that has no `ELSE`, and `W005`, a conversion
that the compiler inserts, such as the `INT` product that `Doubled` returns as a `DINT`. It also
sets the formatter's defaults for Format Document in VS Code: an indent of two spaces and compact
spacing, where `codesys` indents by four.

**The export.** `--target siemens` writes the PLCopen XML and, beside it, a folder of SCL sources,
one a POU, which TIA Portal imports as external sources and turns into blocks. A function block
stays a `FUNCTION_BLOCK`, a `PROGRAM` becomes an `ORGANIZATION_BLOCK` of the same name, and the
`#` references stay as they are. The configuration has no SCL form: `PLCO7SI1` leaves the task, its
50 ms and the program instance to map to an organization block in TIA Portal, and `PLCO7SI2` the
addresses `%IX0.0` and `%QX0.0` to reconcile with the PLC's tags and hardware.
`900_tia_mapping_notes.txt` and the adapter report list those manual steps.

## Try it yourself

- Keep the `siemens` profile but turn the missing-`ELSE` warning on: add `[diagnostics]` with
  `warn_missing_else = true` to `trust-lsp.toml`, and write `src/Checks.st` of step 9 again.
  The check reports `src/Checks.st:6:1: warning[W004]: CASE statement has no ELSE branch` again,
  while `W005` stays off.
- Make a check fail on warnings, as a CI job would: `trust-lsp check --project . --deny-warnings`
  ends with exit code 1 while `src/Checks.st` is there, and 0 without it.
- Import the SCL sources into TIA Portal: `docs/guides/SIEMENS_TIA_SCL_IMPORT_TUTORIAL.md` takes
  you from the external source files to generated blocks and the mapping of the organization block.

## Reference

- Specification 05 §5.2.2: the Siemens SCL `#` prefix.
- `docs/guides/SIEMENS_SCL_COMPATIBILITY.md`: the SCL forms truST accepts and the `siemens` profile's
  formatting and warning defaults.
- Specification 14 and `docs/public/reference/config/vendor-profiles.md`: the vendor profiles and
  what each changes; `docs/public/reference/config/trust-lsp-toml.md`: the `[diagnostics]` keys.
- `docs/guides/SIEMENS_TIA_SCL_IMPORT_TUTORIAL.md`: the import into TIA Portal.
