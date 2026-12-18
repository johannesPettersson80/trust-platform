# 53. Siemens SCL and the TIA Portal target

## 1. Scope

This increment provides a read-only preview of the source application for
Siemens migration. Existing IEC and CODESYS language rules and the PLCopen
migration adapter stay independent. The preview makes no claim about
generated code, scheduling equivalence, TIA acceptance or an actual device.
The contract in §§3–4 covers both the host projection and its CLI representation.
The Siemens-authored dialect and checked export remain planned.

## 2. Qualification

Qualify application generation and Siemens source analysis separately. The
first reference is one 50 ms periodic task on an S7-1500 in a disposable
TIA V18 SP1 project with PLCSIM Advanced V5.0. No lab evidence is implied
by a successful source projection. Distinguish source checks, generated
artifacts, TIA compilation, simulation and physical measurements.

[Planned architecture](../diagrams/generated/siemens-scl-target.svg)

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

`trust-runtime siemens plan --project DIR --json` reads the build's labelled
Structured Text sources and validated project settings. It checks declarations,
types and the prepared configuration before native code generation. It neither
creates build outputs nor emits target code. An unreadable or empty project,
a bad profile, a source error or an invalid task association fails the request.
Reject a project containing a Rust crate instead of trying to build it or
omitting its declarations. Do not select or contact any device.

The machine response has `status: "incomplete"`, `issues: ["missing_target"]`
and a versioned `application`. No inventory is evaluated in this increment.
A successfully described source therefore cannot authorize generation.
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

For IEC §6.8.2 and Tables 62–63 the source order Zeta, P1, P2 stays in that
order. The unmodified Siemens v1 example has P1 of Main on Cycle, 50,000,000 ns,
priority 1. Its Pulse input is %IX0.0 and CountNonZero output is %QX0.0.
These are declared source facts. Deployment overrides, target assignments,
partition checks, body translation and export require later increments.
