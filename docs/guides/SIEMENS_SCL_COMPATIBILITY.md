# Siemens SCL Compatibility (Deliverable 3)

This document defines the Siemens SCL v1 compatibility baseline for `trust-syntax`,
`trust-hir`, `trust-ide`, and `trust-lsp`.

## Scope

- Vendor profile: `vendor_profile = "siemens"`
- Focus: syntax, formatting, and diagnostics compatibility improvements for common
  Siemens SCL authoring patterns
- Example project: `examples/siemens_scl_v1/`

## Inspect an application before migration

Run `trust-runtime siemens plan --project examples/siemens_scl_v1 --json`
from the repository root. The read-only preview reports the existing source
profile, declared tasks, instance calls and resolved I/O. For this application
`Cycle` calls `P1` at 50 ms intervals. Open `application.function_blocks`
to see how `FB_EdgeCounter` reads `Enable` and `LastEnable`, increments
`Count` conditionally and then remembers the input. The preview identifies
an unsupported block by file and byte range without translating it.

Look in `instance_layout.definitions` to see which roots own a counter.
Check `application.configuration_effects` for per-instance retention,
startup values and program parameter connections. Their source locations
identify settings to review separately from the type declaration.
Two roots of `Main` have separate `P1.Counter` and `P2.Counter` state.
Calling `P1.Counter` twice acts on the same state both times.
Read `application.tasks` for the order the roots run in.

Compare `application.bindings` with `bit_mappings` for flat input and output
bits. For example, `P1.Pulse` has the IEC address `%IX0.0` and the proposed
Siemens address `%I0.0`. Verify the module assignment and partition in TIA.

`deployment` shows the configured scan and any task overrides separately.
With no target file, expect `incomplete` with `missing_target` even when
the source checks pass. Supply `--target FILE` to compare the schedule
with an inventory. A successful preview provides no V18 compile result. See
[specification 53](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/specs/53-siemens-scl-target.md)
for the application format.

## Check external sources and write a draft

Start with the included counter project. Choose a new output directory
outside the project. From the repository root run

```bash
trust-runtime siemens export --draft --project examples/siemens_scl_v1 --out counter-draft
trust-runtime siemens check counter-draft/scl/FB_EdgeCounter.scl
```

Open `scl/FB_EdgeCounter.scl` to see the rising-edge logic. To check a
parent or instance DB, pass its dependencies in the same invocation.

```bash
trust-runtime siemens check counter-draft/scl/FB_EdgeCounter.scl counter-draft/scl/FB_Main.scl counter-draft/scl/DB_P1.db --json
```

The check reads UTF-8 external sources directly. Include an organization
block to check its calls against the supplied FBs and DBs. Its name cannot
establish timing or priority. A quoted name denotes a block or symbolic
operand and `#Enable` must resolve in its own block.
The JSON diagnostic ranges count bytes from zero, including any BOM,
and line numbers start at one. Use the same command with your own
external FB files to identify unsupported syntax before migration.
The command checks the supplied files independently of any project
preset. It can report W005 even when the editor preset hides that warning.

Read `review.json` for the generated documents, digests and mappings,
`tags.json` for the proposed bit addresses and `calls/Cycle.sclfrag`
for the ordered call fragment. The fragment needs a verified event
configuration in TIA. The draft stays unqualified even when all offline
checks pass. No command here installs a runtime, compiles in STEP 7
or connects to a controller.

## Supported SCL Subset (v1)

### 1) `#`-prefixed local references

The parser accepts Siemens-style `#` prefixes for local and instance references in:

- expressions (`#input + 1`)
- assignment/call statements (`#counter := #counter + 1;`, `#fb(Enable := #pulse);`)
- `FOR` loop control variables (`FOR #i := 0 TO 3 DO ... END_FOR;`)

Malformed `#` usage reports a targeted parse diagnostic:

- `expected identifier after '#'`

### 2) Siemens formatting defaults

With `vendor_profile = "siemens"` the formatter defaults to:

- 2-space indent
- uppercase keywords
- compact operator spacing
- aligned `END_*` keywords

### 3) Siemens diagnostic defaults

With `vendor_profile = "siemens"` default warning behavior is:

- `W004` (missing ELSE): disabled
- `W005` (implicit conversion): disabled
- other warning categories remain enabled unless overridden in config

## Known Gaps / Deviations

- This is language/tooling compatibility, not full TIA project parity.
- Siemens project metadata and hardware configuration semantics are out of scope.
- Siemens-specific pragmas/attributes are parsed as pragmas (trivia), not executed semantics.

## Related Runtime Export Path

For direct Siemens source handoff to TIA via external source files:

- `trust-runtime plcopen export --target siemens` emits a `.scl` bundle sidecar.
- Tutorial: `docs/guides/SIEMENS_TIA_SCL_IMPORT_TUTORIAL.md`

See `docs/IEC_DEVIATIONS.md` for the formal deviation record.

## Regression Coverage

- Parser coverage:
  - `crates/trust-syntax/tests/parser_expressions.rs`
  - `crates/trust-syntax/tests/parser_statements.rs`
  - `crates/trust-syntax/tests/parser_error_recovery.rs`
- LSP coverage:
  - `crates/trust-lsp/src/handlers/tests/formatting_and_navigation.rs`
  - `crates/trust-lsp/src/handlers/tests/core.rs`
- Runtime/example compile coverage:
  - `crates/trust-runtime/tests/tutorial_examples.rs`
