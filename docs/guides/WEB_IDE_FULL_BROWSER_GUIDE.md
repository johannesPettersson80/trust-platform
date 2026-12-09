# Web IDE Browser Guide

This guide covers the product Web IDE hosted by `trust-runtime` at `/ide`.
It is separate from the static `docs/demo/` showcase.

## Scope

The `/ide` surface is the runtime-hosted browser IDE for real project work:

- project selection/open flow (including no-bundle startup)
- workspace tree navigation
- file create/rename/move/delete
- multi-tab editing with save/format/build/test/validate workflows
- language intelligence (diagnostics, hover, completion, highlights of a symbol's uses,
  definition, references, rename), which the runtime's analysis of the project answers, so a
  definition or a reference in a file that no tab holds is found too

## Start the Web IDE

1. Standalone IDE mode (no runtime cycle):
   `trust-runtime ide serve --project /path/to/project --listen 127.0.0.1:18080`
2. Runtime-hosted mode:
   `trust-runtime run --web --project /path/to/project`
3. Open:
   `http://127.0.0.1:18080/ide`

Notes:

- `trust-runtime config-ui serve ...` is still accepted as a deprecated alias for `ide serve`.
- If startup has no active project, use the IDE "Open Folder" flow to select a workspace root.

## Rename a symbol

Put the cursor on a name and press `F2`, or run **Rename symbol** from the command palette
(`Ctrl+Shift+P`), then type the new name.

- The IDE saves the open tabs first: like a build, the rename runs on the saved files.
- The runtime renames the symbol in every `.st` file of the project, also in files that no tab
  holds, and writes each file that changes. The status line says how many places in how many
  files changed, and each open tab of a changed file shows its new text.
- The editor takes no keys until the rename is done.
- A rename that cannot be done changes no file, and the status line names the reason, for example
  ``Rename failed: `END_IF` is a reserved IEC keyword``, or a tab whose changes could not be saved.
  When the runtime cannot write one of the files, it puts back the files it wrote before, so the
  project is as it was.
- Names do not depend on case in Structured Text, so a rename to another spelling, such as `Pump`
  to `PUMP`, changes only the places spelled otherwise and writes only their files.
- When the runtime's answer does not arrive, for example because the network dropped, the status
  line says `Rename got no answer` and each open tab shows its file as the runtime holds it, renamed
  or not.

## Core API Surface

Session/capability:

- `GET /api/ide/capabilities`
- `POST /api/ide/session`
- `GET /api/ide/project`
- `POST /api/ide/project/open`

Workspace/filesystem:

- `GET /api/ide/tree`
- `POST /api/ide/fs/create`
- `POST /api/ide/fs/rename`
- `POST /api/ide/fs/move`
- `POST /api/ide/fs/delete`
- `GET /api/ide/fs/audit`

Documents/language:

- `GET /api/ide/files`
- `GET /api/ide/file`
- `POST /api/ide/file`
- `POST /api/ide/diagnostics`
- `POST /api/ide/hover`
- `POST /api/ide/completion`
- `POST /api/ide/document-highlight`
- `POST /api/ide/definition`
- `POST /api/ide/references`
- `POST /api/ide/rename`
- `POST /api/ide/format`
- `GET /api/ide/symbols`

Settings:

- `POST /api/ide/runtime-toml/remove-key` returns a `runtime.toml` text without one key and
  writes nothing. The settings panel uses it when an optional setting is emptied or reset: an
  empty Control Endpoint leaves the platform default, and an empty control or mesh token is
  removed instead of written as an empty string, which the runtime refuses.
- `POST /api/ide/runtime-toml/edit` returns a `runtime.toml` text with keys set and removed, and
  writes nothing. Its body is `{"text": …, "set": [{"section": "runtime.web", "key": "listen",
  "value": "0.0.0.0:8080"}], "remove": [{"section": …, "key": …}]}`. Every other line and comment
  stays, and an edit whose result is not a valid `runtime.toml` is refused. The Hardware tab saves a
  communication link's fields this way and then writes the text with the version that it read, so
  a `runtime.toml` changed meanwhile is refused as a conflict instead of overwritten. An MQTT,
  Modbus/TCP or EtherCAT link is a driver of `io.toml`: Hardware saves it through the I/O
  configuration route. Only the fields that you change are saved, and a field that you empty takes
  the driver's default. The route keeps each
  driver's `enabled` and stored secrets, and refuses an enabled driver whose values the runtime
  refuses, with the driver's reason.
- `POST /api/ide/io/edit` changes the drivers of `io.toml` in place. Its body is
  `{"expected_revision": …, "edit": …}` with one of these edits:
  - `{"set": {"driver": 1, "name": "modbus-tcp", "params": {"unit_id": 5}}}` changes parameters of
    the driver at that place among the drivers that `GET /api/ide/io/config` lists, the first at 0,
    with that name. A parameter set to `null` is left out, and one set to the value that it holds
    stays as written. A table, an array or an array of tables, such as an EtherCAT bus's
    `[[io.params.modules]]`, is set part by part and keeps its form.
  - `{"add": {"name": "modbus-tcp"}}` adds a driver of that name after the last one, with the values
    that `trust-runtime comm schema` gives a new connection. The runtime's own I/O, its `gpio`,
    `simulated` or `loopback` driver, is added once: where `io.toml` holds one, the add writes
    nothing. A name that is no I/O driver, such as `opcua`, whose server `runtime.toml` sets, is
    refused.
  - `{"remove": {"driver": 1, "name": "modbus-tcp"}}` removes that driver, named as for a `set`. The
    last driver gives way to the `loopback` driver, since `io.toml` needs one.
  - `{"replace": {"name": "simulated"}}` puts one driver of that name, with the values of a new
    connection, in the place of every driver.

  Every other line and comment stays, the safe state among them; a stale revision is refused as a
  conflict, and an enabled driver whose values the runtime refuses is refused with the driver's
  reason. The answer gives the new `revision`, as `config` the configuration that a read now gives,
  and, for an add or a replace, as `driver` the place of its driver. Hardware's canvas saves each of
  its changes this way: a change of a module's field, with every field of that driver that you
  changed since it read the configuration; a module that you add from the palette, which then shows
  what is stored; a module that you remove, which removes its driver with every module of it; and a
  preset. The standalone IDE's route is `POST /api/config-ui/io/edit`, with the runtime's
  `runtime_id`.

Build/test/validation:

- `POST /api/ide/build`, `POST /api/ide/test` and `POST /api/ide/validate` start the task on the
  saved files. Their body is optional. Its `unsaved`, `[{path, content}]`, lists the open tabs
  that still hold unsaved changes after the IDE saved them. The server starts no task while one
  of those tabs holds other text than the IDE shows of its file. It answers 409, naming the
  files (specification 11, "Unified Web IDE task contract").
- `GET /api/ide/task`

Before a task starts, the IDE saves the open tabs. A save can fail: another session saved the
file first, the file is read-only, or the IDE is offline. Then the task does not start, and the
notice `Build did not start: …` names the files. Save or undo their changes, then use Retry.
Errors in the editor do not stop a Build: the build reports them itself, with their files.

Deploy:

- `POST /api/ide/deploy` starts the deploy task (below). It takes `unsaved` as the tasks do.
  `GET /api/ide/task` reports it, with `accept_broken_bindings_offered` when the runtime refused
  the program only for the HMI bindings that it breaks.

Health/telemetry:

- `GET /api/ide/health`
- `POST /api/ide/frontend-telemetry`

## Saving

The IDE saves a tab 800 milliseconds after you stop typing, when you choose **Save** (`Ctrl+S`, or
`Cmd+S` on macOS), and before Build, Validate, Test or Deploy. A tab whose changes no save has
written yet shows a dot. Keys that you type while a save is under way stay unsaved until the next
save writes them. A tab's saves run one at a time, so a slow link to the runtime cannot make a
save fail against your own earlier save (specification 11, "Unified Web IDE editor save contract").

Until a tab's file holds the tab's text, the browser keeps the text as a draft. If you reload the
IDE or open the file again before a save has written the draft, the IDE shows the draft as unsaved
changes. A save that fails keeps the draft.

A save that gets no answer, because the link to the runtime is slow or drops, says `Save failed` and
keeps your text. The IDE sends that save again before the next one, so a save that the runtime had
written after all is never reported as a conflict with your own save.

**Format document** (in the command palette, `Ctrl+Shift+P`) changes the tab only when you have not
typed in it or opened another tab while the format was under way. Otherwise your text stays as it is,
and the status line says that the format was skipped: run it again.

## Deploy

With the Online panel connected to a runtime, **Deploy** puts the project on that runtime
(specification 11, "Unified Web IDE deploy contract"). The IDE server runs the deployment as one
task, and the task panel shows each step:

1. It asks the runtime for its state and its platform.
2. It builds the project for the runtime's CPU. When the project has an HMI, a
   `hmi/screen.toml`, it reads the project's HMI too.
3. The runtime checks the deployment, the project's HMI included, while its program still runs.
4. It takes the runtime's deployment hold, so that no other client installs, rolls back or starts
   a program on the runtime until the deployment ends, and stops the runtime's program.
5. It installs the new program, with the project's HMI, and starts it cold: its RETAIN variables
   take their initial values. The start ends the hold.
6. It waits until the new program runs.

A refusal at step 3 stops nothing, and the runtime keeps running its program. The task's output
names each binding that is in the way as `<file>:<line>: <message>`:

- **The project's HMI does not fit the new program**, for example a page that binds a variable
  that the program no longer has. Fix the binding in the project's pages, then deploy again.
- **The new program breaks bindings of the runtime's HMI**, for a project without an HMI of its
  own. The IDE then offers **Deploy Anyway**, which deploys the project to the same runtime again
  with those bindings accepted. The program runs, and those bindings show "not in running program"
  on the runtime's HMI until that HMI is updated.

While another client deploys to the runtime, from another IDE or with `trust-runtime ctl install`
for example, the runtime refuses the hold at step 4. The task then ends before the stop with
"another client is deploying to this runtime: try again when its deployment has ended", and the
runtime keeps running its program. A task that ends without the new program running gives the hold
back, so the next Deploy can start at once.

A runtime of an earlier release cannot check a deployment before its program stops, nor the
project's HMI against the new program. The IDE then deploys the program without the project's HMI,
says so in the task's output, and the runtime keeps its HMI. Such a runtime cannot hold a
deployment either: the task says so and deploys without the hold.

## Validation and Evidence


Implementation contract/spec:

- `docs/internal/runtime/trust-runtime-web-ide-full-specification.md`

Checklist and evidence:

- `docs/internal/testing/checklists/web-ide-full-implementation-checklist.md`
- `docs/internal/testing/evidence/web-ide-full-checklist-evidence-2026-02-15.md`

Accessibility/collaboration references:

- `docs/guides/WEB_IDE_ACCESSIBILITY_BASELINE.md`
- `docs/guides/WEB_IDE_COLLABORATION_MODEL.md`
