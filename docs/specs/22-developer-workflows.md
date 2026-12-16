# Developer Workflow Contract

This document defines normative truST behavior for developer-facing source
discovery and project-scoped Git commits. It does not define IEC 61131-3
language semantics.

## Project initialization

When the product wizard initializes Git, an existing `.git` directory, a
symbolic link that resolves to a directory, or a valid worktree `gitdir:` file
means the project is already initialized. An ordinary or malformed `.git`
file, a worktree marker whose target is absent or not a directory, a dangling
or non-directory symbolic link, and any other filesystem object are errors;
the wizard must not silently report Git initialization success. Without an
existing marker, initialization requires an available `git` command and a
successful `git init` exit status.

The guided CLI, browser setup, and automatic first-run wizard must leave a
coherent runnable project rather than a collection of independently valid
files. A selected resource name and cycle interval are applied to
`runtime.toml`, the setup-owned `src/config.st`, and the rebuilt program image
`program.tpi` as one prepared change. The complete source set must compile before these
artifacts are replaced. A cycle interval of zero, an invalid or reserved IEC
identifier, or a source/build failure rejects the setup instead of writing a
known-invalid runtime configuration.

Names derived from a project folder are deterministic valid, non-reserved
Structured Text identifiers under `docs/specs/01-lexical-elements.md`. Empty or
punctuation-only names use `Res`; a leading digit or reserved keyword is
prefixed with `Res`. This generation rule is product scaffolding that consumes
the IEC identifier contract; it is not an IEC decision or deviation.

The wizard's build recursively discovers `.st` and `.pou` files using
ASCII case-insensitive extensions, deterministic path order, and literal
filesystem names. It includes resolved local project dependencies and
propagates directory/file-read failures. Selecting system I/O removes an
existing project `io.toml` regular file or symbolic link, including a dangling
link, but rejects a directory or unsupported filesystem object at that path.
Automatic setup migrates a legacy `sources/` tree to `src/` before discovery,
removes only the exact obsolete generated `io.st` template, and compiles the
migrated project plus resolved local dependencies into a program image that
this computer admits (specification 44 §10.2).

Remote browser setup tokens contain 128 bits from the operating-system secure
random source. If that source fails, setup aborts before binding the server; it
must not use zero bytes, timestamps, process IDs, or another fallback token.
The configured minute TTL is converted and added to the current Unix time with
checked arithmetic. Overflow is a setup error rather than a wrapped or
effectively unbounded credential lifetime. Local loopback setup remains
token-free; remote setup accepts the unexpired token from `X-Setup-Token` or
the `token` query parameter.

Browser setup admission. The setup server admits each request before it routes
it, with the request rules of the runtime's web server (specification 11
§6.9.7). When setup needs no token, as with local access, it admits only a
local client: a loopback peer whose `Host`, when present, names this computer
by a loopback address or `localhost`. Any other request is answered 403, so a
page of another site that renamed itself to this computer's address (DNS
rebinding) can neither read the defaults, which hold the project's path, nor
apply setup. Every `POST` takes the POST admission rules: `Content-Type:
application/json`, otherwise 415, and an `Origin` equal to the setup page's
own, `http://<Host>`, otherwise 403; only a loopback client may omit `Origin`.
A page of another site can therefore not apply setup with a form or a
`no-cors` request either. The body of an apply is read as the runtime's routes
read theirs: at most 1 MiB, a larger body refused with 413 once one byte beyond
the limit is read, and an empty or malformed one with 400, each with
`contract_violation`, and a refused apply writes nothing. With a token, as with
remote access, the token protects the routes and the address is not checked.
(3 December 2026: the setup server admitted every request; checklist G419d. 5
December 2026: it read the body of an apply whole, of any size; checklist
G433.)

Guided setup modes have explicit side-effect boundaries. Browser and CLI dry
runs report their effective project, access, and device defaults without
creating project or system files or binding a server. System-I/O setup flags
cannot be combined with guided project options. A non-interactive invocation
without an explicit mode fails with guidance rather than waiting for input.
Browser-only access, bind, port, and token-TTL options are rejected for CLI
mode instead of being accepted and silently ignored, including when an
explicit value equals the browser default.

The browser defaults response and a partial apply request use the same safe
Boolean defaults: use system I/O is true, write system I/O is false, and
overwrite system I/O is false. Consequently an apply request must explicitly
set `write_system_io` to true before it can attempt a system-wide I/O write;
omitting that optional field must never acquire the side effect. Project data
and apply routes require the configured unexpired setup token in remote mode.
These setup-mode, HTTP API, and filesystem-side-effect rules are truST product
contracts, not IEC decisions or deviations.

## Executable tutorial examples

The first eight single-file programs under `examples/tutorials/` and the
standalone `examples/tutorials/09_simulation_coupling/` project are shipped
product artifacts. Every Structured Text source must build into a program image
for this computer through the in-process test harness (specification 10
§11.1). Tutorial 09
must also pass `trust-runtime check --project` from its checked-in project root,
including its runtime and I/O configuration, so the documented Runtime Panel
flow works without repository-root fallback. Success requires these paths to
return without a compile, type-check, lowering, or validation error; this
bounded fixture set does not certify arbitrary Structured Text programs.

Tutorial 14 runs on tutorial 13's project as its README writes it, on Linux
and macOS: revision A deployed with `trust-runtime deploy` runs on the store's
`current` link and copies `%IX0.0` to `%QX0.0`; after revision B is deployed,
the running program stays A until `shutdown` and `restart cold` load B, which
inverts the input; after `trust-runtime rollback`, the same restart loads A
again (specification 34 §11.2 and STATE-08).

Three tutorials additionally define executable behavior locks:

- `02_blinker.st` starts with `Lamp = FALSE`. After 250 ms and one cycle it is
  `TRUE`, remains `TRUE` after another 1 ms and cycle, in which its timer is
  off, and after another 250 ms and cycle, whose rising edge starts the timer
  again at `ET` T#0s (specification 08 §5), and returns to `FALSE` after another
  250 ms and cycle.
- `03_traffic_light.st` starts red and advances through red+yellow, green,
  yellow, and back to red, each phase observed after 500 ms and a cycle that
  moves it on, a 1 ms cycle that shows it while the timer is off, and a 1 ms
  cycle whose rising edge starts the timer again at `ET` T#0s.
- `05_motor_starter.st` starts stopped, latches `MotorRun` and
  `SealInContact` after `StartPb`, remains latched when `StartPb` is released,
  unlatches on `StopPb`, can start again, and unlatches on `OverloadTrip`.

Tutorial 23 runs on tutorial 13's project as its README writes it: with its
allowlist of `P1.StartCmd` and `P1.LampOut` and the input set on and off with
`ctl io-write`, the history file `history/historian.jsonl` holds exactly those
two variables, equal in every sample and of the BOOL kind, and the Prometheus
path `/metrics` names the runtime's uptime, a fault total of 0 and a historian
sample total of at least the samples in the file (specification 11, the
runtime historian's recording and export contract).

Every observed cycle in these behavior locks must complete without runtime
errors. The exact delays and I/O sequences above describe the shipped tutorial
fixtures, not general IEC timer, traffic-control, or motor-safety semantics.
They are truST product contracts and are neither IEC decisions nor IEC
deviations.

Tutorial 19 runs on tutorial 13's project as its README writes it: with the
fault policy `safe_halt` and the safe state `%QX0.0` FALSE, `%QX0.0` follows
`%IX0.0`; setting `%IX0.1` divides by zero and faults the resource with
`division by zero`; `io-read` then answers with `%QX0.0` at `Bool(false)`,
marked `"safe_state": true`, and the events hold the fault and
`safe_state_applied` for `%QX0.0`; `restart cold` runs the program again, whose
snapshot carries no mark (specification 11 §6.6 and its safe state in the
reads).

## Shipped project example corpus

The reviewed shipped project corpus is a product artifact rather than an
arbitrary-language conformance claim:

- every communication example directory contains its required project,
  runtime, I/O, and source files and succeeds through `trust-runtime build`
  followed by `trust-runtime validate`;
- the plant demo configuration retains its reviewed resource, task, program,
  and directly represented I/O bindings;
- the reviewed EtherCAT, Mitsubishi GX Works3, PLCopen ST-complete, and Siemens
  SCL project examples parse, type-check, and lower;
- every visual example companion/runtime pair builds into a program image for
  this computer, and at least one such pair exists;
- every tracked Structured Text example in the repository example corpus
  parses without diagnostics; and
- every example that is an editor project, with `trust-lsp.toml` and no
  `runtime.toml` (`oscat_smoke`, `vendor_library_stubs`, the OSCAT classic
  projects, tutorial 10, the control lessons' tests), checks with `trust-lsp
  check` without an error; warnings may stay (26 November 2026: nothing built
  or checked `oscat_smoke` and `vendor_library_stubs`); and
- the OSCAT consumer example, an editor project, builds as its README says,
  `trust-runtime build --project examples/oscat_smoke --sources src` from the
  repository's root, and its four tests pass under `trust-dev test`, each by
  its name; and
- the vendor library stubs example, an editor project, works in the language
  server as its README writes it, on a copy of its folder indexed as the server
  loads a workspace folder: with its `[[libraries]]` entry `src/Main.st` has no
  diagnostic, the hover of `TCON` shows the stub's declaration, go to
  definition reaches `vendor/siemens/tcon.st`, completion after `Connect.`
  offers `DONE`, `ERROR`, `REQ` and `STATUS` (specification 14 §6.1.2) and
  after `Extra : NO` offers `NORM_X`, a misspelled input reports E105, and a
  stub file added to `vendor/siemens` resolves once the editor reports it;
  without the entry the program reports E102 for each of its three vendor
  blocks and E103 for each of their calls; and it builds with
  `trust-runtime build --project . --sources src --sources vendor/siemens`
  from its four sources.

Fixture discovery, copying, and filesystem setup are test preconditions. The
product oracle is the bounded tracked corpus and the named build, validation,
parse, type-check, and program-image outcomes; it does not certify arbitrary vendor
projects or every IEC language partition.

## Source Discovery

`trust-dev test` recursively discovers regular files below the selected project
root whose final extension is `.st` or `.pou`, compared with ASCII
case-insensitivity. Every ASCII case spelling of those extensions is supported.
Directory and file names are treated literally, including spaces, Unicode, and
glob metacharacters.

Unsupported extensions are excluded. When no supported source is found, the
command must report that the supported extension set is `.st` and `.pou`; it
must not report a successful empty test run. An unreadable supported source or
an unsupported discovery shape fails visibly rather than disappearing from the
result.

## Test POU discovery

After loading supported source files, `trust-dev test` discovers only test
declarations: truST `TEST_PROGRAM` and `TEST_FUNCTION_BLOCK` declarations, and
an ordinary `PROGRAM` whose declaration carries `{attribute 'test'}`.

The attribute is the form of a test that a CODESYS project can hold. CODESYS
has no `TEST_PROGRAM` and ignores an attribute it does not know, so such a test
lives, and is versioned, in the CODESYS project itself. The attribute counts in
the pragma before the `PROGRAM` keyword, read as `{attribute 'cross_task'}` is
(specification 28 section 6), under every vendor profile. Before a function
block or any other declaration, and inside a body, it declares no test. A
`PROGRAM` with the attribute is a test program wherever this specification says
`TEST_PROGRAM`: discovery reports it with that kind and with the line of its
`PROGRAM` keyword, the runner invokes it as a program, unused-POU analysis
counts it as an entry point, and a production build leaves it unbound.

Discovery reports the test kind, namespace-qualified name, source path,
one-based declaration line, and declaration source line. Comments and other
parser trivia following a test name do not change its identity. Results are
ordered by source path, declaration offset, and name so repeated discovery of
the same source set is deterministic. One implementation
(`trust_runtime::test_discovery`) serves `trust-dev test` and the VS Code
Testing view (specification 25 §11.1), so a test has one name in both. It asks
one rule which declarations are tests (`trust_hir::test_pous`), as the build,
unused-POU analysis and the language server's run entry do.

`TEST_PROGRAM` and `TEST_FUNCTION_BLOCK` are truST test-workflow extensions,
not additional IEC 61131-3 POU kinds and not IEC deviations. The attribute is a
pragma, whose syntax and semantics IEC 61131-3 leaves to the implementer (§6.2,
Table 4).
Test declarations are executable entry points for the test runner. Unused-POU
analysis must not report W009 for a test declaration merely because no
production program instance or function-block variable references it.
Unreferenced production POUs and unused local variables inside tests retain
their ordinary warnings.

## Test case execution

`trust-dev test` prepares one compiled runtime for the selected source set and
cold-restarts it before every selected case. The cold restart restores declared
initial values, so state written by one test case is not inherited by the next.
Shared discovery, compilation, and runtime preparation occur outside the
per-case execution deadline; that deadline begins immediately before the
selected case is invoked.

A matching name filter restricts execution and reported cases, not the source
set needed to compile them. Register every discovered test program during
runtime preparation, including filtered-out declarations in a configured
project. Only matching cases are invoked. Human/CLI and structured JSON paths
must obey the same rule; unrelated test programs must not become unbound or
execute merely because a sibling test was selected.

Execution mode also compiles the complete project when discovery finds no test
POU. An invalid project therefore fails visibly instead of being reported as a
successful empty test run. Listing remains discovery-only, and an explicit
filter that matches none of the discovered tests does not execute or compile a
test case.
The selected declaration is then invoked at its own boundary:
`TEST_PROGRAM` as a program and `TEST_FUNCTION_BLOCK` as a function-block
instance.

The tests run compiled for this computer (specification 44 §14.2), in one
program image that holds every discovered test program as an instance no task
runs, as a debug or a release image as the project's `[build] debug` chooses
(specification 44 §13.2). They need the toolchain of specification 44 §4.6,
named by `TRUST_TOOLCHAIN` or installed; without it the command fails with the
advice to install it. A project with a construct the native build does not
compile yet fails with the build's diagnostic. The image labels each source file
by its path relative to the project folder, as `trust-runtime build` labels it
(specification 44 §5.3), so a diagnostic names `src/tests.st:3` and the image
holds no path of this computer. With `--device <port> --target <target>` they run
on that device instead: the same image, compiled for the target, is installed
once over the device's control link, and each selected test runs by one
`cycle.step` that restarts the program cold and runs its test program's body
(specification 11 §6.8.1). The image runs no test program by itself: its test
programs are instances that no task runs, the background programs' included
(specification 44 §5.6), so a start of the device, at a reset for example, runs
only the project's own programs, and a test runs only when it is invoked. The
device's limits are its own, its statement budget among them. The stepped scans keep one logical time across the
tests (specification 11 §6.8.1), so each test starts where the previous test's last step was; a test's own time, which
its timers measure and its result reports, starts there, as each test's time starts at zero on this computer. Every
request of the link carries the device's control token when its settings set one (specification 34 PORT-06): `--token`,
else `TRUST_CTL_TOKEN`, else the project's `runtime.control.auth_token`, the order of specification 11 §6.8.1; the token
is never printed.
A failed assertion's error, `assertion failed: <message>`,
is the test's failure with that message, and any other error is the test's
error, as on this computer.

When a production `CONFIGURATION` exists, discovered test programs are registered
as additional program instances for the test session. A case filter selects
invocation and reporting, not which declarations participate in whole-project
compilation; unselected tests are not executed. A production build of the same
project (`trust-runtime build`, `run`, a debug or Control Studio session) leaves
its test programs unbound and does not instantiate them: they are
test entry points, not part of the production program, so a runnable project
may keep its tests beside its configuration. An unbound ordinary `PROGRAM`
under a `CONFIGURATION` is still refused. The test runner does not silently
alter the production configuration.

The hosted explicit entry APIs select admitted POU identities: a supplied
program declaration contributes its name, never a replacement executable AST.
Named test-function-block execution constructs a fresh instance from the admitted
template and executable initializer recipes, within one temporary ownership scope.
The common dispatcher runs the body with the same cumulative work/deadline budget;
all scope-owned instances and frames retire on success or failure. This scope is
not an extra PLC call frame, deployment root or persistent global binding. Live
references to its instances cannot escape to longer-lived PLC storage. The test
runner constructs the compiled installation once and cold-restarts it per case;
it does not compile and install the identical application a second time.

An `ASSERT_*` failure is a failed test. A non-assertion runtime failure is an
error. A configured per-case deadline that is reached produces the distinct
execution-timeout result. Successful execution therefore requires entering the
selected test body; merely compiling or locating it is not success.

These runner and assertion behaviors are truST product extensions. They do not
change IEC 61131-3 program execution outside the developer test workflow.

## Multi-cycle tests

A test program may run for many cycles, as a PLC program does, and decide itself when it has seen enough: it
calls `TEST_FINISHED()` (specification 07, "Non-IEC Extensions (MP-014)") once its checks are done. Its cycles run
in simulated time, so a test of a timer, a ramp or a sequence takes the cycles it needs and no wall-clock time
beyond their execution (owner, 7 November 2026, from a CODESYS toolkit's requirements).

- **What makes a test multi-cycle.** A `TEST_PROGRAM`, or a `PROGRAM` with `{attribute 'test'}`, whose body
  calls `TEST_FINISHED()`, or whose declaration carries `{attribute 'test_cycle' := '<duration>'}`,
  `{attribute 'test_max_cycles' := '<count>'}` or `{attribute 'test_simulation'}` (below) in the pragma where
  `{attribute 'test'}` counts. Every other test
  runs its body once, as before. A `TEST_FUNCTION_BLOCK` runs once; it may not carry the two attributes.
- **Its cycle and its budget.** `test_cycle` is a duration literal (`T#10ms`) above zero and at most one hour;
  without it the cycle is 10 ms. `test_max_cycles` is a whole number from 1 to 10,000,000; without it the
  budget is 10,000 cycles. A value that does not read as such is a compile error that names the attribute.
  CODESYS ignores the two attributes, so the same source builds there.
- **How it runs.** After the cold restart, the runner runs the test program's body once per cycle and nothing
  else in between. The program's time starts at zero and advances by the cycle before each later cycle, so
  cycle `n` (counted from 1) runs at the time `(n − 1)·cycle`. Timers, `TIME()` and every other reader of the
  program's time see that time, never the wall clock.
- **How it ends.**
  - The cycle that calls `TEST_FINISHED()` runs to its end; the test then passes unless an assertion failed.
  - A failed assertion ends the test at once as failed; its message names the cycle and the time:
    `<assertion message> (cycle <n>, t = <time>)`, the time as the runtime writes a duration (`T#200ms`).
  - A test that has not called `TEST_FINISHED()` when its budget runs out fails with
    `did not finish within <count> cycles (t = <time>)`. It never runs past its budget, so it cannot hang.
  - Any other runtime error ends it as an error, with the cycle and the time as above.
  - The per-case deadline (`--timeout`) still bounds the whole test in wall-clock time, and reaching it is the
    timeout result.
- **Results.** The JSON report gives a multi-cycle test `cycles` (the cycles it ran) and `simulated_time_ms` (the
  time of its last cycle); TAP, JUnit and the human output carry the cycle and the time in the message.
- **On a device** a multi-cycle test runs alike, by one `cycle.step` per cycle (specification 11 §6.8.1): the
  first restarts the program cold at time zero, each later one runs at the next cycle's time without a
  restart, and each reads back whether the test called `TEST_FINISHED()`.
- **A plant in the loop.** `{attribute 'test_simulation'}`, in the pragma where `{attribute 'test'}` counts, runs
  the project's simulation, its `simulation.toml` (specification 46), in lockstep with the test, as `trust-runtime
  run --simulation` runs it with a program: the cold restart before the first cycle starts the simulation at time
  zero, and the runner does the simulation's work before and after each cycle (specification 46 §2). Each cycle
  samples the inputs into the test program's located variables before its body and publishes its outputs after it,
  as a scan does (a step's `io`, specification 11 §6.8.1), so that a plant wired to a process-image address
  reaches the test as one wired to a variable does; a test without a simulation runs its body alone. Before it,
  the plants publish their feedback and the due disturbances and coupling effects are written; after it, the
  couplings read the outputs and each plant reads its commands and advances to the cycle's time. So a test of a
  loop checks it against its plant, cycle by cycle, in simulated time (a CODESYS toolkit's requirement, the owner
  on 7 November 2026). The attribute takes no value and makes the test multi-cycle; on any other declaration than
  a test program it is a compile error. The simulation runs whatever its file's `enabled` says, as the test asks
  for it; a project without `simulation.toml` ends the test as an error that says so.
- **A plant in the loop on a device.** With `--device` such a test runs on the device and its plants on this
  computer, in the same lockstep (the owner on 8 November 2026: no board-only refusal). The plants work against a
  copy of the test build made for this computer, which holds the values the simulation reaches and runs no scan.
  Each cycle the simulation's work before the cycle writes into the copy; the cycle's `cycle.step` (specification
  11 §6.8.1) carries every program signal the simulation writes, a variable in `inputs` and an address in
  `direct_inputs`, and watches every signal it writes or reads; the reply's values go into the copy; then the
  simulation's work after the cycle reads them there. The signals it writes are the plants' feedback targets,
  the couplings' and the disturbances' targets and the physics' encoders; those it reads are the plants' command
  sources, the couplings' sources and the physics' enable inputs. A `pid:` target is carried as the instance's
  `HeldMeasurement` and `MeasurementHeld` (specification 46 §13.2). So the program on the device takes the
  feedback, and the plants its commands, at the moments a run on this computer has them, and a signal the
  simulation leaves alone in a cycle goes back to the device as the device last reported it. A value no step
  carries (a structure, an array, a character, a date, or a `STRING` with spaces at its ends) ends the test as
  an error that names it.
- **The finished mark.** The test build declares the global `TRUST_TEST_FINISHED` (BOOL), which
  `TEST_FINISHED()` sets and the runner reads after each cycle; a cold restart clears it. A project does not
  declare a global of that name.

## Test reporting and CI output

The test command preserves three result states: `passed`, `failed`, and
`error`. JSON output is version 1 and reports aggregate totals, total duration,
and per-test status, source context, and duration. TAP output uses a version-13
plan and reports each test by `TEST_PROGRAM::<name>` or
`TEST_FUNCTION_BLOCK::<name>`, with source diagnostics for non-passing cases.
JUnit output uses one compatibility suite named `trust-runtime`, reports
separate failure and error counts, and XML-escapes diagnostic text. Every
format names a test's source file relative to the project folder, as
`trust-lsp check` names its paths (specification 14 §7.7): written as the
platform writes paths and without the verbatim prefix (`\\?\`) of a canonical
Windows path, whether `--project` is relative or absolute; JSON's `project` is
the folder's whole path in the same form.

A test that fails or ends in error at a statement is reported at that
statement: the failed assertion, or the statement whose error ended the test,
which may lie in a function or function block the test calls. Its file,
relative to the project folder as above, its line and its source come from the
statement table of the program image (specification 44 §5.9, §8.6), on this
computer as on a device, whose `cycle.step` names the statement (specification
11 §6.8.1). The source is the statement's own text, from its first line to its
last, each line trimmed and the lines that are not empty joined by one space,
so that an assertion written over several lines is shown whole; a statement
that holds others, such as an `IF` or a `FOR`, ends before the line where the
first statement it holds begins, so that a failure in its condition shows the
condition and not the body (27 November 2026: the source was the first line
alone, such as `ASSERT_EQUAL(`). The human output's and TAP's file, line and
source then name that statement. JSON and JUnit keep naming the test by its
declaration's file and line, by which the editor ties a result to its test, and
add the statement: JSON as the test's `failure` object (`file`, `line`,
`source`), JUnit as an `at: <file>:<line>` line and its `source:` line in the
failure's or the error's text. A failure that no statement raised, such as a
timeout, and any failure of a program image without a statement table
(`[build] debug = false`) are reported at the test's declaration.

A failed assertion's values are reported in JSON as the test's `assertion`
object: its `name` (`ASSERT_EQUAL`) and, as the assertion has them, its
`expected` and `actual` values, the `bound` of a comparison, and the `delta` of
`ASSERT_NEAR` (specification 07, MP-014). `ASSERT_TRUE` expects `TRUE` and
`ASSERT_FALSE` `FALSE`, and a comparison's `VALUE` is its `actual`. Each value is
typed as a conformance artifact writes a value (`{"type": "INT", "value": 2}`, a
duration in `nanos`); `ASSERT_NEAR`'s values are the `LREAL` values it compared,
and a value that does not read is left out. A device's run reports the object
its `cycle.step` names (specification 11 §6.8.1), so both give the same values.

Human output identifies every non-passing test with its kind, name, source
path, line, duration, reason, and available source line, followed by an ordered
failure summary and aggregate counts. A filter that removes every discovered
test reports both the filter and the unfiltered discovery count. List mode
reports kind, name, project-relative path, line, and final listed count.

`--ci` changes the default human selection to JUnit. An explicitly requested
JSON, TAP, or JUnit format is preserved. Timeout prose uses singular
`1 second` and plural `<n> seconds`.

### Native runtime CI fixture compatibility

The runtime compatibility entrypoint preserves the following reviewed native
project-fixture contract:

- successful `build --ci` emits version 1, command `build`, status `ok`, the
  selected project path, and a source count of at least the two fixture source
  files;
- successful `validate --ci` emits version 1, command `validate`, status `ok`,
  the selected project path, and resource `Res`;
- successful `test --ci --output json` reports the selected project, zero
  failures and errors, numeric aggregate and per-case durations, at least one
  discovered test, and the `CI_Passes` case;
- the green fixture's explicit JUnit run contains a test suite with zero
  failures; and
- the broken fixture's explicit JUnit run returns process class 12, contains a
  failure entry, and reports `ST test(s) failed` on stderr.

These are bounded compatibility fixtures. They do not certify arbitrary
projects, every JSON field, XML schema conformance, or stable diagnostic prose
beyond the named failure marker.

### Change and release workflow

Owner decision, 31 October 2026: "i want the most professional best workflow".
Work reaches `main` in small pull requests, and CI is the only gate:

- one lane of work is one pull request of a few hours, pushed with its pull
  request from its first commit; the automatic review (Codex) runs when the
  pull request opens and on request after later pushes, and its findings are
  fixed in the same pull request;
- before each push the author runs the compile check of the changed crates and
  the focused tests of what changed and of what uses it; CI runs the quick tier
  on a pull request and the full suites (the tests on every system, the VS Code
  suites, the packaged journeys and, for a version change, the release
  rehearsal) on `main` after every merge and on a pull request that asks for
  them ("Pull-request tiers", below);
- the acceptance journeys of the shipped user paths (the PID walkthrough,
  Identify from Auto, the walkthrough's experiments and F23's runtime
  connection) run in CI on the packaged extension: on the linux-x64 package
  that a full-tier pull request changing the packages builds and that the
  nightly run builds from `main`, and on the rehearsal's and the release's
  package before anything is published (specification 24, "Release rehearsal
  on pull requests");
- a pull request merges at its exact head when every required check is green
  and the review has no open finding. There is no merge queue (owner, 1 November
  2026: the repository stays under the personal account, and GitHub gives the
  queue only to organizations), and the pull request need not hold the newest
  `main`: `main`'s CI checks every merge, a red `main` is fixed before any other
  merge, and a release comes only from a `main` commit whose CI passed or whose
  tree a passed rehearsal built and tested;
- a user-visible change adds a changelog fragment, `changelog.d/<topic>.md`,
  with Keep a Changelog sections and their entries, and leaves
  `## [Unreleased]` in `CHANGELOG.md` empty, so that open pull requests never
  conflict over the changelog. A released section is its GitHub release's
  text and never changes: an entry written before a release, appended to the
  old `## [Unreleased]`, would otherwise merge cleanly into the section the
  release made of it. `scripts/changelog_fragments.py check` runs in CI and
  compares the released sections with the pull request's base. It also gathers
  the pending fragments as the version bump does and refuses them when the
  release text that they make, built as the Release workflow builds it under
  the title `# v999.999.999`, is longer than GitHub keeps, 125,000 characters;
  the refusal names the largest fragments. The bump refuses such a text before
  it writes anything (8 December 2026, checklist G534: the 327 fragments
  pending for 0.45.0 made a text of 206,449 characters, which every pull
  request's check passed and only preparing the release found);
- a release is a pull request that only bumps the version and moves the
  changelog: `scripts/bump_version.py` gathers the fragments into the
  version's section, the newest first; it merges like any other. When the merge
  commit has the tree of the head its rehearsal built and tested, the release
  publishes that rehearsal's packages as soon as `main` has the commit;
  otherwise it follows `main`'s CI and builds them again (specification 24,
  "Release after main CI"). Such a pull
  request changes no behavior of its own, and both bug-fix checks judge it
  so: when the workspace version moves and every changed file is one the bump
  changes, the direct-change contract needs no companion and the
  regression-test-first check asks for no test, although its description names
  the fixes it releases;
- release blockers are regressions and severe bugs (safety, data loss, a
  broken user journey); any other finding goes on the checklist for the next
  release.

The pre-push hook refuses only a direct push to `main` and a pushed release
tag; every other push goes through. Until 31 October 2026 a release guard
(`release_candidate_guard.py prepare`) ran the checks on the builder before a
push. CI runs every stage it ran, and `git diff --check`, and branch protection
refuses the merges its `check-merge` refused, so their code was removed
(5 November 2026). `release_candidate_guard.py` keeps the pre-push check,
`collect-failures` (every failed job log of a pull request), `verify-release`
and the post-merge audit.

### Pull-request tiers

Owner decision, 12 December 2026: a pull request runs quick checks, and the
full suite runs once the change reaches `main`, as professional projects with
long suites do. Before, every pull request ran every job: in #1187's CI run of
12 December 2026 the 21 jobs waited 4 to 103 minutes for a runner, ten of them
more than an hour, and the Test jobs on macOS and Windows then ran 139 and 120
minutes.

A pull request runs the **quick tier** unless it asks for the full tier:

- CI's Tier, Format, Clippy, the three shards of the Linux Test job
  (`Test (ubuntu-latest, shard 1)` to `shard 3`), Architecture Safety,
  Documentation, MP-001 Parity, Supply Chain, Version Release Guard and Release
  Gate Report jobs;
- the Verification Gate, and the workflows whose `changes` job finds their area
  changed (Render Diagrams, Docs Captures, Docs Pages and Web IDE Performance),
  as before;
- the Release workflow's plan, which rehearses a version change or a change to
  the release machinery as before (specification 24) and otherwise skips the
  jobs after it.

The **full tier** adds the Test job's shards on macOS and Windows, the portable core
and firmware builds, Linux ARMv7, Conformance, MSRV, Browser Analysis Gates,
HMI Screen Tests, the VS Code extension and Editor Expansion; Salsa Hardening's
Memory Regression Gate and Fuzz Smoke; and, for a pull request that changes
what the packages hold, the Release workflow's linux-x64 package with the
acceptance journeys on it (specification 24). It runs for every push to
`main`, every merge group and every manual run, and for a pull request that:

1. changes the workspace version from the version where it branched: a
   release, whose rehearsal the release promotes;
2. changes a path of `.github/paths/full-ci.txt`: the workflows and the
   scripts that choose, plan and report their checks, and `Cargo.lock`,
   `rust-toolchain.toml` and the cargo configuration, whose changes break other
   systems first; or
3. carries the label `full-ci`, which its author adds for a change whose risk
   lies on another system or in the packaged extension, such as code for one
   system only or a change to a user journey.

CI's first job, `Tier`, and Salsa Hardening's ask `scripts/ci_tier.py`, which
compares the pull request's head with its base over the full history as the
`changes` jobs do; the Release workflow's plan applies the same rules
(`scripts/release_plan.py`). The label counts from the event that starts the
run: a pull request opened with it, or the next push after it was added. A job
of the full tier is skipped on a quick run. GitHub reports a skipped job to
branch protection as passed, so `.github/required-checks.txt` stays as it is;
the Release Gate Report requires the gate markers and the success of the quick
tier's jobs on a quick run and of every job on a full run, and fails a job of
the full tier that ran and did not pass. A failed or missing tier decision
runs the full tier: the full tier's jobs run when the Tier job did not
succeed, and the Release Gate Report reads a missing decision as the full tier
and fails on the failed Tier job.

After a merge, `main`'s CI and Salsa Hardening's two gates run the full tier,
one run at a time as before ("Pull-request checks and change detection"). Every
night the Release workflow builds `main`'s linux-x64 and win32-x64 packages and
runs the acceptance journeys on each, the win32-x64 package's on Windows (03:23
UTC; "Acceptance journeys on the packaged extension"), and Salsa Hardening runs
Miri and the extended fuzzing as before (02:00 UTC). A failure in any of them
is fixed before anything else merges, as a red `main` is.

### Acceptance journeys on the packaged extension

The acceptance journeys prove the shipped user paths on the package that a
user installs, not on the development build that the VS Code suites test.
`editors/vscode/src/acceptance/runAcceptance.ts` (`npm run acceptance --
--vsix <file> --out <folder>`, under a display) installs the VSIX into an empty
extensions folder of a VS Code that has never run truST (the stable release,
or the executable that `E2E_VSCODE` names; the download is tried three times
with a pause between, since the update service's version lookup fails now and
then, and a failure prints the error's whole value) and runs each session in its own
window, with its own profile and Control Studio state folder, on Linux where
Xvfb is installed its own X server (`Xvfb -displayfd`, 1920×1080 at 24 bits, no
TCP listener), started before the session and stopped after it, one truST data
folder that is empty at the start, and no Rust toolchain: the runner removes
Cargo and rustup from `PATH` and fails when a Rust compiler is still found.
The runner works on Linux, macOS and Windows. On Windows it starts VS Code's
command line, `code.cmd`, through the command shell with each argument quoted,
and asks `where`, not `sh`, whether a Rust compiler is still found.
(16 December 2026, checklist G730: on Windows the install failed with
`spawnSync ... code.cmd EINVAL`, so no journey could run on the Windows
package.)
In CI the Release workflow's `acceptance` job runs the journeys on each package
that its plan names, each on its own system (specification 24): the linux-x64
package under Xvfb (`xvfb-run`, 1920×1080 at 24 bits), and every night the
win32-x64 package too, on Windows, where most PLC engineering tools run (owner,
16 December 2026). The Windows runner's desktop is set to 1920×1080 first, so
that VS Code opens its window at the size it has on Linux; otherwise the
desktop is 1024×768 and VS Code's window 1024×720. As on a user's computer, no
folder on `PATH` holds `sh.exe` (Git's tools), and the temporary folder, which
holds the run's profiles, extensions, projects and truST data folder, is under
a path with a space, as under a user name with one. One package's failed
journeys stop no other's, and the journals and screenshots of each package are
kept as the artifact `acceptance-journeys-<platform>`.
When a session's journey ends, passed or failed, it closes the window's
editors and webviews and then detaches and closes the DevTools sessions it
opened, before VS Code exits, so that no webview is torn down and no DevTools
client is attached while VS Code shuts down. A session's VS Code that still
runs after the session's time limit (its journey's limit and five minutes, or
ten minutes for the two sessions of `start-from-example` and the two of
`copy-lesson-to-folder`) is closed, and the
session fails with that reason while the later sessions run.
Before it removes them, a run that includes `rust-service` builds the price
service and the stand-in price source of `rust_service` from the checkout's
workspace with the computer's own Rust, as that README's `cargo run` does with
the user's own Rust (specification 48, RU-61), and fails when it cannot.
Each session but the two of `start-from-example` and the two of
`copy-lesson-to-folder`, which start from the gallery, copies its project from
the checkout's `examples/`, and every session
runs at 1×. A session that starts its runtime from the command line builds with
the toolchain that an earlier session's Start installed in the run's truST data
folder, so it runs after such a session, as in the list's order:

- `start-from-example` and `start-from-example-lesson`: a new user's first
  lesson (specification 25 §3.1). In a window without a project, the truST
  side panel's Start from example, Open learning path, the first module's Open
  module and lesson 1's Open lesson open the lesson with no folder or name
  asked: its own copy appears whole in the run's examples folder
  (`TRUST_UX_EXAMPLE_HOME`), nothing asks a question or reports a failure, and
  the gallery counts the lesson as opened. Opening the copy's folder reloads
  the window, which ends a test run, so the first session answers not to open
  it (`TRUST_UX_EXAMPLE_OPEN_FOLDER=0`), and the second opens the copy in a
  window with the first one's profile, as the reload does: the window lands on
  the lesson's README, the gallery counts the lesson as opened, and Open lesson
  there keeps the window, whose folder the copy is, and lands on the README
  again;
- `copy-lesson-to-folder` and `copy-lesson-to-folder-copy`: a lesson copied to
  a folder of the learner's choice (specification 25 §3.1 and §11.6). In a
  window without a project, the first module's lesson 2, whose progress shows
  Not started, is copied with View lesson and Copy to folder… into the run's
  examples folder, under a name that is not the lesson's own copy's (the
  destination and name answers, `TRUST_UX_EXAMPLE_DESTINATION` and
  `TRUST_UX_EXAMPLE_NAME`), so that only the language server's record of
  copies counts it: the copy appears whole, nothing asks a question or reports
  a failure, and the lesson's progress shows Opened with Open existing project
  offered. The first session answers not to open the copy
  (`TRUST_UX_EXAMPLE_OPEN_FOLDER=0`) and ends right after the copy, as the
  reload ends the window, and the second opens the copy in a window with the
  first one's profile, as the reload does: the window lands on the lesson's
  README, the gallery counts the lesson as opened, and Open existing project
  offers exactly the copy's folder;
- `pid-commissioning`: the walkthrough of `control-pid-commissioning` on the
  unmodified example: Start, Identify plant, Tune PI to the README's
  requirements, Validate, Apply with the response read from Live Values, and
  Restore previous settings (specification 35, B3 to B7);
- `pid-try`: the walkthrough's settling times of 6 s and 30 s;
- `pid-slow`: the slower heater, `time_constant_s` 8.0;
- `identify-auto-rest`: Identify from Auto waits for the loop to settle before
  the transfer (specification 35, B3.4 step 5); the copy starts in Auto at a
  30 °C setpoint;
- `f23-local` and `f23-tcp`: the tank example's runtime, built and started
  with the installed `trust-runtime` as its README says, on the default
  control endpoint and on a TCP endpoint with a control token generated for
  the run; the Target picker offers it, connects to it, and shows it stopped
  (specification 25, section 5.1);
- `conveyor`: the walkthrough of `conveyor` on the unmodified example: Start,
  the line running in Live Values (the speed in steps of 5, about one part a
  second), Force of the stop input TRUE stopping it, Release leaving the input
  TRUE and the line stopped (specification 11, 6.9.2), and Write of FALSE
  starting it again (specification 25, sections 3.5 and 4);
- `memory-marker-counter`: the walkthrough of `memory_marker_counter` on the
  unmodified example: Start, `%MW0` growing by one a scan with `%QW0` one below
  it in Live Values, a breakpoint holding the scan before
  `Counter := Counter + 1;` with both variables equal, Step Over making
  `Counter` one more, Continue, and Force of 41 on `%MW0` holding both words at
  41 until Release (specification 10, 4.7);
- `hmi-tank-level`: the walkthrough of `hmi_tank_level`, its runtime built and
  started with the installed `trust-runtime` as its README says, on the default
  endpoint: Connect from the Target picker, the Overview in the HMI Builder's
  Live mode (specification 39, §11), a login as `operator`, the setpoint raised
  to 2.6 m until `T-101 level high` comes in unacknowledged, its
  acknowledgement, and the setpoint lowered to 2.0 m until the alarm leaves the
  list (specification 40, §3.1);
- `hmi-equipment`: the walkthrough of `hmi_equipment`, its runtime started in
  the same way: P-101's panel in Auto with Start and Stop held ("Auto: switch
  to Manual", specification 39, §8.4), LIC-101 bringing the level back to its
  setpoint of 1.5 m, following a setpoint of 1.8 m, draining the tank in Manual
  at 0 % until LT-101's Low alarm comes in, and refilling it in Auto without a
  bump;
- `plcopen-motion`: the walkthrough of `plcopen-motion-single-axis` on the
  unmodified example: the axis powered and at 25 after its first move, a Write
  of TRUE to the move request moving it to 0, a second Write of TRUE starting no
  move (a command starts on a rising edge), and FALSE then TRUE moving it back
  to 25;
- `first-program`: the walkthrough of `empty-simulator`: a counter written into
  the copy's `src/Main.st` at `%MD0` and saved, Start, the counter growing by
  about 100 a second in Live Values, Stop, and a step of 10 started again,
  growing by about 1000 a second from 0;
- `rust-function-block`: the walkthrough of `rust_function_block` on the
  unmodified example: Start building the crate with truST's toolchain, with no
  Rust on `PATH`, Live Values showing the setpoint input at 0.0 and the speed at
  0.0 and at speed, a Write of 50.0 to the setpoint moving the speed by 1.0 a
  run of the 100 ms task to 50.0 in about 4.9 s, and a Write of 20.0 bringing
  it down to 20.0 in about 2.9 s (specification 48, RU-88);
- `rust-barcode`: the walkthrough of `rust_barcode` on the unmodified example:
  Start building the crate with truST's toolchain, Live Values showing no label
  at `%IW0` and no verdict, and a Write of each label's number giving its
  verdict: 1 accepted, 2 expired, 3 unreadable with no problem from the reader,
  4 another product;
- `rust-signal`: the walkthrough of `rust_signal` on the unmodified example:
  Start, the median staying between 49.9 and 50.2 while the average jumps near
  56 at the sensor's spike and near 44 at its dip, then a Write of the frame
  that comes in: 1 trusted with the register value 42, 2 refused and counted
  with the register kept, and 1 trusted again;
- `rust-first-cell`: the walkthrough of `rust_first_cell` on the unmodified
  example: Start building the Rust-first crate with truST's toolchain, Live
  Values showing the fixture's seven signals by their addresses with Ready on,
  a Write of TRUE to the part sensor and then to Start running one part, the
  clamp's valve, its sensor, the press's valve and its sensor coming on in that
  order, the cell at rest in `UNLOAD` about 2.7 s after Start with the part
  still in the fixture and Ready off, and FALSE written to Start and then to the
  part sensor turning Ready on again (specification 48, RU-88);
- `rust-service`: the walkthrough of `rust_service`, its runtime started in the
  same way on its platform's default endpoint, without a web server, and the
  service connecting to the endpoint the runtime published (specification 48
  RU-62): the service's token created with `trust-runtime ctl service-token`, Connect
  from the Target picker, which attaches since the runtime allows debugging,
  60.0 written to the tank's temperature in Live Values and the safe setpoint
  of 55.0 without the service, the stand-in at 38.2 EUR/MWh and the service
  giving 65.0 with the heater on, a price of 120 giving 50.0 with it off, and
  the safe 55.0 again about 2 s after the service stops (specification 48,
  section 13; specification 08, section 5A).

Each step records its outcome, the question and notifications on screen, the
truST items of the status bar and a screenshot in `<folder>/<session>/`. A
step that fails is recorded and the journey goes on, so that one run shows
every failing step, and the session fails. Every session runs,
`<folder>/summary.json` lists each result, and the run fails when a session
failed. VS Code's crash reporter writes the crash dumps of a session's
processes to `<folder>/<session>/crashes/` (`--crash-reporter-directory`) and
uploads nothing. A session whose VS Code ends with a signal fails, also after
its journey passed, and its result names the dumps that folder holds
(21 November 2026: VS Code ended with SIGTRAP after the `hmi-equipment` journey
passed, and nothing showed what failed). The session's own X server follows the
same crash: CI ran every session on one X server and saw it, the builder ran
each under its own and never did (28 November 2026). A session whose edit of its copy
finds the example changed, so that the text it replaces is not there exactly
once, fails instead of running on the unmodified project.

### CI reliability and release-gate artifact contract

The reviewed native CI support surfaces preserve the following executable
contract:

- the flake probe emits schema version 1, the selected project, exactly the
  requested run count, pass and failure totals whose sum equals that count, a
  numeric flake rate, and one ordered `pass` or `fail` sample per run;
- the nightly reliability workflow remains manually dispatchable, runs the
  load, soak, and ST flake probes, samples 20 ST runs with zero accepted
  failures, enforces the reliability summary gates, and uploads run-scoped
  machine-readable artifacts;
- the nightly's 14-day flake trend asks GitHub for its list of artifacts again
  after a server error (an HTTP status of 500 or above), up to three more times,
  after pauses of 5, 15 and 45 seconds, so that one bad answer does not fail the
  job; a client error fails at once, and a server error on the fourth attempt
  fails the step, so that a lasting failure stays visible;
- every Ubuntu package that a workflow or a gate script installs is installed
  through `scripts/ci_apt_install.sh`. Before apt runs, it asks the runner's
  resolver for the Ubuntu archives' hosts. When one does not resolve, it adds
  the public resolvers 1.1.1.1, 8.8.8.8 and 9.9.9.9 beside the runner's own for
  the rest of the job, which also serves a later step that installs through apt
  itself (Playwright's `--with-deps`). apt retries each download three times,
  and the whole install is tried three times. On 11 November 2026 the hosted
  runners could not resolve the archives for hours while public resolvers
  answered (`scripts/tests/test_ci_apt_install.py` pins the rule);
- the OpenOT reference that the workflows clone (`scripts/checkout_openot_ref.sh`)
  is cloned up to three times, after pauses of 15 and 30 seconds, each time
  into an empty folder, and the step fails when the third clone fails. On
  18 November 2026 GitHub answered one clone with 403 and failed `main`'s
  Documentation job, which had no fault of its own. On a runner the clone
  carries the job's token: every step that runs the script sets `GITHUB_TOKEN`
  to `${{ github.token }}`, and the script gives it to git as its authorization
  header for github.com through git's environment configuration, never on a
  command line or in the log. GitHub had refused three anonymous clones in a
  row on 22 November 2026 (`scripts/tests/test_workflow_downloads.py` pins the
  rule);
- the Supply Chain gate (`scripts/supply_chain_gate.sh`) fetches from github.com
  with the job's token in the same way: its step sets `GITHUB_TOKEN` to
  `${{ github.token }}`, and the gate gives it to git through git's environment
  configuration. Cargo fetches the git dependencies through git
  (`CARGO_NET_GIT_FETCH_WITH_CLI`), and cargo-deny clones its advisory database
  with git, so both carry it. cargo-audit fetches with a library that reads no
  such configuration, so the gate fetches cargo-audit's database with git into
  `target/advisory-db`, a clone the first time and an update in place after, up
  to three times, after pauses of 15 and 30 seconds, and every `cargo audit`
  reads it there without fetching (`--db`, `--no-fetch`); when the third fetch
  fails, the audits do not run and the gate fails, after its other checks. On
  4 December 2026 GitHub answered every anonymous fetch of a Supply Chain job
  with 403 for about 50 seconds, cargo's fetch of the OpenOT git dependency and
  cargo-deny's clone of the advisory database alike (xtask's
  `portability::supply_chain_tests` and `scripts/tests/test_workflow_downloads.py`
  pin the rule);
- every job that builds in `cross` pulls the image of each target it builds
  for first, through `scripts/ci_pull_cross_image.sh`, after it installs
  `cross` and before its first `cross` build. The image is the one the
  installed `cross` runs, `ghcr.io/cross-rs/<target>:<cross version>`, and the
  pull is tried three times, after pauses of 15 and 30 seconds; the step fails
  when the third pull fails, naming the image. `cross` pulls a missing image
  itself, once and without a retry: on 2 December 2026, during GitHub's outage
  of Actions, docker could not pull the x86-64 image and failed the Release
  workflow's x86-64 Linux build twice, before anything was built
  (`scripts/tests/test_ci_pull_cross_image.py` pins the rule);
- every Python test module under `scripts/tests` runs in CI: a workflow, or a
  script that a workflow runs, names it, because a module that nothing names
  never runs. On 13 November 2026 five of the 34 ran nowhere, and the comms
  conformance gate's had failed unseen since 11 November, when the package
  installs above moved into `scripts/ci_apt_install.sh`
  (`scripts/tests/test_ci_runs_every_test_module.py` pins the rule);
- release-gate aggregation fails with verdict `FAIL` and the exact missing
  required artifact identities when any required gate artifact is absent, and
  returns verdict `PASS` with an empty missing set when all required artifacts
  and successful gate results are present;
- reliability-summary enforcement returns nonzero when a configured load,
  soak, or flake budget is breached;
- the public native CI template builds both CLIs, then performs runtime build,
  validate, JUnit test, and report upload in the reviewed order;
- the VS Code extension job remains a required release-gate input, so a failed
  or absent extension artifact cannot be aggregated as release-ready;
- in every job that checks a pull request or a release, an upload of evidence
  (a test log, a report, test results, screenshots, fuzz findings) is tried
  twice at most, the second time only when the first upload failed, and a failed
  upload never fails a job whose checks passed: the evidence records the checks,
  and the job's verdict is its checks'. An upload of what a later job or
  workflow reads (a gate marker, the firmware image, a package, a toolchain
  bundle, the release conformance result, the rehearsal's files, the release
  bundle, the documentation captures) and of the real-database matrix's
  evidence, which must exist, still fails its job. A runner's DNS failure
  failed a macOS test job after all its tests had passed, and on 11 November
  2026 GitHub's artifact service failed the VS Code job's log upload after all
  its tests had passed, which failed the Release Gate Report too
  (`scripts/tests/test_workflow_evidence_uploads.py` pins the rule); and
- the Windows test job keeps a minidump of every process of its build and test
  suite that crashes, the 20 newest: Windows Error Reporting's local dumps are on
  from before the build, without a dialog, so that a crashed process ends
  instead of waiting for a click. The runner starts every step with error mode
  `SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX`, which a child inherits, and
  `SEM_NOGPFAULTERRORBOX` keeps a crash from Windows Error Reporting, so
  `scripts/run_with_progress.py`, which starts the build and the suite, clears
  that flag alone before it starts its command; `SEM_FAILCRITICALERRORS` stays,
  so that a process that cannot load a library fails instead of waiting on a
  message box. The job runs the script's self-test before the build, and the
  self-test fails when a command it starts keeps `SEM_NOGPFAULTERRORBOX` or loses
  `SEM_FAILCRITICALERRORS`. After the tests, also when a test's retry passed,
  each shard names the exception, faulting module and stack of the first five
  dumps with `cdb`, within 15 minutes so that a hung symbol download cannot hold
  the job, adds a warning to the run, and uploads the dumps with those reports as
  the artifact `crash-dumps-windows-latest-<shard>`, twice at most like the test
  log. A crash that a retry hides is still a crash. None of the dump
  steps fails the job: the dumps are evidence, and the job's verdict is its
  tests'.

These checks prove the named scripts, workflow wiring, machine-readable fields,
and fail-closed aggregation boundaries. They do not prove that an unexecuted
GitHub workflow ran successfully, that uploaded artifacts are publicly
available, or that the final release candidate is green.

Each native test job builds every crate with all its targets and warnings
denied (`RUSTFLAGS=-Dwarnings` for the whole job), in the one build its tests
use, so a warning on any of the three systems fails the job. Until 4 November
2026 a separate step checked only `trust-runtime` that way, and its other
compiler flags compiled the crate and its dependencies a second time: 1.5, 3.5
and 14 minutes on Linux, macOS and Windows.

The suite's `cargo test` reuses that build whole, proc macros included. CI
builds proc macros, build scripts and the crates only they use without debug
info in every profile (`CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG=false`).
Cargo's own default turns their debug info off only "when possible". So until
23 November 2026 `cargo build --all-targets` gave the workspace's proc macro
`trust-plc-macros` the profile's line tables, and `cargo test` gave it none. The
suite then built the macro again, with every crate after it: 7 small crates on
`main`. On #749, where `trust-sim` uses `trust-plc`, it was every
`trust-runtime` test binary, about 20 GB, and the Linux runner ran out of disk
in three runs.

Compiler warnings are denied on each system, but Clippy runs only in the Linux
Clippy job, which never compiles code that only another system compiles. Its
cross-target gate (`check_runtime_cross_target_warnings.sh`) therefore runs
Clippy with warnings denied for `x86_64-pc-windows-gnu`, with default features
and all targets, on the crates with Windows-only code: `trust-runtime`,
`trust-tcads-native`, `trust-control`, `trust-hir` and `trust-lsp` (W40,
5 November 2026: a Windows-only `needless_return` in `trust-tcads-native`,
reported on #254, and three Windows-only lints in `trust-runtime` had reached
`main`). For the same reason the portable lane runs Clippy with warnings denied
for each chip's target: on the `no_std` core, and on the chip's board adapter
with the shared services (G301, 24 November 2026: two lints in the C6
adapter's Wi-Fi driver had reached `main`, where only `cargo check` ran).

The mesh TLS stability gate (`runtime_mesh_tls_stability_gate.sh`, four runs on
Linux and macOS) is the job's last cargo step, after the full suite and its doc
tests. Its `cargo test -p trust-runtime --lib` builds its own variant of
`trust-runtime` and some of its dependencies, and run before the full suite it
made the suite compile `trust-wasm-analysis`, `trust-runtime` and the five
crates that use them again: 14.5 minutes on Linux and 21 on macOS (`main`,
4 November 2026).

The gate repeats the mesh TLS tests named by three filters:
- the certificate requirement (`mesh::tests::mesh_tls`);
- the certificate a socket presents (`mesh::security_tests::mesh_tls`);
- the two-peer TLS exchange (`mesh::hmi_remote_tests::two_tls_peers`).

A run that passes without a passing test of every filter fails the gate. Until
5 November 2026 its filter named a test deleted long before, so every run
reported "0 passed" and the gate passed without testing anything.

The full test suite runs under cargo-nextest with the `ci` profile of
`.config/nextest.toml` on every system: every test in its own process, and the tests of
all programs in parallel. A test whose child process outlives it fails: the profile gives the
test's output 500 ms to close after the test ends, and a child that still holds it is a leak, which
fails the test rather than leaving a note in the summary (W72). A test that asserts how long something takes runs alone: the
profile names it and gives it every test thread, so that no other test runs beside it.
Under `cargo test`, which runs one program at a time, the test holds its program's
measurement lock alone while the program's other tests share it, or it runs in a test
program of its own. The build of every target before it has 30 minutes on Linux, 45 on macOS
and an hour on Windows, and Linux builds with two jobs, which its 16 GB runner holds (one job
took 22 minutes and ran out of the 30 in a third of the runs of 6 November 2026, two jobs 14).
Before the build, the Linux job removes the runner's preinstalled toolchains that it does not use,
.NET, Haskell, Android, Swift, Boost, the JVMs, the hosted tool cache and the Docker images: the
build links each of trust-runtime's integration tests as a binary of its own, and the mesh TLS gate
builds its own variant after the suite, which ran out of the 98 GB a narrower cleanup left in three
runs of 23 November 2026. The job prints the free disk before that gate.
A shard's tests have two hours on macOS and Windows and one hour on Linux,
which `CI_FULL_TEST_TIMEOUT_SECONDS` may change: their runners are slower, and a macOS
runner took longer than an hour (28 October 2026). A shard that exceeds its limit
fails.

Each system's suite runs in three shards, jobs of their own that run at the same time
(`Test (<system>, shard <n>)`). Each shard builds every target and runs a third of the
tests: nextest's slice partition (`--partition slice:<n>/3`) deals the tests of all
programs out in turn, so that each shard runs a share of every program and the three
shards together run every test once. In one job per system, Linux's 21,092 tests ran 32
to 53 minutes after a build of 13 to 15 minutes (13 December 2026); the shards repeat
the build and divide the tests. Three shards and not more: each shard repeats the build,
the account runs at most 20 jobs at once (20 ran and 10 waited for a runner on 13
December 2026), and the slowest test, ten minutes long, bounds a shard's time however
many shards there are. The steps that run once run in one shard each: the OpenOT
scan-overhead comparison in the first, the doc tests in the second and the mesh TLS gate
in the third. Each shard uploads its log and its gate marker, `gate-test-<system>-<n>`,
and the Release Gate Report requires the marker of every shard: Linux's three on every
run, and those of macOS and Windows on the full tier. Each shard's build writes cargo's
timing report (`--timings`), uploaded with its log, which shows how long each crate and
test program took to build.

A failed test runs once more (`--retries 1`) in the same run, and the shard passes when
that retry passes. The step then names each such flaky test in
`test-<system>-<n>-flaky.txt`, uploaded with the log, and as a warning on the run
(`scripts/ci_flaky_tests.py`), so that a flaky test is seen and fixed instead of hidden
by its retry. The whole suite never runs twice: until 13 December 2026 a failed suite
ran every test again, and a Windows job of #1196 took 158 minutes, its suite twice for
one flaky test. A test whose failure must not be hidden by a retry leaves the suite and
runs in a step of its own after it, once and without a retry, where a filter that
selects no test fails: the OpenOT scan-overhead comparison of specification 33, section
6, on Linux and macOS, since it is a Unix test (5 December 2026, G454; on #1025 its
failure was hidden by a second attempt of the suite).

A test that expects no watchdog fault from real cycles against a short watchdog runs alone
too, as the debugger's pause tests do with their 20 ms watchdog.

A test that waits for something to happen waits for that event, receiving or polling
until a generous deadline of ten seconds, never for a short fixed window: a loaded runner
can be slow without anything being wrong, and a passing run still ends as soon as the
event arrives. A test that asserts that something took less than a bound keeps the bound
far from both what it expects and what it rules out, such as a call that waits for a
silent peer, or it runs alone.

Every job that builds Structured Text programs provisions the toolchain of
specification 44 §4.6 itself and names it in `TRUST_TOOLCHAIN`, the release's
self-hosted OpenOT database matrix and the documentation captures included; a
capture that runs in a container is given the same toolchain. A job never
relies on a toolchain left on its runner, so that a release run shows what a
clean runner does, nor on downloading one, because a version is not published
while its pull request is checked. v0.25.0's database matrix had no toolchain
and failed, and so did the browser IDE's build in 0.25.1's documentation
captures (28 October 2026).

Shared-builder Cargo targets used by an active gate MUST hold a stable external
lease for the complete command lifetime. Generated-target cleanup MUST acquire
that same lease without waiting and MUST skip a target whose lease is held; a
globbed deletion of the shared target root is forbidden. Lease descriptors
MUST NOT be inherited by helper daemons or detached background children after
the invoked command exits. A command that intentionally leaves an asynchronous
target user running MUST arrange a separate lease for that user instead of
extending the caller's lease accidentally through descriptor inheritance. A
cross-target command MUST NOT inject host `CC` or `CXX` overrides into the
target build; target-specific compiler discovery remains owned by Cargo and
the cross-target gate. Host-only commands MAY pin the host C/C++ compilers. A
successful assertion run followed by a missing executable due to concurrent
target deletion is an infrastructure failure, never a green test result.

### Pull-request checks and change detection

Every workflow that checks pull requests starts on every pull request; none
filters its trigger by path. Its first job, `changes`, compares the pull
request's head with its base over the full history (`git diff --name-only
--no-renames <base>...<head>`), with no limit on the number of changed files, and
names the areas the change touches. A moved file counts at its old and its new
path, so moving a page out of a watched tree still runs the checks that publish
it. A job that checks an area runs when that area changed
and is skipped otherwise. CI and Salsa Hardening choose their tier from the
same comparison ("Pull-request tiers"). A push to `main` uses the same
detection, with the
same list of paths per area, kept in `.github/paths/`, against the commit of
that workflow's newest passed run on a push to `main`, as GitHub lists the
runs: a newer push replaces a run that still waits (below), so comparing with
the push's previous commit would never compare the replaced push's changes
(4 November 2026). Without such a run, or when GitHub cannot list the runs,
every check runs. A workflow with a `changes` job ends with a `conclusion` job
that runs unless the run was cancelled, needs every other job, and fails unless
each succeeded or was skipped; a failed `changes` job therefore fails the
workflow instead of skipping its checks. GitHub's own path filters compare only the first 300 changed files, so
0.25.0's 10,252-file pull request ran no documentation workflow, and the site
broke on `main` (28 October 2026).

The merge queue is not enabled (above), but the workflows are ready for it, so
that it can be turned on if the repository moves to an organization. The queue
tests each pull request again as a merge group: the pull request merged onto
the current `main`, or onto the groups queued ahead of it.
Every workflow that checks pull requests runs for a merge group (event
`merge_group`), and every job and step that runs for a pull request runs for a
merge group too; a merge group runs the full tier ("Pull-request tiers"). The
detection compares the group's commit with the commit it
was built on (`<base>..<head>`), so the queue runs the checks of what the queued
pull requests change, not those of `main`'s own commits. A merge group neither
rehearses nor releases: its pull request was rehearsed, and the release follows
`main`'s CI (specification 24, "Release after main CI"). The project's own
runner runs neither a pull request nor a merge group, which carries a pull
request's code. The checks that `main` requires before a merge are listed in
`.github/required-checks.txt`; each is the name of exactly one job, in a workflow
that runs on pull requests and in the merge queue, so that a renamed job cannot
block every pull request and a shared name cannot satisfy a check for another
workflow (Render Diagrams and Docs Captures both named their last job
`Conclusion` until 1 November 2026).

A new push to a pull request cancels the pull request's unfinished run of
each workflow, so that no runner works on a head that nobody will merge; the
run of a merge group and a scheduled or manual run are never cancelled by
another (1 November 2026: three pushes to #151 ran three full CI runs side by
side while `main`'s CI, which the release waits for, queued for runners). CI,
Render Diagrams and Docs Captures run the pushes to `main` one at a time: the
running run finishes, and a newer push replaces a run that still waits, so a
series of merges is checked twice, not once per merge (1 November 2026: six
merges in two hours queued about 120 CI jobs ahead of the release pull
request). The newest run checks the code of the merges it replaced, and the
release follows the passed run of any commit whose version has no release yet
(specification 24, "Release after main CI"). Docs Pages' deploys of `main`
share one group the same way, so the site skips the commits between (GitHub's
Pages workflows do the same).

Only a run on `main` saves the Rust build caches: every `Swatinem/rust-cache`
step sets `save-if` to `${{ github.ref == 'refs/heads/main' }}`. A pull
request's run, a merge group's and a run on any other branch restore what
`main`'s runs saved and save nothing. GitHub keeps 10 GB of caches per
repository, evicts the least recently used, and lets a pull request's cache
serve only that pull request, so pull requests that saved their own pushed out
`main`'s, which every pull request restores. On 13 November 2026, 17 of the 21
Test jobs of the seven newest CI runs, three of them `main`'s, found no cache
and compiled every dependency and cargo-nextest again.

Only the jobs that gain the most from a Rust cache keep one, so that their
caches stay inside the 10 GB: CI's Test jobs on the three systems, Conformance,
Clippy and HMI Screen Tests, and Docs Captures' refresh, about 7.4 GB together.
Measured over six of `main`'s CI runs on 13 November, a restored cache
shortened the Test jobs from 76–101 to 61–62 minutes on macOS, from 50–59 to
36–41 on Ubuntu and from 58–77 to 35–50 on Windows, Conformance and Clippy by
about 12 to 14 minutes, Docs Captures' refresh by 7 and HMI Screen Tests by
about 5. Every other job gained under five minutes or nothing: VS Code's time
is its tests, and MSRV, MP-001 Parity, Documentation and Editor Expansion
gained about four. Their caches took about 7 GB more, so `main`'s own caches
pushed each other out; that day the Ubuntu Test, VS Code, HMI Screen Tests,
Editor Expansion and Clippy caches were evicted within two hours of their last
use. The scheduled workflows found no cache in any run checked and saved a new
one each time. The Release workflow's Runtime Validation keeps its cache: it
runs on `main` only when a release builds there, which a promoted release does
not, so it saves at most once per version.

Every job installs the Rust toolchain that `rust-toolchain.toml` names in one
setup step, with the components that file lists (`clippy`, `rustfmt` and
`rust-src`) and every other component and target the job uses; no later step
adds one. A rustup download after the setup is outside the setup's retry: when
the setup leaves a listed component out, the job's first `cargo` or `rustc`
makes rustup fetch the channel again to install it, and `rustup target add`
downloads the target's library. On 14 November 2026 such a download failed on
the runner's DNS and failed a release rehearsal's darwin-x64 toolchain bundle.
The workflow tests check that each setup step installs the file's channel and
components and that no other step installs a toolchain, component or target.
A job that needs nightly, for Miri or fuzzing, installs it in a setup step of
its own and names the toolchain in each `cargo` command. linux-armhf's
toolchain bundle job installs rustup's ARMv7 compiler of the file's release,
which that bundle carries (specification 44 §4.6), in a setup step of its own,
after QEMU's emulation and the ARMv7 C library that the setup's own run of it
needs; the toolchain file never picks it, so it takes none of the file's
components.

A clone of the repository builds with that toolchain alone: the repository's
cargo configuration (`.cargo/config.toml`) names no compiler wrapper, and a
developer who wants sccache sets `RUSTC_WRAPPER=sccache` (`CONTRIBUTING.md`).
Until 20 November 2026 it named `sccache`, so `cargo build` on a computer
without sccache failed at its first `rustc` call, every workflow switched the
wrapper off, and the IEC 61131-3 conformance suite's CI had to do the same to
build truST. The workflow tests check that the configuration names no wrapper.
A `cross` build passes an empty `RUSTC_WRAPPER` into its container, which has
no wrapper, whatever the caller's environment sets.

### Documentation that follows the product

The documentation is tested against the product, not only for its links,
assets, navigation and search. Every code block fenced as Structured Text in
the README, the pages of `docs/public` and the examples' READMEs quotes the
sources of its example, or of an example its page links to, each line without
comments and with its whitespace collapsed (a line or a part of a line written
as `...` stands for code the quote leaves out), or else parses as Structured
Text; a fence marked `ignore` is left out. A line of such a block that includes
a file with the site's snippets (`--8<-- "<path>"`, from the repository's root)
is checked as that file's text, which the site shows in its place, so that a
manual can show an example's program as it ships (26 November 2026: the PLCopen
Motion manual's worked example). A library manual's worked example is the
program of an example that CI runs: its acceptance journey, or its own test
programs, which a native test runs with `trust-dev test` and checks by name, so
that an empty run cannot pass, or its machine tests (specification 48 RU-58)
(26 November 2026: the OSCAT manuals' cold storage alarm; the PLCopen Motion OOP
manual's indexing table). Every command that such a page or
the Marketplace page (`editors/vscode/README.md`) names by its Command Palette
title in bold, or as the title that a palette step
(`Ctrl/Cmd+Shift+P` and an arrow) types, and every setting it names by its key
in backticks, is one the VS Code extension contributes. No page names a name
the extension retired: the command category `Structured Text:`, in bold or
backticks, and the Runtime Panel or Runtime pane, which Live Values and the
truST view replaced. Every `trust-runtime` command line in a fenced block
parses with the runtime's command line, and every `trust-dev` command line with
trust-dev's (14 November 2026: the examples' 218 lines that ran their tests with
the deprecated `trust-runtime test` name `trust-dev test`). The command table of
each command-line reference, "Top-level Command Families" of `trust-runtime`
and "Command Families" of `trust-dev`, names every command that the program's
`--help` shows and no other (26 November 2026: `trust-runtime`'s lacked `plant`,
`discover`, `fleet`, `completions` and `config-ui`, `trust-dev`'s lacked
`rust`), and links each command to its section, a heading of the page by the id
the site gives it. A quote that its program no longer
holds, a renamed or retired command or setting, and a renamed flag therefore
fail a pull request instead of leaving the page behind (30 October 2026: five
blocks that no parser accepted, among them an OpenOT variable named with the
keyword `ACTION`, three command titles that no longer existed, two command
lines that the runtime refused, `ctl restart` without its mode and a run
without its command, and 15 example and docs pages that sent readers to the
Runtime Panel or to `Structured Text:` commands, such as the six ADS commands
that Devices & Connections replaced).

A page's numbered steps read the same on the site as on GitHub. The site's
Markdown (Python-Markdown) nests a step's blocks (a paragraph after a blank
line, a fence, a table, a nested list) at 4 spaces, where GitHub nests them
under the step's text, 3 spaces after `1. `. It also reads a step written right
under a step of several blocks as part of that step's last block. So in every
page the site shows, the pages of `docs/public` and each file one of them
includes with `--8<--`, a step's blocks are indented by 4 spaces, and a blank
line comes before a step that follows a step of several blocks;
`scripts/check_public_docs_ia.py` fails the pull request otherwise (23 November
2026: 77 lines in 14 files ended their lists on the site, so that the later
steps were numbered from 1 again or ran into one paragraph; among them six
specifications and the communication, Rust service and tutorial READMEs).

The syntax diagram follows the lexer the same way: the variants of `TokenKind`,
its keywords and trivia, and the parser's operator precedence in
`docs/diagrams/syntax/syntax-pipeline.puml` and
`docs/diagrams/generated/syntax-stats.md` are what
`scripts/update_syntax_pipeline.py` reads from the lexer's source, and a source
without them fails the script instead of giving zeros. The Format job runs it
with `--check`, so a token or a binding power changed without the diagram
fails the pull request (11 November 2026: the diagram still counted 202 token
kinds and 156 keywords and called `**` right-associative, where the lexer had
214 and 170 and the parser binds `**` from left to right, as specification 05
says).

### Native test and docs-capture lifecycle portability

Native Unix control-endpoint fixtures must derive a collision-resistant socket
path that stays within the portable 100-byte pathname budget even when the
configured temporary directory is longer. A long `TMPDIR` must not turn an
otherwise valid runtime test into a socket-bind setup failure.

A test's temporary directory is its own. Its name holds the process id and a
counter, not a clock stamp alone, because tests run at once in one process and
in several, and two tests given one directory remove it under each other. A
stamp may follow them, so that a directory an earlier run with the same process
id left is not reused.

Test code takes these paths from the dev-only crate `trust-test-support`
(`unique_temp_path`, whose stamp is the microsecond in which the process first
asked for a path; `process_temp_path` gives one name one path within the
process, for a test that reopens what it wrote or names a path twice), and the
Format job's check
`scripts/check_test_temp_paths.py` refuses a `temp_dir()` call in test code
anywhere else. A call that must take the temporary directory itself says why
with `// temp-root-ok: <why>`, such as a socket path that the 100-byte budget
above keeps short.

A test never reserves a port by binding port 0, reading the port and closing
the listener before something binds the port again: another socket, a client
connection's source port among them, can take the port in between. A program
that can listen on port 0 does so, and the test reads the port it bound. A test
that serves a port keeps its listener. A test that needs an endpoint where
nothing answers holds a port that nothing listens on (`trust-test-support`'s
`refused_loopback_port`): an established connection keeps the port, so that
every system refuses a connection there at once (macOS answers none to a socket
bound without listening, which a connection then waits for until its timeout),
and a test that starts a program on the port late holds it with
`held_loopback_port` until the program listens. Where a program takes only a
concrete port, such as a
fleet's managed runtime, the test tries again with other ports when the
program's bind found its port taken (`reports_a_taken_port` for a line of the
program's log, `is_a_taken_port_error` for an error that a library returns),
and after no other failure.

The Format job's check `scripts/check_test_ports.py` refuses test code that
binds port 0 and drops the listener while its port goes on: a `bind` whose
address is read in the same expression, so that the listener is a temporary;
a function that binds port 0 and returns a port; a listener that `let` names
and `drop` drops while a value read from its address is used after the drop;
and a listener that `let` names in a block whose value is kept, a `let`'s or a
function's, when that value reads the listener's address and the block does
nothing else with the listener, so that the end of the block drops it while
the value goes on. A listener dropped after the last use of its address
releases nothing.
A helper whose callers try again on a taken port, as above, says so with
`// port-retry-ok: <why>` on the line of its `bind` or of its function, or on
the line before either.

The automated docs-capture launcher owns every browser, runtime, and Docker
process that it starts. On success, command failure, interruption, or timeout,
it must terminate the complete owned process session and remove the named
code-server container before returning. It must not terminate a reused or
externally managed server. The executable lifecycle tests use fake commands and
processes to prove cleanup ownership; rendered Playwright journeys separately
prove the captured product surfaces. Lifecycle assertion deadlines must exceed
the launcher's bounded graceful-termination window so the KILL fallback and
process reaping can complete before the test runner times out.

### Docs Captures

The Docs Captures workflow must run for pull-request and main-push changes to
the runtime Web UI source tree so browser-visible runtime changes cannot bypass
their registered Playwright journeys. Its change detection uses one list of
paths for pull requests and pushes to `main`. The list holds every shipped
project that a capture opens, so that a change to the project renders its
pictures again. The Marketplace listing capture waits for the extension's
display name and publisher, which hold across releases, not for text of the
listing's README, which each release may change: 0.25.1's listing no longer
said "truST LSP", and the capture that waited for it failed every run (29 October
2026).

The terminal captures record their tapes in the `vhs` image and run the programs
they show there; the VS Code captures run the extension in the `code-server`
image, and its language server there. Both images are Debian stable systems. A
program built on the runner binds the runner's glibc and stops at start where
that glibc is newer than the image's: on 14 November 2026 every terminal capture
of `main` showed only ``version `GLIBC_2.43' not found``, and a language server
built on the same system stopped in the `code-server` image with the same error.
So the captures build these programs in `cross` for `x86_64-unknown-linux-gnu`,
as the release builds its Linux packages (specification 24, "Platform Support
Matrix"), and each container sees that build as `target/debug`: the folder the
tapes name, and the language server, runtime, debug adapter and test runner that
the `code-server` user settings name for every folder a capture opens
(`trust.languageServer.executablePath`, `trust.runtime.executablePath`,
`trust.debugAdapter.executablePath`, `trust.testRunner.executablePath`). When
`TRUST_TOOLCHAIN` names the toolchain of specification 44 §4.6, both containers
see it, and the Rust toolchain that its compiler and linker link into, at the
same paths, so that a capture can compile and run a program. Before
the tapes, each program that they run starts
once in the `vhs` image with `--version`, and before `code-server` starts, the
language server starts once in its image with `command --help`. The captures
fail when one does not start, so that a capture never shows a loader's error or
an extension without its language server. `vhs` records each tape in a headless
browser, which on a busy runner can exit before `vhs` connects to it: `vhs` then
stops with `could not start browser` before it records anything. On 3 December
2026 Docs Captures on `main` failed so at one tape (run 47020438566), and the
scheduled run of the same commit passed. Such a tape is recorded again, after 5
and then 10 seconds, three attempts in all; a tape that fails in any other way
stops the captures at once. `code-server` starts without its
update check (`--disable-update-check`): its notice of a newer release would
cover the corner of a picture. It runs as the user who runs the captures, as the
terminal captures' container does, with its home in the container's `/tmp`, so
that what a capture writes into the repository, such as a new project, belongs
to that user. A capture acts on code-server's own interface only when it shows
the state the action needs, never after a fixed wait: it types into
code-server's folder dialog once the dialog has listed its first folder, whose
path the dialog writes over its box; it accepts the dialog again, while the
dialog still shows, until the next step shows, since the dialog may drop an
accept that comes while it lists a folder; and it checks that the project opened
in the folder it chose.

The documentation site shows the screenshots of `main` without a commit of the
images. The workflow runs on pull requests, on pushes to `main`, every night and
by hand, and none of its jobs writes to the repository. It marks the time before
its captures and uploads only the `.png` and `.gif` files written after that mark,
as the artifact `docs-captures`, kept for 30 days. A run whose captures write
nothing fails. Images that nobody renders, such as the brand and the hand-made
pictures, never enter the artifact, so laying an older artifact over a newer
commit cannot put back an older one of them.

The Docs Pages deploy starts on a push to `main` that changes the site, and
after each Docs Captures run of `main` that passed, that a push, the schedule or
a dispatch started, and that uploaded the artifact. Before it builds the site, it
lays over `docs/public/assets/images` the artifact of the newest such run. A pull
request's run never counts, so no pull request changes the published site. When
no such run exists, the images in git stay. They are the fallback: a change that
adds a capture commits its first image, and nobody commits refreshed ones. The
refresh pull request of earlier releases, which had to be merged into each
release by hand, is gone.

A pull request or a merge group that changes the site's paths runs the Docs
Pages build too, with the newest screenshots of `main`: the media, the link,
catalogue and database example checks, `mkdocs build --strict`, and the asset
and search checks. It publishes nothing, and its run never cancels a deploy of
`main`. Every job but the deploy runs with a read-only token, since a pull
request's run executes the pull request's own scripts; only the deploy may write
to Pages and request an OIDC token. Its conclusion, Docs Pages Conclusion, fails
when a check failed, so a broken page fails the pull request instead of the
deploy after the merge (the retired release guard ran these checks before each
push; Codex's review of #153, 1 November 2026).

### Test-discovery parity

CI's MP-001 Parity job (`scripts/check_mp001_split_parity.sh --verify`) compares
the tests that `trust-lsp`'s handler tests and `trust-hir`'s
`semantic_type_checking` list, and `trust-lsp`'s handler snapshots, with the
checked-in baseline in `tests/fixtures/mp001`. It does not run test bodies.
Adding or moving a handler test updates the baseline alongside the test.

### Builder target storage

A cold `just test-all` on the builder needs at least 80 GiB free on the
filesystem that holds its generated target; moving a target to a mounted volume
does not lower that. Approved targets are strict descendants of the home
Cargo-target cache, `/tmp`, or
`/mnt/HC_Volume_107089260/builder-storage/cargo-targets`
(`scripts/cargo_target_path.sh`). The volume must actually be mounted. Target
paths cannot traverse `.` or `..`, alias another path through symlinks, or name
an existing target/parent owned by another user. The shared external lease and
idle-only reclamation apply to all approved roots, and policy is rechecked after
acquiring the lease.

A target migration holds both path leases, copies only the task-owned generated
target, and verifies file bytes and symlink destinations before removing the
original through the idle-target helper. Source checkouts, unrelated targets and
validation evidence are not migration cleanup targets.

### Post-merge release-candidate cleanup audit

The post-merge audit is read-only. It binds the reviewed candidate SHA, branch,
and main ref, then reports exact local branch, remote branch, clean worktree,
and prunable worktree-registration cleanup targets without deleting them. A
prunable candidate row whose directory is already absent is a
`prunable_worktree` target and must not be passed to `git status` or classified
as dirty. Unmerged candidates, divergent candidate refs, and existing dirty
candidate worktrees fail closed and suppress all cleanup targets until the
operator resolves the blocker.

### Cargo integration-test binary-path portability

Workspace integration tests that launch a workspace binary must remain
compilable when Cargo checks or lints all targets without building that binary.
They must resolve Cargo's `CARGO_BIN_EXE_*` value from the execution environment
instead of using either compile-time `env!` form. This preserves ordinary
`cargo test` executable discovery while allowing the reviewed host and
cross-target warning and clippy gates to compile every crate's integration-test
targets. The CI portability scanner must inspect every Rust source below each
workspace crate's `tests` directory and reject compile-time lookup for every
binary name, not only `trust-runtime`.

### CI performance reference-environment contract

The three native CI timing probes are reference-environment contracts, not
portable performance guarantees. Their reviewed reference environment is:

- Ubuntu 26.04 on Linux x86-64;
- an AMD EPYC-Genoa Processor with 8 logical CPUs;
- 16,361,160,704 bytes of memory;
- `rustc 1.97.0 (2d8144b78 2026-07-07)`,
  `cargo 1.97.0 (c980f4866 2026-06-30)`, and
  `cargo-nextest 0.9.140 (a9fef2964 2026-07-05)`;
- the already-built `trust-runtime` test binary and copied repository
  fixtures, with a warmed shared Cargo target; this is not an installation,
  clean-toolchain, or clean-compilation measurement;
- the test runner's default thread selection unless the retained command says
  otherwise; and
- one observed wall-clock sample per assertion, no in-test warmup, and direct
  comparison with the asserted bound rather than a median or percentile.

On that profile, the first passing copied-fixture path must complete within
600 seconds; the filtered single-test path must complete within 2 seconds and
report exactly one passing case with no errors; and the 10-test versus 40-test
fixture pair must remain inside the asserted total-time, per-test, and scaling
envelopes.

Every accepted execution artifact binds the source revision, exact test,
hostname and profile above, command, terminal result, and observed duration.
A result from different hardware, memory, operating system, toolchain,
prebuilt state, cache state, concurrency, sample count, or aggregation policy
is informative only and cannot satisfy this contract. These probes do not
claim portable latency, clean setup, compilation speed, or arbitrary-project
scaling.

### Registry initialization CLI contract

`trust-runtime registry init` preserves the explicit root, visibility, and
optional token selected by the operator. `--visibility private` remains
private, and an explicitly supplied token reaches the private initialization
action without being reclassified as a public registry or another registry
subcommand. This parser contract does not establish storage authorization,
network authentication, or secret-handling proof beyond exact argument
binding.

### Package registry storage and integrity contract

The local package registry is a fail-closed content store. Its configuration,
index, package metadata, and package payload form one integrity boundary; a
successful CLI message or the mere presence of a package directory is not
publication proof.

Registry roots use schema version `1`. Initialization creates
`registry.toml`, `index.json`, and `packages/`. A private registry requires a
non-empty normalized token before a usable configuration or index is written.
Reinitializing an existing registry may update its access configuration, but
it must first validate the existing index and must preserve every existing
package and index entry. An unreadable, malformed, or unsupported existing
configuration or index is an error and is never replaced with an empty
default.

Package names and versions are normalized by trimming surrounding whitespace.
The remaining value must be one non-empty path segment containing only ASCII
letters, digits, `-`, `_`, and `.`; the complete segments `.` and `..` are
invalid. The same validation applies to publish, download, and verify
requests. Separators, traversal components, absolute paths, and symbolic-link
redirection must not escape the configured registry root. Registry payloads
contain regular files and directories only. A symbolic link or another
special filesystem entry in a source bundle or stored package is rejected
rather than followed or silently omitted.

A package identity is the normalized `(name, version)` pair. Published
identities are immutable: a second publish of the same pair fails without
changing its payload, metadata, or index. Publication validates access, the
bundle, its identity, and the existing index before creating an addressable
package. It stages the payload and metadata outside the final identity path,
then commits a complete package and its index entry. If any publication step
fails, the prior index remains byte-for-byte intact and no final package
identity is left behind. Temporary staging material is not listable and is
removed or safely recoverable before a later publication. JSON/config writes
use same-directory replacement so readers observe the old complete document
or the new complete document, never a truncated intermediate document.

`metadata.json` binds all of the following:

- the package name and version, which must equal the requested identity and
  containing path;
- the runtime resource name and bundle schema version;
- a publication timestamp;
- every regular payload file exactly once, using a `/`-separated relative path
  in ascending lexical order;
- each file's byte count and lowercase SHA-256 digest;
- `total_bytes`, equal to the checked sum of all file byte counts; and
- `package_sha256`, computed deterministically from the ordered path, digest,
  and byte-count tuples.

Verification rejects missing, extra, reordered, duplicated, renamed, resized,
or modified payload facts, inconsistent totals, an identity mismatch, an
invalid digest encoding, malformed JSON, and unsupported registry schema
versions. It does not repair metadata or the index. Download with verification
validates the stored package before mutating the destination and validates the
completed copy before reporting success. A preflight or stored-package
verification failure leaves an existing empty destination empty; a non-empty
destination is rejected without changing its contents. Download without the
verification option is an explicit unchecked copy and supplies no integrity
claim.

`index.json` contains schema version `1`, a generation timestamp, and exactly
one summary for every committed package identity. Entries are ordered first by
name and then by version. Each summary agrees with its package metadata for
resource name, publication timestamp, total bytes, and package digest.
Malformed JSON, a wrong schema version, duplicate or unsorted identities, or a
summary that disagrees with stored metadata is an error. Listing does not
silently normalize, delete, or replace such an index.

Every private-registry operation, including list, publish, download, and
verify, authenticates before reading or mutating package state. Missing,
blank, or unequal tokens are unauthorized. Registry profiles and operation
reports never return the configured token. These local filesystem contracts
do not claim network transport authentication or multi-process transaction
isolation.

## PLCopen XML semantic import contract

PLCopen XML import is a typed translation into the supported truST Structured
Text subset, not text scraping. XML element and attribute names used by the
supported profile are matched case-insensitively. POU identity and declaration
identity remain case-insensitive even when the source XML uses different
spelling. The import report counts every discovered POU exactly once as either
imported or skipped.

The supported POU kinds are `program`/`prg`, `function`/`fun`/`fc`, and
`functionBlock`/`fb`, ignoring ASCII case and punctuation in the kind spelling.
Unsupported or missing POU kinds, missing names, and graphical or otherwise
non-ST bodies are skipped with the stable named migration diagnostic; they are
never scraped into a source file. A supported POU containing both an ST body
and a non-ST executable body is also skipped rather than choosing one silently.
Benign body metadata such as documentation, comments, and `addData` may
accompany exactly one effective ST body.

An ST body that already contains the matching complete top-level declaration
is preserved as the POU source. A body containing only executable statements is
wrapped using the XML POU name, kind, and interface. A missing or empty body may
produce a declaration shell only when the interface or supported vendor method
metadata supplies meaningful declarations. Otherwise the POU is skipped.

The interface translation recognizes `inputVars`, `outputVars`, `inOutVars`,
`externalVars`, `localVars`, `tempVars`, `globalVars`, and `accessVars`, in
that stable order. Ordinary variables require one nonblank name and one
supported type, and may carry a simple initial value. Access variables require
an alias, instance path, type, and a direction mapped to `READ_ONLY` or
`READ_WRITE`. Section Boolean attributes map to `CONSTANT`, `RETAIN`,
`NON_RETAIN`, `PERSISTENT`, and `NON_PERSISTENT`. Mutually contradictory
modifiers, duplicate case-insensitive declaration names within a POU,
unsupported type shapes, invalid ST identifiers, or malformed required
metadata are loss-bearing errors: the POU is not published as apparently valid
ST, and a stable diagnostic names the rejected XML node and remediation.
Silently dropping a malformed declaration while importing the rest of its POU
is forbidden.

Supported type expressions include:

- all IEC elementary scalar tags in the declared profile;
- `STRING` and `WSTRING`, with an optional positive declared length;
- nonblank `derived` type names;
- arrays with one or more complete inclusive dimensions and a supported base
  type;
- structures with at least one valid, uniquely named field;
- enumerations with at least one valid, uniquely named element and optional
  explicit values; and
- subranges with a supported base type and complete lower and upper bounds.

Multi-dimensional array bounds preserve source order. Structure fields preserve
source order and simple initial values. An empty structure or enumeration,
incomplete array dimension, nonpositive string length, missing derived name,
or incomplete subrange is unsupported metadata rather than a fabricated type.
Generated type and POU source must parse as the intended declaration kind
before any source artifact is published.

Functions use `interface/returnType` when present, otherwise an importable
vendor plaintext header. When neither supplies a return type, the compatibility
profile deliberately defaults to `INT` and emits `PLCO211`. A synthesized
function with no real result assignment receives the compatibility
self-assignment and `PLCO212`; occurrences in comments or another identifier
do not suppress that repair.

Supported CODESYS method objects are imported only for function blocks.
Plaintext method headers preserve their declared visibility and return type.
When a method header is absent, import defaults it to `METHOD PUBLIC`, uses the
structured return type when present, and emits `PLCO214`. Interface sections
and the ST method body are preserved. A method already present
case-insensitively in the ST function-block source is not duplicated; missing
methods are inserted before `END_FUNCTION_BLOCK` in XML order. Method metadata
on another POU kind is skipped with `PLCO213`.

A PLCopen POU declared as `program` but referenced as a derived type is promoted
to `FUNCTION_BLOCK` with `PLCO210`, because a program cannot serve as an
instance type in ST. Import reports the resolved kind after promotion. All
fallbacks, promotions, skips, and unsupported metadata remain visible in the
migration report and semantic-loss accounting.

### PLCopen configuration, resource, task, and program-instance translation

The importer recognizes configurations below
`instances/configurations/configuration` and directly below `instances`.
Direct resources below `instances` are wrapped in one deterministic
`ImportedConfiguration`. Element and supported attribute aliases are
case-insensitive. Each discovered configuration is counted exactly once and
produces at most one complete ST configuration source.

Configuration, resource, task, program-instance, target, type, and task
references must become valid ST identifiers. The compatibility translation
replaces invalid identifier characters with `_`, prefixes a leading digit with
`_`, and supplies the documented `ImportedConfiguration`, `ImportedResource`,
`CPU`, `Task`, `Program`, or `MainProgram` fallback only when the corresponding
optional source identity is absent. Every normalization is reported. Resulting
identities are unique case-insensitively within their ST scope; collisions
receive deterministic `_2`, `_3`, and later suffixes in XML order.

A task requires a nonblank identity and exactly one scheduling mode:

- cyclic tasks use `interval`, `cycle`, `cycleTime`, `period`, or a nested
  interval value;
- event tasks use `single`, `event`, or `trigger`.

An omitted mode defaults to `INTERVAL := T#100ms`. An omitted priority defaults
to `1`. Explicit intervals accept valid IEC `T#`, `TIME#`, or `LTIME#`
durations, plus nonnegative ISO `PT...S` or `PT...MS` values translated without
overflow to an equivalent `T#` literal. Explicit priority must be an integer in
the runtime-supported task priority range. Empty, negative, nonfinite,
overflowing, or otherwise malformed schedule values are loss-bearing; they do
not enter generated ST. Supplying both cyclic and event modes is ambiguous and
rejects the task rather than silently preferring one.

A program binding requires a nonblank instance name and POU type. A nested
program below a task inherits that task when it has no explicit task
reference. An explicit reference must resolve case-insensitively to exactly one
task in the same configuration or resource; it is never silently redirected
to the first task. If a scope has program bindings but no task declarations,
the importer creates one `AutoTask` with `T#100ms` and priority `1`, binds every
otherwise unbound program to it, and emits `PLCO506` for a resource or
`PLCO507` for configuration scope. Explicit unresolved references remain
errors and do not use this fallback.

Generated order is deterministic: configuration tasks, configuration program
bindings, then resources in XML order; within a resource, tasks precede
program bindings. Resource programs nested below a task retain their inherited
binding. The output closes every resource and configuration and must parse as
the intended ST project-model declarations before publication. An empty
instances container emits `PLCO501`; an empty normalized configuration emits
`PLCO508`. Neither condition is represented as scheduling proof.

### PLCopen global-variable-list translation

Each `globalVars` element is one discovered list. The list identity comes from
its nonblank name or child name, otherwise the stable `GlobalVarsN` fallback.
Its imported filename and generated ST identity use the same path-safe and
ST-safe normalization rules, and case-insensitive list collisions receive
deterministic suffixes rather than overwriting or publishing duplicate
namespaces/configurations.

Interface-as-plaintext metadata takes precedence when present; otherwise the
importer synthesizes declarations from structured `variable` entries. A list
must contain at least one complete, parseable declaration. Names are
case-insensitively unique within the list; each declaration has a valid ST
identifier, supported type, and optional simple initial value. Malformed,
duplicate, or partially parsed declarations reject that list with a stable
diagnostic instead of being silently omitted. Section modifiers and leading
vendor attributes are preserved only when they produce valid ST.

In native vendor-parity mode, an ordinary list produces `VAR_GLOBAL`; a
`qualified_only` list produces one `NAMESPACE <list>` containing its
`VAR_GLOBAL` block so `List.Member` remains the access spelling. The marker is
recognized from plaintext attributes or structured CODESYS attribute metadata
case-insensitively.

In strict-IEC adapter mode, an ordinary list produces one deterministic
configuration-owned `VAR_GLOBAL` block. A qualified-only list produces a
`<List>_TYPE` structure plus a `<List>_Globals` configuration holding one
global `<List>` instance. POUs that reference `List.Member` receive the
corresponding `VAR_EXTERNAL List : <List>_TYPE;` declaration exactly once,
unless they already declare it case-insensitively. Injection preserves the
POU header and existing variable-section order and occurs before executable
statements. `PLCO603` records every synthesized adapter.

List order, declaration order, initial values, modifiers, and generated paths
are deterministic. Counts and written-source paths in the import report match
the complete artifact set; a skipped list contributes semantic-loss evidence
and never appears in the imported count.

### PLCopen semantic export contract

PLCopen export first performs a read-only semantic preflight over the complete
selected source set. Every source must be valid UTF-8 and must parse without ST
syntax errors. A parser error, duplicate case-insensitive POU/type/GVL/
configuration identity, malformed supported declaration, or incomplete
project-model binding blocks publication before XML, source-map, adapter, or
SCL output is changed. Unsupported but well-formed top-level kinds may be
skipped only with a source-path and physical-line warning and only when at
least one supported declaration remains.

The supported POU projection is `PROGRAM`, `FUNCTION`, and
`FUNCTION_BLOCK`. `TEST_PROGRAM` and `TEST_FUNCTION_BLOCK` use the corresponding
standard PLCopen POU kind and retain a warning that the test marker is not
representable. POU bodies preserve normalized LF text and one trailing newline
inside CDATA. Names, kinds, source paths, and one-based physical declaration
lines are reproduced in the embedded and sidecar source maps. Source-map
entries follow the deterministic exported POU order.

TYPE blocks export elementary, string with and without a declared length, derived,
multi-dimensional array, nonempty structure, nonempty enumeration, and
subrange expressions through their matching PLCopen base-type representation.
Field/element/dimension order and simple initial or explicit values are
preserved. Invalid identifiers, empty structures/enumerations, incomplete
bounds, invalid string lengths, duplicate field/element names, and
unrepresentable expressions are not emitted as plausible XML. A valid but
unsupported type may be skipped with an exact warning; malformed or duplicate
authority blocks the export.

Each complete top-level `VAR_GLOBAL ... END_VAR` block becomes one global list.
The list identity derives deterministically from its project-relative source
stem and block ordinal. Leading attribute pragmas, section modifiers,
declaration order, comma-expanded identities, supported types, and simple
initial values are preserved in plaintext and structured metadata. Unterminated
or partially parsed blocks, invalid or duplicate declaration identities, and
unsupported types block export instead of silently shrinking the list.

Configuration extraction preserves complete `CONFIGURATION`, `RESOURCE`,
`TASK`, and `PROGRAM` bindings under the scheduling rules above. The exporter
normalizes supported interval literals but does not invent meaning for invalid
durations, priorities, ambiguous scheduling modes, missing resource ends, or
unresolved task references. Those are preflight failures. Deterministic XML
order is case-insensitive configuration name, then tasks, programs, and
resources; resource tasks and programs use the same ordering.

Function-block methods are exported in their owning POU metadata. Method
identity is case-insensitively unique within the owner. Header visibility,
return type, supported variable sections and modifiers, body, source identity,
and declaration line are preserved. A malformed method or a method on an
unrepresentable owner blocks its metadata rather than producing a partial
method object.

The export report counters equal the XML nodes actually published. XML
attribute text and CDATA are escaped without semantic change. Re-importing the
generic output must recover the same supported declaration identities, POU
kinds, type expressions, global declarations, configuration bindings, method
order, and normalized ST bodies. Timestamp text is the only permitted
nondeterministic semantic-export field.

## PLCopen XML filesystem transaction and identity contract

PLCopen XML import and export are project migration operations, not IEC
61131-3 language semantics. An explicit library import or export call means the
caller has already completed any required overwrite confirmation. The library
still owns safe path resolution, complete artifact planning, and
failure-atomic publication.

Import reads and parses the complete XML document and validates the `project`
root before creating a source directory or changing any project artifact. It
then plans the complete import result before publication: generated sources,
the optional preserved-vendor-extension file, and the migration report. Source
file and folder components are portable filesystem names. Parent components,
absolute paths, separators, empty components, trailing dots or spaces, and
platform device names cannot escape or make the result platform-dependent.
All generated paths remain below the selected project root, and generated
source paths remain below its `src/` directory.

Generated source identities are compared with ASCII case-insensitivity against
both the complete planned batch and existing destination entries. A collision
uses the deterministic `_2`, `_3`, and subsequent suffix sequence; it never
silently replaces an existing source. Different input names that sanitize to
the same portable component remain distinct through that sequence. A
directory, symbolic link, or other special object at a planned source,
vendor-extension, report, or staging path is rejected rather than followed or
replaced.

A successful import publishes its complete planned artifact set as one
user-visible transaction. If staging or publication fails, every pre-existing
artifact is restored byte-for-byte and no partial source, vendor-extension,
report, empty directory, or temporary artifact remains. Malformed XML, an
invalid root element, an unreadable input, and other preflight failures are
side-effect free. A structurally valid document with no importable ST content
is the one diagnostic-only outcome: it publishes one complete migration report
describing the skipped or unsupported content, returns the no-importable-content
result, and creates no source or vendor-extension artifact.

Export recursively discovers regular `.st` and `.pou` files using ASCII
case-insensitive extension matching and deterministic project-relative path
order. Literal spaces, Unicode, and glob metacharacters in names do not change
identity. A matching directory, symbolic link, or other special filesystem
entry is rejected rather than read or followed. Case-insensitively duplicate
POU identities are ambiguous and reject export before output mutation.

The complete export artifact set is planned before publication. Generic export
contains the XML document and source-map sidecar. A vendor target additionally
contains its adapter report, and Siemens export additionally contains the
complete SCL bundle. The XML embedded source map and sidecar represent the same
profile, namespace, ordered POU identities, source paths, and one-based lines.
An adapter report names the exact XML, source-map, and optional SCL artifacts
committed by that export. Vendor-extension and JSON payloads are split safely
across CDATA terminators so the resulting XML remains well formed and
round-trips the original payload bytes.

Export stages every file and directory beside its final destination and then
publishes the complete set. If any output, source-map, adapter-report, or SCL
bundle step fails, all pre-existing artifacts remain byte-for-byte unchanged,
no partial new artifact or staging path remains, and a symbolic-link output is
never followed. On success, readers observe one coherent artifact generation.
For identical project bytes, target, and output identity, export content is
deterministic apart from the documented generation timestamp.

These guarantees are single-operation filesystem guarantees. They do not
claim multi-process transaction isolation, crash-consistent durability beyond
successful filesystem replacement, semantic equivalence for unsupported
vendor constructs, or native vendor-project generation.

## Developer CI exit classification

The `trust-dev` workbench uses the same stable CI failure classes as the runtime
entrypoint: invalid project or configuration input is 10, build or compile
failure is 11, ST assertion or runtime-test failure is 12, timeout is 13, and
an unclassified internal failure is 20. Matching is ASCII case-insensitive.

Timeout recognition precedes test, build, and configuration recognition. A
recognized class is not replaced by command context. Only an otherwise
unclassified message uses command fallback: `build` maps to 11, `test` to 12,
`validate` to 10, and any other or absent command to 20. The free-form
substring classifier is a compatibility boundary; it does not imply that
arbitrary prose containing one of its tokens is semantically typed.

## Project CI template

`.github/workflows/templates/trust-runtime-project-ci.yml` is the GitHub Actions
workflow that a project's own repository copies to check each change. It starts
on a push or a pull request that changes the project's sources (`src/**`, the
folder `trust-runtime build` takes by default), a configuration file at the
project's root (`*.toml`) or the workflow itself. On `ubuntu-24.04` it installs
the truST release that `TRUST_VERSION` names: it downloads the release archive
`trust-runtime-linux-x64.tar.gz` and the release's `SHA256SUMS`, checks the
archive against its line there before unpacking it, and puts its `trust-runtime`
and `trust-dev` on the `PATH`. It then installs the toolchain of that release
(specification 44 §4.6) and runs `trust-runtime build --project . --ci`,
`trust-runtime validate --project . --ci` and
`trust-dev test --project . --ci --output junit`, in that order, each failing
the job with its exit class above. The JUnit report is uploaded also when a
step failed, so that a failing test's report is kept. Nothing of truST is built
from source, so the project's repository needs no Rust and no truST checkout
(27 November 2026: the template built the CLIs with `cargo build`, which only a
truST checkout can, and started only on changes to `sources/**`, a folder that
truST projects do not use).

## Project CI image

`docker/ci/trust-runtime-ci.Dockerfile` builds an image for a project's own
pipeline on any CI system that runs containers. From `debian:bookworm-slim`,
pinned by digest, it installs the truST release that the build argument
`TRUST_VERSION` names, for the platform the image is built for
(`trust-runtime-linux-x64.tar.gz` for `amd64`, `trust-runtime-linux-arm64.tar.gz`
for `arm64` and `trust-runtime-linux-armhf.tar.gz` for `arm/v7`): it downloads
the release archive and the release's `SHA256SUMS`,
checks the archive against its line there before unpacking it, and puts its
`trust-runtime` and `trust-dev` on the `PATH`. It then installs that release's
toolchain (specification 44 §4.6) in the data folder of the image's user, root.
A pipeline runs the steps of the project CI template in the image, the project's
folder mounted at `/workspace`, its working folder. Nothing of truST is built
from source (27 November 2026: the image was a Rust image whose usage built
truST with `cargo run`, which only a truST checkout can, and ran the deprecated
alias `trust-runtime test`).

## trust-dev output

What a `trust-dev` command prints on the standard output ends quietly when its
reader closes the pipe, by the rule of `trust-runtime`'s (specification 11,
"CLI entrypoint"): the rest of the output is dropped, and the command carries on
to its own end and exit status, so that `trust-dev test --list | head -1` ends
with success and a commit or a service's installation completes. Another write
error, such as a full disk, still ends the command with a failure. A command
whose standard output carries its messages, `trust-dev agent serve`, ends when
its client has gone, as before (26 November 2026: every printing command
panicked on the closed pipe).

## API documentation generation

`trust-dev docs` uses an explicit project path when supplied. Without one, it
uses standard bundle detection and preserves a detection failure; it does not
invent the current directory as a project. Source discovery recursively
includes regular `.st` and `.pou` files under the resolved source root using
ASCII case-insensitive extension matching, deterministic project-relative path
order, and literal filesystem names. A matching directory, symbolic link, or
other special object is rejected rather than read or followed. An unreadable
or non-UTF-8 source and a source with parser diagnostics are generation errors.
The complete source set is read and parsed before the output directory or any
document artifact is changed.

The supported API declarations are `PROGRAM`, `TEST_PROGRAM`, `FUNCTION`,
`FUNCTION_BLOCK`, `TEST_FUNCTION_BLOCK`, `CLASS`, `INTERFACE`, `METHOD`, and
`PROPERTY`. Each item reports its exact declaration kind, namespace/class/
function-block/interface-qualified name, project-relative source path,
one-based declaration line, declared `VAR_INPUT`, `VAR_OUTPUT`, and
`VAR_IN_OUT` names in declaration order, and whether the declaration has a
return value. Ordinary local, temporary, external, access, and global
variables are not parameter metadata. Duplicate qualified names in different
source locations remain distinct source-qualified items.

A documentation block is the uninterrupted line- and/or block-comment sequence
directly preceding a declaration. One line ending between the block and
declaration is allowed. A blank line or any intervening non-comment token
breaks association. Comment delimiters, conventional leading block-comment
stars, and surrounding whitespace are removed while line order is preserved.
An adjacent untagged line is an ordered detail line.

Recognized tags are ASCII case-insensitive `@brief`,
`@param <name> <description>`, and `@return <description>`. Non-tag lines after
a recognized tag continue that tag with one separating space until another tag
begins. Parameter-name matching is ASCII case-insensitive. A return tag is
valid for functions and typed methods or properties; it is invalid on a
non-returning declaration.

Missing tag descriptions, malformed parameter tags, a parameter absent from
the declaration, `@return` on a non-returning declaration, duplicate recognized
tags, duplicate parameter entries, and unknown tags produce visible
documentation diagnostics at the exact physical tag line. The first valid
`@brief`, `@return`, or case-insensitive parameter entry remains authoritative;
a duplicate is diagnosed and cannot replace or duplicate the first rendered
entry. The absence of a tag for a declaration or declared parameter is allowed.

Documentation-tag diagnostics are nonfatal quality findings. Generation
succeeds only when every diagnostic is included in the selected documents and
reported in the command summary. Source discovery, source decoding, parser,
project resolution, output safety, and filesystem publication failures are
fatal and must not publish documents.

Items are ordered by source path, declaration line, and qualified name.
Diagnostics retain source and physical-line order. Markdown and HTML contain
the stable document header, declaration identity, source location, return and
parameter metadata, tag content, and any diagnostic section. HTML escapes
`&`, `<`, `>`, double quotes, and apostrophes in every user-controlled name,
path, description, detail, and diagnostic. Markdown descriptions and details
remain author-controlled Markdown, while generated structural metadata remains
unambiguous.

The selected format owns a fixed artifact set: Markdown writes `api.md`, HTML
writes `api.html`, and `both` writes both. An unselected pre-existing artifact
is unchanged. The complete selected set is rendered and staged beside its
destination before publication. Output components and existing artifacts may
not be symbolic links or special filesystem objects. A successful invocation
atomically replaces the complete selected set and only then prints success. If
any selected artifact cannot be staged or published, all pre-existing output
bytes remain unchanged and no partial document, empty output directory, or
temporary artifact remains. A valid project with sources but no supported API
declarations produces a deterministic empty API index; a project with no
supported source files is an error.

These rules define documentation extraction and filesystem publication. They
do not certify semantic correctness of authored prose, require documentation
for every declaration, or provide multi-process output isolation.

## Interactive numeric prompts

Numeric wizard/setup prompts accept unsigned base-10 values in the complete
`u64` range. Negative values, non-decimal text, and overflow are errors that
name the prompt field; they are not clamped, wrapped, or replaced with the
default. An empty submitted line selects the displayed default.

## Optional project resolution

Developer commands with an optional `--project` use the explicit path when it
is present. Otherwise they use standard bundle detection. If detection fails,
the command preserves that failure and must not substitute the current
directory as an invented project. This applies to package-registry publish and
other optional-project workflows, except when the owning specification
explicitly defines a first-run creation flow. The runtime launcher contract
defines that narrow exception for `trust-runtime play`.

## HMI pages

HMI page generation and editing are specified in
`docs/specs/39-hmi-builder.md`.

## Deprecated runtime workbench aliases

`trust-runtime test`, `trust-runtime docs`, `trust-runtime commit`, and
`trust-runtime agent serve` are compatibility aliases for the identically
named `trust-dev` workbench commands. Each alias preserves all selected paths,
text values, flags, timeouts, and output/format choices as operating-system
arguments. Test output values are `human`, `junit`, `tap`, or `json`; docs
format values are `markdown`, `html`, or `both`.

Before starting the child command, every alias writes a deprecation warning to
standard error that names both commands and the removal-not-before date
2026-10-05. Removing an alias requires a separate behavior-change release.

The child executable is selected in this order: an explicit `TRUST_DEV_BIN`
path, an executable regular-file `trust-dev` sibling of the current
`trust-runtime` binary, then `trust-dev` from `PATH`. A directory,
non-executable file, or other unusable sibling must not shadow a usable PATH
command. An explicit but unlaunchable path fails with installation guidance;
it is not silently replaced by another executable.

The child inherits the alias process streams so interactive and machine
protocols remain usable. Child success returns success, a normal non-zero exit
status is propagated exactly, and on Unix signal termination maps to the
conventional `128 + signal` status. A launch failure or a termination without
a representable status is an explicit command error rather than success.

## Project-Scoped Commit

`trust-dev commit --project <path>` owns only the selected project path. Before
staging or committing, it must resolve that path canonically as an existing
directory contained by the repository; an unresolved or escaping scope fails
closed. It must inspect the existing Git index both before presenting the
summary and again after interactive prompts, immediately before mutation:

- a pre-staged path intersecting the selected project scope is a collision and
  aborts the operation before index or worktree mutation;
- a pre-staged path outside the selected project scope remains staged and is
  excluded from the project commit;
- when the selected project is the repository root, any pre-staged path is a
  collision;
- staged additions, modifications, deletions, renames, non-ASCII paths, and
  mixed staged/unstaged paths are all subject to the same intersection rule;
- cancellation and `--dry-run` do not mutate the index, worktree, or history.

The collision diagnostic must name the intersecting path. The helper never
silently absorbs an existing staged change into the commit it creates,
including one staged while the prompt is open.
