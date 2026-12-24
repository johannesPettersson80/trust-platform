# VS Code Product Contract

Status: normative truST product specification for the shipped VS Code
extension.

This document owns the user-facing shell, Live Values, Devices & Connections,
onboarding, libraries, Control Studio placement, and visual-editor
presentation contracts. The HMI Builder is specified in
`docs/specs/39-hmi-builder.md`.
It is a truST product specification, not an IEC 61131-3 semantic rule.
Reviewed choices that resolve earlier product-plan conflicts are recorded in
`docs/PRODUCT_DECISIONS.md`.

The behavior for creating, configuring, and observing simulated plants inside
Devices & Connections is owned by
[`47-vscode-plant-simulation-ui.md`](47-vscode-plant-simulation-ui.md).
The loop-specific monitoring, experiment, identification, tuning, and
validation behavior of Control Studio is owned by
[`35-vscode-control-studio.md`](35-vscode-control-studio.md).

The words MUST, MUST NOT, SHOULD, and MAY are normative. Static source-contract
tests establish behavior-lock wiring only. They do not by themselves prove
rendered layout, keyboard operation, accessibility, contrast, a produced VSIX,
or a live runtime journey; those claims require the corresponding rendered,
package, or end-to-end evidence.

## 1. Product shell and command exposure

### 1.1 Supported surfaces

- The user-facing runtime/device graph MUST be named
  `Devices & Connections`; its command title is
  `Open Devices & Connections`. User-facing command titles MUST NOT expose the
  internal name `Network Canvas`.
- The value surface and both active and compatibility HTML titles MUST be
  `Live Values`, not `Structured Text Runtime` or `Runtime Panel`.
- The loop engineering surface MUST be named `Control Studio`; its command
  title is `Open Control Studio`. It is a full editor surface and MUST NOT be
  embedded in Live Values or the Devices & Connections inspector.
- The truST sidebar MUST expose the project destinations in this order:
  `Devices & Connections`, `Control Studio`, `Live Values`, and
  `Libraries`. Control Studio is a permanent first-class destination, not a
  command-palette-only feature. With no open project it remains visible but
  disabled and explains `Open a project to use this.`
- Activating the sidebar destination with an open project MUST invoke the same
  `Open Control Studio` command used by contextual plant and loop handoffs.
  Contextual `Open in Control Studio` actions MUST remain available because
  they preserve the selected plant or loop identity.
- Palette-visible commands MUST use the common truST category and MUST NOT
  embed a `Structured Text:` prefix in the title.
- The namespace refactor MUST be named `Move Structured Text Namespace`. It
  MUST request and apply an LSP workspace edit, create a missing target file
  when needed, and remove an empty file it created if the operation fails.
- The language server decides whether the cursor's line is a `NAMESPACE` or
  `USING` line (the keyword alone, or followed by a space, after the
  indentation, in any letter case), which dotted name a move starts from (the
  one under the cursor, else the line's first), whether a new namespace path
  can be taken (identifiers joined by dots, none a keyword) and its default
  file (`<last part>.st` in one folder per earlier part below the first
  workspace folder), and it offers the quick fix
  `Move Structured Text Namespace` on such a line (`trust-lsp.namespaceTarget`).
- The native Testing welcome area MUST explain an empty Structured Text test
  workspace and direct the user to add a `TEST_PROGRAM` or
  `TEST_FUNCTION_BLOCK`.

### 1.2 Hidden and retired commands

- Commands whose intended route is another product surface MAY remain
  registered for internal invocation, but MUST be hidden from the command
  palette. This applies to opening Live Values, debug start/attach/
  configuration/reload, the warm and cold restarts of the side panel's title
  menu (§6.1), and test execution.
- The legacy Communication and ADS panel commands MUST be absent from command
  contributions, activation events, menus, and the package manifest as a
  whole. No visible editor-title, view-title, or view-item menu may expose
  `Communication`, `Open Runtime Panel`, or legacy ADS panel commands.
- The retired VS Code 3D-twin surface MUST be absent from extension activation
  events, commands, menus, language-model tools, build inputs, compiled
  panel/tool output, and packaged media.
- Hiding a command MUST NOT remove the registered handler needed by F5,
  sidebar actions, or native Testing.

## 2. Search for devices

`Search for devices` runs the one search of specification 11 ("One search, device identity, and presence").
§5.2 says where its results stand and what the user does with them. This section owns what it looks for, its
options and its comparison with the project. The words are the ones that Rust gives (`trust-devices`,
`texts/search.rs` and `texts/found.rs`); the page adds none.

### 2.1 What a search looks for

- A search from this computer looks for every kind that this computer can look for. The project can choose fewer; the
  choice is kept.
- Each kind of thing says how its search ended: `Looking…`, `3 found`, `3 found, not finished in time`, `None`, `Not
  searched` with the reason, or `Cancelled`. A kind that listens for announcements has finished when it listened to the
  end.
- **A fieldbus is never searched unasked.** The EtherCAT bus has a tick of its own, which is never kept, and a question
  that names the bus: `This reads every terminal on the EtherCAT bus at port eth1. It does not switch any output, but it
  can disturb a machine that is running. Search the bus?` Rust checks the runtime and the port again after the answer.
  It needs a runtime at that bus and the Engineer role there.
- A computer, a runtime and a device that several kinds found are one card, by the identities of specification 11. A thing
  that is simulated says so: `Simulated, not real hardware`.
- A TwinCAT controller that answers to its name but on none of the asked ports is said once: `None of the ports 301, 501,
  851, 852, 853, 854 answers. TwinCAT does not know this computer yet, or no PLC program runs on it.` The ports are the
  setting `trust.ads.discoveryPorts`, which the options open.

### 2.2 Options

Nobody needs the options for a first search. They are, in this order:

1. **`Look at an address`**: one or several addresses or names, with a port if it is another than usual, and a whole
   network. `Asks every address of the network` stands at the kinds that do so, Modbus devices and computers. What is typed
   lasts as long as the page. An address that is none is refused at its field with an example.
2. **`Look for`**: the kinds, in three groups: `In the network`, `On the computer itself` and `On a runtime's own hardware`.
   A kind that cannot be searched from the chosen place is disabled and says why, such as `Only this computer looks for
   computers.`
3. **`Search from`**: this computer, or a runtime of the canvas. `A runtime searches the networks that it is in, its
   EtherCAT bus and its pins.` What it finds is added to that runtime and no other, whatever the run target is,
   because only that runtime is known to reach it. A runtime that cannot search says why, by its name: it does not
   answer, it wants its access token first, or its truST cannot search yet.
4. **`Last search`**: how each kind ended (§2.1).
5. **`Show what this project ignores`**, and **`Compare with project`** (§2.3).

- The project remembers which kinds it looks for (`protocols`) and what it ignores (`ignored`), under `[discover]` of
  `<project>/.trust-runtime/devices.toml`. One reader serves the canvas and `trust-runtime discover --project`.
  Without an open project nothing can be ignored: `Open a project first. It remembers what you ignore.` The canvas's
  settings show the file too (§5.9).
- A runtime that reports a kind that this truST does not know loses only that part, and the options say: `The runtime found
  something that this version of truST does not know. Update truST to see it.`

### 2.3 Compare with the project

`Compare with project` puts the last finished search beside the devices of the project's files, with the function that
`comm.compare` and `trust-runtime discover --compare` use (specification 11, "Compare with the project"). It starts no
search, and it is refused while one runs, before the first one and after a cancelled one, each with its reason. It
shows four lists:

| List | Holds | When it is empty |
|---|---|---|
| `In the project, not found` | devices that the project names and the search did not find | `Every device of the project was found.` |
| `Found, not in the project` | found devices that no connection uses, without the ignored ones | `The project uses every device that was found.` |
| `Different from the project` | one line for each fact that differs | `Every device is what the project says.` |
| `Not compared` | devices that this search could not judge, with the reason | `Every device of the project was compared.` |

## 3. Examples, project scaffolding, and packaged tools

### 3.1 Curated gallery

- The packaged manifest MUST parse and contain: Empty simulator, Conveyor,
  TwinCAT ADS, Raspberry Pi, and PLCopen Motion single axis.
- A valid top-level manifest MUST retain every valid entry when an individual
  control lesson's `lesson.json` is missing, unreadable, invalid JSON, or fails
  lesson-schema validation. Such an entry remains visible as unavailable with
  a concrete reason and cannot be offered as runnable. A malformed top-level
  manifest remains a gallery load failure; entry-level isolation MUST NOT hide
  catalog corruption.
- The language server decides the gallery (`trust-lsp.examplesCatalog`): it
  reads the packaged `manifest.json` and every control lesson's `lesson.json`,
  checks each lesson's engineering contract (a schema 2 lesson keeps its place
  in the course but is not runnable; schemas 3 and 4 must hold their complete
  contract), and answers each entry's availability with its reason, whether
  the entry can be copied (a starter always, a lesson only while available),
  each entry's program (§3.2), and which lesson ids the learner's progress
  holds: the lesson ids that an earlier version stored (every id the gallery
  still lists with a lesson; ids it no longer lists are dropped), then every
  other lesson whose
  own copy is in the examples folder, or one of whose copies that Copy to
  folder… made still exists (below). It also answers each control lesson's
  copies that Copy to folder… made, in the order they were made, each with
  whether its folder still exists. A record of copies that cannot be read
  leaves its copies out of that answer, which names the problem, and is never
  written over; the gallery shows the problem when it opens. The gallery shows
  that answer.
- Copying a control lesson adapts the copy's README through the language
  server (`trust-lsp.copyExample`): a link whose relative target resolves to a
  lesson of the manifest keeps its text and is followed by
  `(to open it, use truST > Start from example and select Lesson N)`, where N
  is that lesson's `sequence`, else the number of a `Lesson N` link text;
  images, anchors, absolute paths, links with a URI scheme and links to folders
  the manifest does not list stay as written.
- The gallery MUST always expose search plus independent hardware and category
  filters. Filters may be combined. When no result matches, a visible action
  MUST clear the search and both filters.
- Hardware and category filters shall be labelled native select controls, not
  a full wall of tag buttons. They shall retain stable values, combine with
  search, expose a visible result count and remain usable at narrow widths.
  Typing shall preserve search focus; changing a filter shall retain focus on
  that filter. The empty-result reset shall clear all criteria and return focus
  to search so keyboard users can immediately try another query.
- Gallery cards MUST distinguish default execution mode from optional physical
  integration. A card of an example that is not a course lesson MUST display
  `Runs in simulator` when the packaged example's `io.toml` uses the simulated
  driver, as every bundled starter's does; its hardware badge then reads
  `Hardware optional: TwinCAT`, `Hardware optional: Raspberry Pi` (or the
  catalog's other hardware name) or, without hardware, `No hardware needed`. A
  card whose packaged default needs its hardware reads `Requires <hardware>` in
  the warning role, and a course lesson's card reads `No hardware`. The language
  server decides these labels from the packaged example
  (`trust-lsp.examplesCatalog`: `execution`, `hardwareLabel`, `hardwareRequired`),
  and the gallery shows them. These labels describe the packaged default and
  MUST NOT imply physical commissioning or a connected device.
  Existing hardware filter IDs remain stable; optional integration MUST NOT be
  labelled as a prerequisite for starting the simulated example.
- Actual hardware-required badges use the shared warning role. Category identity uses
  stable internal IDs while displaying human-readable names such as `ADS` and
  `Raspberry Pi`.
- Card descriptions MUST contain no more than 80 characters.
- Lesson details MUST retain the full catalog description and the lesson's
  declared objective and expected observation. Their preview MUST contain
  lesson-specific explanatory paragraphs from canonical lesson metadata, not
  only a generic list of section headings. Compact card descriptions shall
  not replace full detail text. Legacy metadata without a specific expected
  observation must be labelled accordingly, not presented as measured evidence.
- One click opens an entry (owner, 8 December 2026: "we shall open a tutorial
  not create any project"). The primary action of an available lesson is
  **Open lesson**, and of every other entry **Open example**; it asks for no
  folder and no name. The language server (`trust-lsp.copyExample`, action
  `open`) answers the entry's own copy, the folder named by the entry's id in
  the examples folder: `truST/Examples` in the user's Documents folder, or in
  the home folder where the system names no Documents folder. The first Open
  copies the packaged entry there whole, a lesson's README adapted as below,
  into a staging folder beside it that moves into place only once complete,
  so the examples folder never holds a partial copy. A move into place that
  the system refuses for a moment, as Windows does while a virus scanner still
  reads a copied file, is tried again for about five seconds. Every later Open
  reopens that copy as the learner left it and never copies over it. An
  unknown entry, an unavailable lesson, a file in the copy's place and an
  examples folder whose path VS Code cannot open are refused with their
  reason, before anything is copied; the extension shows the reason and offers
  Copy to folder…. The answer also names the file to land on (§3.2), by its
  absolute path written with the computer's own separators: the copy's README
  for a lesson and its program for every other entry, while the copy holds that
  file; a copy without it opens with no landing. The extension
  then opens the copy's folder and lands on that file; when the copy is
  already the window's folder, the window stays and lands at once. A lesson
  counts as opened in the learner's progress while its own copy is in the
  examples folder, whatever the window does next.
- **Copy to folder…**, a secondary action of every entry that can be copied,
  on its card in Browse all examples and in a lesson's detail, makes a copy in
  a folder of the learner's choice: it uses native VS Code
  folder and name prompts. Once a lesson's copy is complete, the language
  server records it (`trust-lsp.copyExample`, action `retain`: the lesson's id
  and the copy's absolute folder) before the window opens the copy, in the
  record of copies that §11.6 describes. The lesson then counts as opened in
  the learner's progress while that folder exists, whatever the window does
  next, and a gallery that stays open shows it so, also when the window could
  not open the copy. When the record cannot be written, the window says why in
  a dialog, which the learner closes before the window opens the copy, because
  the window's reload would close a notification unread; then it opens the
  copy. Only acceptance automation may override the
  examples folder (`TRUST_UX_EXAMPLE_HOME`) and the copy's destination, name
  and open-folder answers (`TRUST_UX_EXAMPLE_*`).
- The name of a copy's folder follows the rule of a new project's name (§3.2),
  checked by the language server (`trust-lsp.copyExample`, action `name`); the
  name box shows its reason.
- The repository's catalog (`examples/catalog.json`), which the extension's
  build copies into its package (`npm run build:examples`), passes a packaging
  check that trust-lsp's tests run in CI and in the release guard: every
  catalog entry has a nonblank `id`, `title`, `description`, `path` and
  `hardware`; its path stays inside the examples folder and names a folder; no
  id or path repeats; a control lesson (an id starting with `control-`, or the
  tag `control`) has a `lesson.json` that holds its contract; and the lessons,
  in catalog order, have the sequences 1, 2, 3 … with every prerequisite an
  earlier lesson. The gallery itself keeps a broken lesson visible as
  unavailable (above); the check keeps it out of a release.
- The guide page "Start From An Example"
  (`docs/public/start/start-from-example.md`) names every starter of the
  catalog, each by the title its card shows and with the hardware badge its
  card shows, and no other; trust-lsp's tests compare the page with the
  gallery's answer (26 November 2026: the page named 6 of 18 starters, one by
  an old title).

### 3.2 Runnable scaffold

- Project creation MUST establish one exclusive activation landing destination
  before opening the destination folder: creating, opening or copying a starter
  schedules its program and clears any earlier example README landing. A starter's program is
  `src/Main.st`, or the crate's source of a Rust start (Create Project's
  `focus`, below); a copied example's is the language server's `program`:
  `src/lib.rs` of a Rust-first project (specification 48 RU-65), whose
  `trust.toml` makes the project's own folder its crate, and `src/Main.st` of
  every other. Opening or copying a control
  lesson schedules that lesson's README and clears earlier Main focus. An
  unrelated workspace activation MUST NOT consume this pending destination.
- Pending project landing MUST have one activation dispatcher and one current
  structured intent carrying a unique identity, destination project, landing
  kind and destination file, plus example identity for copied examples. A newer
  intent supersedes an older one. Concurrent activation requests for the same
  intent MUST NOT open it twice. A missing destination shall clear only the
  matching intent and report recovery guidance; an open failure shall retain
  the matching intent for retry. Completing an older request MUST NOT clear a
  newer intent. Existing legacy Main/README keys may be read for migration, but
  newly produced intents shall have one authoritative stored representation.
  That representation MUST read back, in the window that wrote it and in every
  other window of the profile, as it was last written: it is a file in the
  extension's global storage, replaced whole. VS Code's `globalState` does not
  read back so: a window that writes a value 100 to 200 ms after an earlier
  write sees the earlier value for about 150 ms, and keeps it when another
  write follows (VS Code 1.147). An intent that an earlier version left in
  `globalState` moves to the file at the next landing, unless the file holds
  one.
- The unified dispatcher shall migrate legacy handoffs only when their
  destination belongs to the active workspace. A lesson README's parent is
  its project; a starter `src/Main.st` belongs to the parent of `src`. If both
  legacy destinations match, their relative age cannot be recovered: clear
  those ambiguous pending actions, leave all project files untouched, and
  explain how to reopen the desired source or lesson instead of guessing.
- If opening a newly created project folder fails, retain its files and pending
  landing intent. Report that the project was created, name its exact location,
  and offer an explicit Retry opening action. Dismissing recovery MUST NOT retry,
  recopy, overwrite, delete the project, or report that it opened successfully.
  Retrying opens that same folder without repeating project creation.

- Every bundled entry MUST contain `trust-lsp.toml`, `runtime.toml`,
  `io.toml`, `.vscode/launch.json`, `.vscode/settings.json`, and its program,
  which the language server names (`src/Main.st`, or `src/lib.rs` of a
  Rust-first project).
- Each non-control starter MUST also include a source-owned README that is copied
  by the existing example packager. It shall state the first VS Code action,
  expected observable result, simulation mode, physical-hardware boundary and
  relevant existing truST surface. Hardware support claims require separate
  hardware proof; a simulated starter must not imply hardware commissioning.
- The launch file MUST contain a `structured-text` launch configuration named
  `truST Simulator`, use request `launch`, and target an existing source below
  `${workspaceFolder}/src/`.
- The settings file MUST set `debug.showInStatusBar` to `never`; the truST
  sidebar is the product's run-target surface.
- Create Project MUST produce that native simulator launch/settings contract,
  targeting `${workspaceFolder}/src/config.st`. `trust-runtime new --parent
  <folder> --name <name> [--force] --json` writes the project, and the
  extension only prompts for the folder and the name, opens the folder and
  focuses `src/Main.st`. The name box opens with the suggestion
  `my-st-project` selected and without a message; the extension does not check
  the name, and shows the command's message when the command refuses it. The
  command trims the name and checks that it is one
  plain folder name on every platform, so the project folder is always inside
  the parent folder: not empty, not `.` or `..`, no path separator, no drive
  prefix or other character that Windows refuses in a name (`: * ? " < > |`
  and control characters, so `C:x` is refused), no final dot, and not a device
  name that Windows reserves (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`,
  `LPT1` to `LPT9`, in any case and with or without an extension). It writes
  `src/Main.st` (an empty `PROGRAM
  Main`), `src/config.st` (`CONFIGURATION Config`, `RESOURCE MainRes ON PLC`,
  `TASK MainTask (INTERVAL := T#10ms, PRIORITY := 1)`, `PROGRAM MainInstance
  WITH MainTask : Main`), `trust-lsp.toml` (`[project]` with `include_paths = ["src"]`),
  `runtime.toml` (resource `MainRes`, the resource of `src/config.st`, which a
  build requires, specification 11 §6.8.1d; 10 ms cycle; the web server on for
  this computer at `127.0.0.1:8080`, so a deployed HMI opens at once; discovery,
  mesh and observability disabled and the mesh without a token; RETAIN values
  kept in `retain.bin`; watchdog disabled; fault policy `halt`; and
  `[runtime.control]` without an endpoint, specification 11 §6.8.0a), `io.toml`
  (the `simulated` driver), `.vscode/launch.json`,
  `.vscode/settings.json` and a `.gitignore` that lists `/.trust-runtime/` and
  `/build/`, the folder the project's builds write.
  With `--force` the other files are overwritten, but an existing
  `.gitignore` is kept and only gains each of these lines that it lacks: the
  `/.trust-runtime/` line when no line ignores that folder yet.
  It prints `{"project","focus"}`, or `{"error":{"code","message"}}` with a
  non-zero exit, where `code` is `name`, `exists` (an existing non-empty
  folder without `--force`; the extension asks before running again with
  `--force`), `not-directory` or `io`. The `network_canvas_demo`
  acceptance fixture MUST provide the same native simulator launch target.
- Create Project offers three starts (specification 48 RU-51): **Structured
  Text**, the project above; **Structured Text with Rust**, that project with a
  Rust crate (`trust-runtime new ... --rust`); and **Rust-first**, a Rust-first
  project (specification 48 §14, `--rust-first`). The extension asks for the
  start before the folder and the name, offers the name `my-st-project`,
  `my-rust-project` or `my-rust-cell` for the start chosen, and opens the file
  that `focus` names, the crate's source in a Rust start. The command writes
  every file of a start, so that the project builds as it is created, with no
  Rust of the user's (specification 48 RU-76):
  - The crate's `Cargo.toml` names the package after the project: its name in
    lower case, with one `-` for each run of characters other than ASCII
    letters, digits and `_`, without a `-` or `_` at either end; `plc` for a
    name that is then empty, `plc-` before one that starts with a digit, and
    `-plc` after a name
    that cargo refuses as a package's (a Rust keyword, `std`, `core`, `alloc`,
    `test`, `proc_macro`, `proc-macro`, `build`, `deps`, `examples` or
    `incremental`). The package is edition 2024 and depends on `trust-plc` at
    exactly the release's version (specification 48 RU-08); the crate's root
    starts with `#![cfg_attr(not(test), no_std)]` and `#![forbid(unsafe_code)]`.
  - `rust-toolchain.toml` at the project's root names the Rust version that the
    toolchain bundle's compiler is, the devices' module targets
    (`riscv32imac-unknown-none-elf`, `thumbv8m.main-none-eabihf`) and the
    component `rust-src`, so that a user's own rustup gives rust-analyzer and
    `cargo test` the compiler of the build (specification 48 RU-77).
  - `.gitignore` also lists the folder where a user's own cargo builds the
    crate (`/rust/target/`, or `/target/` in a Rust-first project); an existing
    `.gitignore` gains each line it lacks.
  - The generated Structured Text is what `trust-dev rust declarations` writes
    for the crate and `trust.toml` (specification 48 RU-24, RU-67).
  - `--rust` writes the files of the Structured Text start, `src/Main.st`
    calling the crate's function block, and the crate in `rust/`:
    `rust/Cargo.toml`, `rust/src/lib.rs` with the function block `FILTER_EMA`
    of specification 48 RU-22 (an exponential moving average: `y` follows `x`
    by `alpha`, 0.1 unless the call gives another, of the gap at each call, and
    takes `x` at the first), and `src/generated/rust_pous.st`. `src/Main.st`
    declares `Raw` and `Smoothed` (`LREAL`) and `Filter : FILTER_EMA`, and runs
    `Filter(x := Raw, alpha := 0.1); Smoothed := Filter.y;`. `focus` is
    `rust/src/lib.rs`.
  - `--rust-first` writes the crate at the project's root: `Cargo.toml`, and
    `src/lib.rs` with the program `MAIN`, which switches its output `lamp` on and
    off every 50 runs, half a second on its task; `trust.toml` with
    `[rust] crate = "."`, the resource `MainRes`, the task `MainTask` every
    10 ms with priority 1 and the program instance `MainInstance` of `MAIN` on
    it; the generated `src/generated/trust/rust_pous.st` and
    `src/generated/trust/configuration.st`; and `runtime.toml`, `io.toml`,
    `trust-lsp.toml` and `.vscode/settings.json` as the Structured Text start
    writes them, with `.vscode/launch.json` targeting
    `${workspaceFolder}/src/generated/trust/configuration.st`. It writes no
    `src/Main.st` and no `src/config.st`. `focus` is `src/lib.rs`.
- Each example `runtime.toml` MUST explicitly contain `[runtime.control]`,
  `[runtime.retain]`, `[runtime.watchdog]`, and `[runtime.fault]`.
- Each example MUST declare a `CONFIGURATION` and bind a program instance to a
  task using `PROGRAM <instance> WITH <task>`.
- Example fixtures MUST NOT contain populated authentication tokens,
  passwords, secrets, private keys, or API keys. The one exception is an HMI
  example's demo users (`hmi_equipment`, `hmi_tank_level`, `room_heating`):
  their stored password hashes verify passwords equal to the user names, which
  the example's README gives together with `trust-runtime hmi-password` to
  replace them before real use. No example commits a token, the mesh's
  included (specification 11, 6.8.0a).

### 3.3 PLCopen Motion starter

- The motion starter MUST use a project-relative vendored
  `PLCopenMotionSingleAxis` dependency at version `0.1.0`, include that
  library's manifest, demonstrate `MC_MoveAbsolute`, and expose motion proof
  values.
- The starter MUST be portable outside the repository and MUST NOT depend on an
  unnecessary `Globals.st`.

### 3.4 VSIX and acceptance evidence

- Every Unix and Windows release VSIX MUST bundle `trust-lsp`, `trust-debug`,
  `trust-runtime`, and `trust-dev` under `editors/vscode/bin`; Windows artifacts
  use `.exe`. The bundled `trust-runtime` and `trust-dev` MUST come from the
  same target and release build so native Testing cannot fall back to a stale
  workbench binary from `PATH`.
- The VSIX carries the node packages that the extension itself loads, with what
  they need, and no others: they are the `dependencies` of
  `editors/vscode/package.json`. A library that only the bundles of its pages
  hold, such as React or ECharts, is one of its `devDependencies`. The VSIX
  holds no source maps, as it holds no sources.
- The acceptance-journey batch MUST remove helper-produced PNG files,
  including diagnostic `runner-output` copies, before validating the retained
  evidence tree.

### 3.5 Example READMEs

Every example teaches one thing, step by step (owner, 30 October 2026). The
`README.md` of an example has these sections, in this order:

1. The title, then one or two sentences: what you do and what it teaches.
2. `## What you learn`: two to four points.
3. `## What you need`: truST in VS Code, any hardware, and how long it takes.
4. `## Step by step`: numbered steps. Each step says what to do, with the exact
   name of the command, button or field, and what you see, with the values of
   a real run of the packaged extension.
5. `## What happened`: the idea behind the result, as a definition, then in
   words, then its formula with every symbol named where it has one, then
   worked with the numbers of the run.
6. `## Try it yourself`: changes to try, each with what to expect.
7. `## Reference`: the files, the signals and their addresses, and how to adapt
   the example. A control example also states what the control platform
   purpose §3 requires: the plant assumptions, the applicability limits and
   the validation needed before use on another plant.

The control course lessons follow their own template
(`docs/specs/control-course-lesson-template.md`). A folder README that only
lists the examples beneath it is an index: its title, one or two sentences,
and a table of its examples with what each teaches.

A walkthrough's values come from a run of the packaged extension by a journey
of the acceptance harness, so a README cannot drift from the product. The check
`scripts/check_example_readmes.py`, which CI runs, requires the sections in
this order in every README under `examples/` except the catalog
(`examples/README.md`), the course, the archive and the listed indexes. Its
pending list names the READMEs not yet converted and may only shrink: a listed
README that passes fails the check until it is taken off the list.

## 4. Live Values

### 4.1 Ownership, placement, and capability

- Live Values owns runtime values, I/O, globals/memory, controlled Write,
  Force, Release, `Release all forces`, and operation feedback. It MUST NOT
  render Start, Stop, Connect, Disconnect, Local/External target selection,
  embedded compile diagnostics, pause/step controls, or another lifecycle
  selector.
- Opening Live Values from Devices & Connections MUST reuse the active editor
  group. Other launch routes use column two.
- Simulator I/O supports read, Write, Force, and Release. Attached managed or
  remote I/O supports those operations when reported capability and
  authorization allow them; a blanket remote-only disable gate is forbidden.
- Runtime status MUST propagate role-derived write, force, and release
  capabilities to the active session. Controls MUST disable before click with
  a visible reason when denied. A forced row MUST require Release before Write.
- What a row may do follows its section and its state: `live`, `forced` (a
  forced row is released, never written or forced again) or `readOnly` (an ADS
  tag added without writes is neither written nor forced). Each operation that
  is not allowed carries its reason, the row's state first, then its section,
  then the session's access. When the runtime reports no access, everything is
  allowed in simulate mode and nothing in online mode, with
  `Write/force permissions are unknown — reconnect with an engineer token.`
  while a session is attached or running, else
  `Connect with an engineer token to write or force.` (§6.9).
- Write, Force, and Release MUST use the attach-safe I/O request path for
  remote sessions.
- Without a debug session, Live Values reads and writes the runtime that the
  window is connected to (§6.1) over that connection, with the token that
  Connect authenticated with, as CODESYS and TwinCAT offer Write Values and
  Force Values after Login without a debugger (`liveIo` and `liveIoAct`,
  §6.9). Its target is the runtime that the settings name online, at their
  endpoint or, when they name none, at the project's own runtime's; another
  runtime is never read over the window's connection. While the panel is
  visible it asks `io.read` every 250 ms, one request at a time, and shows the
  scan as a session's (§4.3). Write, Force and Release send `io.write`,
  `io.force` and `io.unforce` for a direct address and `set`, `var.force` and
  `var.unforce` for a global's row (specification 11 §6.8.1), once each; a
  Write or a Force needs a value. The runtime decides by the token's role
  (specification 11 §6.9.5): the I/O requests need no debugging, a global's
  need the runtime's debug surface, and a refusal is the operation's error
  with the runtime's words. The runtime status asks the target with the same
  token, so the rows follow the role the writes are sent with, and says
  `windowConnection`; the header then reads `Connected`. A read that gets no
  answer is `connection_lost` and a refused read `request_failed` (§4.4).

### 4.2 Force safety and mutation feedback

- A simulator Force is one deliberate action. A connected managed or remote
  target requires an explicit first `Arm force` action; the second action may
  pin the value. The panel MUST explain this policy.
- Arming feedback remains in the sticky header, uses the shared quiet warning
  treatment rather than a filled action color, and remains explicit after a
  release.
- Every forced row MUST display a visible `FORCED` badge. The header MUST expose
  an accessible, pressed-state `Forced (N)` filter that shows only forced rows
  and suppresses empty groups.
- Row actions MUST spell out `Write`, `Force`, and `Release`; `W`, `R`, `F`,
  and `F*` abbreviations are forbidden.
- Program-driven outputs or memory that cannot be written MUST explain that
  Write is disabled and that Force is the override path when Force is
  available.
- When forces exist, `Release all forces` MUST be visible. The webview sends
  the forced addresses and the host processes the listed releases.
- Write, Force, Release, and Release-all feedback MUST remain visible in the
  sticky header. Failure uses error treatment; permission, armed force, and
  active-force state use warning treatment. Only bounded transient startup,
  unavailable, or success feedback may expire automatically.
- The host says how long each message stays and what it reports, from where
  the message comes, and the panel acts on that, never on a message's words:
  a message of the unavailable route (§4.4) stays until live values arrive;
  success feedback, a write queued or a force released, expires; a failed
  Force says so, which clears the panel's pending Boolean forces; and a
  release says so, which adds `Force remains armed for this target.` while
  the target stays armed.
- Each message's treatment comes from its source the same way. The host gives
  error treatment to every failure it reports, a Start or Stop that failed
  among them, except a runtime that keeps debugging disabled, whose message is
  guidance; warning treatment to a Force that made a value active; and success
  treatment to a write queued and a force released. The panel gives warning
  treatment to its own armed-force feedback, its active-force summary and the
  runtime's access reason. The active-force summary replaces any message but an
  error or an access reason, and goes when no force remains. Guidance,
  including the unavailable route's, is plain.
- Successful row operations use the prefixes `I/O write queued for`,
  `I/O force active at`, and `I/O force released at`. Success feedback expires
  after exactly 5000 milliseconds only if it is still the current message.
  Standing active-force feedback MUST NOT auto-expire or be cleared by an
  ordinary value refresh.
- A mutation captures the preceding scan number and refreshes visible rows
  only after a newer runtime scan is observed.

### 4.3 Table and value presentation

- The debug adapter writes each entry as the table shows it: `TRUE` or `FALSE`
  for a truth value, the decimal digits of a number of any integer type
  (`USINT` included), the value type in capitals; an entry without an address
  or a value is left out, and the globals that an ADS tag binds form their own
  group (trust-debug `adapter/io_values.rs`).
- The value type is the runtime's; when the runtime names none, the debug
  adapter names the type that the entry's direct address names by its size
  (IEC 61131-3 §6.5.5, Table 16: `X` or no size prefix `BOOL`, `B` `BYTE`, `W`
  `WORD`, `D` `DWORD`, `L` `LWORD`). The table shows that type and infers none.
  `Type` and `State` are visible columns, state uses badges, and source
  provenance is muted context beneath the name rather than another column.
- BOOL rows use a compact TRUE/FALSE chooser for Write and Force. A forced BOOL
  row shows Release, hides the editable value, and explains that release is
  required before Write. Row controls remain aligned.
- A numeric row's write box starts empty: the operator types the value to write
  or force, as the prepared value of a CODESYS or TwinCAT watch list, and the
  current value stays in the Value column. Write or Force with an empty box
  sends nothing and asks for a value.
- The header identifies the selected target, current scan, and DEC/HEX/BIN
  format. The table identifies `Name`, `Value`, `Type`, `State`, and `Actions`.
- The target label is the runtime's name of §5.1, `Simulator` for the built-in
  simulator; without a name, `Connected runtime`, `Runtime at <endpoint>`, and
  `Local runtime (control socket)`. Scan labels
  use `scan #N`, and accessible context states
  `Rows are from runtime scan #N`.
- BYTE, WORD, and DWORD values use uppercase IEC-style `16#…` and padded
  `2#…` forms in hexadecimal and binary modes.
- Safety verbs MUST not wrap. Row actions are quiet secondary controls, not
  repeated filled-primary buttons, and the action column reserves stable
  width and spacing.
- The shared row grid reserves actions with `minmax(160px, max-content)`, a
  6-pixel column gap, and compact control widths of 46 and 62 pixels.
- Narrow panes retain identifiable columns with horizontal scrolling. Long
  names ellipsize without collapsing adjacent columns, expose the full name
  and address as accessible context, and allow source provenance to wrap.
- The five columns use minimum tracks of 116, 52, 38, 64, and 160 pixels for
  Name, Value, Type, State, and Actions respectively.
- Active and compatibility Live Values surfaces consume shared `--trust-*`
  roles and MUST NOT define or consume a private Live Values token layer.

### 4.4 Session truth

- No-session, stopped, disconnected, terminated, and cancelled-I/O paths MUST
  clear stale values through one unavailable-state route.
- A simulator with no session tells the user to Start. A selected unattached
  remote tells the user to Connect. Raw adapter no-session errors are
  normalized to those product states. The language server words them
  (`trust-lsp.runTargets`, action `unavailable`, §6.9) from the lifecycle
  snapshot: an online runtime that the lifecycle does not name connected gets
  `Connect to the selected runtime to see live values.`, or, when that runtime
  answered Connect but keeps debugging disabled (§5.1), that reason and the
  state `Debugging disabled`; a runtime that the controller bar is connected
  to (§6.1) needs no session, since Live Values reads it over that connection
  without debugging (§4.1), and gets `Waiting for the connected runtime's
  values.` until its values arrive, also when it keeps debugging disabled;
  every other target, the Simulator among them, gets `Start the runtime to see
  live values.`
- The language server reads a failed I/O state request of Live Values
  (`trust-lsp.runTargets`, action `failure` with `request: "ioState"`, §6.9)
  as one of three kinds, and the panel acts on the kind:
  - `no_session`, `No active Structured Text debug session.`: there is no
    session to ask, or the session is gone. VS Code says
    `No debugger available`, `Can not send 'stIoState'`, or `Canceled` (one
    `l`) for the requests of a session that ends; the debug adapter says
    `no program runs: launch or attach first`. Live Values takes the
    unavailable route with the guidance above; a Start whose first request
    fails so, and Devices & Connections, show the message.
  - `connection_lost`: the connection under the request failed: its text
    names a connection, a socket, `ECONNRESET`, `ECONNREFUSED` or `EPIPE`, a
    timeout, or something `cancelled`, `closed`, `terminated`, `not connected`
    or `disconnected`. Live Values takes the unavailable route with
    `Live Values lost connection to the runtime. Restart or reconnect the
    runtime, then retry.`
  - `request_failed`: any other failure, `I/O state request failed: <its
    text>`, shown as the panel's status; the rows stay.
- An attached session is `Connected`; its endpoint comes from the debug
  session. A reachable online target without an attached session is
  `Not connected`, not `Running`, unless the window is connected to it, when
  it is `Connected` (§4.1), also when that runtime keeps debugging disabled,
  since Live Values reads it without debugging. An online runtime that the
  window is not connected to, which answered Connect but keeps debugging
  disabled, is `Debugging disabled` in Live Values, not `Not connected`.
- The lifecycle pill contains only lifecycle state and MUST NOT append ADS or
  other protocol commentary.
- Ending Debug drops the debugger's values and reads the selected controller
  through its window connection. Changing editor focus does not change the
  target. A debug session for another PLC cannot supply the connected
  controller's values or receive its writes, forces or releases. Ignore
  delayed I/O events from the previous session. After reconnecting, even to
  the same address, the Live Values header and rows MUST reflect the current
  connection. A delayed status, failure or repeated disconnect notice from
  an earlier view MUST NOT clear those rows or change the current header.
  Losing the connection clears stale values, capabilities, operation
  banners and Connected state. A status message
  changes the runtime header only when the host says the session was lost
  without a runtime status to send, as when the active debug session becomes
  one that is not Structured Text; the header then shows the target it last
  showed, without a connection or capabilities, and invents no mode or
  endpoint. Every other header comes from a runtime status. Termination handling
  MUST NOT immediately restore stale state from an older lifecycle snapshot.
- Structured Text Stop MUST track the relevant ST session even when VS Code has
  no active session, await its termination event, and wait the bounded UI
  settle interval before resolving.
- The contributed and dynamically provided debugger configurations MUST both
  expose `truST Simulator`.
- Live Values prefers the selected runtime's friendly label. Managed Start,
  lifecycle attach, sidebar Connect, and canvas Connect propagate that label;
  raw endpoint text is fallback only.
- Live Values subscribes to the shared lifecycle model for status but MUST NOT
  request another I/O snapshot for every lifecycle event.

## 5. Devices & Connections

Devices & Connections is the one place in VS Code where a user sees and sets up everything that belongs to a machine:
computers and chips, runtimes, devices, servers, other systems, simulated plants, and what each is doing. This section
is its only specification. The specifications 11, 34, 42, 47, 49, 50, 51 and 52 own what a runtime, a chip, a
protocol, a plant or a socket does; they point here for how the canvas shows it.

It is the whole design: what each screen shows, what every sign on it means, each way to set something up step by
step, every state, and what a user reads when something fails. Code, tests and guides follow it. What it does not say
is decided here first, not while building.

Three people reach their goal with it without a manual: someone who has never seen a PLC, an automation engineer, and
a software developer.

| The user wants to | Where | Section |
|---|---|---|
| try a program without hardware | the Simulator's card: `Start` | 5.2 |
| find what is there | `Search for devices` | 5.2 |
| put a runtime on a computer | `Add runtime` in the head of that computer's frame | 5.2 |
| connect a device to a runtime | `Add device` on that runtime's card | 5.2, 5.14 |
| add anything else by hand | `Add` | 5.14 |
| know whether it works, and why not | the card, then the panel at the right | 5.10, 5.13 |
| change a setting | the item's `Settings` | 5.9 |
| choose variables of a controller or server | `Choose variables` | 5.4 |
| see all as a table | `List` | 5.14 |
| start, stop, download, debug | the runtime's card and panel | 5.12, 6.1 |

Nine rules hold everywhere:

1. **One system.** One command, one page, one picture of the plant. The canvas, the list, the search, the issues and
   the panel show the same objects with the same words and actions.
2. **Rust decides, TypeScript draws** (§5.15).
3. **Nothing happens by itself.** Selecting, searching, opening and closing write nothing. Every change comes from an
   action that names what it does, and says afterwards what it did.
4. **Plain words.** Every state is a word a machine operator knows. Every problem says what is wrong, what to check,
   and offers the step that helps. No raw error code, JSON or internal name is shown, except as the row
   `Error message`.
5. **Nothing of the user's is lost.** A save changes only what the user changed; comments, order, spacing and unknown
   entries stay. `Undo` takes the last change back.
6. **A button always has the same words** (owner, 23 December 2026), in every place and every state. The button that
   starts a runtime reads `Start` on every card, also while the start is under way. No button holds the name of a
   runtime, a device, a computer or a project, nor a number or an address: the text beside it says what it is about.
   One list in Rust holds the words of all buttons, and a test refuses any other. A field that shows what is chosen,
   such as the project in the toolbar, is no button: it shows the choice, and what is too long ends in `…`.
7. **One sign has one meaning** (§5.7). Two things that look alike are alike, and what looks different is different.
8. **What cannot work says so** (owner, 23 December 2026). It stays where the user looks for it, and choosing it says
   what is wrong and what to do next, with a button where truST can do it (§5.2). A grey button alone is no answer: it
   says its reason when the pointer rests on it, and when it is pressed.
9. **One question at a time.** A form, a question and a problem each have one main button, and a way out: `Cancel` or
   `Close`. While a form asks something, its question holds the main button and the form's own one is away.

### 5.1 Runtimes, run target and sessions

- The page and its tab are called `Devices & Connections`. The command keeps its identifier
  `trust-lsp.networkCanvas.open`, which users may have bound to a key.
- **Who starts what.** The extension owns the processes of the Simulator and of managed runtimes: they have `Start`
  and `Stop`. Of any other runtime it owns only its connection: `Connect` and `Disconnect`.
- Every runtime reports in its `status` what `shutdown` does to it, as `program_control`: `keeps_control` when it
  still answers after `shutdown` and `restart` starts its program again (specification 34 STATE-08), and `process` for
  a runtime whose process ends. One that does not report the field counts as `process`. This is a fact of every
  runtime, not a mark of a chip.
- A runtime that the extension did not start and that reports `keeps_control` also offers `Start` (or `Resume`) and
  `Stop` of its program, by the rules of the controller bar (§6.1), so that the canvas and the bar never disagree.
  Start sends `restart` with the mode `warm`: RETAIN variables keep their values and every other variable takes its
  initial value (IEC 61131-3 Ed.3 §6.5.6.1), as after a power cycle. Before it sends a program command the canvas
  reads `status` again; when the runtime, its state, a debugger's hold or the installed program changed since the
  canvas showed it, it sends nothing and says so. A command is sent once: a lost answer is followed by a reading of
  the state, never by the command again. Start and Resume need the Operator role, Stop the Admin role (specification
  11); below it the action stays visible and says which role it needs. A `process` runtime on another computer is
  never stopped from here, because nothing here could start it again:
  `If it stops, nothing can start it again from here.`
- **Names.** Every runtime has a name of its own in Devices & Connections, whatever the case of its letters:
  `There is a runtime <name> already. Enter another name.` The name that the user gives is kept for the workspace by
  the runtime's normalised control address, also the one that it was installed with. A runtime that is added without one
  keeps the name that it reports then: a `Download` gives a runtime the resource name of the project, and no card
  changes its name because of it. One from the shelf keeps the name of its card there; when its announcement does not
  say at which port it is reached, the runtime that answers says its own. Without a kept name it is the name that the
  runtime reports, else `Runtime`: the frame around its card says where it is. Two runtimes of one name are each
  followed by where they run. The project's own runtime is called by the name given here, else by `[resource] name` of
  its `runtime.toml`, else by its folder; a resource called `Simulator` is named by its folder.
- **The open project's own runtime** is on the canvas while it answers on this computer, also when the user started it
  in a terminal: existing runtimes appear by themselves (owner, 19 December 2026). Its address and its access token
  come from the project (`trust-runtime ctl endpoint`, specification 11 §6.8.0a), so that nobody has to type them. It
  stands beside the Simulator, which runs the same project in a process of its own and has no address of that runtime.
- **The run target** is the runtime that Start, the status bar, Live Values and the HMI act on. The sidebar and the
  canvas share it. `Set as run target` selects a runtime without connecting to it: the Simulator, a managed runtime by
  its name, the project's own, or any other by its control address. Selecting another target ends the session with the
  earlier one first; the program there keeps its state. When the earlier session does not end, the selection stays and
  a warning says why. A saved selection that no longer exists falls back to the Simulator. The sidebar's Target list
  has one entry for each runtime.
- **Connect** changes nothing until it succeeds. It asks the runtime for its `status` with the token kept for that
  address; it succeeds when the runtime accepts it and answers. Only then does the runtime become the run target and
  its address the workspace's runtime setting. A runtime that refuses debugging still connects: its program controls
  and Live Values work, and Debug says `Debugging is turned off on this runtime. Turn on Allow debugging in its
  settings.` (`debug_enabled` under `[runtime.control]`). A late answer to an earlier selection changes nothing.
- A failed Connect says why on the runtime's card and panel, and offers the step that helps: the token when the
  runtime refused it, the address when nothing answers. The sidebar's notice of the same failure offers
  `Open Devices & Connections` or `Set auth token`. The language server names the remedy (`trust-lsp.runTargets`,
  action `connect`); the extension never reads it out of a text.
- With an empty `runtime.controlEndpoint` in online mode, Connect goes to the project's own runtime and asks for its
  address at each attempt, so that it follows a runtime that restarted on another port. The setting stays empty.
- Stopping a managed runtime ends the extension's session with that runtime and no other. The debug helper of
  `trust-lsp.runTargets` (action `stop`) ends a debug session; without one it leaves the online runtime by turning
  `runtime.controlEndpointEnabled` off.
- **When a start or a stop is done.** A start is done when the runtime reports `running`; the Simulator's first answer
  can say so already. A stop is done when the runtime reports `stopped`, when the process of a managed runtime has
  ended (specification 11 §6.8.3), or when the session of the Simulator has ended. Until then the card says `Starting`
  or `Stopping`, the button that was pressed stays there, grey and with its word, and an older reading never brings
  the earlier state back. One that succeeds says nothing else: the card shows it.

### 5.2 Finding and setting up

#### The way from an empty project to a running plant

(Owner, 23 December 2026: "Sometimes there are runtimes without a host in the pictures you show, how is that possible?
Sometimes there is a host but no plus to add a runtime. What is the intended workflow?")

**A computer holds runtimes, and a runtime reaches devices.** The canvas always shows these three levels in one way:

- **Every computer and every chip is a frame** with its name in its head. Every runtime stands in the frame of the
  computer or chip that it runs on, also when it is the only one there. None ever stands outside of one.
- **A runtime is a card in that frame.** It runs one program.
- **A device stands outside of the frame**, at the end of a line from the runtime that uses it. Only what belongs to
  the runtime itself, its built-in inputs and outputs and its servers, stands inside its card.

```text
┌─────────────────────────────────────────────────┐   ┌─────────────────────────────────────────────────┐
│ ▭  This computer                + Add runtime   │   │ ▭  Packaging cell               + Add runtime   │
│    Raspberry Pi 5 · Linux                       │   │    192.168.10.20 · Raspberry Pi 5               │
│  ┌───────────────────────────────────────────┐  │   │  ┌───────────────────────────────────────────┐  │
│  │ [⚗] Simulator                             │  │   │  │ [▣] Packing                               │  │
│  │     Try your program here                 │  │   │  │                                           │  │
│  │ (○ Stopped)                     [ Start ] │  │   │  │ (● Running · 10 ms)              [ Stop ] │  │
│  │ ───────────────────────────────────────── │  │   │  │ ───────────────────────────────────────── │  │
│  │               +  Add device               │  │   │  │               +  Add device               │  │
│  └───────────────────────────────────────────┘  │   │  └─────────────────────┬─────────────────────┘  │
└─────────────────────────────────────────────────┘   └────────────────────────┼────────────────────────┘
                                                                           Modbus TCP
                                                                     ┌─────────┴─────────┐
                                                                     │ Level meter       │
                                                                     │ ● Connected       │
                                                                     └───────────────────┘
```

Each level has one button for what comes next. It is always there, always at the same place, and always has the same
words:

| Button | Where | What it adds |
|---|---|---|
| `Add runtime` | at the right in the head of every computer's and every chip's frame | a runtime on that computer |
| `Add device` | the last row of every runtime's card | a device, a server, another system or a simulated plant for that runtime |
| `Add` | the toolbar | anything, also a computer or chip that is not on the canvas yet, together with the runtime on it |

The way is the same for everybody, and a step that is not needed is left out:

1. **Open the canvas.** This computer is there, with the Simulator in it. `Start` on the Simulator tries the program.
2. **Bring in the computer or chip that will run the plant**, unless it is this one. `Search for devices` finds it, or
   `Add`, `truST runtime`, `Another device` takes its address. Its frame appears with its runtime in it. Where truST
   is not there yet it installs itself, and the frame shows how far it is.
3. **Add a runtime for each program** that will run on a computer: `Add runtime` in its head.
4. **Add the devices** that the program of a runtime uses: `Add device` on its card.
5. **Bring the program there**: `Download` on the card of a runtime on another computer or a chip. A runtime of this
   computer runs the program of its own folder and needs none.
6. **`Start`.**

What `Add runtime` does depends on the computer, and never asks what the canvas knows already:

| In the frame of | What happens |
|---|---|
| this computer | The form asks for a name. `Add` makes the runtime, and it stands beside the Simulator. |
| another computer with Linux | The form opens that installs truST. It asks who signs in and what the new runtime is called. A computer gets as many runtimes as the user adds, each with a name, a program, a port and a state of its own. While no runtime of the computer is on the canvas yet, truST looks there first, and one that answers joins the frame. Any other one that runs there already is found by `Search for devices`, or added by its address. |
| another computer with Windows or macOS | `This is a Windows computer, and truST can install itself from here only on Linux. Install truST on that computer itself and start your runtime there. Then add it here by its address.` (of a Mac `This is a Mac, …`), with `Open the guide`. |
| a computer whose address truST does not know, such as one behind a forwarded port | The form asks for the address. |
| a chip | The button is grey: `A chip runs one runtime for now. Choose a computer for another one, or connect a second chip.` Several on a chip come with its firmware (specification 34 ARCH-15). A chip that has no runtime yet, because its installation failed, gets one: the form opens that installs truST on it. |
| any computer while truST is being installed on it | The button is grey until that is done: `truST is being installed here. Wait until that is done.` |

#### Every way to set something up

Each way needs one window at most. The words in the steps are the ones on the screen.

**A first program, without hardware**

1. Open Devices & Connections. The canvas shows this computer with the Simulator in it: `Stopped`, with `Start`.
2. `Start`. The card says `Starting`, the first time with a new truST `Preparing compiler`, then `Running` with its
   cycle time.
3. `Live Values` in the panel shows the variables of the program.

**The Simulator is the truST runtime for trying out the program on this computer.** It is the same truST as on any
other device, but it belongs to VS Code: VS Code starts it, it begins anew at every start, and it ends when VS Code
closes. It serves nobody else, so a screen for an operator or a server that others read needs a runtime from
`Add runtime`. Its card says what it is for, `Try your program here`, and its panel `For trying out your program on
this computer. It needs no hardware, and ends when VS Code closes.`, also with a simulated plant or simulated inputs
and outputs. With a real device in the project the program really reads it and writes to it. The card then says
`Reaches real devices`, and the panel `For trying out your program on this computer. It really reads the devices of
the project and writes to them, and ends when VS Code closes.`

**A device whose address is known**

1. `Add device` on the card of the runtime that will use it.
2. Choose what it is, such as `Modbus TCP`. Its short form stands beside the list.
3. Type its address, and what the program reads from it or writes to it: a name for the program, the register, and its
   type. The help at each field says where the manual of the device has it. `Test` says whether anything answers at
   that address.
4. `Add`. The window closes, and the device stands under its runtime. The program has the new variables, under the
   names that were typed. The panel offers the step that brings the device into use.

A `Siemens S7` or a `Rockwell Logix` PLC is added in the same way: its variables have an address or a tag in place of
a register.

**A device whose address is not known**

1. `Search for devices`. What answers stands on the shelf under the canvas.
2. `Add` on its card opens the same short form, with its address filled in.
3. The rest is as above.

**A runtime on this computer**

1. `Add runtime` in the head of `This computer`.
2. Type a name.
3. `Add`. The runtime stands beside the Simulator, and the panel says `The runtime Packing is ready, with a small
   program of its own.`, with `Open program`.
4. `Open program` shows that program in the editor. It is what this runtime runs, and becomes what the user makes of
   it. It stands in a folder of the project with the runtime's name, apart from the program that the Simulator runs.
5. `Start` runs it. `Online Change` and `Debug` work on that program too, never on the open project's (§6.1).

**A runtime on a computer that is not on the canvas yet**

1. `Add`, then `truST runtime`, then `Another device`.
2. Type its address, then `Add`.
3. truST asks that address and goes on by itself with what it finds there: a runtime joins the canvas in the frame of
   its computer, and on a computer without one truST offers to install itself. The table below has every case.

**One more runtime on another computer**

1. `Add runtime` in the head of that computer.
2. Type who signs in there and what the runtime is called, then `Install truST`.
3. Its place in the frame shows the steps. Then the runtime stands there, beside the others.

**A chip**

1. Connect it to this computer with a USB cable. It appears on the shelf by itself.
2. `Install truST` on its card opens a form with its name and, to use it without the cable, the Wi-Fi network.
3. `Install truST`. The frame of the chip appears and shows the steps. Then its runtime stands in it, and the panel
   says whether the cable can go.

**The program for a new runtime**

1. The card says `No program`, with `Download`.
2. `Download` connects to the runtime, builds the open project, and puts the program there together with the settings
   of its devices (§5.9). It asks first only when something could get lost: files that are not saved yet, or devices
   that are set up on that runtime (§6.1).
3. `Start`.

**The variables of a TwinCAT controller or an OPC UA server**

1. `Add device`, then `Beckhoff TwinCAT` or `OPC UA server`, and its address.
2. `Choose variables`. The same window goes on, and nothing is saved yet. A login, a certificate or a route that is
   missing is one step in it (§5.4).
3. Tick what the program uses, then `Save`. The device stands under its runtime, and the program has the variables.

**Letting others read a runtime**

1. `Add device` on its card, then what will read it, under `Let others read this runtime`: `SCADA or HMI`,
   `TwinCAT PLC` or `Other truST runtimes`.
2. `Add`. The server stands inside the runtime's card. Its panel says at which address others reach it, who may
   connect, and what they read.

**The inputs and outputs of the board itself**

1. `Add device`, then `Pins`, `Analog`, `PWM` or `Counter`.
2. Name the pins or lines, then `Add`. They stand inside the runtime's card, because they are a part of it.

**A plant to try the program with**

1. `Add device`, then `Simulated plant`.
2. Choose a model, what it takes from the program and what it gives back, then `Save` (specification 47).

#### Searching

(Owner, 19 December 2026: "Show discoveries on the canvas automatically and let me choose which to keep.")

- **One click.** `Search for devices` starts one search of everything that this computer can look for: truST runtimes,
  computers, Modbus TCP devices, MQTT brokers, OPC UA servers, TwinCAT controllers, and what is plugged into its USB
  (§2; specification 11, one search). It asks no question first. While it runs, `Cancel` beside it stops it. A kind
  that only a runtime can look for is searched by that runtime (§2.2). A PLC of Siemens or Rockwell does not answer to
  a search: it is added by its address.
- **The canvas also looks around by itself** when it opens, in what already announces itself: runtimes on the network
  and what is plugged into this computer's USB. That sends nothing to a device. It is quiet: only something new and
  useful gets a card; everything else waits for a search.
- **Found things stand on a shelf** under the canvas, `Found around this computer`, apart from the equipment of the
  project. A card names the thing, what it is, and where: `USB`, `USB serial`, `USB network` or `Network`, with the
  address. Its tooltip says how it was found. One thing that answers over several protocols, or that several sources
  found, is one card.
- **What a runtime found says so.** The shelf is then headed `Found by the runtime Filling`, and the sentence for
  nothing found names the network of that runtime. Each of its cards goes to that runtime, and the form does not offer
  another one.
- **Each card of the shelf has one button.** `Add` opens the thing's short form, filled in (§5.14), with the field
  `Runtime` when there are several; a runtime joins the canvas at once, and asks for its access token only when it
  needs one. A computer without a runtime, and a chip that truST can install itself on, have `Install truST` instead.
  The card's menu holds the other ways: for such a chip that runs truST already, `Add`; `Not now`; and
  `Ignore in this project`. `Not now` and closing the shelf last until the next search; an ignored thing is kept in
  the project's `.trust-runtime/devices.toml`.
- **What the canvas already has** is one line under the cards, and leads to its place there. A gateway is the
  exception: when the search finds a unit ID behind its address that the project does not have, it stays a card with
  `Add`, which says where the other one is: `On the canvas as Level gateway`.
- Nothing found says what to check: `Nothing answered. Is the device switched on, and in the same network as this
  computer? If you know its address, type it under Options.`
- **`Options`** holds what is seldom needed: an address or a whole network to look at, the kinds of things to look
  for, another place to search from, the ignored things, and the comparison of the last search with the project. A
  runtime can search its own networks, its EtherCAT bus and its pins. A fieldbus is never searched without a question
  that says what it can disturb.
- **A search asks and reads, and changes nothing.** It may open a connection for a moment to read what answers, and
  closes it. It writes to no device, opens no serial port, installs nothing, and stores nothing in the project.
- **A found thing is called what its answer proves**, and is never drawn as connected. A computer is a computer until
  the signing in shows what it runs; a chip on USB is known for certain when truST is installed on it; a serial port
  alone is no controller.

#### Runtimes, computers and chips

- **There is one truST runtime** (owner, 23 December 2026). It runs on Windows, macOS, Linux and chips, and is called
  `truST runtime` everywhere. `Add` has one entry for it and asks one question, `Where does it run?`, with the answers
  `This computer` and `Another device`. No choice names a product or an operating system: truST finds out what is
  there, and the card shows it.
- **On this computer** the form asks for a name, and truST makes the runtime.
- **On another device** the form asks for its address: a host name or an IP address, with port 9901 unless another is
  typed, or an address with `tcp://`, `tls://`, `unix://` or `serial://`. The help under the field says that a chip on
  a USB cable needs none, because it shows up by itself. truST asks that address and goes on with what it finds:

| What is there | What happens |
|---|---|
| a truST runtime | It stands on the canvas. The form asks for its access token only when the runtime refuses without one. Over TLS it first shows the fingerprint of the certificate: `Trust it if you expect a runtime at this address. No other certificate is accepted from then on.` |
| a computer that answers SSH | The form goes on to install truST there: the user who signs in, and the name of the runtime. After the signing in truST checks that the computer can run it (below). |
| a Windows computer or a Mac, as its answer or the signing in shows | `No truST runtime runs at <address> yet.` It says that truST is installed on that computer itself, once, and its runtime is then added by its address. `Open the guide` shows how. |
| another program at the typed port, or a serial port without truST | The form says so, and what to check. |
| nothing | `Nothing answers at <address>.` It says what to check, and offers `Add anyway` for a device that is switched off now. |

- An access token goes to VS Code's secret storage and is never written into a file.
- **A computer** stands on the canvas also without a runtime and stays across restarts of VS Code, in `[[computers]]`
  of the project's `.trust-runtime/devices.toml`. Its name is optional. Computers that VS Code 0.47 kept in its
  workspace move there once.
- **Installing truST on a computer** over SSH works on Linux (specification 34 TARGET-11). The form asks for the user
  who signs in and the name of the runtime. VS Code asks for the password, and to trust a computer that it does not
  know yet. The place of the new runtime in the computer's frame shows each step while it runs. Then the runtime
  stands there, with its token kept. A failure says why, at the same place, with `Try again`; the computer stays. The
  palette's `Install truST on a Computer over SSH…` opens this window. `Update truST on a Computer over SSH…` and
  `Remove truST from a Computer over SSH…` ask for the computer's address, and the removal whether the projects go
  too.
- **Installing truST on a chip** on this computer's USB (specification 34 TARGET-04) needs a chip whose firmware came
  with this truST. The form asks which chip when several are connected, what it is called in the network and,
  optionally, the Wi-Fi network and its password; `Forget what the chip has stored` stands under `More settings`.
  Nothing is written to a chip before the user starts the installation, which first makes sure that the chip is one
  that this firmware is made for. Its place shows the steps: writing and checking the firmware, starting, setting up.
  Then the chip stands on the canvas with its runtime. A chip that keeps a program keeps it.
- **A chip without the cable.** A chip answers over the network only while it has an access token (specification 34
  PORT-06). With a Wi-Fi network the installation therefore gives the chip a token when it has none, VS Code keeps it
  in its secret storage, and the installation waits until the chip answers over the network. Only then it says that
  the cable can go. When the chip does not join, it stays connected over the cable, its panel says why, such as a
  wrong password, and `Network and name` corrects it.
- **A chip that has an access token keeps it.** VS Code uses the one that it holds for this chip, over the cable and
  over the network alike, and asks for it when it holds none. Whoever lost it connects the cable and installs truST
  again with `Forget what the chip has stored`: at a chip that asks for its token over the cable, `Install truST`
  beside `Enter token` opens the form with that tick set, and with `More settings` open. The sentence under it says
  what goes: `Its name, its networks, its access token, its paired devices and the keys for
  signed programs. It then takes a program without a signature. The program on it stays, and starts again.`
- An operation that runs at another place, an installation or a slow start, never blocks the page.

#### What cannot work

Whoever chooses something that truST cannot use reads at once what is wrong and what to do instead (owner, 23 December
2026). Every kind of thing stays on offer for that, at every runtime. The sentence stands in the form or on the card
where it was chosen.

| Chosen | What the user reads | Next step |
|---|---|---|
| a Windows computer or a Mac, to install truST from here | truST can install itself from here only on Linux. It is installed on that computer itself, once; then its runtime is added here by its address. | `Open the guide` |
| a Linux computer that is too old, has another C library, no systemd, too little space, or a processor that truST does not run on | which of them it is, with the number that was found and the one that is needed | `Try again` |
| a chip for which there is no firmware | `truST cannot be installed on this chip yet. It installs itself on ESP32-C6.`, with the chips that this truST has firmware for | none: the card says it |
| a debug probe | `A tool that programs chips, and no chip itself. Connect the USB port of the chip to this computer.` | none: the card says it |
| `EtherCAT`, at a runtime on Windows | `This runtime runs on Windows, where truST reaches no EtherCAT cable. Choose a runtime on Linux or macOS. To try your program without hardware, choose Without hardware as the network port.` | the field `Runtime`, or that port |
| `CAN`, at a runtime on Windows or macOS | `This runtime runs on macOS, and truST reaches a CAN bus only on Linux and on chips. Choose a runtime there.` | the field `Runtime` |
| `Pins`, `Analog`, `PWM` or `Counter`, at a runtime on Windows or macOS | `This runtime runs on macOS, and truST reaches a board's own pins only on Linux and on chips. Choose a runtime there, or use Simulated I/O to try your program.` | the field `Runtime` |
| a second `EtherCAT` bus, at a runtime that has one | `The runtime Filling drives an EtherCAT bus already, and a runtime drives one. Add the terminals to that bus, or choose another runtime.` | the field `Runtime` |
| a module on an EtherCAT bus that truST does not know | its name and its place, and `truST knows the coupler EK1100 and the digital terminals EL1… and EL2…` | none: the row says it |
| `Simulated plant`, at a runtime that gets its program by `Download` | `A simulated plant runs with the Simulator and with the runtimes of this computer. A download does not bring it, so that a controller never works with made-up values.` | the field `Runtime` |
| a server for others, at the Simulator | `The Simulator leaves it out. A truST runtime on a device or on this computer runs it.` | the field `Runtime`, or `Add runtime` |
| `Modbus TCP`, `EtherCAT`, `Siemens S7`, `Beckhoff TwinCAT`, `Rockwell Logix` or `OPC UA server`, at a runtime whose project is not on this computer | `truST declares the variables of this device in the project of the runtime Packing, which is not on this computer. Open that project to add the device, or choose another runtime.` | the field `Runtime` |
| any device, at a runtime that nobody added yet, because only its announcement or another runtime speaks of it | on its grey `Add device`: `Add this runtime first. Then it can get devices.` | `Add` on its card |
| any device, at a chip whose project is not on this computer | `A chip gets its devices with its program, and the project of the runtime Conveyor node is not on this computer. Open that project to add the device, or choose another runtime.` | the field `Runtime` |
| a kind of thing that the runtime does not have | why: `The truST on a chip has no OPC UA server. Choose a runtime on a computer.`, or for an older truST `This runtime does not know Siemens S7 yet. Update truST there, then try again.` | the field `Runtime`; `Update truST` where it can be done from here |
| something for a runtime whose truST is too old to say what it can use | in place of the kinds: `truST cannot tell which devices this runtime can use. Update truST, then try again.` | `truST runtime` stays in the window |
| a TwinCAT controller or an OPC UA server that refuses the runtime | the steps of §5.4 | in the same window |
| a Siemens or Rockwell PLC that refuses a variable | which one, and what to change in the PLC and where its engineering tool has it, such as the access by PUT and GET (specification 51 §7) | in the panel of the PLC, as soon as the program runs (§5.14) |
| something that no entry fits | `Your own protocol`: the program talks to it itself (§5.14) | opens the examples |

The sentence names the runtime's own system: on Windows it reads `This runtime runs on Windows`.

### 5.3 Turning off, removing and undoing

- `Turn off` keeps a device and its settings in the project and stops using it. Its card stays, pale, and reads
  `Turned off`. `Turn on` uses it again with the same settings. While the running program still uses it, its panel
  says so, with `Restart`. Turned on again before that, it goes on as before: nothing waits, and the message says no
  more than `Turned on.`
- **Devices of one client are switched together.** A runtime reaches all its Siemens PLCs through one client, and so
  for each of `Siemens S7`, `Rockwell Logix`, `Beckhoff TwinCAT` and `OPC UA server` (specification 11, "Communication
  apply mutation and security"). With more than one the buttons read `Turn off all` and `Turn on all`, and the
  question names them: `This turns off all Siemens S7 devices of the runtime Filling: Oven, Press and Mixer. Their
  settings stay.` Adding a device to a client that is turned off, or choosing variables of one, turns the others on
  too, and so it asks first: `This turns on all Siemens S7 devices of the runtime Filling: Oven, Press and Mixer.` In
  the settings of the runtime the sentence under the client's `On` says so:
  `Connects to all Siemens S7 PLCs that are set up here, or to none.`
- `Remove from the project` asks first and says what goes with it:
  `Its settings are deleted from the project's files.` `Remove from the canvas`, of a runtime on another device and of
  a computer, changes nothing there.
- After each of them the item's panel stays, or its runtime's when the item is gone, and says when the change is used.
- **`Undo`** puts back every file that the last change of the project's files changed or made, with its earlier
  rights, as long as none of them changed since. A button takes back its own change: when a newer one followed, it
  says `You saved another change after this one. Only the last change can be undone.` A chip has no `Undo`, and
  neither has a computer that left the canvas together with runtimes: those stand in the settings of VS Code, and come
  back with `Add`.
- A change of a connection names it by its place in its file and by the settings that were shown. When the file
  changed since, so that the place holds another connection, nothing is written:
  `It changed since you opened it. Open it again.`
- The answer of a runtime, a refresh or a search never closes a form or a panel, and never replaces what the user is
  typing.

### 5.4 Choosing variables and channels

- `Choose variables` of an OPC UA client, an ADS client, an OPC UA server or an ADS server, and `Choose channels` of
  an EtherCAT bus open the same window: a tree with a search field, a tick for each thing that the program uses, and
  `Save`. The text beside `Save` says what it will do, such as `Adds 7 variables, removes 1.`.
- What is used already is ticked, also when it lies in a group that is not open. Unticking it stops using it. Types
  that truST cannot read are shown and say so. A variable can be changed by the program only when the user says so.
- A large server is read as its groups are opened; the search then says that it knows only the groups that were read.
- The device is read from where the program runs: by its runtime, or by this computer for the Simulator and a stopped
  project of this computer.
- **`Save` writes the whole choice at once**, into the project of the runtime that uses the device and nowhere else
  (§5.9). What was ticked is added and what was unticked goes. A TwinCAT controller or an OPC UA server that is new is
  added together with it, so nothing is saved before the first `Save`. Such a device keeps at least one variable; to
  stop using it, it is removed.
- **An EtherCAT bus is added with a variable for each of its channels**, such as `EL1008_1_Channel_3` for the third
  channel of the terminal at place 1. A channel that the program has a variable for already, such as
  `Lamp AT %QX0.0 : BOOL;`, keeps that one and gets no second one, and the window names it. `Choose channels` in its
  panel then says which of them the program gets, and nothing else, and the panel says how many those are: `All 16`,
  `5 of 16` or `None`. Beside `Save` stands: `The bus still reads every input and switches every output. An output
  that the program does not use stays off.` The window calls a terminal `EL1008 · place 1` and its channels
  `Channel 1`, `Channel 2` and so on, as they are printed on it, and says after `Save`:
  `Added Channel 3 of EL1008 at place 1.` A bus that the search found brings its network port and its terminals into
  the form, in their order on the cable.
- **truST declares each chosen variable for the program** in a file that it keeps: `src/generated/opcua_client.st`,
  `src/generated/ads_generated.st`, or `src/generated/io_devices.st` for the channels of an EtherCAT bus, and offers
  `Show in the program`. A file of that name that truST did not write stays as it is; the variables then go into a
  file beside it, such as `opcua_client_devices.st`. A variable that the program still uses stays declared when it is
  unticked, and the window says so.
- **For a server of truST** the ticks are what others can read. Without a tick an ADS server publishes nothing, and an
  OPC UA server every variable, up to its limit. The window says which of them holds. Saving an OPC UA server without
  a tick, here or with `Add` in its form, asks first:
  `Nothing is chosen, so whoever may connect reads every variable of the program.` The button that goes on is
  `Allow all variables`.
- Every way in which a server can refuse has its own step in the same window:
    - it wants a **login**: user name and password, kept for this server only;
    - its **certificate** is not known yet: its fingerprint, and `Trust this server`;
    - it does not accept **truST's certificate** yet: its name and thumbprint, `Save the certificate`, what to do on
      the server, and `Read again`;
    - it offers no **security** that the settings ask for: which one, and `Settings`;
    - a TwinCAT controller has no **route** to the computer that runs the program, which is this computer for the
      Simulator and the runtime's own computer for any other:
      `The controller does not know the computer of the runtime Filling yet`, or
      `The controller does not know this computer yet`, with the address and the AMS Net ID of both. The controller's
      administrator signs in once, and truST creates the route with `Create route`. The login is sent once to that
      runtime's guarded `ads.route_add` (specification 11), which neither keeps nor repeats it. Where the route cannot
      be created from there, and on request, `Create it on the controller instead` shows the steps by hand.
- **A TwinCAT controller tells its AMS Net ID by itself.** When it does not, the form asks for it, with an example and
  where the controller shows it; until then that field stays under `More settings`. ADS has no encryption: before the
  first variables of a controller on another computer are saved, the window says so and goes on with
  `Continue without encryption`.
- An ADS connection asks for its port with the usual ones offered: 851 `PLC 1`, 852 `PLC 2`, 301 `I/O`, 501 `Motion`.
  A whole number from 1 to 65535 is a port.
- The variables of a PLC that cannot list its own, such as `Siemens S7` and `Rockwell Logix`, are typed in the form:
  the name for the program, the address or tag in the PLC, and the type. truST declares them in the same way.
- A variable of the program stands for one value of one device. Where the settings use one for a second, they say
  `The variable Level is used for two values. Choose another variable for one of them.`

### 5.5 Words and states

A state is one word beside a dot, or two. The colour says how it is, the word says what it is, and the colour never
stands alone. One table in Rust gives each state its word, its colour and its button, and every screen takes them from
there:

| Colour | Means |
|---|---|
| green | it works |
| yellow | somebody should look at it, or decide something |
| red | it failed, and does not work until somebody does something |
| grey | it is off, stopped, under way, or not known |

- A runtime reads one of these. The button is the one on its card, and it is always there. Where this window cannot do
  it, such as to stop a runtime on another computer that nothing here could start again, or may not do it with its
  access token, the button is grey, and the pointer and the panel say why:

| Word | Colour | Means | Button |
|---|---|---|---|
| `Running`, with the cycle time | green | its program runs | `Stop` |
| `Paused` | yellow | a debugger or a pause holds the program; its outputs keep their values | `Resume`; `Stop` while a debugger holds it, because only `Continue` there lets it go on, which the panel says (§6.1) |
| `Ready` | grey | the program is loaded and waits | `Start` |
| `Stopped` | grey | its program does not run | `Start` |
| `No program` | grey | it has none yet | `Download` |
| `Starting`, `Stopping`, `Restarting` | grey | it is under way | the one that was pressed, which cannot be pressed again |
| `Preparing compiler` | grey | the first start of a new truST version unpacks the compiler (specification 44 §4.6); the program starts after it, by itself | `Start`, which cannot be pressed again |
| `Fault` | red | the program stopped on an error | `Restart` |
| `Did not start` | red | the last start failed; the panel says why | the step that helps, else `Start` |
| `Port in use` | yellow | another program has a port that it needs | `Use a free port` |
| `Login required` | yellow | it asks for its access token, or refused the saved one | `Enter token` |
| `Not trusted yet` | yellow | this computer does not know its certificate | none on the card: `Trust this runtime` stands in the panel, beside the fingerprint that has to be compared first |
| `Not reachable` | yellow | nothing answers at its address; it is asked again by itself | none on the card; `Try again` in the panel |
| `No answer` | yellow | it did not answer in time; it is asked again by itself | none on the card; `Try again` in the panel |
| `Not connected` | grey | another runtime tells of it, or it announces itself, and nobody has added it | `Add` or `Enter address` |
| `Unknown` | grey | it answers, and does not say what its program does | none |

- Only a runtime whose own `status` says so runs; that it answers does not prove it, and another runtime's word for it
  does not either. A runtime whose picture cannot be read, because it is too large or refused, is still drawn from its
  `status`.
- A connection or a device reads one of these. Where something is wrong, its card says the reason in place of the
  word, such as `The device does not answer`; its panel offers the step that helps (§5.10):

| Word | Colour | Means |
|---|---|---|
| `Connected` | green | its runtime reports values or a session |
| `On` | green | a part of the runtime itself works: built-in I/O, or a server |
| `In use` | grey | the program runs with it, and its runtime does not say whether it answers, as a chip does not |
| `Connecting` | grey | the first try is under way |
| `No connection` | red, or yellow while the program goes on without it | it should be connected and is not |
| `Not connected`, `Off` | grey | its runtime does not run, or leaves it out (§5.9): a server reads `Off` then, a PLC `Not connected` |
| `Not active yet` | grey | it is saved, and the runtime uses it after a restart |
| `Not used yet` | grey | the program uses none of its values, so the runtime does not contact it |
| `Check settings` | red | one of its settings is wrong; the panel says which |
| `Warning` | yellow | it works, and reports something to look at |
| `Fault` | red | it reports an error of its own |
| `Login required` | yellow | it refused the login |
| `Runtime not reachable` | grey | nothing is known of it, because its runtime does not answer |
| `Turned off` | grey, and its card is pale | the user turned it off |
| `Switched off` | grey, and its card is pale | the program switched it off, with `Enable` of its block (specification 42 §4); the panel says so |
| `Closed` | grey | the program closed it |
| `Ready, no client yet`; `On, nobody found yet` | grey | a server that nobody reads yet; a mesh without a partner yet |
| `Rules set` | grey | what may connect from outside is set, and nothing connects now |
| `Not set up` | grey | settings that it needs are missing |
| `Not in this runtime's build` | grey | the runtime was built without this part |

- What a device said last no longer counts once its program has ended: beside a runtime that reads `Stopped` or `Ready`
  no device is connected, none has a fault, and none shows a value. A program that is paused or in fault keeps the last
  word of its devices, which shows what stopped it. One that is paused, also by a debugger, still has its devices, and
  its outputs keep their values: the devices of a chip, which gives no word of them, read `On` and `In use` then as while
  it runs, and a device that it does not have yet reads `Not active yet`. Beside a chip in fault they read `Off` and
  `Not connected`, because its program has ended. A server goes on with its runtime.
- It reads `Connected` only after its runtime reports values or a session. A device of a runtime that does not answer
  here, that only announces itself or that asks for its token reads `Runtime not reachable`, whatever another runtime
  says of it. The state of a device never colours its runtime or its computer green.
- A simulated plant reads `Running`, `Starting`, `Stopped`, `Not active yet`, `Turned off`, `Fault` or `No answer`
  (specification 47 §5.2).
- A computer reads `Reachable`, `Not reachable`, `Login required`, `Not trusted yet`, `No answer`, `No runtime yet`,
  `Not connected`, `Installing truST` or `Not installed`. An answering route is `Reachable`; `Connected` is kept for a
  session that the editor holds.
- This computer is headed `This computer`, another by the name that the user gave it with its address, else by its
  address; a chip by its model, with its address when the canvas reaches it over a network. A computer whose address
  is a port of this computer, forwarded from elsewhere, is never called `This computer`.
- **Each kind has one name**, the same on its line, its card, its small button, in the list and in the filter:
  `Modbus TCP`, `EtherCAT`, `CAN`, `Siemens S7`, `ADS`, `EtherNet/IP`, `OPC UA`, `MQTT`, `truST mesh`,
  `Simulated plant`, `TCP`, `UDP`, `Service`; `Pins`, `Analog`, `PWM`, `Counter`, `Simulated I/O`, `Loopback I/O`;
  `OPC UA server`, `ADS server`, `Web and HMI`, `TCP server`. The window that adds something names what the user has
  instead (§5.14).
- Where a panel lists things with their states, the name of each leads to it, in the colour of a link. The state
  beside it is no link, and keeps its dot and its colour.
- A saved change that the runtime does not use yet says so, with the step that brings it into use (§5.9).
- In a sentence a runtime is never its bare name, which reads as a thing or an activity:
  `The runtime Filling is stopped.`
- A sentence names up to six things. Of more it names the first five and says how many are left:
  `Oven, Press, Mixer, Dryer, Packer and 4 more`.
- **What says nothing is left out**: the name that a virtual machine or a mainboard maker puts in place of a board,
  such as `KVM` or `To be filled by O.E.M.`, and the address with which a computer reaches only itself, such as
  `127.0.0.1`.
- **A lost device reads the same for every protocol.** Rust decides which of six things happened, from the cause that
  the runtime names, else from the words of its driver or of its operating system. The card, the panel, the issues
  list and a program that the device stopped say it in one sentence:

  | What happened | Sentence | What to check |
  | --- | --- | --- |
  | Its name is unknown | `Nothing in the network has this name` | the spelling, or the IP address instead |
  | Nothing listens on its port | `<Device> refuses the connection` | that its server for this protocol is on, at this port |
  | It says nothing | `<Device> does not answer` | that it is on, its address, and its unit ID or a firewall in between |
  | No way leads to it | `<Device> cannot be reached` | the cable or the Wi-Fi, and that its address belongs to the runtime's network |
  | It hung up | `<Device> closed the connection` | whether it restarted, or serves no more connections |
  | The connection was cut | `The connection broke off` | the cable, the switches in between, and that the device stays on |

`<Device>` is `The PLC` for S7, `The controller` for ADS and EtherNet/IP, `The server` for an OPC UA client,
`The broker` for MQTT, `The other side` for a socket of the program, and `The device` for everything else. Its state
is `No connection`, in the warning tone while a driver reports that the program goes on without it. One line says what
to check and that the runtime tries it again by itself, unless the program stopped or opens the socket itself. The
runtime's exact words are the panel's row `Error message`. An answer is no loss: a refused password, a missing data
block or an address that the project does not allow keeps its own words.

An OPC UA server answers with a status code, which nobody has to know. So the card and the panel say what it means, in
the words of the window that chooses its variables (§5.4), and the panel has the button for it:

| What the server or truST refuses | Sentence | What helps |
| --- | --- | --- |
| The server does not know truST's certificate | `The server does not accept truST yet` | `Choose variables` |
| truST does not know the server's certificate, or it is another one than before | `The server is not trusted yet` | `Choose variables` |
| The user name or the password | `The server does not take the login` | `Settings` |
| The security that the settings ask for | `The server does not offer this security` | `Settings` |

### 5.6 One picture of many reports

Rust asks every runtime of the canvas at the same time and makes one picture of their answers and of the project's
files. No answer holds back the others.

- **Which runtimes are asked:** the Simulator, the managed runtimes of the project's `fleet.toml`, the addresses that
  the user added, the selected target, and the open project's own (§5.1). A runtime that announces itself on a
  computer of the canvas is drawn there without being asked for more than it announces, whether this computer hears it
  or a runtime of the canvas does. One that the canvas has already gets no second card, also while it does not answer.
  One on any other computer is not drawn: it stands on the shelf (§5.2), and a search from the runtime that hears it
  finds it too.
- **Identity.** A container is known by `(host_id, container_id)` and a runtime by
  `(host_id, optional container_id, runtime_id, optional instance)`. The instance tells apart runtimes of one host
  with one runtime ID (specification 34 ARCH-15): the stable ID that the runtime reports, else the address at which it
  was reached. That tuple scopes the runtime's endpoints and the mesh partners that it configures. Equal names,
  resource names, IDs or indexes under different owners never join two things, redirect a line or hide a state. IDs
  are encoded without loss; no truncated hash or folded case stands for one.
- These rules hold for topology schema versions 2, 3 and 4. A line of version 2 gets an ID of its own; those of
  versions 3 and 4 are scoped by their owner. The ends of a line are resolved each on its own; `source` can confirm an
  owner but not replace it. A reference with more than one possible owner draws no line, and everything else stays.
- **Merging** takes the highest schema version, joins hosts and runtimes by identity, and joins the runtimes that use
  a shared system. A host keeps the facts of the first report that names it; the project's own runtime and its files
  come first. A runtime that answers and is also seen by another one is one runtime.
- **The project's files and the running program.** The files describe the project's own runtime where it runs, on this
  computer, on another or on a chip, and the Simulator while it runs the project. A connection then carries both: what
  the files say, which the settings, the variables in the panel and every choice of them show, and what the program
  runs with. When they differ, the panel says `Saved, not in use yet`, with the sentence and the button of the table
  in §5.9, and nothing of a start that would not bring the change; a device that is in trouble with its earlier
  settings keeps its problem, and that sentence and that button come first there. What belongs to the computer of a
  run target may differ for good, and says nothing; a server that only the project has is not that runtime's (§5.9).
  When another program answers at the runtime, the files' connections are not drawn as its own. What a running runtime
  reports of its own files (specification 11, "Connections that wait for a restart") joins it in the same way, on
  every computer.
- **Which runtimes have the open project.** The Simulator while it runs the project or is the run target, the project's
  own runtime, and the runtimes elsewhere that the project is for. Beside another run target the stopped Simulator
  shows none of the project's devices: that one does. The project remembers the runtimes elsewhere by their address, in
  `[[runtimes]]` of its `.trust-runtime/devices.toml`, with the resource and the checksum of the program that each got
  last; after an `Online Change` a runtime goes by the name that it had, until its next start. One is remembered from
  its first `Download` or `Online Change` from here; a new runtime, which has no program, as soon as a device is added
  to it, and `Undo` of that device takes the note back too. A note that cannot be written is said with the message of
  what the user did, with the reason.
    - A remembered runtime has the project while it has no program, while it waits with exactly that program for its
      `Start`, and while it calls its resource by the name that it got or by the one that the project has now. One that
      does not answer has what it had when it last did.
    - One that calls its resource by another name runs another program, which somebody else put there. Its card then
      shows none of the project's devices. A truST before 0.49.0 goes by the name that its process started with, which
      says nothing about its program, so that the project's note decides.
    - A run target that the project does not remember, such as one that got its program from another computer, has the
      project while nothing says that it runs another program.
    - The files are drawn at every runtime that has the project. A connection that the runtime reports and the files
      hold is one there, whatever the runtime calls its resource: between its first `Download` and its `Start` it still
      goes by the name that it was installed with. While there is no such runtime, the files stand for the project's
      own.
    - A runtime that gives no picture of itself, as a chip does not, has the devices that came with its last `Download`
      from here, and none while it holds no program. The project remembers them beside the program: `devices` in
      `[[runtimes]]` holds a checksum of the settings of each, without its password. While the program runs, built-in
      I/O reads `On` there and a device on a network `In use`. A device that was added, changed or turned off since
      then says `Saved, not in use yet`, with `Download`.
    - A new runtime shows none of the project's devices before the first one is added to it or its first `Download`.
      Which runtime is the run target makes no difference to any of this, nor to where a change goes (§5.9).
- **A managed runtime is drawn once,** from its own project, whether it runs or not, also when another runtime reports
  it.
- A server of the OPC UA or the ADS client is the same server for as long as its name or its address is, whatever
  place its file gives it: one whose address was changed has a change that waits, and is no new server. One that the
  running program uses and that the files hold neither by its name nor by its address any more keeps a card of its own
  until the restart, and never lends its state to the one that took its place.
- **A state belongs to the connection that reported it.** A report of a connector is joined to the connection of the
  same runtime and protocol that it names: by its name, else by exactly the same address, with the unit of a Modbus
  device and the AMS Net ID and port of a TwinCAT controller, by the identity rules of specification 11 ("Connector
  status and discovery truth contract") and specification 42. A report that says neither belongs to the one connection
  that its runtime has of this protocol. A report that fits none, or more than one, belongs to none, and lends its
  state to none: each connection then shows what its runtime says of it. A connection that is turned off takes none. A
  report that cannot be understood is a fault of its connection, not a guess.
- A runtime that does not answer keeps its place, its name and its last known devices, marked as not reachable. Its
  place is the computer or the chip that it runs on, also when it is the run target and never answered yet. A
  computer that nothing answers from is `Not reachable` too; this computer never is. A runtime that refuses the login
  keeps its place too; nothing about its program is guessed.
- A project without a runtime shows the Simulator, stopped. The Simulator has the name `Simulator`, whatever its
  resource is called.
- A runtime that runs truST but does not know `fleet.topology` or `connectors.status`, as a chip or one with an older
  truST, is drawn with what its `status` says. That is no problem, and nothing on the canvas says that it is one.
- A runtime whose connection breaks off after its `status` stops or starts at that moment. The canvas keeps what it
  showed of the runtime's devices, and the next look says how the runtime is: that is no problem either. One that does
  not say in time how its devices are, or whose answer cannot be read, has a problem. It is said once, and by the name
  that the runtime has on the canvas.

### 5.7 Lines and signs

#### Lines

**A line says one thing: this runtime talks to what is at the other end, in the language that the word on the line
names** (owner, 23 December 2026, who asked what it means that MQTT and Modbus share a line; it meant nothing, so they
share none).

- **One line for each protocol of a runtime.** It goes from the runtime's card to the one device, or to the one group,
  that the runtime reaches over this protocol. A runtime that talks Modbus TCP and MQTT has two lines. What it shares
  with other runtimes stands apart from its own devices and has a line of its own, also for the same protocol.
- **Devices stand together in one group** when they have the same protocol and are used by the same runtimes, side by
  side or one under the other in one area, and the line leads to the group. Eight Modbus devices of one runtime are
  one line, one word and one group, not eight lines that say the same. A single device is no group. The terminals of
  an EtherCAT bus are a group, in their order on the cable.
- **Lines never run together.** No two lines share a piece, none branches, none ends on another, and none passes
  behind a card or a word. Where two have to cross, they cross at a right angle, and the crossing means nothing. A
  line goes straight down or clearly to the side, never in a small step that looks like a mistake.
- **Every line looks the same**: solid, equally thick, in one quiet grey, with rounded corners. None is dashed,
  coloured, crossed out, moving or an arrow. How a connection is stands on the card at its end.
- **Every line has its word**, just above the card or the group that it leads to: the protocol in small plain text, on
  the line, without a box. A lock beside it says that the connection is encrypted. Where one word stands for several
  connections, those to a group or those of several runtimes, it has the lock only when all of them are encrypted; the
  panel of each says how it is. Nothing else between the cards has text.
- **What several runtimes use** stands under all of them, once. Each runtime has a line of its own to it, for each
  protocol. The lines of one protocol arrive there side by side, under one word. A device that is reached over two
  protocols has a card of its own, outside of any group, with both words above it.
- **Two runtimes that exchange values** have a line between their cards, with its word: straight across when they are
  neighbours, under their row when others stand between them, and beside the cards when they stand in different rows.
  They are recognised by the address of the connection: the computer of the other runtime with the port where it
  serves this protocol, or its AMS Net ID. The other runtime then has no second card. Several connections of one
  protocol between the same two are one line. When one of them is lost, the runtime that needs it says so on its card,
  under its own state: `Packing values: No connection`.
- **What belongs to a runtime itself has no line**: its built-in inputs and outputs, and its servers, stand inside its
  card (§5.12). Only what is reached over a cable or a network has a card of its own.
- **That this window can ask another computer is no connection of the plant**, so no line shows it. The computer's
  panel has it as the row `Connection`: `Encrypted`, `Not encrypted` or `USB cable`, and `over a forwarded port` for
  one that comes from elsewhere.
- Only the line to what is chosen stands out, in the colour of everything that is chosen. Choosing a device that
  several runtimes use makes each line to it stand out; choosing one runtime's connection to it, in the panel or by
  its line, only that line. Choosing a line or its word opens the panel of its connection. A line to a group of
  several connections has no panel of its own: each device in the group has one.
- The other end is called by what it is: `MQTT broker`, `OPC UA server`, `ADS client`, the reported name where there
  is one, and `truST runtime` for a partner in the mesh that is not on the canvas. That one stands at the end of its
  line as a small card, like a device: this window does not know the runtime, only the connection to it.
- **One card for one device.** Two connections lead to one card when they reach the same device: the same address and
  port, for Modbus TCP also the same unit ID, because a gateway has several devices behind one address, and for a
  TwinCAT controller the same AMS Net ID, whatever the port. An address that only means something at the runtime's own
  computer, such as `127.0.0.1` or the port of an EtherCAT bus, is the same device only for the runtimes of that
  computer. Devices behind one address say which one they are: `192.168.1.50:502 · unit 2`. The panel of a card with
  several connections lists each of them, with its own state and settings.

Two runtimes of one computer, one with three protocols, and a broker that both use:

```text
  ┌───────────────────────────────────────────────────────────────────────────────────────────┐
  │ ▭  This computer                                                          + Add runtime   │
  │    Raspberry Pi 5 · Linux                                                                 │
  │  ┌─────────────────────────────────────┐          ┌─────────────────────────────────────┐ │
  │  │  Filling                            │          │  Packing                            │ │
  │  │  ● Running · 4.2 ms         [Stop]  │          │  ● Running · 10 ms          [Stop]  │ │
  │  │ ─────────────────────────────────── │          │ ─────────────────────────────────── │ │
  │  │            +  Add device            │          │            +  Add device            │ │
  │  └─────┬──────────────┬─────────────┬──┘          └─────┬──────────────────┬────────────┘ │
  └────────┼──────────────┼─────────────┼───────────────────┼──────────────────┼──────────────┘
           │              │             └────────┐          │                  │
       Modbus TCP     Siemens S7                 │   ┌──────┘              OPC UA
  ┌────────┴────────┐ ┌───┴────────┐             │   │               ┌───────┴────────┐
  │ ● 3 connected   │ │ Oven       │             │   │               │ Boiler house   │
  │ ┌─────────────┐ │ │ ● Connected│             │   │               │ ● Connected    │
  │ │ Level meter │ │ └────────────┘             │   │               └────────────────┘
  │ └─────────────┘ │                            │   │
  │ ┌─────────────┐ │                          🔒 MQTT
  │ │ Drive 1     │ │                       ┌────┴───┴──────┐
  │ └─────────────┘ │                       │ Plant broker  │
  │ ┌─────────────┐ │                       │ ● Connected   │
  │ │ Drive 2     │ │                       └───────────────┘
  │ └─────────────┘ │
  └─────────────────┘
```

#### Signs

Each sign has one meaning, on every screen:

| Sign | Means |
|---|---|
| frame with the symbol of a computer or a circuit board and a name in its head | one computer or chip, with the runtimes on it |
| large card in it, with the symbol of a processor | a truST runtime; it runs a program, wherever it is |
| large card in it, with a flask | the Simulator |
| place in it with a dashed edge | no runtime is there yet, or one is being installed |
| small card | one device, server or other system that a runtime reaches; its symbol is that of its kind |
| area around small cards, with a state in its head | a group: the devices of one protocol |
| quiet area with `Network ·` in its head | the computers of one network |
| line, with a word | §5.7, Lines |
| lock | this connection is encrypted |
| dot and word | the state (§5.5) |
| target beside a runtime's name | this is the run target: `Start` in the sidebar, `Live Values` and the HMI act on it (§5.1). It is there once the canvas has two runtimes |
| small button inside a runtime's card | a part of the runtime itself: its built-in I/O, or a server that lets others read it |
| number before a device's name | its place on the bus |
| yellow or red edge | this card needs attention; its words say why |
| blue edge, blue line | chosen; the panel shows it |
| pale | it takes no part now: it is turned off, or the search does not mean it |

The colour of a symbol belongs to its kind and says nothing about its state.

### 5.8 Servers, and clients with several connections

- A server of truST, such as OPC UA, ADS or the HMI, belongs to its runtime. Its panel says where it listens, who may
  connect, what it publishes and who is connected, or `Ready, no client yet`. A self-test does not count as a client.
  One that listens in every network of its computer says `Every address of its computer, port 4840` in place of
  `0.0.0.0`, which nobody can connect to. The OPC UA server does not report its clients yet, so its panel says nothing
  of them.
- An ADS server publishes the globals that were chosen, and its panel counts them, `2 of 2 published`, where a
  device's counts what was `received`. It names them as the program does: `TankLevel, PumpRunning`,
  `Every global variable` for the pattern `global.*`, or `None`. An OPC UA server publishes the variables whose names
  its patterns match, such as `TankLevel, Main.Speed`; without a pattern it is `Every variable, at most 128`
  (specification 11, "OPC UA server surface, security, and cold start").
- **A server, or the mesh, that could not start** says so at its own place, with what helps there and not at a
  partner: `The mesh does not run`, and
  `Another program uses its port. Choose another one in Settings, then restart the runtime.` Any other reason is given
  in the words of the runtime, with `Check its settings, then restart the runtime.`
- **Two runtimes of one computer** can both have a server, or take part in the mesh: a server that is added starts
  with its usual port, or with the next one that no other runtime of the same computer listens at, such as `4841`.
- Choosing the variables of a server, or the channels of a bus, changes that and nothing else of it (§5.4).
- An OPC UA login is required by default when a server of truST is added. A server that is reachable without a login,
  or that everybody in the network may write to, says so in its panel.
- A server that is on and lets nobody in, because no client is allowed yet, says so and what to set.
- Importing the variables of a TwinCAT controller turns the ADS client of the project on: `[runtime.ads]` with
  `config_path = "ads.toml"` and `worker_tick_interval_ms = 20`, after the question of §5.3 when other controllers of
  it are turned off. The import works for a stopped project too.
- One card stands for one server: each of an OPC UA, ADS, S7 or EtherNet/IP client's connections is a device of its
  own on the canvas, with its own state, settings and removal, although they stand in one file and are switched on and
  off together (§5.3).

### 5.9 Settings and saving

#### Editing project settings

Every setting that a truST reads from a file can be seen and changed here, without knowing the file (owner, 21
December 2026: "Every configurable TOML setting must be editable directly from the canvas").

Every runtime, device, server and chip has `Settings` beside its `Overview` in the panel. A computer that the user
added has them under `More`, because its name and its address are all that it has. Where the project that holds them
is not on this computer, they say so: `The project of the runtime Packing is not on this computer. Open its project to
change its settings.` The first section holds what is most often changed; the rest follows in sections that open on a
click. The line of a closed section says whether what it holds is on, then its first values, such as `Off`,
`On · 0.0.0.0:4840` or `1 safe output`. A search field finds a setting by its name, its meaning or its key. Each
setting has a name in plain words, one sentence under it that says what it does, its unit and its default. Names and
sentences are written by hand, one place in Rust for each, and a test refuses a setting without them. The long
description and the key in the file stand behind the info button. A setting has the same name everywhere: in the form
that adds a device, in its settings and in the messages. What turns a thing on is its first row and is called `On`.
What only few need stands under `More settings` at the end of its section. The same page always has the same rows in
the same order, whether the file names them or not, and an empty field shows its default in grey. A choice is a list,
a switch is a switch, and a list of entries is edited entry by entry. A setting that another one makes useless is
hidden or says why. Where a message or a button leads to a setting, the page opens at exactly that row and marks it.

| The settings of | hold | Storage |
|---|---|---|
| the project | language, build, libraries, tests, Rust programs | `trust-lsp.toml` or its recognised alias, and `trust.toml` |
| a runtime | program and tasks, control access, networking, services, storage, security | `runtime.toml` |
| this computer's managed runtimes | which runtimes it starts, and how | `fleet.toml` |
| a device on an I/O driver | address, registers, channels, what happens when it fails | `io.toml` |
| a connection of a client | server, security, login, variables | the configured path of `ads.toml`, `opcua_client.toml`, `s7.toml` or `enip.toml` |
| a simulated plant | model, connections to the program, start values | `simulation.toml` (specification 47) |
| the program's equipment | settings, dependencies, signals | `plant.toml` (specification 39 §10.4) |
| the display | start page, size, theme, languages, navigation, colours | `hmi/screen.toml` (specification 39 §15) |
| the keys for signed downloads | which keys a deployment accepts | the configured keyring, normally `security/deploy-keys.toml` |
| a package registry | visibility and access token | `registry.toml` at its root (specification 22) |
| the search and the canvas | what is looked for, ignored things, the canvas's computers (§5.2), the runtimes that the project is for (§5.6) | `.trust-runtime/devices.toml` |
| an attached chip | name, Wi-Fi, Ethernet, control access, Bluetooth, time, signed downloads, board | `device.toml` on that chip (specification 34 TARGET-02) |

- **`Save`** checks the whole file with the reader that uses it, and writes only what the user changed. Order,
  comments, spacing, line endings, unknown entries and the other form of a setting stay. A save without a change
  writes nothing and creates no file. A refused value stays in its field with the reason, and nothing is written.
- **When a change is used** is said after every save, by what really happens, with the button that brings it about
  (specification 34 STATE-08):

| What was changed | When it is used | Button |
|---|---|---|
| a device, a simulated plant, the cycle, the tasks, the watchdog, the retained and the safe values | the next time the program starts; for one that runs: `The runtime Filling keeps running with its current settings until you restart it.` | `Restart` |
| the same, for a runtime that runs a copy of the project; and for every runtime that VS Code did not start itself, what gives the program new variables, which has to be built again for that | `The runtime Packing gets a saved change with the next download.` | `Download` |
| what truST opens once, when it starts itself: the address and the access token of a runtime, its web pages and its display, its OPC UA and ADS servers, discovery, the mesh, the historian | with `Restart` for the Simulator and a runtime of this computer, because truST starts anew there. For any other: `The runtime Packing uses it when truST starts again on its computer. Restart that computer, or the program trust-runtime there.` | `Restart`, or none |
| the same, for a runtime that runs a copy of the project, when it was saved in the project here | only when it is changed on that computer too: `This belongs to the computer of the runtime Packing, so a download does not bring it. Change it there too, in its file runtime.toml.` | none |
| a chip's name, network and access token | after the chip restarts (below) | `Save and restart`, or `Restart` |
| the settings of the project and of the search | at once | none |

One save of a runtime's settings can hold changes of two rows. The message then says both, and names the part that its
button does not bring about: `The runtime Packing gets a saved change with the next download. What you changed under
Web and HMI belongs to its computer, so a download does not bring it. Change it there too, in its file runtime.toml.`
The form of a new device says beside its buttons, before it is added, when the device will be used. `Download` needs a
program that stands still (§6.1): while it runs, the button is grey and says
`Stop the program first. Online Change would not bring it.`

- A form closes when what it holds is saved. The canvas then selects what was saved, and the message stands in its
  panel. A refused save leaves the form open, with the reason in it.
- A save is refused, and the settings are read again, when the file or its item changed since they were shown. A draft
  that the user is typing is never replaced by a refresh.
- **Unsaved changes reach what they were made for, or nothing.** They are remembered with the text that they were made
  on. When the file changes meanwhile, a change stays while the connection, driver or entry that it was made in stays
  the same at the same place, and the user sees it on the new text before it is saved. Adding and removing an entry
  needs the whole list as it was. Otherwise the changes in that file are taken back, and the panel says so: `s7.toml
  changed while you were editing, and what you edited has another place in it now. Your changes were taken back. This
  is what it says now.` The same holds for another package registry and for another chip at the same address.
- A password, token or key never leaves Rust for the page: a stored one shows as set, stays as it is when it is not
  touched, and can be removed. A form shows it as `Saved. Type a new one to replace it.`, also for a runtime on
  another computer. It stays only while the address and the user that it belongs to stay the same: another server
  never gets a stored password. A secret is never sent to another computer without encryption, unless the user agrees
  to that at a `Download` (§6.1). The password of the display is stored as a hash. An address that holds a login is
  shown without it. Where the report of a runtime does not tell whether a secret is set, as for the mesh, its panel
  says nothing of it.
- A file with a mistake is shown at the item it belongs to: `runtime.toml has a mistake in line 12`, with `Open file`.
  What can still be read is still drawn, and nothing is written into the broken file. A mistake that belongs to no
  single device stands on the card of the runtime, and is a fault in the list of issues and in the count (§5.11). The
  card's next step then leads to the line or to the setting that is wrong, because a start would fail. The reason is a
  sentence about the setting by its name: `Cycle time must be a whole number, not "fast".` In the settings it also
  stands beneath that setting, until the setting is right. It does not hold up a change to another file of the
  project.
- **A chip's settings** are read from the chip and written to it, checked against the schema that it is built from.
  The write goes to the same chip, over the same connection, on which its identity, its stored revision and its state
  were just checked. A chip takes new settings only while its program is stopped, and uses them after it restarts
  (specification 34 TARGET-02):
    - While its program runs, the button is `Save and restart`, for Ctrl+S and Cmd+S too. It asks first, and names the
      chip by its address and every runtime on it: `The ESP32-C6 at /dev/ttyACM1 restarts to use the new settings. The
      program of the runtime Conveyor node stops for about 5 seconds and then starts again.` Afterwards the panel says
      `The chip restarts now and uses your changes in a few seconds.` When a part of it fails, the panel says which
      part was done.
    - While its program is stopped, the button is `Save`. It restarts nothing:
      `The chip uses a saved change after it restarts.` `Restart` beside it asks first, because a chip that restarts
      also starts its program.

    A chip is never stopped or restarted without its question. When the change could cut the connection over which it
    is made, the question says so. Without a change nothing is asked and nothing is sent. The chip's stored passwords
    stay on it. A new Wi-Fi password or access token goes to a chip over the USB cable only, because its network
    connection is not encrypted. Without an access token a chip answers over the cable only, and the setting says so.
- Which settings exist, their names, defaults, limits and texts come from Rust, from the readers' own schemas; a test
  walks the readers and fails for a setting that the canvas does not offer (§5.16).

#### Ownership and actions

- **Where a change goes.** Every device belongs to one runtime, and every action names it. The project in the toolbar
  decides which project the page shows, and nothing more. A change goes to the project of the runtime that owns the
  device, whatever the run target or the open file is:
    - **Its project is on this computer**, as for the Simulator, for a runtime of this computer, for one that got its
      program from here (§5.6), and for a new one, whose first program comes from here: the change goes into the files
      of that project. A runtime that runs a copy of the project, on another computer or on a chip, gets it with the
      next `Download`. A changed setting that leaves the
      variables of the program as they are, such as the address of a Modbus device, is also stored there at once when
      that runtime answers and can store it, which a chip cannot. `Restart` is then enough; the message says which of
      the two it is.
    - **Its project is not on this computer**: the runtime itself writes the change into its own files (`comm.apply`,
      specification 11), and the panel says so. What only the project holds cannot be changed from here, which is the
      program, with the variables that truST declares in it, and the runtime's own settings: `The project of the
      runtime Packing is not on this computer. Open its project to change its settings.`
- **`Download` brings what the program needs**, as CODESYS and TwinCAT do: the program, its tasks and safety settings,
  its devices on I/O drivers, the settings of its clients, which are Siemens, Rockwell and TwinCAT controllers and OPC
  UA servers, and the addresses that the program may reach (`[runtime.sockets]`). The runtime then has the devices of
  the project and no others. What belongs to the computer stays there: the address and the access token, the
  certificates, the web pages, the mesh. A simulated plant stays here, and the settings of a runtime that runs a copy
  leave it out. What could not be brought is named in the answer of the `Download`, with the reason and the step that
  helps.
- **What a runtime does not have stays on offer and says why** (§5.2). The Simulator runs the clients of the project
  and none of its servers. A chip has no servers, and another computer has its own: no `Download` brings one there. A
  server of the project that its runtime leaves out so is not on the runtime's card. Its panel lists it as `Off` and
  says why, such as `The truST on a chip has no web pages. Choose a runtime on a computer.` A chip reaches no Siemens,
  Rockwell or TwinCAT controller and no OPC UA server either. Such a device of the project stays on the canvas, reads
  `Not connected` and says the same.
- What the program must allow is offered where it is missing. An address that `[runtime.sockets]` does not list yet
  reads `<address> is not allowed yet`, with `Allow`, which writes it into the project of the runtime. A runtime that
  answers takes it at once, and a copy of the project keeps it with the next `Download`. Adding, changing or removing
  a device keeps that list in step, and never removes an entry that somebody else needs.

### 5.10 What went wrong, and what to do

- A problem stands where it belongs: on the card in one or two words, in the panel as one sentence with what to check
  and the step that helps, once in the issues, and nowhere else. One problem is never told twice in different words.
- **The next step has one place on the card**, beside the state, and one in the panel, its first button. It is the
  token or address that is missing, the port to free, the line of the program to correct, the start, or the first
  download.
- **What a runtime says when something is wrong:**

| What happened | Sentence | What it adds | Button |
|---|---|---|---|
| Nothing answers | `Nothing answers at 192.168.0.20:9901` | when it last answered, what to check, and that it is asked again by itself | `Try again` |
| No answer in time | `It did not answer in time` | `It is asked again by itself.` | `Try again` |
| It wants its token | `This runtime asks for its access token` | what the token is and where it stands (below) | `Enter token`; `Install truST` at a chip on the cable |
| The saved token is wrong | `The saved access token does not fit this runtime` | the same | the same |
| New certificate | `This computer has not met this runtime before` | the fingerprint, and what trusting it means | `Trust this runtime` |
| Another certificate | `This runtime shows another certificate than before` | that it was set up again, or that another computer answers there; the fingerprint | `Trust this runtime` |
| The program failed | `The program stopped on a fault` | why, in the words of the runtime, a chip's too: `The installed application uses the loopback driver, which the C6 does not carry out` | `Restart`, `Show log` |
| A port is taken | `Port 9900 is in use` | that another program uses it, perhaps a runtime of another project | `Use a free port`, `Start` |
| The program has an error | `Your program has an error` | the file, the line and the message | `Open file`, `Start` |
| A setting is wrong | `runtime.toml has a mistake in line 12` | the reason, about the setting by its name | `Open file`, or the setting itself |
| The Simulator ended at once | `The Simulator ended while it started. Its log says why.` | | `Start`, `Show log` |
| Any other start that failed | `It did not start` | the words of what failed | `Start`, `Show log` |

- **The access token is explained where it is asked for:** `An access token is the password of a runtime. It stands on
  the device that the runtime runs on: in runtime.toml, as auth_token. VS Code keeps it safe on this computer.` For a
  chip it says instead that the token stands in the chip's `device.toml`, and what to do when it is lost. Over the
  cable: `When it is lost, install truST again. The chip then forgets what it has stored, its token too.` Over the
  network: connect the chip with a USB cable and install truST again with `Forget what the chip has stored`, under
  `More settings`.
- A start that fails keeps the picture. A failure is never guessed from a word in a text: the start names its kind,
  such as `missing_binary`, `port_conflict`, `workspace_permission` or `failed_spawn`, and the kind decides which step
  is offered. The time limit of a start does not count the installation of the compiler (specification 44 §4.6). A
  failed start opens no dialog beside it: the launch carries `simulatorLaunchId`, and its refusal `showUser: false`.
- **The Simulator runs as soon as its first answer says so**: every `Start` is done with it, and the card says
  `Running`. It is watched for 2.5 s more, and nothing waits for that (owner, 23 December 2026). One whose session
  ends in that time did not start. One that the user stops in that time has not failed.
- **A device that stops the program is named**:
  `Filling pump does not answer. The program is set to stop when that happens.`, or `The connection to Filling pump
  broke off.` in its place. Whether it stops is the device's setting `When it fails`.
- **A device that recovers says so by its card alone.** The runtime tries it again by itself, the word turns to
  `Connected`, and the problem is gone from the panel, the issues and the count. No button has to be pressed. Where
  trying again cannot help, such as an EtherCAT bus whose terminals are not the ones of the project, the panel says
  what to correct and offers `Restart`.
- A problem that the device itself reports, such as an exception of a Modbus device, is told in its words, with where
  to go on: `The device reports this itself. Its manual says what to do.`
- A refused login or token leads to the field for it, at the runtime or device that refused it, and nowhere else.
- A status that could not be read is `No answer`, never `Stopped`.
- A result belongs to the pane where the action was started. A result that comes later, of an installation or a slow
  start, comes there too, once. A message goes when its state has come, when the user goes on, or when the pane is
  closed; an old error never stands beside a new form.
- **A message never covers the canvas.** Without a pane of its own, a good result stands in the strip at the bottom
  for a few seconds, and a failure in a row above that strip until the user closes it.

### 5.11 The canvas

```text
┌────────────────────────────────────────────────────────────────────────────────────────────────────┐
│ [line1 ⌄]  [⌕ Find a device, connection, …  /]  [≡]  [Topology|List]  [Search for devices]  [+ Add]│
├─────────────────────────────────────────────────────────────────┬──────────────────────────────────┤
│  ┌──────────────────────────────────────────────────────┐   [+] │ [▦]  Level meter              ×  │
│  │ ▭  This computer                     + Add runtime   │   [−] │      Modbus TCP                  │
│  │    Raspberry Pi 5 · Linux                            │   [⤢] │  ● No connection                 │
│  │  ┌───────────────────────┐ ┌───────────────────────┐ │   [⟲] │ ┌──────────────────────────────┐ │
│  │  │ ⚗  Simulator          │ │ ▣  Filling            │ │       │ │ The device does not answer   │ │
│  │  │ ○ Stopped     [Start] │ │ ● Running      [Stop] │ │       │ │ Check that it is on, …       │ │
│  │  │ ───────────────────── │ │ ───────────────────── │ │       │ │ [Test]                       │ │
│  │  │     + Add device      │ │     + Add device      │ │       │ └──────────────────────────────┘ │
│  │  └───────────────────────┘ └───────────┬───────────┘ │       │ [Settings]                       │
│  └────────────────────────────────────────┼─────────────┘       │  Runtime               Filling   │
│                                      Modbus TCP                 │  …                               │
│                               ┌───────────┴───────────┐         │  More                            │
│                               │ Level meter           │         │  Turn off                        │
│                               │ ● The device does …   │         │  Remove from the project         │
│                               └───────────────────────┘         │                                  │
├─────────────────────────────────────────────────────────────────┤                                  │
│ Found around this computer · 3 new      [Search again] [Options]│                                  │
│ [ESP32-C6 …  Install truST]  [Press line …  Add]  [Meter …  Add]│                                  │
├─────────────────────────────────────────────────────────────────┴──────────────────────────────────┤
│ ● 1 of 2 runtimes running    ● 1 problem                       The device Level meter was added.   │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **The toolbar** holds, from the left: the project, as a field that shows the chosen one; the search field
  `Find a device, connection, signal or issue`; the filter; `Topology` and `List`; `Search for devices`; `Add`. In a
  narrow window, such as beside a second editor, it takes another line, and nothing of it is hidden or cut.
- **The canvas** is the picture of the plant. At its right edge stand `Zoom in`, `Zoom out`, `Show everything` and,
  once the user moved something, `Tidy up`, which puts everything back in its place.
- **The panel** at the right shows the chosen item, a form, the settings, the issues or the options of the search: one
  at a time. It opens when something is chosen and closes with `×` or `Escape`.
- **The shelf** (§5.2) lies under the canvas while something is found or searched for. It never lies over a card.
- **The strip at the bottom** holds the count of runtimes that run, the count of problems, which opens the list of
  issues, and the last result (§5.10).
- **A button that changes something turns until the canvas shows what came of it.** Until then no other button on that
  card or in its panel can be pressed. The result is said together with a picture that was read after it, so that
  `Downloaded. Start runs it.` never stands beside the state from before, and nobody who follows that sentence at once
  is refused because the canvas was behind (§6.1). The states that are asked for have numbers: `trust-lsp.devicesView`
  says which one is the newest and which one it shows, and the first picture that was read after the action ends the
  wait, whatever is asked meanwhile. What only opens, shows or copies something waits for no picture.
- The project in the toolbar lists the truST projects of the workspace and opens the settings of the project. The
  chosen project decides which configuration, managed runtimes and devices the page shows, so that they never come
  from different folders; where a save goes says §5.9. A project is a folder with a `runtime.toml`: a workspace folder
  or a direct subfolder of one, but not the folder of a managed runtime of a listed project.
- **Without an open project** the canvas says what is missing in place of the plant:
  `Open a project to see its runtimes and devices.`, with `Create project` and `Open folder`, which are the steps that
  truST and VS Code have for it.
- **One frame for each computer and chip, one card for each runtime in it, and one for each device, server and system
  that a runtime reaches** (§5.2). A runtime never stands without the frame of its computer. The devices stand under
  their runtime, outside of the frame, in the order of their protocols, each protocol at the end of its own line
  (§5.7). The computers of one network share a quiet area with its name (`Network · 192.168.10.0/24`, from the address
  and prefix that a runtime reports, else `/24`) when it holds two or more of them. This computer stands outside of
  it: its frame says `This computer`, whatever networks it is in.
- **`Add runtime` stands in the head of every computer's frame, and `Add device` is the last row of every runtime's
  card** (owner, 23 December 2026), always there and always with these words, whatever the state is. A frame that goes
  on in a second row of the canvas has its head there again, with the button. `Add` in the toolbar offers everything.
  The canvas has no mode in which it is edited.
- **Names of 50 characters fit everywhere.** A name takes up to two lines, in the head of a computer's frame up to
  three, and breaks after `_`, `-` and `.`; what is longer ends in `…`, and the pointer shows all of it. A name never
  widens a card, a frame, a button or the window.
- **The picture fits itself until the user moves it.** The canvas then shows the whole plant while every name stays
  readable, also when the panel or the shelf takes a part of the window; from far away a card shows its name and its
  state only. Once the user has zoomed or moved the picture, it stays as it is, and only a chosen item that would lie
  under the panel or outside is brought into view. A click moves nothing. `Show everything` lets it fit itself again.
- The user's own zoom, places and unfolded groups are kept with the project. A computer is dragged by its head, with
  everything in it. A runtime's card and a group of devices can be dragged too. What belongs to them, and the lines,
  follow. Another computer never moves because of that.
- **Many devices.** A group says in its head how many of its devices are connected and how many have a problem, and
  folds on a click. More than 12 start folded: one card with the count and the worst state. When the plant is too
  large for the window, the canvas shows it from its first runtime down.
- `Tab` reaches every item, the arrow keys go from card to card, `Enter` opens its panel, `Escape` closes what is
  open, `/` goes to the search. A right click on a card opens a menu with what its panel offers; at a runtime also
  `Add device` and `Set as run target` (§5.1). The keyboard opens the same menu. The page takes its colours from the
  shared `--trust-*` names, follows VS Code's dark, light and high-contrast themes and the system's wish for less
  motion, and is readable at 100 % in a window of 1280 × 800 with the panel open.
- **In half a window** the panel takes the place of the canvas, with a way back, and the window that adds something
  shows its list first, and in its place the form of what was chosen, with `Back`.
- Until the first answer the page shows its frame and that it is loading. A page that cannot be drawn says so and
  offers `Try again`.

### 5.12 Runtimes, computers and chips

Every computer and every chip is a frame, and every runtime on it stands in that frame (§5.2). Every runtime is drawn
and handled the same way, whether it is the Simulator, a runtime that this computer runs, one on another computer, or
the firmware of a chip (specification 34 ARCH-11 and ARCH-14).

```text
┌──────────────────────────────────────────────┐
│ ▭  Packaging cell             + Add runtime  │   symbol, name; the button is always there
│    192.168.10.20 · Raspberry Pi 5            │   its address, its board and its system
│  ┌────────────────────────────────────────┐  │
│  │ [▣]  Filling and capping of the        │  │   symbol, name in at most two lines
│  │      small glass bottles               │  │
│  │                                        │  │
│  │ (● Running · 4.2 ms)          [ Stop ] │  │   state, and the next step
│  │                                        │  │
│  │ Built-in I/O                           │  │   what belongs to the runtime itself
│  │ [Pins] [Analog]                        │  │
│  │ Lets others read it                    │  │
│  │ [OPC UA server] [Web and HMI ●]        │  │   a dot only when something is wrong
│  │ ────────────────────────────────────── │  │
│  │              +  Add device             │  │   always there
│  └──────┬────────────────────┬────────────┘  │
└─────────┼────────────────────┼───────────────┘
```

- **The head of a computer's frame** has its symbol, its name, and under it in small text its address, its board in
  few words, such as `Raspberry Pi 5`, and its system. It never cuts the name for them, and leaves the system out
  whole where it does not fit; the panel has everything. A chip has its model as the board, and `Chip` when its name
  says the model already. A chip on the cable says `USB cable` in place of the address. An address that the name says
  already is not said twice, and a runtime's card does not repeat it: the runtime's own address, with its port, is in
  its panel and in the list. `Add runtime` stands at the right (§5.2). A click on the head opens the panel of the
  computer.
- **A chip is a chip before it lets anybody in.** Only a chip answers over a USB cable, and the numbers of its plug say
  which one it is; `Chip` is its model where they do not. One that does not answer now, or asks for its token, stays
  what it said when it last answered. Its frame, its symbol and its texts are never those of a computer.
- **A computer without a runtime** has an empty place with a dashed edge in its frame: `No runtime yet`, with
  `Add one to run a program here.` `Add runtime` in its head is then the main button.
- **While truST is being installed**, on an empty computer or beside the runtimes of one, the same place says
  `Installing truST` with each step. After a failure it says `Not installed`, why, and has `Try again`. The panel has
  the whole reason, and `Close` there takes the message away; a chip has `Remove from the canvas` for that, because
  nothing else of it is there. On a chip that has a runtime already, that runtime's card says how the installation
  goes, and `truST was not installed` when it failed, because it is what truST puts there anew. On a Windows computer
  or a Mac trying again changes nothing, so that `Open the guide` stands in place of `Try again` (§5.2).
- **What only the computer can say**, such as that nobody knows how to reach it, stands in the empty place too. When a
  computer has runtimes, each of them says how it is, and the canvas says nothing else of the computer than how an
  installation goes. Its panel always has its own state.
- A runtime has the same symbol and the same card wherever it runs; only the Simulator has a symbol of its own,
  because it is no PLC. The card shows its name, its state with the cycle time while it runs, and the next step beside
  the state (§5.5); where it runs says the frame around it. Under the state it says what is wrong where no other card
  can: a mistake in a file of its project (§5.9), or a lost connection to another runtime (§5.7). The Simulator says
  under its name whether it reaches real devices, and a runtime in a container the container's name. The run target
  has its sign beside the name (§5.7). The place of the next step is always kept, so that nothing moves when the state
  changes. A step that needs an answer or something typed opens the panel with it.
- **What belongs to the runtime itself stands inside its card** as small buttons, without a line. `Built-in I/O` is
  the inputs and outputs of the board or chip that it runs on: pins, analog, PWM and counters, and the simulated ones,
  which have no hardware (owner, 23 December 2026). `Lets others read it` is its servers and services that are on in
  the project, also while the runtime is stopped: what the user adds is there at once, and the card keeps its height
  when the program starts and stops. One that is turned off stands in the panel only, and so does one that its
  runtime leaves out (§5.9). A button has a dot only when something is wrong with it, and opens the panel of what it names.
- Its panel shows, in this order:
    1. its symbol, its name, what it is, and its state;
    2. a sentence that says what the state means, or the problem with its step (§5.10);
    3. the main actions, as the controller bar decides them (§6.1): `Start` or `Stop`, `Live Values`, `Download` or
       `Online Change`, `Debug`. One that is not possible now says why;
    4. the cycle time with the longest one, how long it is up with its faults, of which a program that stands in
       fault has at least one, and its truST version;
    5. where it runs, by the name of its frame, its address, and what this connection may not do, unless it may do
       everything;
    6. `Built-in I/O` and `Lets others read it`, with the state of each;
    7. `More`: `Open program` of a runtime that this computer runs from a folder of its own (§5.2), `Set as run
       target`, `Restart`, `Identify`, `Connect` or `Disconnect`, `Update truST`, `Show log`, `Network and name` of a
       chip, `Remove from the canvas`. Each entry has one line that says what it does. `Open program` opens the
       `main.st` of the runtime's `src` folder, else the first source there by name.
- `Restart` is a `Stop` and a `Start` in one, also after a fault, so that the program starts with the saved settings
  and opens every device anew. It asks first and says so: `Its program stops and starts again with the saved settings.
  truST sets every output that has a safe value to it, and does not switch the others. RETAIN variables keep their
  values.` A runtime that saves no RETAIN values says instead that every variable gets its initial value, and one that
  this computer does not run says `RETAIN variables keep their values where the runtime saves them.`, because nobody
  here knows it. When a device does not confirm its safe values, the program does not start again, and the fault names
  the device. The Simulator starts anew each time and says so; it also asks before it leaves another project that it
  runs.
- `Remove from the canvas` changes nothing on the runtime. A managed runtime is not removed from here.
- `Identify` makes the runtime blink its identify output for ten seconds (specification 11, "Identify"). It needs the
  Operator role and a runtime that answers. A runtime without that output answers what to set.
- A runtime without a program reads `No program`. Its first step is `Download` (§6.1).
- A runtime of another truST version says which side to update (specification 34 TARGET-05). `Update truST` under
  `More` updates an older one: a chip by the form that installs truST on it (§5.2), another Linux computer over SSH,
  for which VS Code asks who signs in. It asks first and says that every program there stops and has to be downloaded
  again, because a program belongs to the release that built it. A chip that the canvas reaches over its network has
  to be on this computer's USB for it: the chip there is asked which one it is, and another one is never written.
- **A computer's panel** shows its address, how it is reached, its system, board, temperature, up time and load as far
  as a runtime reports them, and its runtimes with their states. Its actions are `Add runtime`, `Settings` for its
  name and address, and `Remove from the canvas`. A chip's shows the same as far as the chip reports it, with its
  model as the board. What the chip keeps of its own, its name and its network, is in `Network and name` beside the
  `Settings` of its project.

### 5.13 Devices, systems and connections

```text
┌────────────────────────────┐      ┌────────────────────────────┐      ┌────────────────────────────┐
│ [▤]  Level meter           │      │ [▤]  Level meter           │      │ [◎] (1)  EL1008            │
│      192.168.1.50:502      │      │      192.168.1.50:502      │      │      8 digital inputs      │
│      ● Connected           │      │      ● The device does     │      │      ● Connected           │
└────────────────────────────┘      │        not answer          │      └────────────────────────────┘
        it works                    └────────────────────────────┘          its place on the bus
                                       it does not, and why
```

- A device's card shows its name, its address and its state, or the reason in place of the state (§5.5). A device
  without a name is called by what it is, such as `Modbus device`, and by its address too where a text is about
  another one: `Modbus device at 192.168.1.50:502`.
- Its panel shows, in this order:
    1. its symbol, its name, its kind, and its state;
    2. what it is waiting for, or the problem with its step (§5.10);
    3. the main actions: `Settings`; `Test`, where there is one (§5.14); and `Choose variables` or `Choose channels`,
       where there is something to choose (§5.4). While its runtime is stopped `Start` stands before them, and at a
       device that is turned off `Turn on`;
    4. how many of its values arrive, when it was last heard, and how fast it answers;
    5. the runtime that it belongs to, its address, its login and its security;
    6. `Live values`: those that the device itself exchanges with the program, as far as its runtime reports them, and
       never those of another device;
    7. `Settings`: the few that matter most, in plain words;
    8. `More`: `Turn off`, `Remove from the project`.
- **How a program gets its values** is said in the panel: the variables that truST declared, each with what it is on
  the device, such as `Level: holding register 0`. For a device with addresses only it names the first one to read and
  the first one to write, such as `%IW0` and `%QW0`. While the program uses none of them the panel says
  `Your program does not use it yet`. One whose variables have to be chosen reads `No variables chosen yet`, with
  `Choose variables` or, where they are typed by hand, `Settings` at that list.
- **A device that several runtimes use** is one card, with a line from each of them. It has the name and the address
  that it has with one runtime, and the state that says most: what is wrong with one of them, else that it is
  connected. It reads `Connected` only while every runtime that runs and uses it reaches it. Its panel names them all,
  each with the state of its own connection, because one can work while another does not. The name of each leads to
  its connection, which has its own settings and its own `Remove from the project`.
- **Connections of the program.** A Rust service with a token of the runtime (specification 11 §6.8.1a) is a client of
  the runtime with the age of its last heartbeat. A socket block of the program (specification 49 §9) is a
  `TCP client`, `TCP server` or `UDP socket` with the name of its instance, and the state of its link. Devices that
  several blocks speak to, such as a PLC over EtherNet/IP or S7, are one card. They have nothing to set, because the
  program sets them up; what they show is their link, partner, counters, last error, its cause and what to check, in
  the words of specification 49 §7.
- **`Activity`** of such a connection shows what happened to it in sentences, such as `Connected to 10.0.0.5:44818` or
  `Closed by the program after 45 s`, and what it sent and received, oldest first: the time in UTC, the direction, the
  length, the bytes and their text. It reads what the runtime keeps (specification 49 §8 item 3) when it opens and on
  `Refresh`, and says when older pieces are gone. `Save capture…` writes a pcapng file, which Wireshark opens, where
  the user says.
- **`Test`** of such a connection checks the link step by step on the runtime (specification 49 §8 item 4). Each step
  is one short line with a tick or a cross, such as `Network reachable` or `Port not open`; then comes the cause in
  one sentence.
- **The terminals of an EtherCAT bus** stand in their order on the cable, each with its channels. A terminal has the
  state of its bus, which its runtime reports as one: the head of the group says it, and a lost bus is one problem,
  not one for each terminal. A bus on the port `Without hardware` says so on its group, in its panel and in the list:
  `Simulated, not real hardware`. The number on a terminal's card, the row `Place` in its panel, the setting `Place`
  and the message of the runtime are one number: its place on the bus, counted from 0. It is said once: a name that
  the runtime ends with that place, such as `EL1008 (slot 1)`, is shown without it. A terminal is called
  `EtherCAT device`. truST knows the coupler EK1100 and the digital terminals EL1… and EL2… (specification 11 §6.5);
  another module is shown by its name and place, and says that truST cannot use it. When the terminals on the cable
  are not the ones of the project, the bus is a fault: its panel says what the project expects and what is there, as
  `The bus has EK1100 and EL1018, and the project expects EK1100 and EL1008.` A terminal that drops out while the bus
  runs is named: `EL1008 does not answer`, or `EL1008 exchanges no values any more` when it left its state
  Operational, with `It is at place 1 of the bus. Check that it has power and that it sits firmly beside the one
  before it. Then restart the runtime.`
- A simulated plant is a card at its runtime, with a line like any device (specification 47). Its `Settings` open its
  window: the model, what it takes from and gives to the program, and a preview. `Open in Control Studio` leads on.
- The HMI Builder opens this page to choose the signals of a piece of equipment; the panel then holds that choice, and
  returns to the builder.

### 5.14 Adding, searching, issues and the list

#### Adding

```text
┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
│ Add                                              [⌕ Find, such as Modbus or Siemens]         ×  │
├───────────────────────────────────────────────────────────────┬─────────────────────────────────┤
│ Controller                                                    │ [▤] Modbus TCP                  │
│ [truST runtime                ]                               │ Read and write the registers of │
│ It runs your program.                                         │ a Modbus TCP device.            │
│                                                               │                                 │
│ Devices                                                       │ Runtime          [Filling    ⌄] │
│ [Modbus TCP       ] [EtherCAT         ] [CAN              ]   │ Address *        [192.168.1.50 ]│
│ [Siemens S7       ] [Beckhoff TwinCAT ] [Rockwell Logix   ]   │ Unit ID          [1            ]│
│ [OPC UA server    ] [MQTT broker      ] [Your own protocol]   │ The program reads               │
│                                                               │ [Level   ] [Holding ⌄][0][INT ⌄]│
│ Built-in I/O                                                  │ [+ Add]                         │
│ [Pins] [Analog] [PWM] [Counter]                               │ The program writes              │
│ Without hardware                                              │ Nothing          [+ Add]        │
│ [Simulated plant] [Simulated I/O] [Loopback I/O]              │ ▸ More settings                 │
│ Let others read this runtime                                  │                                 │
│ [SCADA or HMI] [TwinCAT PLC] [Other truST runtimes]           │     [Test]  [Cancel]   [ Add ]  │
└───────────────────────────────────────────────────────────────┴─────────────────────────────────┘
```

- `Add` opens one window: what was found and is not yet on the canvas, then `truST runtime`, then the kinds of things,
  grouped by what the user has in mind and **named after what the user has**, as printed on it or as its maker sells
  it. A search field filters all of it. Choosing one shows its short form beside the list. Opened by `Add device` of a
  runtime, the window offers what goes there, and that runtime is filled in.
- **A form asks only what cannot be known.** Everything else has a default and stands under `More settings`. The
  kinds, groups, fields, defaults, help and rules come from the communication catalog of the runtime (specification
  11, `comm.schema`), so that a form only asks what that runtime takes. A kind that it does not have stays in the
  window and says why (§5.2). A field that depends on another shows only when it applies. Each field has its name in
  plain words and one sentence of help under it; one that has to be filled in is marked with `*`.

| Entry | The form asks | The program uses it by |
|---|---|---|
| `Modbus TCP` | address, unit ID (1), the values that the program reads and writes: a name, the kind, the register, the type | variables that truST declares |
| `EtherCAT` | the network port, from the ports of that computer; the terminals, in their order on the cable | variables that truST declares, one for each channel |
| `CAN` | the interface, from those of that computer; the bit rate; the messages to receive and to send | addresses |
| `Siemens S7` | name, address, slot (1), the variables | variables that truST declares |
| `Beckhoff TwinCAT` | address, and the AMS Net ID when the controller does not tell it; then `Choose variables` | variables that truST declares |
| `Rockwell Logix` | name, address, the variables | variables that truST declares |
| `OPC UA server` | address; then `Choose variables` | variables that truST declares |
| `MQTT broker` | address, the topic to read and the topic to write, the login, the encryption with its CA certificate | addresses: the topics carry the program's inputs and outputs as they are. Single values as variables: its `Settings` |
| `Pins`, `Analog`, `PWM`, `Counter` | which pins or lines, and for what | addresses |
| `Simulated plant` | the model, what it takes from the program and gives back | the variables that were chosen |
| `Simulated I/O`, `Loopback I/O` | nothing | addresses |
| `SCADA or HMI` | where it listens, the login, what may be read | nothing: others read the program |
| `TwinCAT PLC` | where it listens, who may connect, what may be read and written | nothing: others read the program |
| `Other truST runtimes` | the other runtimes, the shared secret, what is given, and what is taken: their variable, such as `PlcB:P1.LampOut`, and the variable of this program that gets its value | variables of both programs |
| `truST runtime` | where it runs; then a name or an address (§5.2) | |

- **The values of a Modbus device** stand in two lists, `The program reads` and `The program writes`. Each value has a
  name for the program, its kind (`Holding register`, `Input register`, `Coil`, `Discrete input`), its register,
  counted from 0, and its type. truST gives each value a place of its own in the inputs or outputs of the program, so
  that no two devices fill the same one, and declares it in `src/generated/io_devices.st`, such as
  `Level AT %IW4 : INT;`. An empty list means none, and reads `Nothing`: a device that the program only reads never
  gets a value written to it. A device with neither is refused: `Add at least one value.` A value that has no name, as
  a project from before 23 December 2026 has it, may stay without one when the form changes something else. Scaling,
  byte order and the place are in its `Settings`.
- **The form says where the manual of the device has it**, one sentence at each field, and in a list at the fields of
  its first entry only. The unit ID: `The device's own number, from its communication settings. Mostly 1.` The
  register: `From the register table of the device, counted from 0. Where the table begins with 40001, type 0 for
  40001.` The kind: `Holding register is the usual one. A table that begins with 30001 lists input registers.` The
  type: `As the table says it: INT is a whole number of 16 bits with a sign, UINT one without.`
- **A device whose file names no values**, as projects from before 23 December 2026 have it, reads all inputs of the
  program from the device and writes all its outputs to it (specification 11 §6.5). Each direction stands for itself:
  its panel and its settings say `All inputs of the program` or `All outputs of the program` where a device with
  values has its list. When its inputs are also filled by another device, both panels say it in a row `Same inputs`,
  and whose values the program gets, which are those of the later one in the file: `Modbus device at 192.168.1.50:502
  fills some of these inputs too. There the program gets the values of this device.` Because such a device gets new
  values too, whatever adds them to the same runtime asks first, which are the form, the settings of a device and the
  choice of the channels: `Modbus device at 192.168.1.50:502 exchanges all inputs and outputs of the program, so the
  new values go to it too. That can write to registers that it did not write to before.` The question names only the
  directions in which values are added and which the device exchanges whole: `Modbus device at 192.168.1.50:502
  exchanges all outputs of the program, so the new values go to it too. That can write to registers that it did not
  write to before.` or `Modbus device at 192.168.1.50:502 reads all inputs of the program, so it is read for the new
  values too. That can ask for registers that it does not have.` Several such devices stand in one question: `Modbus
  device at 192.168.1.50:502 and Modbus device at 192.168.1.51:502 exchange all outputs of the program, so the new
  values go to them too. That can write to registers that they did not write to before.` The button that goes on is
  `Continue`.
- **A certificate or a key that the runtime needs** is a file on the runtime's computer, and its field says on which
  computer. The field of the CA certificate stands under `Encrypt` as soon as that is on.
- **A refused form says what to correct** in a sentence about the field by its name. Where only the user's word is
  missing the form asks for it, with one button that goes on. An MQTT broker on another computer without encryption,
  the most usual one, reads `This connection is not encrypted.`, says who can read what, and offers
  `Continue without encryption`.
- What truST has no connection for stands there as `Your own protocol`: the program talks to it itself, with a TCP or
  UDP block (specification 42 §2). It opens the examples, and the canvas draws the block's connection (§5.13).
- With several runtimes a form has the field `Runtime`, filled in with the one whose `Add device` was pressed or which
  is selected. For what a runtime found it shows that runtime and cannot be changed (§5.2).
- **`Test`** is offered where truST can try the connection from where the program will run, and says exactly what that
  proved:
    - `Modbus TCP` and `MQTT broker`: that something answers at the address and port.
      `The port answers. The running program shows whether its values arrive.`
    - `OPC UA server`: that the server accepts the security and the login.
    - a socket of the program: step by step, each with a tick or a cross (§5.13).

    What has no `Test` tells by its own state how it is, as soon as the program runs. `Siemens S7` and
    `Rockwell Logix` have none until a runtime can test them step by step (specification 51 §8 item 4 and
    specification 50 §8 item 4). Their panel names the variable that the PLC refuses and what to change in the PLC
    (specification 51 §7), and their form says before `Add`: `The card of the PLC then says whether it answers.`
- `Add` writes it into the project of the runtime (§5.9), closes the window, selects the new device and says when it
  is used: at the next start, after a restart, or with the next download. `Beckhoff TwinCAT` and `OPC UA server` have
  `Choose variables` as the main button of their form instead, because such a device is saved together with what the
  program uses of it (§5.4). A form sends one request at a time, so that a double click never adds a device twice.
  `Cancel` leaves without a change.
- A value that does not fit is refused at its field, in a sentence that says what fits, such as 1 to 4,294,967,295
  bytes for the ring size of an OpenOT driver. It is said there and nowhere else, and goes as soon as the field
  changes. A device that would do nothing, such as pins without a pin, is refused with what is missing. What was typed
  stays, also when the window is closed and opened again; a password does not.
- A runtime without a project on this computer can be shown and controlled. Which devices can be added to it from
  here, and which need its project, says §5.9.

#### Search, filter and issues

- The search field finds computers, runtimes, devices, systems, signals and issues by everything that their card,
  panel and list row say, without regard to case. What does not match becomes pale and stays where it is; its state
  still counts. The matches are listed under the field: first those that have it in their name, then those whose own
  address has it, then the rest. Choosing one selects it on the canvas and opens its panel. What can be added under
  that name follows them, under `You can add`.
- The filter hides kinds of connections, with their lines and with the cards that nothing else reaches. It offers the
  kinds that the picture shows, by the words that stand there. It says how many it hides and how many of those need
  attention, and never removes an issue. It is there once the picture shows two kinds.
- **What is chosen is always seen.** Choosing something in the search, the list or the issues brings it into view: a
  folded group opens, and a card that the filter hides is there for as long as it is chosen.
- The issues list holds every fault and warning, also an installation of truST that failed, grouped by the item they
  belong to. The item's name is the heading of its group; `Show` chooses the item on the canvas and opens its panel,
  and beside it stands the step that helps. What only follows from another problem is not a second issue.
- The strip at the bottom counts the runtimes that run and the problems; a click on the problems opens the list.
- A new fault or a changed state never moves an item, and neither does the choice of another run target: everything
  keeps its place. This computer comes first, then the others in the order in which they were added; on each, the
  Simulator comes first, then its runtimes in the order in which they were added.

#### The list

`List` shows the same items as the canvas in one table that can be sorted and searched: name, state, address, type,
what it belongs to, detail, live values, last seen, response time and identity. Choosing a row opens the same panel.
The address of a terminal is its place on the bus, such as `Place 1`, and its detail is what it has, such as
`8 digital inputs`.

### 5.15 Where the logic lives

Rust, in the crate `trust-devices`, owns identity, project, states, words, actions and whether they are allowed,
forms, defaults, checks, the search, the issues and every write. It also decides what hangs together: which devices
stand in one group, which card several runtimes share, and what each line is called. The extension
(`editors/vscode/src/devicesPanel`) opens the page, sends each request on, and does what only VS Code can do: its
secret storage, dialogs, files, debug sessions and the programs that it starts. The page (`devicesPanel/webview`)
draws the answer and keeps only what is about looking: where a card and a line are drawn, the zoom, the open tab,
unfolded groups, and what is being typed. It contains no rule of its own, no second copy of a text or default, and no
decision about what an action does.

The language server serves the page with these commands:

| Command | Does |
|---|---|
| `trust-lsp.devicesView` | the whole picture |
| `trust-lsp.devicesAct` | one action that the picture or a form offered |
| `trust-lsp.devicesBrowse` | the window of §5.4 |
| `trust-lsp.devicesSearch` | the search of §5.2: `start`, `status`, `cancel`, `compare` |
| `trust-lsp.devicesSettings` | the settings of an item: `open`, `preview`, `save` |
| `trust-lsp.devicesTraffic` | what a socket block sent and received: `read`, `capture`, `name` |
| `trust-lsp.devicesPlant` | the draft of a simulated plant, its check and the program's signals |
| `trust-lsp.devicesClose` | ends the page's session and its searches |

- An action is one of a closed set, with a payload that Rust made. The page sends it back unchanged with the values
  that the user typed. Rust checks the destination, the owner and the values again when it runs.
- No command keeps the page waiting. Each answers within about 25 ms with what is known, and works on: a view asks the
  runtimes in the background; an action that takes longer answers `pending` with an operation, whose result comes
  once, in `operations_done` of a later view. The button that was pressed keeps its word and cannot be pressed again
  meanwhile. A session that is idle for ten minutes is closed. A script or a test that wants the result in the answer
  sets `wait`.
- What a runtime may see for the first time, a transition that is only expected, is shown as under way until a later
  reading confirms it.
- An answer carries what the extension has to do as `effects`, each a named step such as `connect`, `install_chip` or
  `open_settings`. No answer carries a secret: the extension adds what the user typed.
- A command that can carry a secret is refused while the language client's trace writes parameters (§6.4).
- `devicesTraffic` `capture` lets the server write the file, so that its bytes never cross the language server's
  channel. It checks each part's CRC-32 and the file's length and SHA-256.

### 5.16 One page, and how it is proved

There is one renderer, `editors/vscode/src/devicesPanel`, and one command that opens it. A test fails when a second
one is built, registered or tested (owner, 21 December 2026: "NO. WE MUST HAVE 1 SYSTEM, NOT 2").

| Proof | What it catches |
|---|---|
| Rust tests of `trust-devices` and of the language server | a wrong state, word, action, default, check or write |
| the walk through every button of every recorded picture, form and window | a button whose words are not in the one list, or hold a name |
| the walk through the words of every setting | a setting without a name or a sentence, or two names for one setting |
| the walk through every reader's settings, and through every kind that a runtime's catalog names | a setting or a protocol that the canvas does not offer |
| a save of every setting: one change, no change, a refused value | a lost comment, a changed neighbour, a file created for nothing |
| the drawing tests of the extension, on pictures that the Rust tests wrote | a control that is missing, dead or without its reason; a line that looks unlike the others, has no word, runs through a card, or shares a piece with another |
| a picture of every screen of this section, dark, light, in high contrast, in half a window and with names of 50 characters | a screen that is not what this section says |
| journeys in a real VS Code window against real runtimes and test devices of each protocol | a step that a user cannot do |

- A journey does what a user does, with the mouse and the keyboard, on the installed extension: it adds a device from
  nothing, starts the program, sees its values, takes the device away, sees what the canvas says, brings it back and
  sees it recover. It runs at real speed. Each way of §5.2 is one journey.
- A setting or protocol counts as proved when its value was typed on the canvas, written by Rust, read again from the
  file and used by the runtime.
- What needs real hardware, such as a chip, a fieldbus or a controller of another vendor, is proved on that hardware
  or listed as not proved. A simulator does not replace it.

## 6. Sidebar actions, Compile, update, and authentication

### 6.1 The controller bar

The sidebar's controller bar controls the selected target (§5.1, §6.9). It is the same bar, with the
same controls in the same places and the same words, for every target: the Simulator, a runtime that
the extension launches (managed), and a runtime that it does not launch, such as trust-runtime on
this or another computer, a chip or a WebAssembly host. Only what a control does and whether it is
available depends on the target. The engineering tools of the PLC vendors work this way: one online
command set acts on one selected controller, whether simulated or real. CODESYS: "Online actions
apply only to the active application." and "The list box displays the active application with its
device path."
(https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_set_active_application.html,
https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_active_app_selector.html);
TwinCAT: "Drop-down list for selecting the active PLC project."
(https://infosys.beckhoff.com/content/1033/tc3_userinterface/3907516043.html); TIA Portal: "Select
the "Go online" command in the "Online" menu." and "The "Select device for opening the online
connection" dialog opens with a table of all available devices."
(https://docs.tia.siemens.cloud/r/en-us/v20/using-online-and-diagnostics-functions/connecting-devices-online/connecting-online-with-several-devices).

The bar, from top to bottom, in the layout that the owner approved on 13 and 14 December 2026:
one toolbar drawn like VS Code's own debug toolbar ("vscodes built in debug buttons looks much
nicer"), and the connection beside the target ("is it not more logical that you select in your
drop down and then you connect to the right of it with a small button (square button?)"):

1. **Target**: the picker of §5.1, one line with the selected target's name, and to its right a
   square connection button for a runtime that the extension does not launch: `Connect`, with
   the Codicon `debug-disconnect` (separated plugs, blue), or `Disconnect`, with
   `debug-connected` (joined plugs, green). These Codicons mean the connection and nothing else.
   The Simulator and a managed runtime have no connection button, and the picker takes the width.
   The picker's tooltip says where the target runs, in words: `on this computer` for the
   Simulator, a managed runtime and a runtime at a loopback or local socket endpoint; the host and
   port of any other TCP endpoint; `on serial port <port>` for a chip on a serial port. A socket
   path is never shown. For the project's own runtime the resource that its `status` names comes
   first: `RESOURCE · on this computer`.
2. **Status line**: a dot and the state in words, those of the table below. For a runtime that
   the extension does not launch it says whether the window is connected: `Disconnected` before
   Connect, and `Connected · <state>` after it, such as `Connected · Running`, with
   `Connected · Empty` for a runtime without a program; a runtime known not to answer keeps its
   own words (`Not reachable`). Its dot is grey before Connect, green while the window is
   connected, whatever its program does, and red while its program faulted or it does not answer
   (owner, 14 December 2026: the approved bar). Any other target shows the state alone, with a dot
   of the state's colour: green running, amber paused, red faulted, neutral otherwise. The status
   bar keeps the state's own words and colour (§6.9). At its end, `Debugger attached` while a debug
   session of the extension is attached to the target, or the Codicon `debug-pause` and
   `Breakpoint`, in amber, while the runtime reports that a breakpoint holds the program
   (`debug_hold` `breakpoint`); the state then reads `Paused`. A pause or a step of the debugger
   also holds the program and is no breakpoint: it keeps `Debugger attached`.
3. **Toolbar**: one bordered row of transparent icon buttons, with a click area of at least 32 px
   square, a hover highlight and a visible keyboard focus, in the theme's debug colours; no
   control is a filled button. From left to right:
   - `Compile` (§6.2): the Codicon `tools` before the first compile, `check` (green) when it
     passed, `warning` when the source changed since and `error` when it failed;
   - the run place: `Start` (`debug-start`, green) while the program does not run, `Resume`
     (`debug-continue`) while it is paused, and `Stop` (`debug-stop`, red) while it runs, is
     held by the debugger, starts, stops or faulted;
   - `Debug` (`debug-alt`, blue), and while the extension's debug session runs, `End Debug` in the
     same place (`bug`, highlighted);
   - after a separator, the transfer place with its label: `Download` (`cloud-download`) while
     the program does not run, and `Online Change` (`edit-code`) while it runs, is paused, held
     or faulted. Where the label would be cut, the place shows its Codicon alone.

   The language server names the control that each place shows (`run`, `transfer`).
4. **Simulation speed** (§6.7): `Simulation speed` and the speed, such as `1×`, `5×`, or
   `3.2× of 5×` while the runtime falls behind, as a button that changes it, or the speed and why
   it cannot change now (`1× · Paused`). A runtime that the extension does not launch shows the
   row in every state (owner, 14 December 2026: the speed control is there for external
   runtimes), with the step that makes its speed changeable: `Connect first` before Connect,
   `Download first` without a program, `Start first` while the program is stopped, `Paused`,
   `Faulted` or `Not running` while it does not run, `Real time only` while its clock or its I/O
   is real (`simulation_enabled` or `simulated` false), `Speed unavailable` while it reports no
   speed from 1 to 100, and `Engineer access required` while the connection's role may not set
   it. The Simulator always shows the row, and a runtime that the extension launches while its
   `status` reports `simulation_enabled` (specification 46 §6.1); either's speed changes at any
   time, and while it does not run the row shows the speed that the project saves.
5. **Attention line**: one line, only while the target needs attention (below). The usual next
   step is not repeated there: the speed row says what to do first, and every disabled control
   says why in its tooltip, as in the approved bar.

Every control has its label as its tooltip and accessible name. A place keeps its position in
every state: a control that is not available is shown disabled, with its reason in its tooltip
(`<label> — <reason>`) and as its accessible description. At 245 px or less the toolbar keeps its
places and their height, and the status line and the attention line keep their words. The
language server decides, for the selected target and its state, each control's label, whether it
is available, its reason, the confirmation it asks, the request it sends, the status words and the
attention line (`trust-lsp.runTargets`, `controller`); the extension draws its answer and
forwards the user's choice. Devices & Connections' runtime inspector (§5.12) names the actions it
offers with the same words.

**Shared controller state.** Devices & Connections, the sidebar, Live Values, HMI Live and
the status bar refer to the same selected controller. Reachability, selection,
connection, program state and debugger attachment are separate facts.
For the same endpoint and controller ID, every surface reports the
same connection even without a debugger. For an external runtime that reports
`keeps_control` the canvas offers the one of Start (or Resume) and Stop that applies,
and both while its program is paused, whether or not the window is connected to it
(§5.12). They use the bar's permissions, reasons, confirmation and recheck. A control
chosen on the canvas acts on
the runtime that the user pointed at, and `Download` and `Online Change` build the project
that the canvas shows, whichever editor is active. When the selected target is another
runtime by then, nothing is sent: `The target or its program changed since this was shown.
Check it and try again.` Reconnecting to the same controller invalidates any
choice from the previous connection. Disconnect ends only the matching connection and its
debug session. End Debug leaves the connection and PLC state intact.

**Command acknowledgement.** Acceptance of a queued request does not prove a
state transition. For program Start or Stop, show `Starting…` or `Stopping…`
until status from that controller confirms the transition. On a fault or
loss of connection show the observed fault or connection loss. A stale
refresh cannot clear the pending state or apply it to a different target.
Never report the program started or stopped from acknowledgement alone.
After a lost or malformed reply, keep the transition pending and read
status without resending the command. The last state before the command
cannot authorize a second send. An explicit refusal ends the pending
transition immediately.

**Checking the installed program.** The controller bar and Devices &
Connections use the same rule for `program.active` (specification 34 §11.2).
A valid answer reports an empty store or identifies the installed program
by sequence and full SHA-256. A timeout, malformed answer or refusal
disables Start, Download and Online Change until a successful read.
The reason is `Cannot verify the installed program. Check the connection and try again.`
The check also applies when the action reads the target again. A failed
lookup must not prevent Stop or substitute a different controller.
If the runtime explicitly reports that the lookup is unsupported, the
existing controls remain available according to its status and permissions.
An unsupported lookup is distinct from an empty store.

**A runtime that the extension does not launch.** The extension owns only its session. Current
truST runtimes report `program_control` `keeps_control` and stay reachable
when stopped (§5.1 and specification 34 STATE-08). A legacy runtime with
`process` or no such field retains the process protections of §5.1.

- `Connect` checks the endpoint, authenticates with the endpoint's credential (§6.4) and reads
  the runtime's `status` and `program.active`. It starts, stops, changes and attaches nothing: a
  connection is not a debug session, and the program keeps running or stays stopped as it was. The
  connection keeps the credential that Connect authenticated with for its later requests, and
  never gives it back to the extension. A failed Connect shows its reason and remedy (§5.1): the
  bar's message line reads `Could not connect to <target>: <reason>`, followed by `Open Devices &
  Connections to start or diagnose this runtime.` when the remedy is `openDevices`, and the notice
  offers the remedy's action. A
  runtime that a debug session of this window is attached to, from any surface, is connected as
  after Connect, with the session's credential, and stays connected when the session ends.
  `Disconnect` ends the connection, and the debug session attached to the runtime, and changes
  nothing on the runtime; Devices & Connections' Disconnect of a runtime ends this window's
  connection to it as well. A connection is lost when the
  runtime stops answering or answers with another `runtime_id`; the bar then clears what it showed
  and offers `Connect` again.
- `Start` starts the installed program with a warm restart (`restart`, mode `warm`, §5.1): the
  RETAIN variables keep their values and every other variable takes its initial value, as a power
  cycle starts it. While the program is paused and no debug session of the extension holds it,
  the same place offers `Resume` (`resume`), which continues it with all its values, as CODESYS's
  Start continues a halted application. While the extension's debug session holds the program,
  `Resume` is disabled: VS Code's debug toolbar continues it.
- `Stop` stops the program (`shutdown`): its outputs take their stop state (specification 34
  STATE-02), the retained values are saved, and the runtime stays connected. Stop asks for
  confirmation, naming the target and that its outputs take their stop state.
- `Restart`, in the language server's answer, offers `Warm restart` and `Cold restart`
  (`restart`, mode `warm` or `cold`). The toolbar keeps the places that the owner approved, and
  the side panel's title menu (More Actions) holds the two restarts as `Warm Restart` and
  `Cold Restart`, hidden from the Command Palette as §1.2 asks: CODESYS has Reset Warm and Reset
  Cold in its Online menu, and TwinCAT 3 has Reset cold in its PLC menu, each after a question
  (`docs/PRODUCT_DECISIONS.md`, 17 December 2026). Both are disabled while Restart is not
  available. Restart keeps its two restarts then,
  each disabled with Restart's reason, so that a restart chosen when the target can no longer be
  restarted says why under the bar. Its restarts are confirmed with what they reset: a warm
  restart gives every variable but RETAIN its initial value, a cold restart every variable,
  RETAIN included. They are the restarts of IEC 61131-3 Ed.3
  §6.5.6.1 and correspond to CODESYS's "Reset Warm: All variables are reset, except RETAIN and
  PERSISTENT variables. Reset Cold: All variables are reset, except PERSISTENT variables."
  (https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_reset_application.html),
  with the program started again. When the runtime accepts the request, the bar says
  `Warm restart queued.` or `Cold restart queued.` A debugger hold delays the restart until
  the held scan finishes (specification 11 §6.9). There is no Reset Origin: no runtime request
  removes the installed program.
- `Download` installs the saved project's program while the program is stopped, and `Online Change`
  changes the running program at a cycle boundary without stopping it (specification 34 §11.2 and
  §11.3). Both confirm the target and the project first, with `Download project <project> to
  <target>? It replaces the installed program and its devices, and the program stays stopped.` and
  `Change the running program on <target> to project <project>? The change takes effect between two
  cycles, without a stop.`; the Online Change of a faulted program adds `The change also clears the
  fault and runs the changed program.` (specification 34 §11.3). A controller without a program and
  without a device of its own has nothing to replace, so its first Download asks nothing. One
  without a program that has devices, which its `fleet.topology` tells, asks `Download project
  <project> to <target>? It replaces the devices that are set up there.` While editors of the
  project hold unsaved changes, both add
  `<n> files have unsaved changes; the saved files are built.` (`1 file has …` for one), and the
  first Download asks `Download project <project> to <target>?` with that sentence. When a password
  of the project's devices would leave this computer without encryption, the Download adds `The
  password of <devices> goes to <target> without encryption, and whoever can read the network can
  read it.` and asks also where it would ask nothing else. Then the language server builds the saved
  project with the extension's `trust-runtime` for the platform that the target's `status` reports
  (the rule of the web IDE's deployment, specification 11), reads the target again, and sends the
  build once; a cancelled confirmation, a failed build, which names its first error, and a target
  that changed during the build send nothing. The comparison includes the install sequence and
  complete program SHA-256 from `program.active`, both for a connected controller and for Online
  Change on a running managed controller. For a Download it also includes what the question says of
  the devices and their passwords, so that a password which was added since then is asked about
  first. A plain project folder always reports sequence zero, so the sequence alone cannot identify
  its program. A Download is verified with `program.active` and leaves the program stopped; its
  message is `Downloaded. Start runs it.` A runtime with a program store installs an applied Online
  Change (specification 34 §11.3), and the message says
  `The changed program runs, and stays after a restart.` A runtime that holds the change in memory,
  such as a chip, says so: `The changed program runs. After a Stop, Start runs the program from
  before the change.`; and one whose store refused the program names its reason: `The changed
  program runs, but the runtime could not keep it: <reason>. After a Stop, Start runs the program
  from before the change.` A Download brings the project's devices along: the I/O drivers with the
  program's record, and the clients of other controllers and servers with it (specification 34
  §11.2, "A computer takes the project's clients"). The addresses that the program may reach go
  along too. A chip has no such client, so nothing of them is sent to it. What the runtime could not
  take is named in the same message, with the devices by their names and what to do: `The runtime
  Packing runs an older truST, which did not take Oven and Press. Update truST there, then download
  again.`; `This chip reaches no Siemens S7 PLC, so the program runs without Oven.` Where the
  project has no such device and only its allowed addresses were not taken, the message names those:
  `The runtime Packing runs an older truST, which did not take the addresses that its program may
  reach. Update truST there, then download again.` An Online Change changes the program alone. A
  failed Download or Online Change names the runtime's refusal (`Online Change failed: <reason>`)
  and frees its upload; a failed Online Change keeps the program that runs, and the extension never
  falls back to Stop and Download. Where truST knows what helps, the reason says it in the words of
  the canvas. A runtime of an older truST: `The runtime Packing runs an older truST, which cannot
  run a program of this version. Update truST there, then try again.` A part that the runtime does
  not have (specification 34 §5.1.1): `this project has PWM outputs, and the truST there cannot
  drive any. Turn that device off, or choose another runtime.` An Online Change that no longer fits
  the project's devices names each of them with its variables (specification 11 §6.7.1,
  `links_unfit`): `the changed program does not fit Press (speed) any more: this variable is gone or
  has another type. Correct it, or stop the program and use Download, which brings the devices of
  the project along.`
- `Debug` attaches a debug session to the running, paused or faulted program, through the
  connection; `End Debug` ends that session and keeps the connection and the program's state.
  With VS Code's default settings, the editor gutter and Toggle Breakpoint (F9) set and clear
  Structured Text breakpoints, including after attach (specification 13, Breakpoints). The
  extension declares `structured-text` in `contributes.breakpoints`.

| State (status words) | Start | Stop | Restart | Download | Online Change | Debug |
| --- | --- | --- | --- | --- | --- | --- |
| `Not connected` | disabled | disabled | disabled | disabled | disabled | disabled |
| `No program` (stopped, nothing installed) | disabled | disabled | disabled | Download | disabled | disabled |
| `Stopped` | Start | disabled | Restart | Download | disabled | disabled |
| `Running` | disabled | Stop | Restart | disabled | Online Change | Debug |
| `Paused` | Resume | Stop | Restart | disabled | Online Change | Debug |
| `Paused in the debugger` (a hold: breakpoint, step or the debugger's pause) | disabled | Stop | Restart | disabled | disabled | Debug or End Debug |
| `Faulted` | disabled | Stop | Restart | disabled | Online Change | Debug |
| `Starting…`, `Stopping…`, `Status unavailable` | disabled | disabled | disabled | disabled | disabled | disabled |

A runtime that the extension knows does not answer, because its probe in this refresh failed or
because it is the project's own runtime and trust-runtime reports it not running (§5.1), shows
`Not reachable` or `Not running` with a red dot instead of `Not connected`; its `Connect` is
disabled with the reason of §5.1, and the attention line repeats it. A runtime that is connected is
read, whatever an earlier probe said.

A Simulator whose last start failed, from any surface, stays `Stopped` with a red dot, and the
attention line says `Could not start: <reason>`, with the lifecycle's reason, until the next
`Start` clears it. A red state's attention line is drawn in red.

A control that the table makes available is still disabled when the connection's role does not
allow its request, as the runtime's operation registry states (specification 11 §6.9): its reason
names the role needed and the connection's role. `Debug` and `Resume` are disabled while the
runtime keeps debugging disabled. Before it sends a request the language server reads the target's
state again; when the target, its `runtime_id` or its state changed since the bar was drawn, it
sends nothing and says so. One request runs at a time, and one request to a runtime, from the bar
or from Devices & Connections (§5.1): another waits for nothing and is refused with `Another
request to this runtime is still running.` A reply that is lost is reconciled by reading the
state, never by sending the request again.

**The Simulator and a managed runtime.** The extension owns their processes, so they have no
`Connect`: `Start` compiles the saved project and launches the process with its program (§6.5),
and `Stop` ends the process. `Restart` sends its request to the running process's control endpoint
(§6.8). `Download` is disabled with `Start runs the saved project.`, since every Start runs the
newest build. The Simulator's `Online Change` is the update of §6.3; a managed runtime's is the
Online Change above. Their Stop asks no confirmation: it ends a process that the extension
started on this computer. The Simulator always runs under the debugger: its `Debug` launches it as
`Start` does, and while it runs `Debug` is disabled with `The Simulator runs under the debugger.`
A managed runtime's `Debug` attaches a debug session to it, as a connected runtime's does. The
saved project of a managed runtime is the one in its own folder, whatever project is open: `Start`
and `Online Change` build it, `Debug` shows its sources, and the question and the count of unsaved
files are about it.

**Stop and status updates.** Once Start owns a running session, the toolbar
keeps Stop available for that session, including during a slow status read,
a debugger hold or a transient error. Stop addresses the exact session that
Start launched. It does not wait behind a background poll, terminate another
session or wait for other sessions to end. A changed target invalidates a
pending action. An external controller keeps its normal authorization,
identity recheck and confirmation before stopping the program.

The extension forwards launch, session, I/O and termination events in order to
`trust-lsp.runTargets` with the `simulatorLifecycle` action. Rust decides which
session owns the Simulator, whether a pending launch is still current, and
which session a Stop may end. The extension holds the VS Code session handles
and carries out the returned operation. These decisions require no runtime
read. A pending launch, I/O operation or status refresh cannot hold up the
delivery of a Stop event.

A background refresh cannot replace a pending lifecycle update or overwrite
a newer state. A failed read reports the error and retries on the next tick
while the target remains active. A stopped session stays stopped until the
next launch. While the program runs the editor shows its values regardless of
whether the target uses a debug session. On a debugger stop the paused frame
supplies them instead (specification 14 §7.1.3). The toolbar layout is unchanged.

**Attention line.** A runtime known not to answer: its reason, such as `Not reachable — open
Devices & Connections to start or diagnose this runtime.`; a Simulator whose last start failed:
`Could not start: <reason>`; `Faulted`: `The program faulted: <reason>. Stop it, or restart it.`,
with the reason in the `fault` that `status` reports, as Devices & Connections names it (§5.10); a
main action that a compile error holds back: its reason.
A connected runtime that keeps debugging turned off adds `Debugging is turned off on this runtime.
Turn on Allow debugging in its settings.`
Otherwise the line is empty. The outcome of an action, such as a request that the runtime
refuses for a hung scan thread (specification 11 §6.6), takes its place until the next action or
refresh.

- The status bar is passive, follows the shared target selection, reveals the sidebar, and shows a
  neutral no-project state. It MUST NOT provide a second lifecycle action, and editor-title menus
  MUST NOT provide Run/Stop lifecycle controls.
- Compile state uses icon plus semantic tone: clean is check/neutral/outline, dirty is warning, and
  failure is error/danger. Clean diagnostics MUST NOT claim `Build OK`, `Build succeeded`, or
  equivalent.
- No control of the bar is filled (owner, 16 December 2026: no big blue buttons):
  every control is a transparent Codicon button in the toolbar's border, as item 3 says. All
  controls use Codicons rather than emoji or text glyphs.
- Live Values MUST NOT retain a compile-diagnostics card or synthetic `No compile run yet` state.
  It has no compile card at all: Compile is the sidebar's action, and its result goes to Problems
  and the sidebar.

### 6.2 Compile and project identity

- `Compile` is a fixed sidebar action and palette escape hatch invoking
  `trust-lsp.checkProgram`; it is not nested in a retired Project menu.
- Compile checks the project of the nearest folder at or above the active file
  that holds `trust-lsp.toml`; without one, the workspace folder of the active
  file; without an active file, the first workspace folder. The language server
  chooses it (`trust-lsp.projectRoot`).
- A workspace is an open truST project when the language server reads its
  `trust-lsp.toml` as it loads a project (`trust-lsp.manifestCheck`). A
  manifest it cannot read, such as one with an unclosed table header or a
  value of the wrong kind (`include_paths = "src"` under `[project]`), shows
  `Project needs repair`, with the line the server could not read; valid TOML
  such as `[ project ]` or a quoted key is readable.
- Success is `Compile passed — N source(s), no errors.` Failure is
  `Compile failed — N error(s), M warning(s).` Correct singular/plural and the
  effective diagnostic totals are required.
- The project name is a non-interactive identity row with the open-folder
  Codicon, `Current truST project` help, visible 600-weight name, and theme
  roles. Project switching MUST NOT hide behind that label.
- The truST view title exposes Settings as its sole visible navigation icon;
  `New diagram` remains in overflow.
- Native Settings are titled `truST`; keys use `trust.*`, not `trust-lsp.*`,
  and every title uses product language. Executable-path titles are
  `Runtime executable path`, `Debug adapter path`, and `Test runner path`.

### 6.3 The Simulator's Online Change

- The Simulator's `Online Change` (§6.1) is available while the Simulator runs
  and a saved Structured Text change exists; otherwise it is disabled with
  `Start the Simulator first.` or `There is no saved change to apply.`
- It invokes `trust-lsp.debug.reload`, publishes compact success/failure,
  summarizes Problems-oriented compiler failures rather than raw paths, clears
  pending state only after success, and leaves retry visible after failure.
- The debug adapter answers a failed `stReload` with that summary, and the
  extension shows it as it is: `Compile failed — N error(s). Open Problems,
  then try again.` when N lines of the build's error name a source file
  (`<name>.st:` or `<name>.pou:`), or when the project's Rust crate does not
  compile with N errors, which Problems shows (§6.10); else the error's first line that is not
  blank, a line longer than 160 characters cut to its first 157 and `...`;
  `Update did not report a reason.` for an error without such a line.
- The language-model reload tool inspects the structured command result and
  reports `Failed to update running simulation:` when `ok=false`; invocation
  alone is not success.

### 6.4 Runtime authentication

- Token reads use the per-endpoint SecretStorage-backed API. A nonblank secure
  value wins; when absent or blank, a trimmed nonblank
  `trust.runtime.authTokenFallback` MAY be used.
- Runtime-target, lifecycle, and Live Values code MUST NOT directly read a raw
  plaintext token setting.
- Managed-runtime token import reads the runtime project's `runtime.toml` and
  imports the value to SecretStorage before attach, never to plaintext
  settings.
- No output channel of the extension shows a credential. The "truST Debug"
  channel names a debug session by its name, type and request, and a Debug
  Adapter Protocol message by its kind, command or event, sequence number,
  success and error text, never a configuration or a message's arguments or
  body (28 November 2026: every attach session wrote its `authToken` there,
  in the attach request that the channel logged in full).
- The retired `trust-lsp.runtime.controlAuthToken` key is not contributed.
  The fallback key remains only with UI text that explicitly says legacy,
  fallback, and OS secret store.
- A runtime's refusal names a credential failure by its code only:
  `missing_auth_token` is a missing token and `invalid_auth_token` a rejected
  one (specification 11 §6.9.6); its text is never read. A token travels on a
  trusted channel to a Unix socket and to a TCP endpoint on this computer
  (`localhost`, a `127.0.0.0/8` address or `[::1]`); any other TCP endpoint is
  an untrusted plain-TCP channel, and a blank, unreadable or serial endpoint
  has none.
- A credential crosses the language server's channel only where no trace logs
  it (5 November 2026). The language server never logs the messages it
  receives or sends, whatever `RUST_LOG` says (specification 43, AT-08). Its
  `initialize` answer names the credentials it receives or answers
  (`capabilities.experimental.credentials`):
  - the channel's own request fields:
    - `authToken`, a runtime's access token: run targets, HMI deployment and
      a simulator journey's target;
    - `controlAuthToken`, for Live Values;
    - `cookie`, a named HMI session's (specification 43, AT-08);
    - `runtimeToml`, a project's `runtime.toml`, whose `[runtime.control]` and
      `[runtime.mesh]` hold tokens: the HMI users;
  - the secret configuration keys of specification 11 §6.9.7 (`password`,
    `auth_token`, `token`, `credential`, `credentials`, `secret`,
    `client_secret`, `private_key`), which a protocol form or Devices &
    Connections sends by name;
  - the answer of `trust-lsp.simulatorControl` `create` (§6.8);
  - the answer of `trust-lsp.devicesTraffic` `read` (§5.15): a socket
    block's traffic, which may hold the passwords that a protocol sends
    (specification 49 §8 item 3), and which a trace would keep in VS Code's
    log files.

  A field carries a credential when it holds non-blank text. The HMI colour
  command therefore names its colour token `colourToken`.

  While the language client's trace logs each message's parameters, the
  extension refuses such a command before it sends anything. The caller gets
  `UNSUPPORTED_CONTEXT`, and the user gets a warning naming the setting, with
  Open Settings, at most once a minute. The trace logs parameters with
  `trust.languageServer.trace` at `verbose`, or with `trust-lsp.trace.server`
  at `verbose`, at `compact` or in the `json` format. A simulator launch whose
  control token is refused this way stops with that refusal instead of starting
  without a token. A language-model tool never sends or receives such a
  command, whatever the trace.
- Remote Connect verifies control authentication. Debug checks `debug_enabled`
  before opening an attach session. Managed token parsing accepts only root
  `runtime.control`, including its root dotted form; an identically named key
  below another table does not supply runtime-control authority.

### 6.5 Lifecycle execution and bounded recovery

- Managed-runtime list/status projection preserves the authoritative
  `running`, `stopped`, `starting`, and `stopping` states. A missing or unknown
  status is `Status unavailable`, never `Stopped`; the sidebar keeps Start
  visible but disabled until a successful status refresh.
- Start completes Compile successfully before launch dispatch. A failed
  Compile prevents launch. Successful simulator Start also requires the
  post-launch I/O acceptance probe; background polling failures after an
  accepted Start do not become persistent Start failures.
- Stop is idempotent when the matching session has already disappeared,
  publishes the fresh lifecycle state only after termination, and managed Stop
  disconnects the matching Live Values session.
- Start and Update requests are bounded. Timeout and failure text is
  human-facing and MUST NOT expose raw local paths, adapter JSON, or debug
  console noise. Managed logs likewise render readable event summaries rather
  than raw JSON records: each record as `[level] event key=value …` with its
  details in the order the runtime wrote them and `ts` left out, any other line
  as it is.

### 6.6 Gates

The language server decides whether Start, the Simulator's Online Change and Debug
may run (`trust-lsp.compileGate`). The extension sends the error count of every
file VS Code shows in Problems, the last Compile and the selected target's
status, and shows the answer. The controller bar (§6.1) takes the answer into
its own rules: a reason disables the Start of the Simulator and of a managed
runtime, which build the saved project, the Simulator's Online Change and every
target's Debug, and a Start held back so names its reason in the attention
line. A connected runtime's Start runs the installed program and is not held
back; its Download and Online Change build the project and name a failed
build's first error (§6.1).

- An error in a Structured Text source (`.st`, `.pou`) blocks a verb with
  `Fix N error(s) to <verb>.`. An error in a configuration file blocks it with
  `Fix <file> to <verb>.`, also beside source errors. The configuration files
  are those whose text the runtime checks, `runtime.toml`, `io.toml`,
  `simulation.toml`, `ads.toml` and `opcua_client.toml` (§12.3), and the
  project's settings file by each of its names, `trust-lsp.toml`,
  `.trust-lsp.toml` and `trustlsp.toml`, in any letter case. A file in a folder
  of the HMI is none of them, whatever its name (`hmi/pages/io.toml`,
  specification 14 §6.6.12). The reason names each configuration file in
  error once, in that order, as a sentence lists them: `Fix runtime.toml and
  io.toml to start.`, `Fix runtime.toml, io.toml and ads.toml to start.`.
  Errors in other files do not gate.
- Without errors in Problems, a failed Compile blocks the same way, by the kind
  of its error issues: an issue about a configuration file, or whose code names
  the configuration (such as `config.resource`), is a settings error of its
  file, else of `runtime.toml`, and the count is the report's error count. A
  Compile that passed, is stale after a save or has not run blocks nothing.
- (Until 14 December 2026, checklist G629, every settings error was named
  `runtime.toml`, also one in `trust-lsp.toml`, and an error in `io.toml`,
  `simulation.toml`, `ads.toml`, `opcua_client.toml`, `.trust-lsp.toml` or
  `trustlsp.toml` in Problems did not gate.)
- Only Start is gated as the primary action. The Simulator's Online Change
  is gated by Problems and the last Compile; the
  `trust-lsp.debug.reload` command by Problems alone.
- Debug is unavailable while its gate blocks it, with the gate's reason as its
  title, and while the target is unreachable or starting
  (`Debug is unavailable until the target is reachable.`).
- The Compile button shows the errors in Problems (`N error(s) — see
  Problems`) before the last Compile's.
- A start of the Simulator that has just compiled its project from the files is
  not gated by Problems: the compile is the newer and the stronger evidence
  (§11.6).
- While the language server is not running no gate blocks; Start still
  completes Compile before it launches (§6.5).

### 6.7 Simulation speed

The `Simulation Speed…` chooser offers 1×, 2×, 5×, 10×, 20×, 50× and 100×,
with the speed of the selected target marked, and saves the choice in the project's
`simulation.toml`
(`[simulation] time_scale`, specification 46 §6.1 item 5), changing only
that line, or adding the key after the `[simulation]` header, or the table
before the first table; the file lies beside `runtime.toml` (the workspace
folder, else its `bundle` folder). The selected simulator takes the speed at
once with `config.set` only while it runs and has a control endpoint; a
managed runtime only saves it. A runtime that the window connects to takes the
speed at once while the bar's speed row offers a change: the language server
reads the target again, sends `config.set` with `simulation.time_scale` when
the target is still the one the bar was drawn for and the row still offers the
change, and saves the speed in the project's `simulation.toml` once the runtime
took it (`trust-lsp.runTargets`, `controllerSpeed`); otherwise it sends and
saves nothing and says why. The language server saves the file and names the
Simulator's request (`trust-lsp.simulationSpeed`).

### 6.8 Simulator control endpoint

A simulator that Start or a launch configuration without `controlEndpoint`
launches serves its control API on an endpoint, and with a token, that the
language server names (`trust-lsp.simulatorControl`): on Linux and macOS the
socket `trust-debug-<h>.sock` in the system temporary folder, and on Windows
the loopback endpoint `tcp://127.0.0.1:<port>`, where `<port>` is 20000 plus
the value of `<h>` modulo 20000, below the dynamic port range from 49152 that
Windows hands ports out from, or, when that port does not bind because another
workspace's simulator or another program holds it, or the language server named
it for another workspace folder in the session, the next port that binds and
is not so named, at most 64 ports on and from 39999 back to 20000; `<h>` is the first 8
hexadecimal digits of the SHA-256 of the workspace folder's path. On every platform the token is a new
one of 32 bytes from the operating system's secure random source as unpadded
base64url (specification 11 §6.8.0a). The simulator's control server requires
a token on a TCP endpoint, so a launch configuration that names a TCP
`controlEndpoint` without `controlAuthToken`, and a launch that names no
endpoint where the debug adapter's default is a TCP port, gets a new token from
the debug adapter, which the adapter uses for its own requests. The extension
asks once per workspace folder in a VS Code session, so the launch and Devices
& Connections (§5.1) use the same endpoint and token. A launch configuration's
own `controlEndpoint` is used as it is, and the debug adapter connects to the
simulator it launched at the endpoint that the simulator's control server
bound. Before Start launches on a TCP endpoint,
the language server tries to connect to it for at most 300 ms; when a program
accepts the connection, Start is refused with `The runtime port is already in
use.`

When a debug session attaches to a runtime, the extension names the session,
its runtime root, else its workspace folder, and the endpoint it attached to to the language server
(`trust-lsp.attachedRuntime` `{ session, folder, endpoint }`), and names the
session with `endpoint: null` when it ends, so that inline values show the
attached runtime's values while the session lasts (specification 14 §7.1.2);
two sessions of one folder keep their own records, and the later serves the
folder's documents.
It names no token: the language server finds the token of the folder's own
runtime itself. A Debug attach session starts in the workspace folder of
the runtime's project, which is the folder it names: the folder whose settings
named the endpoint and token, the project folder of a managed runtime, also
where that lies inside the open project, or the folder whose settings
Devices & Connections reads; that
folder is the session's working folder and runtime root. The runtime-source
options that an attach configuration carries win over the folder's settings.

### 6.9 Run targets and runtime requests

The language server decides what the sidebar, the status bar, Live Values and
the runtime lifecycle show of a runtime; the extension shows its answers.

- Every control request of the extension to a runtime goes through
  `trust-lsp.runtimeRequest`: it reads the endpoint, connects, sends the
  request and decodes the answer as a result, a refusal with its code and the
  result a refusal carries, or a failed transport. A probe connects and sends
  nothing.
- `trust-lsp.runTargets` answers the configured target's status and
  credential channel (`target`); the target list, the selected target with its
  status and its one action, whether the compile gate can block that action
  (an enabled Start, §6.6), the endpoint that selecting a target points the
  runtime settings at, and the runtime the status bar names connected
  (`selection`); the Live Values status with the row operations of §4.1 and
  whether a Force must be armed (`liveValues`); the I/O state of the runtime
  that the window is connected to, and Write, Force and Release on it, without
  a debug session (`liveIo`, `liveIoAct`, §4.1); the running values of the
  visible part of a source while its PLC runs (`runningValues`,
  specification 14 §7.1.3); the simulator's speed and its
  words (`speed`); the Connect check of §5.1 (`connect`); the kind of a
  failure from its text, or of a simulator Start whose session ended
  (`failure`, §5.10); what Live Values says when it has no session to read
  (`unavailable`, §4.4); the run target that the HMI Builder's
  Live mode and Deploy talk to (`hmiTarget`, specification 39 §11 item 6); and
  the managed runtimes with their states, the outcome of a managed Start or Stop
  and the managed logs (`managed`, `managedOutcome`, `managedLogs`); and the
  controller bar of the selected target (`controller`), the window's connection
  (`controllerConnect`, `controllerAccept`, `controllerDisconnect`) and the bar's control requests,
  each sent once after the target is read again (`controllerAct`), and its
  Download and Online Change (`controllerDeploy`, §6.1).
- The status bar shows the selected target as the sidebar names it, then the
  state of its controller bar (§6.1) in lower case, with an icon for the bar's
  tone: for example `truST: Line 3 not connected` or `truST: Line 3 running ·
  debugging`. A running Simulator shows its speed and whether it runs or is
  paused instead (specification 35, B9.2). A runtime that answers without a
  connection, such as one started outside the extension or the project's own
  runtime right after it is selected, is `not connected` until Connect, from
  the bar or from any other surface, connects it (§6.1). The language server
  names the runtime the extension is connected to (`selection`'s entry of that
  runtime): the project's own runtime by its own name (§5.1); else the name the
  extension gave the runtime, which is the debug session's target name or, for
  a runtime that answered Connect but keeps debugging disabled, the name
  Connect was given; else `runtime` for a local control socket, else the
  endpoint without its scheme. The side panel's list, the status bar and HMI
  Live name it the same way (specification 39 §11 item 6). Live Values' header names the runtime it shows the same way
  (`liveValues`' `targetLabel`, §4.3): online with or connected to the
  project's own runtime, by its own name (§5.1), whichever action connected it (the side
  panel's Connect, Live Values' Start or the canvas's) and whatever name that
  action gave the debug session; online with or connected to another runtime,
  with or without a debug session, by the name saved for its endpoint, else the
  name Devices & Connections gives it (§5.1), as the Target list names it; else
  the debug session's target name. The Simulator keeps its own name.

### 6.10 The Rust crate's build diagnostics

The Simulator's build of a project with Rust POUs, at a launch and at Update
running simulation, puts the compiler's errors and warnings of the project's
crate in Problems, each at its place, with the source `truST (rustc)`
(specification 48 RU-44). After each such build, whether it succeeds or fails,
the debug adapter sends the custom event `trustBuildDiagnostics`: its `source`,
and its `diagnostics`, each with its file's absolute `path`, its `severity`
(`error` or `warning`), the compiler's `code` (`null` without one), its
`message`, and `line`, `column`, `end_line` and `end_column`, 1-based, a column
in UTF-16 code units and the end after the last character (specification 11
§6.8.1c). The extension shows them as they are, in place of the last build's: a
build without diagnostics clears them, and they stay after the session ends until
the next build. They lie in `.rs` files, so they do not gate (§6.6).

## 7. Libraries

- Libraries is reachable from the project sidebar and `Open Libraries`.
- It loads and packages the shared truST theme, uses shared buttons, and MUST
  NOT establish a private token layer.
- OSCAT and PLCopen Motion are curated. Catalog installation remains hidden
  until its backend exists. Empty copy is
  `No libraries added. Add OSCAT, PLCopen Motion, or your own.`
- Failed add remains an alert with `Fix and retry`; success clears stale error.
- Installed/update state comes from the project's vendored copy, preferring its
  package version over stale project information.
- Counts use correct singular/plural grammar.
- The symbol browser supports complete-collection search and pagination,
  declaration detail, copy, and insertion into a visible Structured Text
  `VAR` block.
- Read-only files use `View source`; updates name the target version.
- The panel's entries (status, version, update offer, symbols with their
  declaring line and insertion snippet) and every edit it makes (vendoring
  OSCAT or PLCopen Motion into `libraries/<folder>`, a local library's
  `[package] version = "0.1.0"` manifest template only after the user agrees,
  the Git pin's selector, the dependency entry) are answered by the language
  server's `trust-lsp.projectLibraries`; Plant is added by the HMI Builder's
  bundled-library install, whose packages, nested dependencies, files and
  manifest entry the language server's `trust-lsp.hmiLibraries` answers. `View source` opens the library's first `.st` or
  `.pou` file in path order and appears only when one exists.

## 8. Shared HMI and visual-editor contract

### 8.1 Shared theme and runtime placement

- SFC, Statechart, Ladder, and Blockly use the truST sidebar for lifecycle and
  Live Values for values. They MUST NOT embed runtime, I/O, runtime-settings,
  or compile-diagnostics panels.
- They retain the shared Structured Text generation, launch, attach, and debug
  command route from `17-visual-editors-runtime-unification.md` sections 1-4.
- Devices & Connections, Control Studio, and all four visual editors consume
  `src/webview/theme.css`; React/inline styles consume shared
  `src/webview/theme.ts` roles. Parallel private theme layers are forbidden.
- Shared protocol roles are `protocolBlue`, `protocolOrange`,
  `protocolGreen`, `protocolCyan`, `protocolRed`, `protocolPurple`, and
  `protocolMuted`. Shared topology roles are `roleHostBg`,
  `roleHostBorder`, `roleRuntimeBg`, `roleRuntimeBorder`, `roleEndpointBg`,
  `roleExternalBg`, and `roleExternalBorder`. The CSS layer MUST expose the
  corresponding `--trust-protocol-*` and `--trust-role-*` tokens.
- Filled primary actions use VS Code button background, hover, and foreground
  roles, never focus/accent as the fill.
- Shared theme defines dark-high-contrast, light-high-contrast, and
  forced-colors behavior for surfaces, inputs, borders, identity, primary
  actions, and focus outlines.
- Default minimap/statistics overlays MUST NOT obscure the program.

### 8.2 HMI

The HMI Builder editor and its pages are specified in
`docs/specs/39-hmi-builder.md`.

### 8.3 Common authoring shell

- All four editors share product header, workspace, canvas, inspector, section,
  button, and input treatment. Inspectors name their actual surface.
- Right-pane order is `Tools`, `Edit`, `View`, with one Fit View placement.
- Preview ST does not write; Generate ST writes or offers to save the companion.
- Invalid SFC, Statechart, and Blockly models offer `Open as text` in VS Code's
  default text editor for the same file.
- Ladder contacts/coils resolve mapped variables and show symbol and address
  separately. Edit strokes are neutral; live power flow owns live wire color.
- The EtherCAT ladder fixture maps `%MX1.0` to the symbol `Step0Active`.
- Blockly derives workspace, toolbox, flyout, block, and category presentation
  from shared theme and counts all live workspace blocks.

### 8.4 SFC, Statechart, and visual hygiene

- SFC Add Step, Split, and Join place nodes relative to the graph and reframe
  after mutation commits.
- SFC transitions use an IEC-style perpendicular bar and offset condition
  label. Backward/skip routes use side handles; initial steps are distinct.
- Statechart import, Add State, and Auto Layout reframe after mutation.
  Spacing and side routes leave room for labels.
- Product/semantic colors outside theme modules use shared CSS/React roles;
  private hex/RGB colors are forbidden.
- Network, SFC, and Statechart grids use the shared grid-line role.
- Blockly toolbox labels use normal foreground. Generated-code actions use
  shared buttons and no emoji; layout CSS does not override button chrome.
- Parse failures use user-facing `Could not open…` recovery, not
  `Editor Error`.

## 9. Tooling and example truth

- Extension-test and development binary resolution MUST honor
  `CARGO_TARGET_DIR` before the repository `target` directory. This is a
  developer-workflow contract, not a visual claim.
- OPC UA and ADS server examples expose scan-driven globals: `TankLevel`
  increments by `1.0` during continued ST execution. OPC UA derives
  `PumpRunning` from `TankLevel > 50.0`; ADS derives it from
  `TankLevel > 40.0`.
- When optional local runners are present, they MUST prove a before/after
  change to `TankLevel`, not merely read its static initializer. Their absence
  is not evidence that a runner executed.

## 10. Proof limits and remaining authority gaps

- Source-contract tests do not prove rendered visibility, focus order,
  keyboard accessibility, responsive behavior, or contrast ratios.
- Workflow-copy assertions do not prove produced VSIX contents.
- Positive focus/invocation of shared Run and Live Values from every visual
  editor requires a rendered journey; removal of duplicate panes is not that
  proof.

## 11. Existing authoring workflow contracts

### 11.1 Native Testing and snippets

- Native Testing MUST discover the test declarations of specification 22
  ("Test POU discovery": `TEST_PROGRAM`, `TEST_FUNCTION_BLOCK` and a `PROGRAM`
  with `{attribute 'test'}`), run all or one selected test through the registered
  test command, and project pass/fail results into the test-controller state.
- Refresh MUST remove results for declarations that disappeared and preserve
  results for declarations that remain.
- The language server finds the tests (`trust-lsp.testDiscovery`) by
  specification 22, Test POU discovery: namespace-qualified names and one-based
  declaration lines, from an open editor's text where a file is open; without
  named files, every `.st` and `.pou` file in any letter case (19 §3) below the workspace
  folders outside `node_modules`, `target` and `.git`. A test runs in the
  nearest folder at or above its file that holds `src` or `sources`, else in
  its workspace folder; a `trust-dev test` result belongs to the test with the
  same file, line, kind and name, the name in any letter case.
- The snippet contribution MUST be registered under identifier-friendly
  aliases. Its JSON MUST parse and contain the required declaration patterns.
- A snippet syntax check proves validity only after affirmative parser/LSP
  analysis completes. Observing an initially empty diagnostic collection is
  not proof of valid Structured Text.

### 11.2 OPC UA browse-to-save identity

- A browsed OPC UA leaf's raw `node_id` is its protocol identity. Display
  labels, sanitized identifiers, and tree paths MUST NOT replace or merge that
  identity.
- React/tree keys prefer raw `node_id`, then the source node ID, then the path.
  Leaves with colliding sanitized IDs or equal paths but different raw NodeIds
  remain distinct and preserve browse order.
- A leaf without a raw NodeId cannot be saved. Saved points round-trip the raw
  NodeId and the apply-ready data type; generated variable names are
  deterministic and valid identifiers.
- Write access requires both server-writable evidence and explicit user
  opt-in. Username mode carries credentials; anonymous mode does not.
- Connection assembly requires a usable endpoint and at least one usable
  point. Browse failures use one product recovery action and human-facing text,
  never raw backend status tokens.
- Saving the ticked leaves adds one connection to the project's OPC UA client
  (specification 11, communication apply mutation and security): every
  connection that the client file holds stays with its login, and a server
  that it already reads under the same name and endpoint gets the leaves that
  it does not bind yet.
- Browse follows the server's continuation points up to the configured depth and
  node limits. When a limit stops the tree, the browse result carries a warning
  naming that limit, and no truncated tree looks complete.

### 11.3 PLCopen import and export workflow

- Import and export cancellation is side-effect free. Missing input, missing
  project, missing runtime binary, malformed XML, and command failure produce
  actionable, operation-specific errors. The runtime binary is missing when
  Node cannot start it and names the failure by the code `ENOENT`; the words
  of an error never decide it, so a failure that only says `not found` is a
  failed run with its own text.
- Import into a nonempty target and export over an existing file require
  explicit confirmation before mutation.
- Successful import and export preserve the selected project/file identity and
  complete atomically from the extension user's perspective.
- PLCopen interchange carries Structured Text bodies. A POU with a Ladder (LD),
  FBD or SFC graphical body is skipped with its diagnostic (`PLCO215` to
  `PLCO217`); the visual editors have no PLCopen interchange of their own.

### 11.4 Visual-model transformations and generated execution

Every rule about a Ladder, Blockly, Statechart or SFC program is the language
server's (crate `trust-visual`). The editors draw the program and handle the
pointer (drag, snap, the wire being drawn); they reach every rule through
these commands and show the answers:

| Command | Answers |
|---|---|
| `trust-lsp.visualCompanion` | the Structured Text companion and runtime entry of a program |
| `trust-lsp.visualSources` | the glob of every visual program, for the save hook and Sync |
| `trust-lsp.visualValidate` | the editor's Validate: the problems of a program |
| `trust-lsp.visualParse`, `trust-lsp.visualFormat` | a file as the editor's model, and the model as file text |
| `trust-lsp.visualEdit` | an edit the editor stores in the file |
| `trust-lsp.visualNew` | the name rule and the file of a new program |
| `trust-lsp.visualImport` | the shape check and the file name of an imported copy |

- Ladder edits preserve deterministic IDs, ordering, declaration
  reconciliation, branch topology, and auto-route geometry. A new element,
  rung, branch node or wire gets the smallest free numbered id of its kind
  (`contact_1`, `rung_2`, `edge_<rung id>_3`), and a new timer, counter,
  compare or math block the smallest free instance name (`T_1`, `C_1`,
  `CMP_1`, `MATH_1`) with its operands declared as locals. Invalid shortcut or
  topology requests fail without partial mutation.
- A number typed into the Ladder properties panel (timer preset in
  milliseconds, counter preset, position X or Y) is read by the language
  server (`trust-lsp.visualEdit` `setNumber`) as JavaScript's `Number(text)`
  reads it: a decimal number with an optional sign, fraction and exponent, or
  a `0x`, `0o` or `0b` integer, with blanks around it. A timer preset is
  rounded half up and a negative one becomes 0; a counter preset is rounded
  half up; a position snaps to the 20-unit grid. Blank, non-numeric or
  non-finite text is refused with a message under the field, and nothing is
  stored. Dragging an element snaps it in the editor.
- The text and choice fields of the Ladder properties panel (an operand, a
  type, a timer's or counter's instance and connections, a block's operator)
  are stored by the language server (`setField`): a choice field takes only
  the values of specification 16 §3, and any other value is refused with a
  message under the field. A changed operand reconciles the implicit locals
  (specification 16 §5). Toggling a contact (`toggleContactType`) turns NO
  into NC and back.
- Deleting a Ladder element (`removeElement`; 1 November 2026) takes its term
  out of the rung's logic, as CODESYS and TwinCAT do: its wires go with it,
  and each node that fed it is wired to each node it fed unless another path
  still joins the two. A series element closes the gap (`A AND X` without `X`
  is `A`), and an element that was a parallel leg on its own leaves the other
  legs (`A OR X` without `X` is `A`). Its implicit locals that no element
  names any more are removed. Clear wiring (`clearWiring`) removes every wire
  of the rung, which then runs as one series chain from left to right.
- Blockly lowering preserves connected statement order, control-input slots,
  variable identity, and deterministic inference for supported untyped numeric
  variables.
- SFC topology validation accepts a well-formed parallel split/join and rejects
  missing continuations or fewer than two branches.
- The SFC companion executes the chart by IEC 61131-3 §6.7 as
  `sfc-profile.md` ("Execution of a visual SFC") states it: a parallel split
  enters all its branches together and a join leaves them together when every
  branch's last step is active and its conditions hold; transitions clear
  together, in priority order; actions run with final scan under the
  qualifiers N, R, S, L, D, P, SD, DS, SL, P1 and P0 of Table 59, with their
  durations; each step is read as `<step>.X` and `<step>.T` (Table 54). A
  transition's Priority field in the SFC editor's properties sets its
  `priority` (a whole number from 0, the lowest first; empty for none), which
  Validate checks.
- Ladder, Blockly, Statechart, and SFC execution authority is the generated
  Structured Text companion `<base>.st` and runtime entry
  `<base>.visual.runtime.st` (`17-visual-editors-runtime-unification.md` §3).
  Companion generation preserves declared symbols, addressed globals,
  topology, and event/action inputs. Saving a program, Sync Structured Text,
  and an editor's Generate write the same two files; no other Structured Text
  file is written for a visual program.
- A direct address that a program names becomes one global
  `ld_io_<address>` that the runtime entry declares `AT` the address, typed by
  the address size (`03-variables.md` §5: `X` `BOOL`, `B` `BYTE`, `W` `WORD`,
  `D` `DWORD`, `L` `LWORD`); a declared variable keeps its declared type at its
  address. An address written in a comment, a pragma or a string literal of
  the companion, such as a Blockly comment block's text, is only text: it is
  neither declared nor rewritten. A text written like an address that the
  runtime's address parser refuses (such as `%IX0.9`) makes a Ladder program
  untranslatable.
- A Ladder operand or a Statechart action target written like an address that
  the runtime refuses makes the program untranslatable; an output is never
  skipped silently.
- Text the companion writes is Structured Text: strings use the escapes `$'`
  and `$$` (`01-lexical-elements.md` §9), and a name or message inside a
  generated comment cannot end the comment or, in a `//` comment, the line.
- A Blockly chain that leads back to itself is reported as a warning and left
  out of the companion.
- Statechart Validate refuses a chart its companion cannot be made of: no `id`,
  no state, or an action mapping in use without an action type. The editor's
  action-mapping panel shows the actions that states and transitions name
  without a mapping, and the mappings nothing names, as the language server
  answers them.
- The Statechart auto-transition timer and an action-mapping value are read
  by the language server from the text typed (`trust-lsp.visualEdit`
  `afterDelay`, `mappingValue`). A blank timer removes the delay; otherwise
  the timer is a number of milliseconds from 0 (read as `Number(text)`, its
  fraction dropped), and other text is refused with a message while the
  transition keeps its delay. A mapping value of exactly `true` or `false` is
  a Boolean, text that reads as a finite number is that number, and any other
  text, blank text included, is kept as text.
- A webview asks its host for every dialog, since VS Code's webview sandbox
  ignores `alert`, `confirm` and `prompt`. The Statechart's Add action mapping
  asks for the name in VS Code's input box; the language server refuses a
  blank name or one that a mapping already has, and gives the new action a
  mapping that writes `TRUE` to `%QX0.0` (`trust-lsp.visualEdit`
  `addMapping`). Deleting a mapping asks in a modal VS Code warning. Ladder's
  Find and replace asks for the symbol or address and its replacement in VS
  Code's input boxes, Escape on either asking nothing more, and says how many
  it replaced.
- SFC Validate checks the chart on the canvas and refuses a chart its
  companion cannot be made of (`sfc-profile.md`, "What Validate refuses");
  saving, Preview ST and Generate ST show those findings instead of a
  companion. Preview ST shows the companion without writing a file; Generate
  ST writes the companion and runtime entry. An action's duration is typed as
  a `TIME` literal and checked by the language server.
  A file whose steps or transitions are not lists, or a parallel split or join
  without `branchIds`, opens with the reason instead of failing.
- Saving a Statechart keeps the chart's `id`; saving an SFC keeps its `name`
  and metadata (`author`, `description`, `created`, `version`) and sets
  `metadata.modified` to the time of the save.
- A Statechart file names each state once and starts in one state. A new
  state (`trust-lsp.visualEdit` `addState`; 2 November 2026) gets the smallest
  free name `State<n>` and the id `state_<name>`; adding an initial state
  while one exists is refused with the reason. Saving a chart in which two
  states share a name, or more than one state is initial, is refused with the
  reason and writes nothing, since the file would keep only one of the two
  states or one start.
- Deleting SFC nodes and transitions (`deleteSelection`) deletes the selected
  ones and every transition into or out of a deleted node, as the language
  server answers them.
- The runtime entry runs the companion in one task with
  `INTERVAL := T#20ms` and `PRIORITY := 1`.
- Ladder division is Structured Text division: a zero divisor faults as it
  does in Structured Text (`16-ladder-profile-trust.md` §4).
- The editors have no execution engine, runtime controls, runtime settings or
  I/O pane of their own (`17-visual-editors-runtime-unification.md` §5): a
  visual program runs through its runtime entry, and its values show in Live
  Values.
- A new program's name is trimmed and may end with the suffix of its kind,
  which is cut; what remains must be one or more letters, digits, hyphens or
  underscores. The new file is the template of its kind with that name.
- An import accepts a JSON file of the shape of its kind: a Ladder program has
  a `networks` array, a Blockly workspace a `blocks.blocks` array, a Statechart
  `id` and `states`, an SFC `name`, `steps` and `transitions`. The copy keeps
  the file name and gets the suffix of its kind when the name lacks it, so it
  opens in its editor and gets its companion.
- An imported Ladder, Statechart or SFC file that already lies inside the
  workspace folder opens where it is; a file outside it, and every Blockly
  workspace, is copied. A file lies inside the folder when the folder's names
  begin its path, name by name, so `/ws-other/a.sfc.json` is not inside `/ws`.
  On Windows and macOS, whose file systems ignore case, the names match in any
  case, as VS Code compares paths there.
- Creating a Ladder, Blockly, Statechart, or SFC program opens the new file in
  its visual editor, in the active editor group and with focus. With
  `trust.visual.openStructuredTextCompanionOnCreate` on, the generated
  Structured Text companion is written and opens beside it without taking
  focus; with it off, no companion opens, and the companion is written only
  when `trust.visual.generateStructuredTextCompanions` is on.
- While `trust.visual.openVisualEditorsAutomatically` is on, a `.ladder.json`,
  `.statechart.json`, `.sfc.json`, or `.blockly.json` file opened as text also
  opens in its visual editor. A file already shown in its visual editor in the
  current window session stays in the text editor, so `Open as text`
  (section 8.3) keeps working.

#### 11.4.1 Execution engines and runtime panes removed

The TypeScript Ladder, Blockly, Statechart and SFC executors, their runtime
clients, the embedded runtime and I/O panel, its controller and bridge, and
the PLCopen Ladder interchange that only tests reached were removed on
26 October 2026 with the tests that locked them. No editor-specific component
defines visual execution: the generated Structured Text is the only execution
path, and its rules are tested in `trust-visual`.

### 11.5 HMI authoring

HMI authoring workflows are specified in `docs/specs/39-hmi-builder.md`.

### 11.6 Libraries, project creation, persistence, and focused recovery

- Library dependency edits preserve unrelated manifest structure. Path and Git
  dependencies parse deterministically; a Git dependency has exactly one
  reviewed pin selector; update and removal mutate only the selected entry.
- Library code actions are offered only for known OSCAT or PLCopen Motion
  symbols when the corresponding dependency is absent.
- The panel reads `[dependencies]` by the language server's own rules,
  including `[dependencies.<name>]` tables. An updated entry keeps its place
  and the comment above it, a new entry ends `[dependencies]`, and a removed
  entry takes the comment directly above it. A Git pin of 7 to 40 hexadecimal
  digits is `rev`, an optional `v` followed by `<digits>.<digit>` is `tag`,
  anything else is `branch`. Library code actions come from the language
  server: a QuickFix `Add <library> to this project` that runs
  `trust-lsp.libraries.add`.
- Create Project is cancellation-safe at every prompt, requires confirmation
  before using a nonempty target, produces parseable/buildable ST and TOML, and
  resolves single-root and multi-root workspace targets deterministically.
- Created control-lesson projects MUST persist their lesson identity and exact
  project location. The language server keeps that record of copies, a file in
  the extension's global storage, replaced whole, which reads back in every
  window of the profile as §3.2 requires of the landing intent; VS Code's
  `globalState` does not, and a value written there just before the window
  reloads to open the copy can be lost. Windows of the profile that record
  copies at the same time take turns, so that each copy is kept. Lesson ids
  that an earlier version kept in `globalState` still count as opened, and the
  copies it recorded there are still offered and count as the record's copies
  do. The record is additive, so two copies of one lesson remain independently
  reopenable and creating a project MUST NOT imply that its lesson is complete.
  Continue may select only a retained location whose project still exists. A
  deleted or moved location remains a visible project record with explicit
  recovery guidance; it MUST NOT be silently replaced by another copy or by a
  newly created project. A retained-copy action asks the language server for
  the lesson's copies again and uses a QuickPick of their exact saved
  locations; a missing location offers Locate moved folder or Cancel. Without
  the language server's answer it says why and offers nothing.
  The generic Open existing folder picker remains separate from Create another
  copy.
- Visual right-pane width persistence uses stable per-editor keys, clamps
  configured bounds, prefers VS Code webview state, falls back to local
  storage, and falls back again to the default for invalid values. It governs
  authoring panes only.
- Compile reports actionable missing-runtime and report-version mismatch
  recovery. Runtime source options preserve explicit include globs and apply
  documented defaults only when they are absent.
- The simulator compiles the files its runtime source options choose: the
  include globs below the project folder (`**/*.{st,ST,pou,POU}` by default),
  less the exclude globs and the files whose first 20 lines hold an ignore
  pragma (`@trustlsp:runtime-ignore` by default), plus the entry, which is
  always taken, and the sources of the project's local package dependencies.
  Another project inside that folder (a folder with its own `runtime.toml` or
  `trust-lsp.toml`), such as the one of a runtime that `fleet.toml` names, has
  a program of its own: its files stay out, unless an include glob names its
  folder. An entry inside such a project starts that project's program: its
  files are taken, and those of a project around it stay out.
  One implementation (`trust_runtime::runtime_sources`) serves the debug
  adapter and the language server. This selection is not the build's:
  `trust-runtime build` and `check` take every source below `src/`, while the
  simulator keeps marked test sources out (specification 38 §3).
- Before a debug session starts, every `PROGRAM … : <type>` entry of its
  CONFIGURATION names a PROGRAM that those sources declare, by its
  namespace-qualified name or, for a type without a namespace, by its own
  name; test programs (`TEST_PROGRAM`, or a `PROGRAM` with `{attribute 'test'}`,
  specification 22) and configuration instances declare no PROGRAM type. Otherwise the session does not start, and the message names
  the unknown types (`trust-lsp.runEntry`). An open editor's text counts
  instead of its file.
- A debug session starts from a CONFIGURATION file: a Structured Text file
  below the workspace folders, outside `node_modules`, `target` and `.git`,
  whose syntax declares a `CONFIGURATION` (the word in a comment does not
  count). With several, Start lets the user pick; an automatic start takes the
  one it started from last, else the only one in the workspace folder of the
  active Structured Text file, else the first by path, and notes its choice in
  the debug output (`trust-lsp.runEntry`).
- The Simulator's Start in the side panel and in Devices & Connections starts one
  project: the one that Compile checked, which in Devices & Connections is the
  project that it shows. Only that project's CONFIGURATION files count, never those
  of another project of the workspace nor of a runtime inside the project's folder
  that `fleet.toml` names. The compile that this start made just before decides
  whether the program is in order, not Problems, which can lag behind files that
  changed outside the editor (§6.6). Whatever refuses the start is shown as its
  reason with the Simulator, and nowhere else. The
  window has one Simulator: on the canvas of another project it is stopped, says
  that it runs another project now, and its Start ends that one first.
- Without one, Start writes a default CONFIGURATION that runs one PROGRAM in
  task `MainTask` every resource cycle. Its `RESOURCE` and task interval are
  the `[resource]` name and `cycle_interval_ms` of the project's
  `runtime.toml`, which a build requires the program to match (specification
  11 §6.8.1d), else `Res` and 10 ms, the simulator's cycle without one
  (specification 13). Its PROGRAM is one that the active file declares, else
  one that the simulator's sources declare: Start lets the user pick among
  several, and an automatic start takes the active file's first, else the
  first by name. The file goes to the workspace folder of that PROGRAM's file,
  else the only folder, else the folder the user picks (an automatic start:
  the active file's folder, else the first). It is `configuration.st`, else
  the first free name of `configuration_2.st` to `configuration_100.st`; an
  existing file is never overwritten.
- Live Values MAY retry a bounded transient-busy mutation. The retry does not
  authorize immediate success before a newer runtime state confirms the
  mutation.

## 12. Project configuration files

§5.9 defines the settings and their owners. This section covers editing
the files as text. A matching filename below an HMI path such as
`hmi/pages/io.toml` belongs to the HMI (specifications 14 §6.6.12 and
39 §15.1).

### 12.1 Colours

- VS Code has no support of its own for TOML, so the extension contributes the
  language `toml` (`TOML`) for every file whose name ends in `.toml`: its line
  comment is `#`, its brackets are `[]` and `{}`, and it closes a bracket and a
  quote as they are typed, a quote not inside a string or a comment.
- A TextMate grammar (`source.toml`) colours the parts of TOML 1.1, the version
  that the runtime reads, each by the colour that the active theme gives its
  scope:
  - a table's heading `[a.b]`: the heading as `markup.heading.table.toml`,
    which the themes set in bold, its name as `entity.name.type.table.toml` and
    its brackets as `punctuation.definition.table.begin.toml` and
    `punctuation.definition.table.end.toml`; an array of tables' heading
    `[[a.b]]` the same with `array-table` in place of `table`; a `.` in a dotted
    name or key as `punctuation.separator.dot.toml`;
  - a key, bare, quoted or dotted, in a table or an inline table:
    `support.type.property-name.toml`, as a key of a JSON file, and the `=`
    after it as `keyword.operator.assignment.toml`;
  - a string: `string.quoted.double.basic.toml`,
    `string.quoted.single.literal.toml`,
    `string.quoted.triple.basic.block.toml` or
    `string.quoted.triple.literal.block.toml`, with its quotes as
    `punctuation.definition.string.begin.toml` and
    `punctuation.definition.string.end.toml`. In a basic string, an escape that
    TOML 1.1 knows (`\b`, `\t`, `\n`, `\f`, `\r`, `\e`, `\"`, `\\`, `\xHH`,
    `\uHHHH` and `\UHHHHHHHH`) is `constant.character.escape.toml`, a
    multi-line basic string's line-ending `\` is
    `constant.character.escape.line-ending.toml`, and any other escape is
    `invalid.illegal.escape.toml`;
  - an integer, with `_` between its digits:
    `constant.numeric.integer.decimal.toml`,
    `constant.numeric.integer.hex.toml`,
    `constant.numeric.integer.octal.toml` or
    `constant.numeric.integer.binary.toml`; a float, with a fraction or an
    exponent, and `inf` and `nan`: `constant.numeric.float.toml`;
  - an offset or local date-time, a local date and a local time:
    `constant.numeric.datetime.toml`;
  - `true` and `false`: `constant.language.boolean.toml`;
  - an array's brackets and commas: `punctuation.definition.array.begin.toml`,
    `punctuation.definition.array.end.toml` and
    `punctuation.separator.array.toml`; an inline table's the same with
    `inline-table` in place of `array`;
  - a comment: `comment.line.number-sign.toml`, its `#` as
    `punctuation.definition.comment.toml`.
- Only an entry's value is coloured as a value. A line that is no heading,
  entry or comment, such as a `[` just typed at the start of a line, leaves the
  colours of the lines below it as they were.
- In VS Code's default themes, Dark 2026, Light 2026 and High Contrast, and in
  Dark Modern, Light Modern, Dark+ and Light+, a heading's name, a key, a
  string, a number, a Boolean and a comment have six different colours. The
  other built-in themes colour by their own design, as they colour a JSON file:
  High Contrast Light, for one, gives a string and a Boolean one colour.
- The colours decide nothing about a file's content: what a setting means and
  whether it is right come from the language server.

### 12.2 Hover

- Hovering a heading or a setting in `runtime.toml`, `io.toml`,
  `simulation.toml`, `ads.toml`, `opcua_client.toml`, `fleet.toml`,
  `trust.toml` or the project's settings file, `trust-lsp.toml` (also named
  `.trust-lsp.toml` or `trustlsp.toml`), shows what it is, in this order
  (owner, 11 December 2026, checklist G630):
  1. On the first line, its full name, the kind of value that it takes and
     whether the file must give it: `` **`runtime.web.auth`** · text · optional ``.
     A heading, `[runtime.mesh]` or `[[resource.tasks]]`, is a section or a
     list of sections, and a setting is a key that is bare, quoted or dotted, in
     a table or an inline table. The kinds are text, whole number, number,
     `true` or `false`, section, a list of one of these, and a table of names
     and texts or of names and sections, whose names the user chooses, such as
     the mesh's `subscribe` or `trust.toml`'s `[services]`. A setting that
     takes more than one kind names each: `simulation.toml`'s `seed` is a whole
     number or text.
  2. What the section is for or what the setting does, without the sentence
     that says what leaving it out means.
  3. **Values**, for a setting of fixed choices: one line for each value, in
     the order of the setting's list, written as the file writes it, `"token"`
     in quotes and `500000` bare, with what it means and the other spellings that
     the file accepts for it. A table of names whose values are of fixed
     choices, such as `trust-lsp.toml`'s `[diagnostics.severity_overrides]`,
     lists them as **Values of each entry**, and a name in it, such as `W003`,
     is described by them.
  4. **Settings**, for a heading: one line for each setting of the section, in
     the order of their names, with its kind, `required` where the section must
     give it, its values or else the first sentence of its description, and its
     default. A list of sections and a table of names of sections list
     **Settings of each entry**, and the heading of an entry that the user
     names, `[tasks.Fast]` or `[services.recipe]`, lists its own settings.
  5. **Default:** what leaving it out means, on a line of its own.
  6. A link to the file's page of the configuration reference.
  - Hovering one part of a dotted name describes the name up to that part: in
    `[runtime.mesh]`, `runtime` describes `[runtime]`.
  - A setting in an entry of a list of sections, a `[[resource.tasks]]` table
    or an array of inline tables, is named below the list with `[]`, as the
    runtime's own messages name it: `resource.tasks[].name`.
  - Whether the file must give a setting, or have a section, holds where the
    file has the section around it: the file need not have
    `[runtime.openot.persistence.sqlite]`, but where it has it, it must give
    `path`.
  - A key that the file accepts under a second name has a hover of its own,
    which names the other key: `driver` for the `name` of an entry of
    `io.toml`'s `[[io.drivers]]`.
  - In `io.toml`, a setting inside a driver's `params` is the driver's own, and
    the driver describes it. The driver is the one that the setting's entry of
    `[io] drivers` names, by `name` or `driver`, or in the single-driver form
    the `[io]` table's `driver`, by any name of the driver (`modbus_tcp` names
    `modbus-tcp`). The setting is named below `params`, as the hover names
    `params`: `io.drivers[].params.unit_id`, `io.params.input_points[].scale`.
    Where no driver is named, or the driver describes no settings, a key inside
    `params` has no hover. The `modbus-tcp`, `mqtt`, `gpio`, `ethercat`,
    `analog`, `pwm`, `counter` and `can` drivers describe their settings, also
    those of a table inside `params`, such as `mqtt`'s `sparkplug`, and those
    of a list's entries, such as an `ethercat` module's `model` or a `can`
    receive's `id`; `simulated` and `loopback` take none.
  - In `simulation.toml`, a plant's settings have a hover, also its
    parameters, each naming the models that take it, its actuator's, its
    uncertainties' and its validity range's, and a plant event's.
  - In `ads.toml`, a connection's settings, its points' and an array
    dimension's have a hover, named below their lists:
    `connections[].points[].dimensions[].upper`.
  - In `opcua_client.toml`, a connection's settings and its points' have a
    hover, named below their lists: `connections[].points[].node_id`.
  - In `fleet.toml`, a runtime's settings have a hover, named below their
    list: `runtime[].control_endpoint`.
  - In `trust.toml`, the settings of a service, a task, a program instance and
    a global have a hover, named below the name that the user gives:
    `services.recipe.heartbeat`; so do a measurement's in `[timing.measured]`,
    below its POU's and its target's names. A binding's key, a variable's path,
    is a name that the user chooses.
  - In `trust-lsp.toml`, a package's settings in `[dependencies]` have a
    hover, named below the name that the user gives the package:
    `dependencies.MyLib.path`. So do a library's settings and those of its
    dependencies, named below their lists, `libraries[].dependencies[].name`,
    a target's, `[package]`, which a package's own settings file gives, and the
    runtime's own keys, `[build] debug` and `embed_source` and `[signing] key`.
- A value, a comment, a key that the file does not accept, and a name that the
  user chooses whose value is neither a section nor a value of fixed choices,
  such as a binding's variable or a peer's path in the mesh's `subscribe`, have
  no hover.
- The hover reads the file as it is typed: an unfinished line elsewhere in the
  file does not stop it, and a heading below an array or inline table that is
  not closed yet still heads the settings under it.
- truST adds nothing else to the file, beyond the errors of §12.3 and the
  links and warnings of `trust-lsp.toml` (specification 14 §6.6.12): another
  extension's formatting, completion or outline of TOML files works as it does
  without truST.
- The descriptions are those of the program that reads the file, the runtime,
  or for `trust-lsp.toml` the language server and, for the keys that the
  runtime reads when it builds and runs the project, the runtime too: a
  setting that both read shows what each does with it, the language server's
  description first. Each description is kept beside the field that its
  program reads the setting into, and a test fails for a setting without one,
  so every setting that a program describes has a hover (specification 14
  §6.6.12).
- The values of a setting of fixed choices, with what each means, are kept by
  the program that reads the file, beside the check that it makes of the
  setting's value, and a test ties each list to its check: the check takes each
  listed value and each of its other spellings, also in capitals where the
  description says that the case does not matter, and refuses a value of none
  of them. `runtime.execution_backend`, which is kept only so that older files
  still load, and `bundle.version`, whose description names the one value that
  it takes, list no values; nor does a setting whose values follow a pattern,
  such as an `ads.toml` point's `type`, or that takes values of more than one
  kind, such as `seed`.

### 12.3 Errors while typing

- While `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or
  `opcua_client.toml` is open, VS Code shows what the runtime refuses in it, in
  the runtime's own words, as an error in the file and in Problems, and updates
  it as the file is typed (owner, 10 December 2026, checklist G587 D;
  `simulation.toml` since checklist G669, 13 December 2026). The check is the
  one that Compile makes of the file's text (`trust-runtime check`,
  specification 11 §6.8.1c), so the error goes when the file passes it; for
  `simulation.toml` it is the simulation's own reading of the file when the
  runtime starts. A check that needs more than the file's
  text, such as whether the program declares the `[resource]` that the file
  names, comes with Compile and Start; the names of the program's variables
  that the file holds are underlined as §12.6 says.
- The runtime reports the first thing that it refuses, so one error shows at a
  time; once it is fixed, the next one, if there is one, shows.
- The error marks the place that the refusal names:
  - where the text is not TOML, such as a text without its closing `"`: the
    place where TOML's reading stops;
  - a key that the file does not take, such as a misspelt one: the key;
  - a value of the wrong kind, `cycle_interval_ms = "ten"`: the value;
  - a setting that a section must give and leaves out: the section's heading;
  - a value that the runtime refuses: the setting that its message names, as
    the hover names it. `resource.cycle_interval_ms must be >= 1` marks
    `cycle_interval_ms` in `[resource]`; `io.drivers[1].name must not be
    empty` marks the `name` of the second driver, as the runtime counts from
    0; `connections 'line-b' ams_port must be >= 1` marks the `ams_port` of
    the connection `line-b`. Where the file leaves the setting out, as for
    `runtime.tls.cert_path required when TLS is enabled`, the error marks the
    nearest section around it that the file has, `[runtime.tls]`. Where
    several entries of a list have the setting, such as two
    `[[resource.tasks]]`, it marks the one in the entry that holds a text that
    the message quotes; where the message quotes none, it marks the nearest
    section around them that the file has once;
  - a message that names no setting of the file but quotes a text that one key
    of the file holds: that key;
  - a message that quotes a text that one list of the file holds: that text,
    such as a plant's command source `"Main.Levels[1]"` in `simulation.toml`,
    which the simulation refuses as neither an address nor a program variable;
  - else the file's first line.
- The error's code is that of Compile's issue for the file: `config.runtime`,
  `config.io`, `config.simulation`, `config.ads` or `config.opcua_client`. The error goes when the
  file closes; Compile's own issues stay until the next Compile, as they do
  for the sources.

### 12.4 Completion

- In the files that §12.2 names, VS Code's suggestions offer what the place in
  the file takes, from the descriptions that the hover shows (owner, 10
  December 2026, checklist G587 E). They open as the file is typed, and with
  Ctrl+Space. A suggestion of a heading or a key shows the kind of value that
  it takes and whether the file must give it, as the hover's first line does,
  and beside it the hover itself.
- **A heading.** On a line that begins with `[`: the file's sections by their
  full names, `[runtime.web]`, and each list of sections with its double
  brackets, `[[resource.tasks]]`, in the order of their names, each followed by
  the sections below it. A section that the file has already is left out,
  except one that belongs to an entry of a list, such as `[plants.parameters]`
  of a `[[plants]]` entry, which each entry may have. Choosing one writes the
  heading in place of the brackets on the line and what they hold.
- **A key.** Where a key begins or is being typed, on a line of a section or in
  an inline table, `{ … }`: the keys that the section takes and does not give
  yet, in the order of their names, as the hover's **Settings** lists them. In
  a `[runtime.mesh]` that gives `enabled = true`, they are `auth_token`,
  `connect`, `listen`, `plugin_versions`, `publish`, `role`, `subscribe`, `tls`
  and `zenohd_version`.
  - Choosing a setting writes `name = `. Where the setting offers values
    (below), their suggestions open at once.
  - A key that takes a section or a table of names, such as a driver's
    `params` or the mesh's `subscribe`, writes `name = { }` with the cursor
    between the braces, and a key that takes a list of sections, such as a
    plant's `actuators`, writes `name = [{ }]` with the cursor in the first
    entry's braces, as the examples write them. For a section and a list of
    sections, the suggestions of the keys of the section or entry open at
    once.
  - Where an `=` already follows the key at the cursor, choosing one changes
    the name only.
  - In `io.toml`, a driver's `params` offers the settings of the driver that
    its entry names, as its hover lists them (§12.2).
  - A key that the section gives already is left out, except the key at the
    cursor. In an entry of a list, only the keys of that entry count, so each
    `[[resource.tasks]]` entry offers `name`, and each inline table of
    `actuators = [{ }]` an actuator's settings.
- **A value.** After a setting's `=`: a setting of fixed choices offers its
  values as the file writes them, each with what it means, such as `"peer"`,
  `"client"` and `"router"` for the mesh's `role`; a `true` or `false` setting
  offers `true` and `false`; and a setting whose default is one value offers
  that value, such as `"0.0.0.0:5200"` for the mesh's `listen`. The default is
  marked `default` and selected first. Choosing one writes it in place of the
  value at the cursor, after a space where the `=` has none.
- Nothing is offered in a comment, after the complete heading or entry of a
  line, inside a list's brackets other than in an inline table there, such as
  an entry of `actuators = [{ }]`, or on a line that TOML cannot read up to the
  cursor.
- The suggestions come from the language server. Another extension's
  suggestions for TOML files show beside them.

### 12.5 Comments in the examples

- The configuration files of the examples and tutorials carry comment lines
  written from the descriptions that the hover shows (owner, 10 December 2026,
  checklist G587 C: "comments in all examples and tuturials", and, with the
  hover in place, one line for the file and one for each section, "yes to all
  your suggestions"). They are every file that §12.2 names below `examples/`
  and below a library's `examples/` folder. A reader without the hover, on a
  device over SSH, in the Web IDE, on GitHub or in a support mail, still sees
  what the file and each of its sections are.
- **The file.** Its first line names the file, says what it is and links its
  reference page:
  `## runtime.toml: the runtime's settings. Reference: https://johannespettersson80.github.io/trust-platform/reference/config/runtime-toml/`.
- **A section.** Directly above the first heading of each section that the
  file's description describes, one short line, of at most 100 characters, says
  what the section is: the first sentence of its description, which ends with a
  period where the description goes on after a colon. Above `[runtime.web]` it
  is `## The built-in web server.`. A section that later headings repeat, an
  entry of a list of sections or a section below one, such as each
  `[[resource.tasks]]` or each driver's `[io.drivers.params]`, has the line
  above its first heading only. A section that the user names, such as
  `[tasks.Fast]` in `trust.toml`, has the line of the table that holds such
  sections, above the first of them. A heading that the description does not
  describe has none. A description whose first sentence is too long for the
  line is shortened at its source, which the hover shows as well.
- No line describes a single setting: the hover and the reference page do.
- The lines that begin with `##` are written from the descriptions: a test
  fails while an example's lines differ from what the descriptions give, and
  the same code rewrites them. Every other comment stays as it is written,
  above the section's line where it stands above a heading.

### 12.6 Names of program variables

- Some settings name a variable of the program, and VS Code links such a name
  to the variable's declaration (owner, 10 December 2026, checklist G589: "yes
  to all your suggestions", on the proposal that a variable that a
  configuration file names "shows its Structured Text declaration on hover,
  goes to it, is underlined where the program declares no such variable, and
  follows a rename of the variable"). The settings are:

  | File | Setting | What the name names |
  | --- | --- | --- |
  | `io.toml` | `tag` of each entry of `mappings` in the `params` of an `mqtt` driver, also named `mqtt-tcp`: `[io.params]` under `driver = "mqtt"`, or an entry of `[[io.drivers]]` | a variable that a program instance declares, by the instance's name and its own: `MainInstance.Green` (specification 32 §5) |
  | `runtime.toml` | each text of `publish` in `[runtime.mesh]` | a variable, or a member or an array element below one: `TempA`, `Main.Tank.Level`, `Main.Levels[2]` |
  | `runtime.toml` | each value of `subscribe` in `[runtime.mesh]`, the variable that takes the other runtime's value; the name before it, `"Plant-1:TempA"`, is the other runtime's | a variable, or a member or an array element below one, as in `publish`, that is no constant: `RemoteTemp`, `Main.Tank.Level`, `Main.Levels[2]` (specification 11, "Data sharing") |
  | `runtime.toml` | `path` of each `[[runtime.web.hmi.write]]` rule, without the spaces around it, which the runtime ignores; in a path that ends with `.*`, the part before it, whose points the rule covers; a path with a `:` names another runtime's value and is not read here | a point that the runtime HMI writes, as an HMI binding's path names it: a global variable, a program instance, or a variable, a member or an array element below one; before `.*`, also a namespace (specification 39 §7 item 2, §12.8): `Loop.Setpoint`, `Loop.Tuning.*` |
  | `runtime.toml` | `variable` of each `[[runtime.observability.alerts]]` alert, without the spaces around it, which the runtime ignores | a value that the historian records, by the name that the historian gives it: a global variable, `Instance.Variable`, a member or an array element (specification 11, "Runtime historian recording and export contract"): `Main.Temp`, `Main.Timer.ET`, `Main.Levels[1]` |
  | `runtime.toml` | `producer_instance`, and each text of `producer_instances`, in `[runtime.openot]` | a function block instance that a program instance declares, by the instance's name and its own: `Main.OotProducer` (specification 27 §12.1) |
  | `opcua_client.toml` | `var` of each entry of `points` | a global variable, by its name, which may begin with `global.`: `conveyor_speed` or `global.conveyor_speed` |
  | `ads.toml` | `var` of each entry of `points` | a global variable, by its name: `line1_temp` |
  | `simulation.toml` | each text of `command_sources` and of `feedback_targets` of a `[[plants]]` plant that is no address, which begins with `%`, and no `pid:` target; a text that is no path of names, such as `Main.Levels[1]`, is the runtime's to refuse (§12.3) and is not read here | a variable of the program that holds a number, by its path as `publish` names a variable, but without an array element: `Main.Command`, `gCommand`, `GVL_IO.lrPumpCommand`, `Main.Valve.Position` (specification 46 §13.1, §13.2) |
  | `simulation.toml` | the path after `pid:` in a text of `feedback_targets` | an instance of the Control library's `PID`, whose measurement the plant gives: `pid:Main.TIC101` (specification 46 §13.2) |
  | `trust.toml` | each text of `writes` of a service, `[services.<name>]` | a variable that the service may write, by its path as `publish` names a variable: `Recipe.target`, `Line.Tank.Level`, `Main.Levels[2]` (specification 48 RU-63) |

- A variable is named as the runtime names it (specification 10 §11.1.2): a
  global by its name, `TempA`, or a program instance's variable by the
  instance's name and the variable's, `Main.Speed`. In `publish`,
  `subscribe` and a service's `writes`, where no global has the name, a
  variable's name alone names the
  variable of that name of the one program instance that declares one; an MQTT
  `tag` always names the instance. A program instance has the name that the
  configuration gives it, `Main` in `PROGRAM Main WITH Fast : MainProgram;`;
  in a project without a configuration, each program runs under its own name
  (specification 10 §11.1.3). A member follows with its name,
  `Main.Tank.Level`, and an array element with its index within the declared
  bounds, `Main.Levels[2]` for `Levels : ARRAY[1..3] OF REAL`. Names are
  compared without regard to case (IEC 61131-3 §6.1.2). The historian,
  though, compares an alert's `variable` with the names that it records with
  letter case counting (specification 11), so such a `variable` that differs
  from them only in case is underlined, while its hover and Go to Definition
  find the variable.
- **Hover.** Hovering such a name shows what hovering the variable's
  declaration in its source shows, over the whole name. Hovering the setting's
  key still describes the setting (§12.2).
- **Go to Definition** on such a name opens the source at the declaration of
  the variable or member that it names; for an array element, at the array's
  declaration. In a write rule's `path` that ends with `.*`, the name is the
  part before it, and so for the hover and a rename.
- **Rename and Find All References.** Renaming in the program's sources what
  such a name names, a global variable, a namespace, a program instance (in a
  project without a configuration, a program), a variable or a member,
  renames it in the name as well, part by part, and changes no other byte of
  the file: renaming `Level`, the output of `FUNCTION_BLOCK Tank`, to `Height`
  changes `Main.Tank.Level` to `Main.Tank.Height` and `Main.Tanks[2].Level` to
  `Main.Tanks[2].Height`; renaming the program instance `Main` to `Line1`
  changes `Main.Speed` to `Line1.Speed` and a plant's `pid:Main.TIC101` to
  `pid:Line1.TIC101`, and leaves `Speed`, a variable's name alone; renaming
  the global `conveyor_speed` to `belt_speed` changes
  `global.conveyor_speed` to `global.belt_speed`. Find All References lists
  each such part beside the program's own references. A part counts where Go
  to Definition follows its name and the part names what Go to Definition
  finds from the place in the source where the rename or Find All References
  starts; the name is read against the program as it is before the rename. So
  a name stays as it is where it names nothing, or names what its setting does
  not name, such as a member in an MQTT `tag`, and so does the key of a
  `subscribe` entry, the other runtime's name. The files are those of the
  table above in the runtime project that holds the source, the nearest
  folder above it that holds `runtime.toml` or whose `bundle` folder holds
  one, and in each workspace folder's runtime project (the workspace folder,
  else its `bundle` folder, §6.7), each as the editor holds it where it is
  open.
- **Underline.** A name that names no variable as its setting names one is
  underlined, and Problems lists it from truST with the code
  `config.variable` and a message that says why:
  - as an error where the runtime refuses to start with it, or fails its
    first scan: an MQTT `tag` (specification 32 §5), a point's `var` in
    `opcua_client.toml` and `ads.toml`, and a producer of `[runtime.openot]`,
    which the runtime reads after each scan (specification 27 §12.2); a
    plant's command source or feedback target, with which the plant faults
    at its first publish (specification 46 §13.2); and a text of a service's
    `writes`, with which the build refuses the project, so that it never runs
    (specification 48 RU-63);
  - as a warning where the runtime runs and leaves the name out: a text of
    `publish`, which it does not publish, and a value of `subscribe`, which
    takes no value. The warning's message ends `The runtime leaves it out.`
  - as a warning, a write rule's `path`, which then covers no point, so that
    no control writes through it: the message ends `The rule covers no
    point.`; and an alert's `variable`, which the historian then does not
    compare, so that the alert never fires: the message ends `The alert never
    fires.`
  - as a warning, a value of `subscribe` that names a constant, or a member or
    an element of one, for which the runtime refuses each sample as it refuses
    a write to a constant (specification 11, "Data sharing"): `` `Main.Limit` is
    a constant: the runtime refuses each sample for it. ``. Go to Definition and
    the hover still lead to the constant's declaration.

  The messages, with the name as the file writes it and its leading part as far
  as it names something:
  - a first name that names nothing: ``The program declares no global variable
    `line1_tmp`.`` for a point's `var`, or ``The program declares no namespace
    `Utilty`.`` where a name follows it; ``The program has no program instance
    `Mian`.`` for a `tag` and a producer; ``The program declares no variable
    `Speedd`.`` for `publish`, `subscribe`, a service's `writes` and a
    plant's command source or feedback target, also after `pid:`; ``The program declares no global
    variable, program instance or namespace `Lop`.`` for a write rule's `path`
    and an alert's `variable`. A producer of one name: ``A producer names a
    function block instance of a program instance, as
    `Program.Instance`.`` A `tag` of one name that exactly one program
    instance declares as a variable, as the runtime's refusal says
    (specification 32 §5): `` `Speed` leaves out its program instance: write
    `Main.Speed`. ``; a `tag` of another single name, or a text that is no
    path, such as `Main..Speed`: ``An MQTT tag names a program instance's
    variable, as `Instance.Variable`.``; in another setting, a text that is no
    path has the message of a first name that names nothing;
  - in `publish`, `subscribe` and a service's `writes`, a variable's name
    alone that more than one program instance declares: ``More than one program instance declares
    `Mode`: `Backup.Mode`, `Main.Mode`.``, the instances in order of name;
  - a later name that names nothing: ``Program instance `Main` has no variable
    `Sped`.``, ``Namespace `Utility` has no `Presure`.``, or below a variable
    `` `Main.Tank` has no member `Lvl`. ``; a temporary variable, which no
    instance holds, is no variable here;
  - an index outside the array's declared bounds, with another number of
    indices than the array has dimensions, or after what is no array:
    `` `Main.Levels` has no element `[4]`. ``;
  - a name of something other than its setting names: `` `TempA` is a global
    variable; an MQTT tag names a program instance's variable, as
    `Instance.Variable`. ``, `` `Main.Speed` is a variable of a program
    instance; a point's `var` names a global variable. ``, `` `Utility` is a
    namespace; `publish` names a variable. ``, and so for `subscribe`;
    `` `Utility` is a namespace; a write rule's `path` names a point, or with
    `.*` the points below one. ``; `` `Main` is a program instance; an alert
    names a value that the historian records. ``; `` `Main.Line.Producer` is a
    member; a producer names a function block instance of a program instance, as
    `Program.Instance`. ``; `` `Utility` is a namespace; a plant takes a
    variable. ``; `` `Utility` is a namespace; a service writes a variable of
    an elementary type, an enumeration or a subrange. ``; and after `pid:`, `` `Utility` is a namespace; `pid:` names an
    instance of the Control library's `PID`. ``. What a name names is said as a
    namespace, a global variable, a program instance, a variable of a program
    instance, a member, a member of an array element, or an array element;
  - a name of an instance of a program, a function block or a class, which
    holds no value of its own (specification 44 §13.3): `` `Main.P101` is an
    instance of `Pump`, which holds no value of its own. ``, but not in a write
    rule's `path`, where an instance is a point whose method commands the
    rule's role governs (specification 39 §21.2); and a producer that names a
    variable that is no function block instance: `` `Main.Speed` is no
    function block instance; a producer names a function block instance of a
    program instance, as `Program.Instance`. ``;
  - a plant's command source or feedback target that names a variable whose
    value the plant does not convert to a number or from one (specification 46
    §13.1, §13.2), such as a string, a time, an enumeration's value, a structure
    or an array: ``A plant converts only a `BOOL`, an integer, a bit string,
    `REAL` or `LREAL`, and `Main.Label` is none.``; after `pid:`, what is no
    instance of the Control library's `PID`, as the runtime tells it (an
    instance of `Control.PID` or of a block derived from it, or of a block named
    `PID` with the members `ParametersValue` and `StateValue`), such as a
    variable, a program instance or an instance of another block:
    `` `Main.Speed` is no instance of the Control library's `PID`. ``; and an
    instance of the Control library's `PID` without the members that hold the
    measurement, from a library older than the plants' extension:
    `` `Main.TIC101` is a `PID` without the simulation members `HeldMeasurement`
    and `MeasurementHeld`. ``;
  - a text of a service's `writes` that the build refuses beyond a name that
    names nothing (specification 48 RU-63; specification 44 §5.14):
    - a constant, or a member or an element of one, which no write changes
      (IEC 61131-3 §6.5.4): `` `Main.Limit` is a constant: the build refuses
      a service that writes it. ``;
    - a value that a service's write cannot give as one value, whose type,
      through any alias, is a structure, a union, an array, a reference, a
      pointer or an interface: `` `Main.Recipe` is a structure; a service
      writes a variable of an elementary type, an enumeration or a
      subrange. ``, with a union, an array, a reference, a pointer or an
      interface named in its place;
    - a variable that the service gives again: `` `[services.recipe]` writes
      this variable already, as `Main.target`. ``; and one that a service
      before it gives: `` `[services.recipe]` writes this variable already,
      as `Main.target`: a variable has one service that writes it. `` Two
      texts give one variable where they name the same variable, member or
      element, so that `MAIN.TARGET` gives `Main.target`, and where they
      name two values in the backing of one `STRUCT OVERLAP` that lie at the
      same place and are of the same type, which share their storage
      (specification 02 §3.6), whichever members and elements reach them, as
      the build tells variables apart by their place and their type, one type
      for each layout and meaning (specification 48 RU-63). A member of the
      overlap lies at its relative address; below it, a structure's field
      lies where `SIZEOF` lays it out, and an array's element at its position
      in row-major order times its element type's `SIZEOF` (specification 29
      §1): in a `STRUCT OVERLAP` that holds `words AT %B0 : ARRAY[0..1] OF
      WORD` and `tail AT %B2 : WORD`, `frame.words[1]` and `frame.tail` give
      one variable. A `BOOL` in the backing, a member of the overlap at a bit
      address or a byte address or a structure's field there, takes its bit
      of its byte, a type of its own apart from an array's `BOOL` element,
      which fills its byte (specification 02 §3.6, specification 44 §5.8):
      `flag AT %X40.0 : BOOL` and `flags[0]` of
      `flags AT %B40 : ARRAY[0..1] OF BOOL` give two variables, and
      `whole AT %B41 : BOOL`, `bit AT %X41.0 : BOOL` and the first `BOOL`
      field of a structure at `%B41` one. A union's
      variants are variables of their own (specification 02 §3.7). The
      running program holds each of them, one after another where a
      structure of them would hold them (specification 44 §5.8), and so
      does a backing: a union's variant lies there at that place, and a
      union there takes the bytes of all its variants, more than its
      `SIZEOF`, the largest variant's, in a structure and as an array's
      element too. With `Cell : UNION count : INT; level : INT;
      END_UNION`, `a AT %B0 : Cell` and `b AT %B0 : Cell`, `frame.a.count`
      and `frame.b.count` give one variable, and `frame.b.level` lies at
      byte 2, apart from `frame.a.count`; a `WORD` after a `Cell` in a
      structure lies 4 bytes after its start, and element 1 of an
      `ARRAY[0..1] OF Cell` 4 bytes after element 0.
      (14 December 2026, checklist G696: the editor told such values apart by
      the shapes of their paths, and compared only members at one relative
      address and the same member or element below two of them; a union's
      variant in a backing had no place there, so two members of one union
      type at one address were told apart by their names.) The
      services are read in the order in
      which the file first names each, by a heading or a key, and each
      `writes` in its order, as the build reads them: after
      `services.first.heartbeat`, `services.second.writes` and then
      `services.first.writes`, `first`'s writes come before `second`'s. The
      later text is underlined; a text that the build refuses for another
      reason is not compared;
    - a text that the build does not read as a path, such as one with a
      space in a name (`Main. target`), has the message of a first name that
      names nothing;
  - not a write rule's `path`, a plant's command source or feedback target,
    nor a text of a service's `writes`, that goes on to a property of the
    instance of a function block or a class (`Main.V1.Setpoint`): the runtime
    HMI writes, a plant reads and writes, and a service writes a property that
    the program keeps as an alias of a variable (specification 39 §7 item 2;
    specification 44 §5.8, whose name lookup finds such an alias), and the
    editor does not tell such an alias from a property that computes its
    value. A rename of what the steps before the property name renames them
    there too;
  - not a producer that names the hidden `OotProducer` that the compile
    session gives a program with a variable that has an OpenOT attribute
    (specification 27 §10.3), such as `Filler.OotProducer`, though no source
    declares it: it has no hover and goes nowhere, and a rename of the program
    instance renames it there too. `OotProducer` of a program without such a
    variable is underlined as a name that names nothing: ``Program instance
    `Main` has no variable `OotProducer`.``;
  - an alert's `variable` that names a value but no name that the historian
    records with a number (specification 11): ``The historian records
    `Main.Mode` as text, which an alert does not compare.`` for a string, a
    character or an enumeration's value; in `allowlist` mode, where no
    `include` entry records it, each entry read as the runtime decodes it, also
    one written with an escape, ``No `include` entry records `Main.Speed`.``;
    ``Letter case counts: the historian names it `Main.Speed`.``; for a
    structure, an array or another variable whose values the historian names
    below it ``The historian names the values below `Main.Recipe` by their own
    names, such as `Main.Recipe.Temp`.``; otherwise ``The historian does not
    record `Main.Target`.``. Each ends `The alert never fires.` These are told
    only where the editor lists the names that the historian records: not while
    `mode` names no mode, nor in a program that holds more than 100,000 values
    (see Patterns).

  A program's `VAR_GLOBAL` is a global, named by its own name, as the runtime
  lifts it into the global table (specification 10); a namespace's global is
  named below its namespace, `Utility.Pressure`, as it keeps its qualified
  name, and so is the `VAR_GLOBAL` of a program that a namespace declares:
  `Cell.Shared`, not `Shared`, for `PROGRAM Filler` in `NAMESPACE Cell`. The
  underline follows the program: it comes and goes as the sources
  change, an open source as it is typed. An empty text is not underlined, nor
  is a name of a file in a folder whose program the editor does not analyse.
  It is not the runtime's refusal of the file's text (§12.3), and both show
  where both apply.
- **Patterns.** Four lists of `runtime.toml` hold glob patterns over the
  names of the program's variables, in which `*` stands for any text, `?` for
  one character and `[...]` for one of a set (owner, 10 December 2026, checklist
  G589, the proposal that a pattern shows its matches on hover and a pattern
  that matches nothing is underlined). The runtime compares letter case in
  them, so `main.speed` does not match `Main.Speed`:

  | Setting | The names that its patterns match |
  | --- | --- |
  | `expose` in `[runtime.opcua]` | the variables that the OPC UA server can publish: each global by its name and each variable of a program instance as `Instance.Variable`, but no instance of a function block or a class, no hidden variable (specification 10 §4.8) and no variable of a type that the server does not publish (specification 11, "OPC UA server surface, security, and cold start") |
  | `expose` in `[runtime.ads_server]` | the globals that the ADS server can publish, each as `global.Name`, or `<namespace>.global.Name` with a `symbol_namespace`, and by its name alone, but no instance and no global of a type that the server does not publish, a `STRING` declared longer than the file's `max_string_bytes` among them (specification 11, "ADS server runtime publication and lifecycle") |
  | `writable` in `[runtime.ads_server]` | the globals that the patterns of `expose` publish, named as there |
  | `include` in `[runtime.observability]` | the variables that the historian can record: each global by its name and each variable of a program instance as `Instance.Variable`, a structure and an instance of a function block or a class by each of its members (`Main.Recipe.Temp`, `Main.Timer.Q`), and an array by each of its elements, named by its declared subscripts (`Main.Levels[1]`), each of a type that the historian records (specification 11, "Runtime historian recording and export contract"); an entry that equals a name records it, though as a pattern its `[1]` matches only the character `1` |

  A name is the variable's as its declaration writes it, as the runtime names
  it; the server's limit on how many it publishes, `max_nodes` or
  `max_symbols`, does not count here.
  - **Hover.** Hovering a pattern shows how many names it matches, then those
    names, one on each line and in the order of their names: **Matches 3 of
    the 12 variables that the OPC UA server can publish**, then `Main.Level`,
    `Main.Speed` and `Pressure`. The ADS server's names are listed as it
    publishes them, `global.Level`. The hover lists at most 20 names and then
    says how many more the pattern matches. Hovering the setting's key still
    describes the setting (§12.2). The historian records every variable while
    `mode` is `all`, its default, and `include` chooses what it records only
    in `allowlist` mode: in `all` mode the hover of an `include` entry ends
    with ``While `mode` is `all`, the historian records every variable:
    `include` chooses what it records only in `allowlist` mode.``
  - **Underline.** A pattern that matches no name is underlined as a warning,
    and Problems lists it from truST with the code `config.pattern`:
    ``No variable that the OPC UA server can publish matches `Main.Spd*`: the
    server publishes nothing for it.``, ``No global that the ADS server can
    publish matches `global.Lvl`: the server publishes nothing for it.``, or
    ``No global that `expose` publishes matches `global.Setpont`: it makes
    nothing writable.``, or ``No variable that the historian can record
    matches `Main.Lvl*`: the historian records nothing for it.`` Where a name
    matches it when letter case is ignored, the message ends with the first
    such name: `` Letter case counts: `Main.Speed` differs from it only in
    case.`` An `include` entry is underlined only in `allowlist` mode, where
    it chooses what the historian records.

  A text that is no glob pattern, such as `Main.[`, is neither listed nor
  underlined here: the runtime refuses the file (§12.3); nor is a pattern of
  `writable` while a pattern of `expose` is no glob pattern, nor a pattern of
  the ADS server while its `max_string_bytes` is no whole number from 1, which
  the runtime refuses. A pattern that
  the file writes with an escape or as a multi-line string, such as
  `"global.\u0054empA"`, which the runtime reads as `global.TempA`, is neither
  listed nor underlined, as its text in the file is not the pattern, but it
  counts as the runtime reads it: such a pattern of `expose` publishes its
  globals to `writable`. A pattern that
  holds a `%`, which only the name of a directly represented variable such as
  `%IX0.1` holds (IEC 61131-3 §6.5.5, Table 16), is neither listed nor
  underlined either: the editor does not list those variables. Nor is an
  `include` entry where the program holds more than 100,000 values, counting
  the value of each variable, member and element, each element as one at
  least, such as one of a structure without members, and each instance of a
  function block or a class: the editor does not list so many, so that a
  large array, or a bound mistyped as one, does not hold it up. An empty
  text is not underlined, nor is a pattern of a file in a folder whose program
  the editor does not analyse. The hover and the underline follow the
  program, as a name's do.
- The program is what the editor analyses for the project, its sources and
  libraries, with the text of each open source as it is typed. A name that
  names nothing of the program shows no variable's hover and goes nowhere.

### 12.7 Settings tables of the reference pages

- The reference pages of `runtime.toml` list every setting of the file in
  tables written from the descriptions that the hover shows (§12.2), so that a
  page and the hover cannot disagree (16 December 2026, checklist G591: the
  page had fallen behind the runtime, with settings that it did not list, such
  as all of `[runtime.realtime]`, and paths, defaults and rules that the
  runtime does not have). The pages are its reference page and Runtime Cloud
  Profiles (`docs/public/reference/config/runtime-cloud.md`), which holds the
  sections of `[runtime.cloud]`.
- Each section of the file has one table, below its heading on one of the
  pages: every table below the file's top level, such as `[runtime.tls]`, and
  the entries of a list of tables, such as `[[resource.tasks]]`, named
  `resource.tasks[]`. Sections that have the same settings, such as the
  `postgresql`, `timescaledb` and `sqlserver` sections of
  `[runtime.openot.persistence]`, may share one table. A table of names, such
  as the mesh's `subscribe`, is a setting, not a section.
- A table has the columns Setting, Kind, Default and Description, and a row
  for each setting of the section, in the order of their names, as the hover's
  **Settings** list them: the setting's name; its kind, as the hover names it;
  `required` where the section must give the setting, else its default as the
  hover's **Default** line gives it, without the closing full stop of a default
  of one sentence, or `—` where the description gives none; and its
  description without its default, followed for a setting of fixed choices by
  **Values**, each value as the file writes it with what it means and its
  other spellings. A section within the section is a row too, and has a table
  of its own.
- A table stands between the lines `<!-- settings: <section> -->` and
  `<!-- /settings -->`, which the page does not show; the first names each
  section that shares the table. Everything else on the pages is written by
  hand: what a section is for, rules between settings, and examples.
- A test of the language server keeps the tables: it fails while a table
  differs from what the descriptions give, while a section of the file has no
  table or more than one, while a table names a section that the file does
  not have, and while sections that share a table have different settings.
  The same code writes the tables when `TRUST_WRITE_REFERENCE_TABLES` is set.
