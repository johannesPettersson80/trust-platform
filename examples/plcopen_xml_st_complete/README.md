# PLCopen XML import and export

Import a CODESYS project's PLCopen XML into a new truST project, build it and export it back, then
import a file that holds what truST does not take. You learn what truST reads from a PLCopen XML
file, how its migration report names what it changed or left out, and what a round trip keeps.

## What you learn

- `trust-runtime plcopen import` turns a PLCopen XML file into a project's sources: each POU with
  its Structured Text, the data types as a `TYPE` block, and the configuration with its resources,
  tasks and program instances. Beside them it writes a migration report,
  `interop/plcopen-migration-report.json`.
- The report counts what the file held and what the import took, names each change and each
  omission with a code, such as `PLCO301` for a vendor's block renamed to its IEC name and
  `PLCO203` for a POU in another language, and ends in a verdict: `full` or `partial`.
- `trust-runtime plcopen export` writes a project back to PLCopen XML, with a source map that names
  the file and line of each POU. An export, its import and a second export hold the same POUs, data
  types and configuration.

## What you need

- This repository, whose `examples/plcopen_xml_st_complete` you copy, and `trust-runtime`, from the
  truST extension for VS Code or a release archive, on the `PATH`.
- The truST toolchain, which compiles the imported project in step 4: the extension installs it on
  its first build, and beside the tools of a release archive `trust-runtime toolchain install`
  installs it once.
- Linux or macOS, whose shell runs the commands below. About 15 minutes.

## Step by step

1. From the root of the repository, copy the example into a folder of its own:

    ```bash
    rm -rf /tmp/trust-plcopen
    mkdir /tmp/trust-plcopen
    cp -R examples/plcopen_xml_st_complete /tmp/trust-plcopen/example
    cd /tmp/trust-plcopen/example
    ```

    `interop/` holds two PLCopen XML files: `codesys-small.xml`, as CODESYS V3.5 exports a
    project, and `openplc.xml`, as the OpenPLC Editor does. `src/` holds a small truST project, a
    pump controller with its types and configuration, which step 7 exports.

2. Import the CODESYS file into a new project folder:

    ```bash
    trust-runtime plcopen import --input interop/codesys-small.xml --project /tmp/trust-plcopen/codesys
    ```

    The import says what it found, what it took and where it wrote it:

    ```text
    Imported 1 POU(s) into /tmp/trust-plcopen/codesys
    Discovered 1 POU(s), source coverage 100.00%, semantic loss 0.00%
    Imported 1 data type(s), 0 interface(s), 0 global list(s), 1 configuration(s), 1 resource(s), 1 task(s), 1 program instance(s)
    Discovered 0 global list(s), imported 0 project-structure object node(s), used 0 folder path(s)
    Detected ecosystem: codesys
    Compatibility coverage: 100.00% (supported=1, partial=0, unsupported=0, verdict=full)
    Migration report: /tmp/trust-plcopen/codesys/interop/plcopen-migration-report.json
     - /tmp/trust-plcopen/codesys/src/plcopen_data_types.st
     - /tmp/trust-plcopen/codesys/src/plcopen_configuration_CfgMain.st
     - /tmp/trust-plcopen/codesys/src/Main.st
    2 warning(s):
     - imported 1 PLCopen dataType declaration(s) into /tmp/trust-plcopen/codesys/src/plcopen_data_types.st
     - imported 1 PLCopen configuration(s), 1 resource(s), 1 task(s), 1 program instance(s)
    ```

    Everything came across: one POU of one, with the verdict `full`. The two warnings only say
    where the data type and the configuration went. The file's header names CODESYS V3.5, so the
    import took it for a CODESYS export; the detected ecosystem is advice for the migration, not a
    check.

3. Read what the import wrote for the data type and the configuration:

    ```bash
    cat /tmp/trust-plcopen/codesys/src/plcopen_data_types.st /tmp/trust-plcopen/codesys/src/plcopen_configuration_CfgMain.st
    ```

    ```text
    TYPE
      MotorState : (Stopped := 0, Running := 1);
    END_TYPE
    CONFIGURATION CfgMain
    RESOURCE ResMain ON CPU
        TASK CyclicTask (INTERVAL := T#100ms, PRIORITY := 1);
        PROGRAM MainInstance WITH CyclicTask : Main;
    END_RESOURCE
    END_CONFIGURATION
    ```

    In `interop/codesys-small.xml`, `MotorState` is a `<dataType>` whose base type is an `<enum>`
    of two values, and the configuration is a `<configuration>` with a `<resource>`, a `<task>`
    whose interval and priority are attributes, and a `<program>` instance on that task. `Main.st`
    holds the POU's Structured Text as the file had it.

4. Build the imported project:

    ```bash
    trust-runtime build --project /tmp/trust-plcopen/codesys
    ```

    It writes the program's image, here on an x86-64 Linux computer, and then names the image's
    memory figure, the key that signed it and its three sources:

    ```text
    Wrote /tmp/trust-plcopen/codesys/program.tpi
    Wrote /tmp/trust-plcopen/codesys/build/install.x86_64-unknown-linux-gnu.bin for trust-runtime ctl install
    Debug image 1572 bytes: code 268, read-only data 0, starting memory 1
    ```

    The import wrote a project that builds as it is.

5. Export the project back to PLCopen XML:

    ```bash
    trust-runtime plcopen export --project /tmp/trust-plcopen/codesys
    ```

    Without `--output`, the export writes `interop/plcopen.xml` in the project, and the source map
    beside it:

    ```text
    Wrote /tmp/trust-plcopen/codesys/interop/plcopen.xml
    Target adapter: generic-plcopen
    Exported 1 POU(s), 1 data type(s), 0 global list(s), 1 configuration(s), 1 resource(s), 1 task(s), 1 program instance(s) from 3 source file(s)
    CODESYS project structure: 2 object node(s), 1 folder path(s)
    Source map: /tmp/trust-plcopen/codesys/interop/plcopen.source-map.json
    ```

    The XML holds the data type, the POU and the configuration again. Beside them it carries the
    metadata that CODESYS writes into its own exports: each POU's declaration as plain text, an
    object ID, and the project structure, an `Application` folder with `Main` in it. The source map
    names the file and line each POU came from:

    ```bash
    cat /tmp/trust-plcopen/codesys/interop/plcopen.source-map.json
    ```

    ```json
    {
      "profile": "trust-st-complete-v1",
      "namespace": "http://www.plcopen.org/xml/tc6_0200",
      "entries": [
        {
          "name": "Main",
          "pou_type": "program",
          "source": "src/Main.st",
          "line": 1
        }
      ]
    }
    ```

6. Import the OpenPLC file, which holds what truST does not take:

    ```bash
    trust-runtime plcopen import --input interop/openplc.xml --project /tmp/trust-plcopen/openplc
    ```

    ```text
    Imported 1 POU(s) into /tmp/trust-plcopen/openplc
    Discovered 2 POU(s), source coverage 50.00%, semantic loss 44.17%
    Imported 0 data type(s), 0 interface(s), 0 global list(s), 0 configuration(s), 0 resource(s), 0 task(s), 0 program instance(s)
    Discovered 0 global list(s), imported 0 project-structure object node(s), used 0 folder path(s)
    Detected ecosystem: openplc
    Compatibility coverage: 25.00% (supported=1, partial=2, unsupported=1, verdict=partial)
    Migration report: /tmp/trust-plcopen/openplc/interop/plcopen-migration-report.json
    Applied library shims:
     - openplc: R_EDGE -> R_TRIG (1 occurrence(s)) [Schneider/CODESYS edge alias mapped to IEC R_TRIG.]
     - /tmp/trust-plcopen/openplc/src/Main.st
    1 unsupported node(s) preserved/skipped
    2 structured compatibility diagnostic(s):
     - info PLCO301 [vendor-shim:R_EDGE] pou=Main: Vendor library shim mapped 'R_EDGE' to 'R_TRIG' (Schneider/CODESYS edge alias mapped to IEC R_TRIG.)
     - warning PLCO203 [pouType:SFC] pou=LegacySfc: POU type 'SFC' is outside the ST-complete subset (POU skipped; convert to PROGRAM/FUNCTION/FUNCTION_BLOCK or supported aliases)
    2 warning(s):
     - applied vendor library shim in pou 'Main': R_EDGE -> R_TRIG (1 occurrence(s))
     - skipping pou 'LegacySfc': unsupported pouType 'SFC'
    ```

    The file holds two POUs. `Main` declares an `R_EDGE`, which is not an IEC 61131-3 function
    block: the import renamed it to the standard rising-edge block `R_TRIG` and reports that as
    `PLCO301`, for information. `LegacySfc` is a Sequential Function Chart, which truST does not
    take: the import skipped it and reports that as `PLCO203`, a warning. So one POU of two came
    across, and the verdict is `partial`. The renamed declaration:

    ```bash
    cat /tmp/trust-plcopen/openplc/src/Main.st
    ```

    ```text
    PROGRAM Main
    VAR
        Rising : R_TRIG;
    END_VAR
    Rising(CLK := TRUE);
    END_PROGRAM
    ```

    The report, `/tmp/trust-plcopen/openplc/interop/plcopen-migration-report.json`, lists the same
    diagnostics and each POU's status, `imported` for `Main` and `skipped` for `LegacySfc` with the
    reason `unsupported pouType`.

7. Take this example's own project around the loop: export it, import that file into a new folder
    and export the new project. Then compare the two exports:

    ```bash
    trust-runtime plcopen export --project . --output /tmp/trust-plcopen/first.xml
    trust-runtime plcopen import --input /tmp/trust-plcopen/first.xml --project /tmp/trust-plcopen/again
    trust-runtime plcopen export --project /tmp/trust-plcopen/again --output /tmp/trust-plcopen/second.xml
    diff /tmp/trust-plcopen/first.xml /tmp/trust-plcopen/second.xml
    ```

    The first export takes two POUs, four data types and the configuration from the three files
    of `src/`, and the import writes them back as four files, the POUs in the `Application` folder
    that the export's project structure names:

    ```text
     - /tmp/trust-plcopen/again/src/plcopen_data_types.st
     - /tmp/trust-plcopen/again/src/plcopen_configuration_PlantConfig.st
     - /tmp/trust-plcopen/again/src/Application/PumpController.st
     - /tmp/trust-plcopen/again/src/Application/Main.st
    ```

    The two exports differ only in what does not change the program:

    ```text
    3,4c3,4
    <   <fileHeader companyName="truST" productName="trust-runtime" productVersion="0.44.1" creationDateTime="2026-11-30T10:45:01Z"/>
    <   <contentHeader name="example"/>
    ---
    >   <fileHeader companyName="truST" productName="trust-runtime" productVersion="0.44.1" creationDateTime="2026-11-30T10:45:05Z"/>
    >   <contentHeader name="again"/>
    108d107
    <
    122d120
    <
    151,152c149,150
    <       "source": "src/main.st",
    <       "line": 10
    ---
    >       "source": "src/Application/PumpController.st",
    >       "line": 1
    157c155
    <       "source": "src/main.st",
    ---
    >       "source": "src/Application/Main.st",
    220d217
    <
    235d231
    <
    ```

    The header holds the time of each export and the name of its project's folder, and the source
    map names the file each POU came from: `src/main.st` the first time, a file of its own the
    second. In `src/main.st`, an empty line parts `Main` from `PumpController`, and the first export
    counted it as the end of `Main`'s text, which the XML holds four times; the import, writing
    `Main` into a file of its own, did not keep it. The POUs' code, the four data types and the
    configuration came around unchanged.

## What happened

**What the import takes.** truST reads PLCopen TC6 XML 2.0, the namespace
`http://www.plcopen.org/xml/tc6_0200`, and takes its ST-complete profile, `trust-st-complete-v1`:
POUs of the kinds `program`, `function` and `functionBlock` with Structured Text bodies, data types
whose base type is elementary, derived, an array, a structure, an enumeration or a subrange, the
configurations with their resources, tasks and program instances, and CODESYS's global variable
lists, methods and folders. A POU in a graphical language (FBD, LD or SFC) it skips and reports.
Vendor data that it does not read, it keeps in `plcopen.vendor-extensions.imported.xml` at the
project's root. `trust-runtime plcopen profile` prints the whole list.

**What the report says.** Each import writes `interop/plcopen-migration-report.json`. Its counts
say how much of the file came across, as step 6 printed them for the OpenPLC file:
- the source coverage is the share of the POUs imported: 1 of the 2, 50.00 %;
- the semantic loss weighs what did not come across: 70 times the share of the POUs skipped (1 of
  2), 20 times the share of the unsupported nodes among them and the POUs (1 of 1 + 2), and 10
  times the warnings of a loss per two POUs (1 of 4), so 35 + 6.67 + 2.5 = 44.17 %;
- the compatibility coverage is the share of the items supported: the 1 POU imported, against 2
  partial items (the unsupported node and the renamed `R_EDGE`) and 1 unsupported (the skipped
  chart), so 1 of 4, 25.00 %.

Each change and each omission is a
diagnostic with a code, a severity, the POU and what to do, and each POU has an entry with its
status and, when it was skipped, the reason. Read it before you build: a skipped POU is not in the
project, and its callers then fail to build.

**What the export writes.** The export writes the project's POUs, data types and configurations as
PLCopen XML, with the metadata that CODESYS writes into its own exports for each POU and for the
project structure. It embeds the source map in the XML and writes it beside it, and it warns, with
the file and line, about each declaration in `src/` that it leaves out: a class, an interface, a
namespace, an action, a configuration it cannot read, and each type it does not export, by its
name. It reads a `TYPE` block whose `TYPE` and `END_TYPE` stand on lines of their own, as the
import writes them; a declaration that `END_TYPE` follows on its line it leaves out, with a warning.

**What a round trip keeps.** The POUs' code, the data types and the configuration survive an export
and an import unchanged. The layout of the files does not: the import writes each POU into a file of
its own, in the folders of the project structure, and the data types and the configuration into a
file each, so the second export's source map names other files and lines, and an empty line after a
POU's end is gone.

## Try it yourself

- Import the CODESYS file again into `/tmp/trust-plcopen/codesys`. The import keeps the files there
  and writes the new ones beside them, `Main_2.st`, `plcopen_data_types_2.st` and
  `plcopen_configuration_CfgMain_2.st`, so the project declares `Main`, `CfgMain` and `MotorState`
  twice. `trust-runtime build --project /tmp/trust-plcopen/codesys` refuses it with
  `error[E104]: duplicate imported declaration of 'Main'` and the like, once for each copy. Import
  into an empty folder.
- In VS Code, run **truST: Import PLCopen XML** from the Command Palette. It asks for the XML file
  and the folder to import into, asks again before it imports into a folder that is not empty, and
  ends with `PLCopen import complete (codesys): imported 1/1 POU(s).` and the buttons
  **Open Migration Report** and **Open Imported Project**. **truST: Export PLCopen XML** asks for
  the project folder and where to save the file.
- Export for an Allen-Bradley controller:
  `trust-runtime plcopen export --project /tmp/trust-plcopen/openplc --target ab` writes
  `interop/plcopen.ab.xml` and an adapter report beside it, and prints the migration's manual
  steps, such as recreating the task classes and scan rates in Studio 5000, and the adapter's
  limits: it writes PLCopen XML, not a native `.L5X` file. `--target siemens` writes `.scl` sources
  for TIA Portal as well, as `examples/siemens_scl_v1` shows.

## Reference

- Specification 14, Appendix C: the ST-complete profile, the import's migration report and the
  export.
- The PLCopen page of the migration guide, `docs/public/migrate/plcopen.md`, and the compatibility
  table, round-trip limits and known gaps in `docs/guides/PLCOPEN_INTEROP_COMPATIBILITY.md`.
- `docs/PLCOPEN_DECISIONS.md`: how truST reads CODESYS and e!COCKPIT exports.
