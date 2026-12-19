# 53. Siemens SCL and the TIA Portal target

## 1. Scope

Use a read-only application preview, an external-source checker and
an unqualified draft export for Siemens migration. Existing IEC and CODESYS language rules and the PLCopen
migration adapter stay independent. The preview makes no claim about
generated code, scheduling equivalence, TIA acceptance or an actual device.
The contract in §§3–4 covers both the host projection and its CLI representation.
Execution of Siemens-authored files and a validated export remain planned.

## 2. Qualification

Qualify application generation and Siemens source analysis separately. The
first reference is one 50 ms periodic task on an S7-1500 in a disposable
TIA V18 SP1 project with PLCSIM Advanced V5.0. No lab evidence is implied
by a successful source projection. Distinguish source checks, generated
artifacts, TIA compilation, simulation and physical measurements.

[Architecture diagram](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/diagrams/generated/siemens-scl-target.svg)

## 3. Source selection and host boundary

[19 §3](19-project-model.md) and [14 §7.6](14-lsp.md) own source interpretation. One `[project] vendor_profile` selects the effective language of an analysis. `siemens` retains its existing IEC rules and vendor presets. `siemens-scl` is reserved for future opt-in and remains unavailable. Projecting an IEC or CODESYS project to TIA never selects another language. The target inventory is a separate, explicitly supplied file. Local builds, analysis caches, execution and image compatibility are independent of its presence and contents.

The full engineering host projects facts from its checked compiler model. The `trust-tia` crate defines the versioned `Application` contract and has no dependency on another truST crate. Target inventory is a later input. Keep private compiler types, memory offsets, process-local identifiers and the native image layout on the compiler side. The kernel, language server, browser analysis and debugger need no target dependency.

The complete target contract will require the following facts. Section 4 defines the first projection.

| Input | Required information |
|---|---|
| Application identity | Contract version, source digests and relative labels, effective semantic rules, relevant libraries and block properties |
| Execution | Selected resource, ordered tasks and calls, period in integer ns, priority, trigger, background work, declared and effective deployment settings. Preserve the difference between absent and empty overrides |
| Definitions and state | Stable identities, dependency order constraints, types, declarations, initial values, storage, retention, nested instance paths and actual bindings |
| Operations | Source-resolved operations and conversions with types, evaluation order, operands, effects and source ranges. Carry only the supported subset. Raw text alone cannot establish equivalence |
| Target inventory | Version, template identity, CPU, modules, occupied names/numbers, ownership, tag addresses, access mode, IEC check, event properties, partition and transfer boundaries. Record source and observation time for each readback |

Use typed values for distinct units and priority domains. Reject an unknown contract version, missing required identity, contradictory facts or lossy unit conversion. For a known source subset the compiler may traverse its private expression tree, but the target must decide representability before rendering. Preserve original text and source spans for comments and verified pass-through. Never reconstruct meaning from text substitutions.

## 4. Read-only application preview

`trust-runtime siemens plan --project DIR [--target FILE] --json` reads the build's labelled
Structured Text sources and validated project settings. It checks declarations,
types and the prepared configuration before native code generation. It neither
creates build outputs nor emits target code. An unreadable or empty project,
a bad profile, a source error or an invalid task association fails the request.
Reject a project containing a Rust crate instead of trying to build it or
omitting its declarations. Do not select or contact any device.

Without an inventory the machine response has `status: "incomplete"`,
`issues: ["missing_target"]` and a versioned `application`. Section 7 defines
the additional schedule findings and the optional JSON inventory. A successful
preview cannot authorize generation.
The application schema is `"1"`. Readers reject other versions. It reports:

- The normalized vendor profile (default `iec`), its conversion rules,
  the build's SHA-256 of labelled source text (44 §5.2), configuration and resource.
- Program instance names and types in declaration order. Tasks name the entries
  they actually run, including separately assigned FB instances after program
  calls, with declared interval in ns, priority and SINGLE source. Represent
  background work separately without manufacturing a periodic task.
- Resolved process image bindings including VAR_CONFIG. Each gives the path,
  area, IEC address, byte and optional bit (IEC §6.5.5, Table 16). Preserve
  the compiler's leaf order without exposing internal offsets. Each path names
  the selected member and each declared array subscript, including nonzero
  lower bounds. For example, `P1.Pairs[2].Left` and `P1.Pairs[2].Right`
  are distinct leaves. A whole overlapping structure maps its shared backing
  bytes in wire order, identified by zero-based byte index (`View[%B0]`,
  `View[%B1]`). These display names do not imply an IEC operand syntax.
- For a flat BOOL with a unique matching `VAR_CONFIG` entry (IEC §6.8.2,
  Table 62), include `binding.origin`. Record the project-relative `file`
  and half-open UTF-8 byte `span` from the access path through the last
  token of the configuration entry, excluding the semicolon. Match the
  resolved path and address. A bit number alone cannot identify its owner.
  Leave the origin absent for an ambiguous or unavailable source location.
  Older v1 reports without this optional field remain readable.

For IEC §6.8.2 and Tables 62–63 the source order Zeta, P1, P2 stays in that
order. The unmodified Siemens v1 example has P1 of Main on Cycle, 50,000,000 ns,
priority 1. Its Pulse input is %IX0.0 and CountNonZero output is %QX0.0.
These are declared source facts. The schedule report describes deployment
settings separately. Body translation and export require later increments.

### 4.1 Checked function block bodies

The additive `application.function_blocks` list describes source-defined
function blocks in source order. A missing list in an earlier version 1
report means the bodies were not examined. An empty list means no source
function blocks were found. Neither state authorizes generation.

Each entry gives a qualified name, project-relative file, source range
and a `body`. Ranges are half-open UTF-8 byte offsets into the labelled
source, excluding leading and trailing trivia. Keep the ranges of fields,
statements and expressions so a later diagnostic can identify the operand.
Never expose a compiler index, memory address or absolute path as a name.

For the counter subset (IEC 61131-3 §§6.5.6.2, 6.6.3, 7.3 and Table 72),
`described` means the host can report the following **source** facts.

- Record declared BOOL and DINT inputs, outputs and instance variables in
  declaration order. They have their type's default initial value and no
  explicit retention override. Instance variables survive between calls.
- Resolve each field read and write to the declaration in this FB. Use its
  spelling even for mixed-case or `#` references. A global with the same
  spelling cannot stand in for an instance field.
- Preserve the order of assignments and conditional writes. Record the
  operands of BOOL AND and NOT and DINT addition in evaluation order.
  The decimal increment in `Count + 1` has value one in that DINT operation.
  These operations describe the native source semantics of specification
  44 §§6.5–6.6. BOOL AND skips the right operand when the left is false.
  DINT addition faults on integer overflow. These facts do not prove
  equivalent arithmetic or overflow handling on V18.

For any unrepresented declaration, binding, operation or branch report
`unsupported` with the reason and offending range instead of a partial
body. Keep the rest of the preview available. Source errors still fail
analysis. The schedule assessment stays independent.

### 4.2 Program calls

The additive `application.programs` list describes each source PROGRAM
type once, in source order. The existing `instances` and `tasks` identify
the roots and their execution order (IEC 61131-3 §§6.6.3, 6.6.4 and 6.8.2,
Tables 47 and 63). Each root owns the nested FB state declared by its type.
The same byte ranges and refusal rules as §4.1 apply. A missing list
in an older report means programs were not examined.

In the reference program, resolve `Counter` to the declared instance of
`FB_EdgeCounter`. A call writes the named input `Enable` from `Pulse`
and executes that instance once. Keep repeated calls as separate statements.
Keep the following read of `Counter.Count` after the call. Record the
assignment to `Total` and the DINT comparison `Total > 0` whose BOOL
result is assigned to `CountNonZero` (IEC §7.3, Tables 71 and 72).
The BOOL result alone does not determine the operand types. Use the
checked integer context of 05 §5.2.1. In particular `1 > 0` has no
DINT operand and cannot be reported as a DINT comparison.
The reference subset uses named input assignments in source order.
Report a gap for an unrepresented argument form, an unresolved or unsupported
callee, or an unrepresented output read. Never substitute a block of the
same spelling or discard a call. No part of this preview emits SCL.

### 4.3 Shared value in the two-instance control

The application preview distinguishes the reference program's shared
DINT from each root's private fields (IEC 61131-3 §§6.5.6.2, 6.6.4 and
6.8.2, Tables 47 and 63). `application.shared_dints` lists the supported
top-level declarations in source order, with name, file, declaration
range and initial value. Omit the list when empty. The control uses
ordinary mutable, unlocated DINTs with default or literal initialization
and no explicit retention settings. This list is not a global inventory.

Use the compiler-resolved declaration for each program read or write.
`write_global` and `read_global` name the same declaration across source
files. A local of the same name stays local. A `#` fallback to a global
or a reference to unrepresented storage leaves the program unsupported.
Do not silently rebind or change existing source-language lookup.

Starting from zero, Zeta's Producer writes 7. P1 and P2 each copy the
shared value into their own `Seen` before calling their own counter.
The task call list determines the order. Reversing P1 and Zeta changes
the first value P1 sees to zero (11 §6.8.1). The source preview reports
these operations without allocating a Siemens DB or proving target execution.
The text view gives the shared name, type and initial value once, and
summarizes each described program or FB by its field count and top-level
statement count. The JSON view retains the individual operations.

### 4.4 Configuration effects

Program bodies alone cannot describe startup and parameter transfer.
Under IEC 61131-3 §§6.5.6.2, 6.8.1 and 6.8.2, Table 62 and Figure 28,
a program instance can be retained or connected to an actual argument.
A VAR_CONFIG entry can supply an initial value separately from its address.
Keep these facts separate from the block type and the task schedule.

The preview lists `application.configuration_effects` in source order.
Identify `retained_program`, `configured_initializer`, `program_input`
and `program_output` with the file and UTF-8 byte span of the respective
program declaration, initialization entry or connection. A VAR_CONFIG
address alone, explicit NON_RETAIN and an FB task binding are distinct
from these effects. Continue to report the binding and schedule separately.

An examined configuration with none of these effects gives an empty
array. Earlier v1 previews without this information can still be read.
An offline draft needs a fresh projection. Refuse an unexamined
configuration or an effect without a supported translation. Never
replace a configured value with a type default or drop a transfer.

## 5. Instance ownership and call order

The preview groups state by definition in `instance_layout` (IEC 61131-3
§§6.6.3.1, 6.6.4 and 6.8.2, Tables 47 and 63). This view describes
storage for configured roots and their declared FB fields. It does not
assign Siemens names, DB numbers or offsets.

For a `described` layout, `definitions` lists each used `function_block`
before the `program` definitions that use it. Preserve source order within
each group. Each entry gives the declaration's `name`, `kind` and
`instances`. Use the configured root order, then field declaration order
within a root. Include uncalled fields. A repeated call uses the same
state. Exclude unused types and keep shared globals separate.

For example, P1 and P2 of Main give one program definition with instances
`P1`, `P2` and one FB_EdgeCounter definition with `P1.Counter`,
`P2.Counter`. A third root Zeta of Producer can run first. Read
`application.tasks` for call order and `application.programs` for actual
calls, including repeated or conditional calls. Never infer calls from
the storage list or override them with a deployment setting.

If a required definition is missing, ambiguous or unsupported, or ownership
is ambiguous, report `unsupported` with the affected `field` and `reason`.
Omit the entire list of definitions in that case. The application facts,
including any unsupported source ranges, and the separate schedule remain
available. No layout is evidence of target compatibility.

### 5.1 Process image bit addresses

For each flat IEC input or output bit (IEC §6.5.5, Table 16), the read-only
preview lists the source `path` and proposed Siemens `address` in
`bit_mappings`, in binding order. For example, `%IX0.0` maps to `%I0.0`
and `%QX0.1` to `%Q0.1`. Retain the original IEC address in
`application.bindings`. Keep the direction, byte and bit. A bit index
must be 0 through 7. A hierarchical address, marker or wider value has no
flat bit proposal. The list describes spellings only. It cannot verify
a module, ownership or a transfer boundary.

For the schedule comparison, accept the original IEC spelling or the
exact proposed address for the same path. Never remove an address
component to make a match. If two paths claim the same flat bit in the
same area, flag both as `overlapping_bit`. Input and output areas are
distinct even at identical byte and bit numbers. A matching inventory
cannot clear a source overlap. Report an unverified width or hierarchy
as `unverified_io_shape` pending independent checks. Keep the existing
marker and partition diagnostics.

## 6. Offline source review

The engineering library can render an **unqualified draft** of the
counter subset from the checked application (§§4–5). This is an in-memory
review of a proposed translation. The product preview remains read-only.
An offline draft cannot become a validated export or authorize import,
simulation or download. No new language profile or native behavior follows.

For IEC 61131-3 §§6.5.6.2, 6.6.3, 6.6.4 and 6.8.2, Tables 47, 63 and 72,
use the declared state owners, operand types, and the actual statement
and task sequences. Render the shared DINT storage once before its users.
Keep the FB definition before the parent program FB, one instance DB
per configured root, and one static child per declared FB field.
Write the proposed caller as a fragment for an owned cyclic interrupt.
Do not infer an OB number, period or priority from the generated text.

For a program type, the same fields must map to input and output ports
on every root. A proposed PLC tag combines the root and field names.
Keep inputs and outputs on the correct side of the call. Require an
unambiguous flat BOOL binding for each port. Preserve unbound private
state. Reject conflicting directions, aliasing, writes to a bound input,
unrepresented bodies, invalid names and source scheduling conflicts.
For a saved preview, require exactly one actual for every input in the
described child interface. Check that the scalar operand and result
types agree with the described operations in §§4.1–4.3. Never infer
an omitted value or insert a conversion to repair inconsistent input.
Check the source without test counters as well as the instrumented run.
The three roots and the nested call must keep their order and number
of invocations even when the statement counters are absent.
Never render a partial result as a complete candidate. The fixture
exercises values in range. V18 arithmetic faults, identifiers, storage
attributes, syntax and import properties still require lab evidence.

The review representation uses UTF-8 with a leading byte order mark and
CRLF for reproducible inspection. This is a working encoding choice.
Capture each origin in final bytes, including those prefixes, and keep
the project-relative file and half-open source byte range of the original
operand or declaration.

Reject a saved preview if a mapped range is empty, reversed or outside
its enclosing block. Check these limits before publishing the review.
The range checks alone cannot tell whether the source has changed.
Create a fresh preview after editing the project.

A diagnostic within nested ranges selects the smallest matching span.
A location in synthetic glue has only the
supported object identity. Never guess an origin or a column. Record
the declared source digest and version and keep generated paths relative.
Each generated tag use carries the matching binding location when known.
Keep synthetic operators and instance calls separate from that location.
The review format does not claim comment fidelity, template ownership
or TIA diagnostic coordinate conventions.

## 7. Scheduling and process images

The host reads the project with the deployment parser (34 §5.1.1). Report
`deployment` separately from the source, with the resource name, scan in
nanoseconds and configured task overrides. An absent runtime file gives
`null`. An absent `resource.tasks` gives `null` and an explicit empty list
gives `[]`. Preserve a replacement list in order with period, priority,
trigger and program names. Never rewrite the source task list. The report
describes configured settings, without claiming a deployed CPU runs them.

IEC 61131-3 §6.8.2 and Table 63 describe task activation. Under specifications
10 §§4.3–4.7 and 34 §4.4 the resource samples before dispatch, executes ready
tasks cooperatively by lower priority number, due time and declaration order,
then publishes outputs. A Siemens cyclic interrupt can preempt other work.
Do not derive a priority class from a truST priority or infer a partition
from an OB number. The kernel stays unchanged (44 §16).

Compare one periodic 50,000,000 ns task on a 50,000,000 ns resource scan
against one 50,000 µs cyclic interrupt. Require the same resource and no
deployment overrides, SINGLE trigger, background work, separately scheduled
blocks or competing tasks. Always identify mismatches and missing evidence
in `schedule.findings` by code and field. Report every failing condition.

The optional target is a separate JSON document, version `"1"`. Use the
[incomplete example](https://github.com/johannesPettersson80/trust-platform/blob/main/crates/trust-tia/tests/fixtures/pending.json)
for the field names. A proposed inventory is never a readback. For comparison
require an observed V18 SP1 template digest, observation time, CPU order
number `6ES7512-1DM03-0AB0` and configured firmware `V3.0`. Require the
event's OB number, period, legal priority class confirmed for that CPU,
phase less than the period, a dedicated linked partition and confirmation
of input transfer immediately before and output transfer immediately after
the OB. Each binding must have a unique matching path, address and partition.
Require exclusive ownership, no additional OB1 caller and no unknown or
competing effects. A missing field stays unknown. A malformed document,
unknown version or unknown field is an invalid request.

`schedule.status` is `incompatible` for a known mismatch, `incomplete`
for missing evidence or a proposal, and `consistent` only when the supplied
schedule facts agree. The outer report remains incomplete even then.
An observation is supplied by the file author. No command here verifies its
provenance, analyzes block bodies, proves timing or admits a plan for export.
Record first activation separately. Compare the trace, I/O and restart in
the isolated lab before claiming any Siemens behavior.

## 8. Offline review identity and diagnostics

The engineering example wraps the draft in a versioned review. Include
the generator version, application and deployment, ordered document
paths, object names, byte ranges, tags and complete files. Record SHA-256
of each final document including BOM and CRLF. Identify this review by
SHA-256 of the compact JSON representation of the versioned payload in
declaration order. This identity covers the source hash (44 §5.2), source
profile, effective conversion rules, settings, tag mappings, generated
bytes and origins. Changing a mapping without changing code still makes
a previous reply stale. Exclude timestamps and machine paths.

Keep the review independent of any target. The optional file output is
one complete JSON review in a supplied existing directory outside the
source project. Stage a new file beside its destination and publish it
without replacing an existing entry, including a symlink or concurrent
writer. Remove only staging files created by this invocation. Do not
follow directory aliases back into the source project. No file in this
format is an import authorization or a production bundle.

A diagnostic reply must identify this exact review. Keep stage, severity,
original text and message hierarchy. For a known document, use its exact
object and any supplied position in the declared coordinate system of
§6. Match only a unique smallest supported origin. Without a known
position keep the object alone. Keep an unlocated message unlocated,
including when its parent is located. Reject stale replies or conflicting
document identities. These are engineering test coordinates. Native V18
message conventions still require readback.

## 9. Offline comparison of the reference application

The engineering fixture checks the instrumented counter under the task
and process image rules of §§4–7, 11 §6.8.1 and IEC §6.8.2, Table 63.
Index each run by startup and one-based activation. Keep time separately.
Retain the first observed timestamp and require increasing observations
within a run. Do not equate first release times. Reject missing, repeated,
extra or discarded activations. An input write acknowledgement is never
the sample. Host variables and I/O must name the same completed scan.

| Cold activation | P1 and P2 sampled | P1 and P2 totals | Q0.0 and Q0.1 |
|---|---|---|---|
| 1 | 0, 0 | 0, 0 | 0, 0 |
| 2 | 1, 0 | 1, 0 | 1, 0 |
| 3 | 1, 1 | 1, 1 | 1, 1 |
| 4 | 0, 1 | 1, 1 | 1, 1 |
| 5 | 1, 1 | 2, 1 | 1, 1 |

Require Zeta and both roots to run once per activation. Each nested
counter has an independent entry count. Doubling just those calls gives
2, 4, 6, 8, 10 despite unchanged totals. Both roots see 7, except P1
on the first activation of a run with P1 before Zeta, when it sees 0.
After a warm restart sample (1,1), (0,0), (1,0) in that order.

| State preserved | P1 totals | P2 totals | Nested entries |
|---|---|---|---|
| None | 1, 1, 2 | 1, 1, 1 | 1, 2, 3 |
| Whole nested counter | 2, 2, 3 | 1, 1, 1 | 6, 7, 8 |
| Count only | 3, 3, 4 | 2, 2, 2 | 1, 2, 3 |
| Edge memory only | 0, 0, 1 | 0, 0, 0 | 1, 2, 3 |

For the separate high-start control, start with cleared state and
sample (1,0), (1,1), (0,1), (1,0) on four consecutive activations
without a restart. P1 counts 1, 1, 1, 2 and P2 counts 0, 1, 1, 1.
Both roots and both nested blocks run once on each activation.
Check each host image point by its declared name as well as its bit
address, even when both sampled values agree. The observed first
release time remains independent of the activation count.

In the separate reset case, sample (0,0) at activation six. Both outputs
stay high until the warm restart, then both clear with the same low pair.
For normalized lab rows record both counters' Count and LastEnable
after execution. Require agreement with Total and the sampled inputs.
Older native reply logs can establish only the named values they contain.
Check the externally driven pair before partition sampling and the
independently observed outputs after transfer for the same activation.
Require the reviewed partition, bit addresses, matching recording and
review identities, unforced values and ordered observations. Keep logic
and external results separate. A match from a file establishes consistency
of those values only. It cannot certify provenance, timing or the lab.

## 10. Offline SCL analysis and draft export

Run `trust-runtime siemens check FILE... [--json]` on UTF-8 external
sources. Each file is a complete compilation unit. Resolve their declarations
together. Preserve each file's BOM, comments, line endings and byte offsets.
Report file, zero-based half-open byte range and a one-based line for each
diagnostic. Return failure for malformed or unresolvable sources. A successful
check describes only the supported subset. It cannot certify TIA compilation.

For this entry point only, a double-quoted name denotes a symbolic block or
global operand. The local spelling `#x` must resolve to a field or parameter
of the current FB, even if an equally named global exists. Keep typed literals
and their prefixes intact. Ordinary IEC and CODESYS sources keep their existing
interpretation of quotes and local names (IEC 61131-3 §§6.1.2, 6.3 and 6.6.3).
Use the same declaration, expression and statement grammar and type checker.
Report unknown names, invalid member access, bad calls and assignment errors
at their source. A declared FB has no implied Siemens library identity.

Accept a quoted FUNCTION_BLOCK name, optional TITLE line, S7_Optimized_Access
Boolean attribute, AUTHOR line and numeric VERSION, interface and static
sections, BEGIN and END_FUNCTION_BLOCK. Preserve REGION headings and
END_REGION delimiters, require a balanced sequence and check every statement
inside. Treat the quoted ORGANIZATION_BLOCK as a separate declaration with
a statement scope for checking calls. Its name says nothing about OB number,
class, period, priority or image partition (IEC §6.8.2, Table 63 and §7 above).
The [V18 application sources](https://github.com/chad416/cap-strip-thread-tension/tree/c69d3f6583e7d0f2e752cdd49888ec0df3996b6f/plc)
exercise these forms. Model a quoted DATA_BLOCK as a named group of fields
or an instance of a declared FB. Accept the generated NON_RETAIN spelling and
an empty initialization body. Diagnose unsupported block forms and attributes.
These are offline source checks, independent of the execution profile.
The public [Smart Factory FB](https://github.com/asier-vega-gutierrez/Smart_Factory/blob/a2fdad2cd4643facb8d175d04ff896fc42c29ad7/src/ProgramBlocks/Standar_blocks/FBs/FB_Coveyor.scl)
and [conveyor example](https://github.com/Seanye333/scl-field-manual/blob/729ae2a96f68520ed0bccadfff9477af054515f6/src/solutions/FB_ConveyorJam.scl)
provide comparison cases. Their source text is external to this repository.

Run `trust-runtime siemens export --draft --project DIR --out NEW_DIR [--json]`
to project the checked source and deployment again. Export the unqualified
documents of §§6 and 8, including the caller fragment, tags.json and review.json.
Check the generated FBs and DBs together before publication. Keep the final
document bytes, names and hashes identical to the review. The output must
be fresh and outside the project. Reject missing deployment settings, an
unsupported translation, a failed source check or an existing destination.
Publish review.json last as the completion record. A failed operation cleans
up only its own files. Never overwrite an earlier review. This command neither
imports into TIA nor selects a device. A draft cannot authorize a download.
