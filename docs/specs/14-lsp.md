# LSP

### Document Information

| Property | Value |
|----------|-------|
| Version | 0.1.0 |
| Status | Draft |
| Last Updated | 2026-01-30 |
| Author | truST Contributors |

### Table of Contents

1. [Overview](#1-overview)
2. [Architecture](#2-architecture)
3. [Lexer Specification](#3-lexer-specification)
4. [Parser Specification](#4-parser-specification)
5. [Semantic Analysis](#5-semantic-analysis)
6. [IDE Features](#6-ide-features)
7. [LSP Protocol](#7-lsp-protocol)
8. [Runtime & Debugger](#8-runtime-debugger)
9. [Error Handling](#9-error-handling)
10. [Performance Requirements](#10-performance-requirements)
11. [Testing Strategy](#11-testing-strategy)
12. [Current Implementation Status](#12-current-implementation-status)

---

### 1. Overview

#### 1.1 Purpose

truST LSP is a Language Server Protocol implementation for IEC 61131-3 Structured Text (ST). It provides IDE features including diagnostics, completion, navigation, and refactoring for ST source code. The workspace also contains the
ST runtime, the build of programs into program images (specification 44), and the debug adapter used for execution and testing.

#### 1.2 Scope

This specification covers:
- Lexical analysis of ST source code
- Syntactic analysis and CST construction
- Semantic analysis including type checking
- IDE feature implementations
- LSP protocol integration
- Runtime execution of compiled program images
- Debug adapter behavior and control protocols

#### 1.3 Target Standard

Primary: IEC 61131-3 Edition 3.0 (2013)

With extensions for:
- CODESYS v3.5
- Beckhoff TwinCAT 3
- Siemens TIA Portal (partial)

#### 1.4 Design Goals

1. **Correctness** - Accurately parse and analyze valid ST code
2. **Error Tolerance** - Provide useful feedback even for invalid code
3. **Performance** - Sub-100ms response times for interactive features
4. **Incrementality** - Re-analyze only what changed
5. **Extensibility** - Support vendor-specific extensions

---

### 2. Architecture

#### 2.1 Crate Structure

```
trust-platform (workspace)
├── trust-syntax      # Lexing and parsing
├── trust-hir         # High-level IR and semantic analysis
├── trust-ide         # IDE feature implementations
├── trust-lsp         # LSP protocol layer
├── trust-runtime     # Runtime execution engine + program build
└── trust-debug       # Debug adapter (DAP)
```

#### 2.2 Data Flow

```
Source Text
    │
    ▼
┌─────────┐
│  Lexer  │  → Token Stream
└─────────┘
    │
    ▼
┌─────────┐
│ Parser  │  → Concrete Syntax Tree (CST)
└─────────┘
    │
    ▼
┌─────────┐
│   HIR   │  → High-level IR + Symbol Table
└─────────┘
    │
    ▼
┌─────────┐
│   IDE   │  → Completions, Diagnostics, etc.
└─────────┘
    │
    ▼
┌─────────┐
│   LSP   │  → JSON-RPC Responses
└─────────┘
```

Runtime and debugger behavior are specified in:
- `docs/specs/10-runtime-semantics.md`

#### 2.3 Key Dependencies

| Crate | Purpose | Version |
|-------|---------|---------|
| logos | Lexer generation | 0.14 |
| rowan | Lossless syntax trees | 0.15 |
| salsa | Incremental query engine | 0.26 |
| tower-lsp | LSP framework | 0.20 |

#### 2.4 Concurrency Model

- Single-threaded analysis (Salsa-backed source/parse/file symbols/`analyze`/diagnostics/`type_of`)
- Async I/O for LSP communication (tokio)
- Document store protected by RwLock

---

### 3. Lexer Specification

The LSP layer consumes the same lexer/token model defined in
`01-lexical-elements.md`. Keyword reservation, literals, identifiers, direct
addresses, and lexer diagnostics are owned by that language spec; this LSP spec
only defines how lexer-backed editor features surface them in diagnostics,
semantic tokens, completion, and navigation.

### 4. Parser Specification

The LSP layer consumes the concrete syntax and statement/declaration grammar
owned by `04-pou-declarations.md`, `05-expressions.md`, and
`06-statements.md`. This spec does not restate the grammar; it defines how the
editor-facing pipeline uses parser output for recovery, syntax diagnostics,
outline/navigation, and incremental document updates.

### 5. Semantic Analysis

Type rules, name resolution, assignability, and most semantic diagnostics are
owned by `02-data-types.md`, `03-variables.md`, `04-pou-declarations.md`, and
`09-semantic-rules.md`. This LSP spec owns how that analysis is queried and
presented through IDE features such as diagnostics, hover, rename, and
workspace indexing.

### 6. IDE Features

#### 6.1 Completion

##### 6.1.1 Trigger Points

- After `.` - member completion, also while a member's name is being typed after the dot (`Timer.E`)
- After `:` - type completion
- After `(` / inside call arguments - parameter-name completions for formal calls (`name :=` / `name =>`) with direction-aware binding (IEC 61131-3 Ed.3, 6.6.1.4.2; Table 50/71)
- After typed literal prefixes (`T#`, `DATE#`, `TOD#`, `DT#`, etc.) - range-aware typed literal snippets with format hints (IEC 61131-3 Ed.3, 6.1.5; Tables 5-9)
- Start of line - statement/keyword completion
- After `VAR` etc. - variable name suggestions

##### 6.1.2 Completion Kinds

| Context | Suggestions |
|---------|-------------|
| After `.` on a function-block instance | Inputs, outputs, public variables, properties, methods (below) |
| After `.` on STRUCT | Fields |
| After `.` on a namespace's name | The namespace's declarations (below) |
| After `:` | Types in scope |
| Call arguments | Formal parameter names + in-scope expressions (IEC 61131-3 Ed.3, 6.6.1.4.2; Table 50/71) |
| Statement start | Keywords, variables, standard functions (IEC 61131-3 Ed.3, Tables 22-36) |
| Expression | Variables, literals, standard functions/FBs with IEC docs (IEC 61131-3 Ed.3, Tables 22-36, 43-46) |

A POU's body begins after the `END_VAR` of its last VAR block, as its declaration parts come first (IEC 61131-3 Ed.3
§6.5.2.1). A position there is a statement start, also while the body has no statement yet and beside a comment, and
completion offers the statement list, the POU's variables among it. A position between two VAR blocks offers the
list of a VAR block: the declaration keywords with `CONSTANT`, `RETAIN` and `PERSISTENT`, and no variables. A VAR
block whose `END_VAR` is not typed yet runs on to the end of what follows it, so a position after its declarations is
in the block and gets no statement list. (16 December 2026, checklist G516: the first line of a new body offered
the list of a VAR block and none of the program's variables, since the whitespace after `END_VAR` belongs to the
VAR block in the syntax tree.)

After `.` on a function-block instance, completion offers the members that code there may name. Outside the block
these are its inputs, which the separate input assignment `FB_INST.In := A` sets, its outputs, which
`B := FB_INST.Out` reads, and its public variables, properties and methods (IEC 61131-3 Ed.3 §6.6.3.4.2, Figure 13;
§6.6.3.2 item 11). Its in-outs are not offered there, since Figure 13 (rows 5 and 6) does not allow them outside the
block, nor are its protected or private members. Inside the block, and in a block derived from it, those are offered
too, except in a method of the block or of a block derived from it: the block's in-outs and `VAR_TEMP` variables, its
own and inherited, belong to its body, and the analysis rejects them in its methods (specification 04 §7), so
completion leaves them out there. The rule that decides which accesses the analysis accepts also decides what is offered (§6.6.4), so a standard
function block (`TON`: `IN`, `PT`, `Q`, `ET`) and a block of another file or of a library follow it alike. Completion
asked again while a member's name is being typed, as an editor does while the user types, offers the same members.

After `.` on a namespace's name (`Company.Project.`), completion offers the declarations of that namespace, from
every file of the project, that code there may name: its nested namespaces, types and POUs, and the globals of a
CODESYS GVL (`GVL_IO.`), since an element of a namespace is named from outside it through the namespace's name and a
following `.` (IEC 61131-3 Ed.3 §6.9.3). Nothing below an `INTERNAL` namespace is offered outside it and its parent
namespace (specification 03 §4, IEC 61131-3 Ed.3 Figure 29), and an `INTERNAL` element of a namespace, a type or a
POU, is offered only in its own namespace, after its namespace's name and `.` or by its name through a `USING`
(specification 04, "Namespaces", rule 6). A local declaration named like the namespace hides it (specification 09 §1.3), and the members of that
declaration are offered instead. Completion asked again while a declaration's name is being typed offers the same
declarations, and an instance named through its namespace (`GVL_IO.gPump.`) offers its members as any instance
does. A dot of a qualified type name (`item : Company.Project.`) completes a type, as after `:`.

The names completion offers in a scope are every declaration of the project that the position reaches by name,
whether the file names it yet or not. A file's analysis holds only the declarations the file names (§10.2), so
completion, like the learner's suggestions for an unknown name, reads every declaration of the project for each
request.

Completion does not offer a declaration that CODESYS hides from its Input Assistant and its "List components"
(the vendor's help for `{attribute 'hide'}`): a variable, POU, method, property or action with `{attribute 'hide'}`
before it (a variable's line, a POU's first line), nor the `VAR` locals of a POU with
`{attribute 'hide_all_locals'}`. Code may still name them, as the vendor's help says ("without restricting the
access"), and every other service treats them as before.

##### 6.1.3 Comments and String Literals

Completion offers nothing in a comment or in a string literal. A comment has no syntactic or semantic significance in
the program (IEC 61131-3 Ed.3 §6.1.5), and the characters of a string literal are its value (§6.3.3), so neither holds
code to complete. Editors still ask there: VS Code on the trigger characters of §6.1.1 and on Ctrl+Space, the Web IDE
as the user types. A pragma written inside a comment, such as the OpenOT attribute of a declaration that is commented
out, is comment text and gets no item either. The quoted values inside an OpenOT attribute pragma are pragma text, not
string literals, and offer the documented values (§6.6.6).

- A line comment runs to the end of its line, so a position at its end is still in it.
- A block comment that is not closed yet, as while it is typed, runs to the end of the text.
- A string literal whose closing quote is not typed yet runs to the end of its line. The lexer ends every string
  literal at the end of its line, and a line break in a string's value is written `$N` or `$L` (IEC 61131-3 Ed.3
  Table 7).
- A position at the first character of a comment or a literal is before it. A position right after a closed comment or
  literal is after it, and completion there offers what the place takes.

(8 December 2026, checklist G504: completion in a comment or a string offered what the code around it takes, such as
the statement list.)

#### 6.2 Diagnostics

Diagnostics are delivered via both push (`textDocument/publishDiagnostics`) and pull (`textDocument/diagnostic`, `workspace/diagnostic`) APIs. Pull diagnostics return stable `resultId` values derived from content + diagnostic hashes, allowing unchanged responses when the client supplies the previous ID. On configuration/profile changes or workspace file updates, the server requests a refresh (`workspace/diagnostic/refresh`) when supported.

A workspace report (`workspace/diagnostic`) names each file of the analysis whose text is resident, and each workspace configuration file. The analysis also covers a file whose text is evicted under the memory budget: the report leaves that file out, and the client keeps its diagnostics. VS Code's client keeps a closed file's diagnostics from a workspace report until a later report names the file, and it supplies the previous ID of each file it holds one for. A file that the client supplies a previous ID for and that the analysis no longer covers therefore gets an empty full report without a `resultId`: a closed file deleted on disk, a closed library file that the configuration stops naming, and the closed files of a removed workspace folder (§7.6). The client clears the file's diagnostics and, holding no `resultId` for it, supplies its ID no more, so later reports leave the file out. VS Code's client forgets a document's result ID when the document closes and keeps its diagnostics for a workspace report to replace, so it supplies no ID for a file that leaves the analysis at its close, or before the next workspace report after it: a closed file outside every project folder (§7.2.1); an open file whose file goes from disk before the document closes, as when VS Code's explorer renames or deletes an open file and closes the document before its file watcher reports the change; and a file deleted right after its document closes. For a pull-diagnostic client the server therefore keeps each file that leaves the analysis. The next workspace report it delivers names each such file that the analysis does not cover with an empty full report whose `resultId` is `left-analysis`, and a report that ends in `ContentModified` leaves the files for the next one. The client stores that ID even when it skips the report for a document it still pulls, and supplies it, so the report after names the file once more without a `resultId`. A client may spell a URI otherwise than the server reported it, so a URI names a covered file when its decoded path is that file's: VS Code sends back `file:///c%3A/...` for the server's `file:///C:/...` and percent-encodes characters such as parentheses that the server leaves as they are, and such a URI gets no empty report. The same match finds the previous ID of each file the report names, so a file whose `resultId` is unchanged gets an unchanged report under either spelling, instead of all its diagnostics again. The match reads nothing from disk, since VS Code asks for a workspace report again 2 s after each answer.
Warning diagnostics can be filtered via `[diagnostics]` configuration; rule packs can preconfigure defaults and severity overrides can promote warning codes to errors. Vendor profiles may adjust defaults to mirror tooling expectations (e.g., CASE/implicit conversion warnings per IEC 61131-3 Ed.3 §7.3.3.3.3 and §6.4.2).
Project configuration diagnostics are reported for `trust-lsp.toml` to flag library dependency issues (missing libraries or version mismatches).
External diagnostics can be merged from `[diagnostics].external_paths` JSON files, and optional fix payloads are exposed as quick-fix code actions.

A diagnostic's range covers the code that it names, from that code's first token to its last,
and never the whitespace, comment or pragma beside it: `undefined identifier 'Missing'` in
`copied := Missing;` covers `Missing`. The editor marks that code, and a build or a check reports
the line and column where it begins (specification 11 §6.8.1d). A range that holds no code, such
as the empty range of a syntax error at the end of the text, stays as it is. (7 December 2026,
checklist G483: a diagnostic took the range of the syntax node that it names, which holds the
whitespace around the node's tokens, so a build reported the column of the space or the line end
before the code.)

##### 6.2.1 Syntax Errors

- Missing tokens
- Unexpected tokens
- Unclosed blocks

A syntax error found where no token is left, such as a missing `END_PROGRAM` at the end of a
file, lies at the end of the text, as an empty range there, not at the file's start: the editor
marks it there, and a build reports its line and column (specification 11 §6.8.1d).

##### 6.2.2 Semantic Errors

- Undefined variable
- Type mismatch
- Duplicate declaration
- Invalid assignment target
- Missing return statement
- Task configuration errors (missing/invalid PRIORITY) and unknown task references in PROGRAM configs (IEC 61131-3 Ed.3 §6.2; §6.8.2; Table 62)

##### 6.2.3 Warnings

- Unused variable
- Unused parameter
- Missing ELSE in CASE (IEC 61131-3 Ed.3, 7.3.3.3.3)
- Implicit type conversion (IEC 61131-3 Ed.3, 6.4.2)
- Non-determinism checks for time/date usage and direct I/O bindings (tooling lint; IEC 61131-3 Ed.3 §6.4.2 Table 10; §6.5.5 Table 16)
- Shared global access across tasks that can race: two writing tasks, or non-atomic data that one task writes and another reads (tooling lint; IEC 61131-3 Ed.3 §6.5.2.2 Tables 13–16; §6.2/§6.8.2 Table 62)

##### 6.2.4 Diagnostic Explainability

When a diagnostic is mapped to an IEC reference, the LSP payload includes:
- `codeDescription.href` → file URL to the relevant `docs/specs/*.md` (when present in the workspace)
- `data.explain` → `{ iec: "...", spec: "docs/specs/..." }`

Initial explainer coverage:

| Codes | IEC reference | Spec doc |
|------|---------------|----------|
| E001–E003 | IEC 61131-3 Ed.3 §7.3 | `docs/specs/06-statements.md` |
| E101/E104/E105/W001/W002/W006 | IEC 61131-3 Ed.3 §6.5.2.2 | `docs/specs/09-semantic-rules.md` |
| E102 | IEC 61131-3 Ed.3 §6.2 | `docs/specs/02-data-types.md` |
| E103/E204/E205/E206/E207 | IEC 61131-3 Ed.3 §6.6.1 | `docs/specs/04-pou-declarations.md` |
| E106 | IEC 61131-3 Ed.3 §6.1.2 | `docs/specs/01-lexical-elements.md` |
| E201/E202/E203 | IEC 61131-3 Ed.3 §7.3.2 | `docs/specs/05-expressions.md` |
| E208 | IEC 61131-3 Ed.3 §6.6.7; Table 52 | `docs/specs/04-pou-declarations.md` |
| E301/E302 | IEC 61131-3 Ed.3 §7.3.1 | `docs/specs/09-semantic-rules.md` |
| E303 | IEC 61131-3 Ed.3 §6.4.4.5.1 | `docs/specs/09-semantic-rules.md` |
| E304 | IEC 61131-3 Ed.3 §6.4.2; §6.4.4.3–6.4.4.5 | `docs/specs/02-data-types.md` |
| W004 | IEC 61131-3 Ed.3 §7.3.3.3.3 | `docs/specs/06-statements.md` |
| W005 | IEC 61131-3 Ed.3 §6.4.2 | `docs/specs/02-data-types.md` |
| W008/W009 | Tooling quality lint (non-IEC) | `docs/specs/09-semantic-rules.md` |
| W010 | Tooling lint; host-clock reads (`CURRENT_DT`, the POUs that reach it, and the POUs that declare `reads_host_clock`) per specification 07 "Runtime Clock Sources", IEC 61131-3 Ed.3 §6.4.2 (Table 10) for the TIME/DATE family | `docs/specs/28-hir-warning-policy.md` |
| W011 | Tooling lint; Direct variables per IEC 61131-3 Ed.3 §6.5.5 (Table 16) | `docs/specs/09-semantic-rules.md` |
| W012 | Tooling lint; shared global access across tasks (IEC 61131-3 Ed.3 §6.5.2.2 Tables 13–16; §6.2/§6.8.2 Table 62) | `docs/specs/28-hir-warning-policy.md` |
| W013/W014 | Tooling numeric-hazard lints (non-IEC) | `docs/specs/09-semantic-rules.md` |
| W017 | Tooling lint; direct variables that share storage, per IEC 61131-3 Ed.3 §6.5.5 (Table 16) and specification 11 §6.4 | `docs/specs/28-hir-warning-policy.md` |
| L001–L003 | Tooling config lint (non-IEC) | `docs/specs/10-runtime-semantics.md` |

For access-specifier violations reported under E202 (e.g., PRIVATE/PROTECTED/INTERNAL access),
the explainer is mapped to IEC 61131-3 Ed.3 §6.6.5 (Table 50) in `docs/specs/09-semantic-rules.md`.

Diagnostics without a mapping return only `code` + `message` until their IEC references are added.

##### 6.2.5 Severity Levels and Warning Policy

| Severity | Description | Examples |
|----------|-------------|----------|
| Error | Must be fixed; compilation or validation cannot proceed | Type mismatch, undefined reference, invalid task binding |
| Warning | Likely bug or portability issue; build may still proceed | Unused variable, implicit conversion, unreachable code |
| Info | Supplemental context | vendor-profile hints, migration notes |
| Hint | Non-blocking editor guidance | optional quick-fix suggestions |

Recommended warning groups:

- `W003` unreachable code after unconditional terminators or constant-false branches
- `W004` missing `ELSE` in `CASE`
- `W005` implicit conversion
- `W008` cyclomatic complexity quality lint
- `W009` unused POU quality lint
- `W010`/`W011` non-deterministic clock sources and direct-I/O usage. `W010` warns at a read
  of the host wall clock: a call of `CURRENT_DT()`, a call of a function, method, function
  block or program whose body reaches one, directly or through the POUs it calls, or a call of
  a POU that declares `reads_host_clock` (specification 07) — the message names the source the
  call reaches, and the declared POU's own file stays silent. Declarations
  of TIME/DATE/TOD/DT never warn, and neither does a source that cannot be traced, such as a
  body-less library stub without the declaration (redefined 5 November 2026, issue #250: sources,
  not declarations; declared stub sources added 6 November 2026, issue #264).
  `W011` concerns a direct
  `%I`/`%Q` address declared in reusable code (a function block, function, method or class),
  where it ties every use to one channel and to the I/O image's timing. A program's or
  configuration's I/O list is the normal place for addresses and does not warn (refined on
  7 October 2026, when every entry of a plant's I/O list was warned of).
- `W012` shared global access across scheduled tasks
- `W013`/`W014` numeric hazard lints
- `W017` located declarations whose process-image storage overlaps

Workspace warning policy is configured through `trust-lsp.toml` `[diagnostics]`.
Profiles may override severities to mirror vendor expectations, but the
canonical code list and default severity guidance live in this spec.

##### 6.2.6 Diagnostic Cancellation

Diagnostic cancellation must never be reported as a successful empty or
partial diagnostic result:

- a cancelled push diagnostic collection publishes nothing;
- a cancelled `textDocument/diagnostic` request returns the error
  `ServerCancelled` (-32802) with the data `{ "retriggerRequest": true }`, the
  `DiagnosticServerCancellationData` of LSP 3.17 (Document Diagnostics), so
  that the client asks again;
- a cancelled `workspace/diagnostic` request returns the same error for the
  complete request and must not return the documents collected before
  cancellation as a successful partial report.

A cancelled pull is never answered with `ContentModified`: a client may take
it for an empty report and not ask again, and VS Code's language client
(`vscode-languageclient`) does, so that a file's problems would vanish until
its next change.

The server may reuse a completed result only when its content and diagnostic
hashes still match. A stale semantic-analysis ticket is cancellation for this
contract, including when a newer document or workspace request supersedes it.

#### 6.3 Navigation

##### 6.3.1 Go to Definition

- Variables → declaration
- `VAR_EXTERNAL` resolves to the matching `VAR_GLOBAL` declared in the associated program/configuration/resource scope (IEC 61131-3 Ed.3, §6.5.2.2; Tables 13–16, Table 47 feature 8a)
- truST vendor-parity global access also resolves bare global names directly, and qualified names such as `GVL.shared` resolve against namespaced GVL entries recorded in runtime storage.
- Types → type definition
- Methods → method definition
- Properties → property definition

##### 6.3.2 Find References

- All usages of a symbol: every name, member and callee that the analysis resolves to it, in every
  file of the project. A global used through its namespace's qualifier (`GVL_IO.level`, a CODESYS
  GVL), a member or method of an instance declared in another file (`gTank.level`,
  `gTank.Start()`), a method call, and the program that a configuration's program instance runs
  (`MainProgram` in `PROGRAM P1 WITH Cycle : MainProgram;`, IEC 61131-3 Ed.3 §6.8.1, Table 62
  feature 6a) count as a plain name does, so renaming a program renames it there too. The
  references come from the names the type check resolved (the map the compiled-program generator
  reads, specification 44 §3), so find references, rename and the call hierarchy's incoming calls
  agree with go to definition.
- A call through an interface variable (`itf.Run()`, IEC 61131-3 Ed.3 §6.6.6) resolves to the
  interface's method. It is a call that each implementing method may receive, so the references and
  the incoming calls of a method of a function block or class include the calls of the same-named
  method of each interface the block implements, directly, through the blocks it extends, or
  through the interfaces those extend; the interface's own declaration is no reference of it.
- A formal parameter name in a call names the callee's parameter: `IN` in `Timer(IN := Start)`, `Q` in
  `Timer(Q => Done)`, `a` in `Limit(a := 1)` or `motor.Start(a := 1)` (IEC 61131-3 Ed.3 §6.6.1.4.2, Table 20).
  It is a reference of that parameter, the block's own or one it inherits, so go to definition reaches the
  parameter's declaration, hover shows it, and a rename of the parameter renames it in every call. Its access is
  the parameter's side of the binding: `:=` writes the input or in-out, and `=>` reads the output. Until
  27 November 2026 a rename of a parameter left the calls' formal names behind, naming no parameter.
- Include/exclude declaration
- A name of a variable of the program in a configuration file, `runtime.toml`, `io.toml`,
  `opcua_client.toml`, `ads.toml` or `simulation.toml`, is a reference of what each of its parts names, as
  specification 25 §12.6 reads it; the references list such parts after those in the sources and the HMI
  files.
- Each reference has its access, by the one rule of specification 28 §6 (`trust_hir::access`): a
  write (an assignment's or a FOR loop's target, an argument that a call binds to an output or
  in-out parameter), a call (a call's callee, or the instance whose body or method a call runs) or
  a read. Document highlights mark the writes as writes and the rest as reads.
- The `trust-lsp.crossReferences` command gives a symbol's cross-reference list, as CODESYS's
  cross-reference list does, for a client without an editor as for one with it. Its argument is
  the position, `{ "uri": ..., "position": { "line": ..., "character": ... } }`. Its answer names
  the symbol and lists the declaration and every reference: `uri`, `range`, `access` (`declaration`,
  `read`, `write` or `call`) and `pou`, the qualified name of the POU, method or action the
  reference sits in (`FB_Tank.Start`), or null outside one. The entries are ordered by file and
  offset. A position on no symbol answers null.

##### 6.3.3 Document Symbols

- A tree of the file's declarations (`DocumentSymbol` with children), so a client sees each
  declaration's members, its variables among them:
  - a namespace holds its declarations, a CODESYS GVL's globals among them;
  - a configuration holds its resources and its globals, and a resource its tasks and program
    instances;
  - a program, function, function block, class or interface holds its variables and parameters, its
    methods, properties and actions, and each of those its own variables;
  - a type holds its enumeration values;
  - a global list outside a namespace gives its globals at the top.
- Each entry's range is its whole declaration and its selection range its name. A variable's or
  parameter's detail is its section and its type (`VAR_INPUT : INT`).

#### 6.4 Refactoring

##### 6.4.1 Rename

- All references updated (workspace-wide)
- The names of variables of the program in the configuration files follow, part by part
  (specification 25 §12.6), as do the bindings of the HMI files (specification 39 §7.8)
- Preview changes
- Namespace path moves via dotted rename or refactor action (updates namespace declarations, `USING`, qualified names, and namespace-qualified field access; relocation across files moves the namespace block to a derived target file and removes the source file when empty; default target path maps `Namespace.Path` → `<workspace>/Namespace/Path.st` unless an explicit URI is provided) (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66)
- VS Code surfaces namespace relocation via `Structured Text: Move Namespace`, prompting for the new path and optional target file (invokes `trust-lsp.moveNamespace`) (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66)

###### Rename Conflict Safety

Rename is atomic and fail-closed. Before returning edits, the server evaluates
the complete candidate edit set against every declaration of the project,
including those the target's file does not name (§10.2). It refuses the request
when the replacement identifier:

- is invalid or reserved;
- names a different declaration in the target's declaring scope, including an
  imported or project-wide top-level declaration;
- collides with another field in the same structure or union; or
- would make any edited reference unresolved or resolve to a symbol other than
  the original target.

Conflict comparison is case-insensitive because IEC 61131-3 Ed.3 §6.1.2
defines identifier case as insignificant. A case-only rename of the same symbol
is therefore allowed, but a spelling that differs only by case from another
visible declaration is a collision. Refusal returns a named reason and no
partial workspace edit.

##### 6.4.2 Code Actions / Quick Fixes

- Create missing VAR declarations for undefined identifiers (IEC 61131-3 Ed.3, 6.5.3; Tables 13-14)
- Create missing TYPE definitions for undefined types (IEC 61131-3 Ed.3, 6.5.2; Table 11)
- Insert missing END_* blocks (IEC 61131-3 Ed.3, 7.3; Table 72): the keyword goes on a line of its own, indented as
  the line that opens its block. For a block left open at the end of the text (section 6.2.1) that line follows the
  text's last line, on a new line when the last line holds text.
- Insert missing RETURN in FUNCTION (IEC 61131-3 Ed.3, 7.3.3.3.2; Table 72)
- Insert `OVERRIDE` before the name of a class's or function block's method that overrides a base method without it, the error that rule 10 of section 3 in `04-pou-declarations.md` gives under the IEC rules; the keyword goes after the access specifier and `FINAL` or `ABSTRACT`, and a method that has it gets no second one (IEC 61131-3 Ed.3, 6.6.5.5.3 and 6.6.7.2.8; Table 48)
- Convert formal ↔ positional call style (IEC 61131-3 Ed.3, 6.6.1.4.2; Table 50)
- Reorder mixed calls to positional-first argument order (IEC 61131-3 Ed.3, 6.6.1.4.2; Table 50)
- Move namespace path (refactor action invoking rename UI) (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66)
- Move namespace path (execute command; relocates declarations across files) (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66)
- Move namespace quick fix (VS Code lightbulb on `NAMESPACE`/`USING` lines; invokes `trust-lsp.moveNamespace` via UI command) (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66)
- Qualify ambiguous namespace references when multiple USING directives apply (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66)
- Fix VAR_OUTPUT binding operators / add missing OUT bindings (IEC 61131-3 Ed.3, 6.6.1.2.2; Table 71)
- Wrap implicit conversions using standard conversion functions (IEC 61131-3 Ed.3, Tables 22–27)
- Generate stub implementations for missing interface methods/properties from IMPLEMENTS clauses (IEC 61131-3 Ed.3, 6.6.5–6.6.6; Tables 50–51)
- Inline variable/constant with safety checks (const-expression analysis, no writes, cross-file constants when safe) (IEC 61131-3 Ed.3, 6.5.1–6.5.2; Tables 13–14)
- Extract method/property/function from a selection (method/property in CLASS/FB, function in POU body) with inferred VAR_INPUT/VAR_IN_OUT parameters; expression selections extract a FUNCTION returning the inferred expression type (IEC 61131-3 Ed.3, 6.6.5; Table 50 for methods/properties; 6.6.2.2; Table 19 for functions)
- Convert FUNCTION ↔ FUNCTION_BLOCK with safe call-site updates (supports qualified names and assignment/return expression sites; no recursive calls; FUNCTION→FB requires no existing VAR_OUTPUT when a return type is present; FB→FUNCTION requires a single VAR_OUTPUT and no type references/instances) (IEC 61131-3 Ed.3, 6.6.2.2; Table 19 and 6.6.3.2; Table 40)
- Remove unused variables/parameters

##### 6.4.3 Future

- Change signature

#### 6.5 Hover Information

Hover content includes:
- Symbol signature + visibility/modifiers (IEC 61131-3 Ed.3, 6.6.5; Table 50)
- Standard function/FB documentation (IEC 61131-3 Ed.3, Tables 22–36, 43–46)
- Namespace/USING resolution details (IEC 61131-3 Ed.3, 6.6.4; Tables 64–66)
- Typed literal guidance for TIME/DATE/TOD/DT prefixes (IEC 61131-3 Ed.3, 6.1.5; Tables 5–9)
- Configuration/Resource/Task declarations show task scheduling inputs and program bindings (IEC 61131-3 Ed.3 §6.2; §6.8.2; Table 62)

```
motorSpeed : REAL
───────────────────
Variable (VAR_INPUT)
Declared in: FB_Motor

The target speed for the motor in RPM.
Range: 0.0 to 3000.0
```

#### 6.6 Focused editor and command decisions

The following rules are truST language-tooling product contracts. They do not
change IEC 61131-3 program semantics.

##### 6.6.1 Client setting aliases

- Where a VS Code/LSP setting accepts both camelCase and snake_case spellings,
  camelCase is canonical and wins when both aliases are present.
- Alias lookup ignores values of the wrong JSON type and proceeds to the next
  reviewed alias rather than coercing them.
- The `stlsp` section takes precedence over legacy `trust-lsp` aliases.
  Runtime settings accept the documented nested and top-level forms without
  merging unrelated keys.

##### 6.6.2 Binding catalogue command

- `trust-lsp.hmiBindings` rejects malformed argument shapes. A valid request
  returns the deterministic external binding catalogue of process-image and
  control symbols. Its `processImage` lists the numeric plant candidates as `commands`, `feedbacks` and `memory`, and every addressed
  BOOL variable as `booleans`, so that a declared state can name a bit.
- The catalogue, and every other command that compiles the project (the HMI checks and bundles,
  page proposals, program edits and rename), compiles it as its build does: under the rules of its
  `vendor_profile` (§7.6, specification 07 §2.10). A `vendor_profile` that is no profile is refused
  with its name, as the build refuses it. Control Studio's setup reads this catalogue
  (specification 35 §0.1a), so a CODESYS project is set up under the CODESYS rules.
- HMI page validation is specified in `docs/specs/39-hmi-builder.md`.

##### 6.6.3 URI and virtual-document handling

- File URI conversion preserves spaces and fragments and normalizes supported
  platform-specific drive and extended-length forms without changing the
  underlying path identity.
- Virtual-document URIs are accepted for request processing when the client
  supplies their text; they are not rewritten as local file paths.
- Platform-gated URI tests that cannot execute on the current platform remain
  explicit nonmapping evidence rather than cross-platform proof.

##### 6.6.4 Completion recovery and visibility

- Recovery completion in an incomplete statement keeps visible scope symbols.
- Member completion enforces declared visibility.
- Formal-parameter completion supports function and method calls and suppresses
  formals already used by the call.
- A cancelled completion request returns no completion payload. Cancellation
  is not reported as an empty successful analysis result.

##### 6.6.5 Learner hints

- Learner diagnostics MAY add `Did you mean`, conversion, and common syntax
  habit guidance when the primary diagnostic has a high-confidence correction.
- Valid code and low-confidence candidates receive no learner-hint noise.

##### 6.6.6 OpenOT editor projection

- OpenOT completion exposes only documented keys and values.
- OpenOT inlay hints identify the emitted record.
- The OpenOT logging code action is offered only for a declaration whose type
  supports that action.

##### 6.6.7 Hover fallback and presentation

- When resolved runtime/type information is unavailable, hover falls back to
  the declaration's written type rather than omitting or inventing a type.
- Hover presents initializer and retention qualifiers from the declaration and
  keeps function-block member sections and parameter constants explicit.

##### 6.6.8 Runtime inline-value merge

- Runtime instance fields merge into the matching local/namespace projection.
  Runtime values override the same resolved local identity; unrelated locals,
  constants, and instances remain present.
- CamelCase and snake_case runtime client settings follow the precedence rule
  in section 6.6.1.

##### 6.6.9 Call-hierarchy file authority

- Call hierarchy includes incoming and outgoing calls only from the request's
  allowed project files. Dependency or excluded-file calls do not leak into a
  scoped result.

##### 6.6.10 Namespace relocation transaction order

- Namespace relocation applies create operations first, then content edits,
  then deletion of an emptied source file.
- Failure before the delete phase leaves the original source available; no
  command may delete first and attempt recovery afterward.

##### 6.6.11 Browser and WebAssembly analysis projection

The browser analysis engine owns an in-memory document set. A successful
replacement makes exactly the supplied URI and text pairs the next analysis
snapshot. Its status reports that snapshot's document count and URI identities.
Repeated full-set replacements must not retain diagnostics produced only by
superseded text, including when several documents change in one replacement.

For the same accepted document set and request, the browser projection of
diagnostics, hover, and completion must preserve the corresponding native
analysis result. This is a result-projection requirement for the reviewed
features and fixtures; it does not claim identical performance, allocation, or
every unreviewed native capability.

Completion preserves visible program variables for partial statement prefixes
and declared structure members after member access. Function-block hover
preserves declared input and output types instead of replacing resolved types
with unknown placeholders.

Browser navigation and refactoring treat supplied source keys as opaque virtual
document identities. Plain names such as `program.st` are not rewritten into
filesystem URIs. In the reviewed cases, definition preserves its asserted
cross-document target identity, references and rename preserve the asserted URI
membership, and document highlight preserves the asserted occurrence count.
These feature requests also accept the reviewed cursor positions at an
identifier boundary or immediately adjacent punctuation. This does not claim
exact ranges, highlight kinds, edit contents, conflict handling, edit
application, or atomicity beyond the asserted results.

The WebAssembly JSON adapter is a serialization boundary over the same browser
engine:

- malformed document JSON returns an explicit error rather than a successful
  empty snapshot;
- accepted document JSON returns a parseable replacement result;
- status JSON returns the current document count and URI identities; and
- diagnostic JSON returns the current diagnostics for the requested URI.

These are truST product and host-adapter contracts. They do not define IEC
program semantics and are not IEC 61131-3 deviations. The reviewed tests invoke
the native Rust facades; they do not by themselves prove a `wasm32`,
`wasm-bindgen`, JavaScript, or rendered-browser integration lane.

##### 6.6.12 Project configuration files

A truST project keeps its settings in TOML files, which specification 25 §12
makes easy to read and to edit. The language server describes their settings
(specification 25 §12.2). (10 December 2026, checklist G587.)

- **Which documents.** A configuration document is one whose file name is
  `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml`,
  `opcua_client.toml`, a fleet root's `fleet.toml` (specification 25 §5.1), a
  project's `trust.toml` (specification 48 Appendix B), or one of the three
  names of the project's settings file, `trust-lsp.toml`, `.trust-lsp.toml` and
  `trustlsp.toml` (§7.6). When the
  session starts (`initialized`), the server registers, through
  `client/registerCapability`, the opening, changes and closing of such
  documents in any folder (`**/runtime.toml`, `**/io.toml`,
  `**/simulation.toml`, `**/ads.toml`, `**/opcua_client.toml`,
  `**/fleet.toml`, `**/trust.toml`, `**/trust-lsp.toml`, `**/.trust-lsp.toml`,
  `**/trustlsp.toml`), their changes
  sent as incremental edits as the sources' are, and hover, completion and
  Go to Definition (`textDocument/definition`) on them, completion with the
  trigger characters `[`, `.`, `=`, `"`, `{` and `,`.
  It registers nothing else for them, so a client offers none of truST's other
  features there; another extension's formatting of TOML files works alone,
  and its completion beside truST's. The VS Code client's own document selector names only the Structured
  Text documents.
- **Kept apart.** The server tells a configuration document by its file name,
  whatever language the client gives it, also in a request that it did not
  register for the document. It keeps the document apart from the project's
  sources:
  - it never reads the document as Structured Text;
  - it never adds the document to the analysis, also not when a diagnostics
    pull or another request names it;
  - every Structured Text feature answers nothing for it: diagnostics,
    symbols, semantic tokens, completion, formatting and the rest. What it
    answers in their place, the settings file's links and warnings, the
    runtime's refusal, and the hover and completion below, is read from the
    document as TOML, and so is a name of a variable of the program that it
    resolves in the project's analysis (below).
- **A file of the HMI.** A file of a project's or a library's HMI that has one
  of these names is none: a file in `hmi/pages/`, `hmi/popups/`, `hmi/pairs/`,
  `hmi/panels/`, `hmi/symbols/` or `hmi/texts/` (specification 39 §8.7, §14.4
  and §15.1), such as the page `hmi/pages/io.toml`. The server keeps it apart
  from the sources as it keeps a configuration document, since the client sends
  it by its name, and answers nothing for it: no links, warnings or refusal, no
  hover and no completion.
- **The settings file's links and warnings.** The project's settings file keeps
  its document links (§7.1) and its configuration warnings (§7.7), which the
  server reads from the file's text as it is open, with the file's folder as
  the project folder: a diagnostics pull for the open file answers its
  warnings, and a document-links request its links. To a client that does not
  pull diagnostics, the server publishes the warnings when the file opens and
  each time it changes, publishes them again after a change of the files on
  disk (`workspace/didChangeWatchedFiles`) or of the editor's settings
  (`workspace/didChangeConfiguration`), on which they also rest, and publishes
  an empty list when the file closes. It publishes nothing for the file to a
  client that pulls diagnostics. The workspace report (§7.1) gives the
  warnings of the file as it is saved, as it does for a file that is not open.
- **The runtime's refusal.** The server checks the text of an open
  `runtime.toml`, `io.toml`, `simulation.toml`, `ads.toml` or
  `opcua_client.toml` with the runtime's own check of the file's text, the one
  that `trust-runtime check` makes (specification 25 §12.3; specification 11
  §6.8.1c): `trust_runtime::config::runtime_toml_refusal`, `io_toml_refusal`,
  `simulation_toml_refusal`, `ads_toml_refusal` and
  `opcua_client_toml_refusal`. Each
  gives the runtime's first refusal of the text: its message, and where TOML's
  reading refuses the text (its syntax, a key that the file does not take, a
  value of the wrong kind, a setting that a table leaves out), the bytes that
  the reading names, with TOML's message. A refusal of a setting's value gives
  the runtime's message, without the file's name before it, and no bytes. The
  runtime's message for the file on disk is unchanged. The diagnostic has the
  severity Error, the source `truST`, the
  code of `trust-runtime check`'s issue for the file (`config.runtime`,
  `config.io`, `config.simulation`, `config.ads`, `config.opcua_client`), the
  refusal's message,
  and as its range:
  - the bytes that TOML's reading names;
  - else the setting that the message names: its first dotted name that the
    file's schema describes, `resource.tasks[].interval_ms` or
    `io.drivers[1].name`, else its first single name that is the last name of
    a key of the document, `poll_interval_ms`, else of a heading. A word of
    the message leaves out the brackets of a heading around it, a `[]` at its
    end and a full stop after it. The setting's places are the document's
    headings and keys, as the hover reads them, whose names are the setting's
    (for a single name, whose last name it is), by the bytes of their last
    name, of a heading or of a key before its `=`; where the name gives the
    place of an entry of a list, `[1]`, counted from 0 as the runtime counts,
    only those inside that entry. One place: that one. Several: the one
    inside an entry of a list that holds a text that the message quotes in
    `'`, `"` or `` ` ``, where there is one such; an entry is a `[[...]]`
    heading's table, up to the next heading that is not inside it, or an
    inline table in a list. Else, for a dotted name, the same for the name
    without its last name, the section around it;
  - else the key whose text the message quotes, where the document has one
    such;
  - else the text in a list that the message quotes, its quotes among its
    bytes, where the document's lists hold one such: a plant's command source
    `"Main.Levels[1]"` in `simulation.toml`, which the simulation refuses as
    neither an address nor a program variable;
  - else the document's first line.

  As for the settings file's warnings, to a client that does not pull
  diagnostics, the server publishes the diagnostic when the document opens and
  each time it changes, and an empty list when it closes; to a client that
  pulls them, it publishes nothing, and a pull for the open document answers
  it.
- **Hover.** Hover on a configuration document reads the document's text as it
  is open, with TOML's own parser (`toml_parser`), which recovers from errors.
  It finds the heading or key at the position and answers with its description
  (specification 25 §12.2). Nothing else in the document has a hover, other
  than a name of a variable of the program (below). Two of the parser's
  recoveries do not match what the user sees, and the server corrects them:
  - The parser reads every line after the opening of an array or inline table
    that the document never closes as part of that value. The server reads the
    document again from each line inside such a value that begins with `[`, as
    the heading that the user sees there. A value that is closed is read whole,
    so an array of arrays keeps the elements that begin its lines.
  - From a `[` where an inline table expects a key, the parser recovers by
    closing an array that it never opened. That close ends no value.
- **Completion.** Completion on a configuration document reads the document's
  text as it is open, as the hover does, and answers from the file's schema
  (below) what the place at the position takes (specification 25 §12.4). The
  parser's events up to the position give the place:
  - **In a heading**, from its `[` or `[[` up to its closing brackets: the
    file's sections. Each table that the schema describes at names that the
    file gives, not below a name that the user chooses, is a heading `[a.b]`,
    and each list of sections `[[a.b]]`, each followed by those below it, in
    the order of their names. A `[a.b]` that another heading of the document
    gives is left out, unless a list of sections holds it. The edit replaces
    the heading from its first `[` up to the `]` or `]]` after the position on
    its line, or else up to the end of the name at the position.
  - **At a key**, where an entry's key may begin or the position is in its
    names before its `=`: at the start of a line outside every value, after an
    inline table's `{` or a `,` in it, or after a `.` of the key. The key's
    table is the last heading's, or the inline table's, with the key's names
    before the position's. The answer is the keys of that table that the
    schema describes; below a driver's `params` in `io.toml`, the keys of the
    driver's schema, as the hover reads them. A key
    is left out where the table gives it already, other than the key at the
    position: as a key's name below the table, or a heading's, in the table's
    part of the document, from the heading before the position up to the next
    heading that is not below the table or that is the table's own, or else
    inside the inline table. The edit replaces the name at the position with
    `name = `, or with the name alone where an `=` follows it on the line; a
    key whose value is a section or a table of names gets the snippet
    `name = { $0 }`, and one whose value is a list of sections
    `name = [{ $0 }]`.
  - **In a value**, after an entry's `=` up to the end of the value's first
    token: the setting's fixed choices, as its hover lists its **Values**;
    `true` and `false` for a `true` or `false` setting; and the default, where
    the description's `Absent:` sentence is one value in a code span: as it is
    where TOML reads it as a value of the setting's kind, and else, for a text,
    in quotes. The edit replaces the value's token at the position, or inserts
    at the position, with a space before the value where an `=` is right before
    it.
  - **Nowhere else**: in a comment; after the value of an entry, or the
    closing brackets of a heading, until a `,` follows; inside an array, other
    than in an inline table that is an element of it; and on a line where the
    parser recovered from an error before the position.

  Each item has as its label the name, the heading or the value as the file
  writes it, and as its kind `Property` for a setting, `Module` for a section,
  `EnumMember` for a fixed choice and `Value` for `true`, `false` and a
  default. A key's or heading's item has as its detail the kind of value and
  `required` or `optional`, as the hover's first line gives them, and as its
  documentation the hover of its key, with the link to the reference; a value's
  item has the detail `default` where it is the default, and a fixed choice's
  meaning as its documentation. The items keep the order of the schema
  (`sortText`), and the default is preselected. An item of a setting with values
  to offer, or of a key whose value is a section or a list of sections, carries
  the command
  `editor.action.triggerSuggest`, so that the client asks again after the edit.
- **Names of program variables.** A value of a setting that names a variable
  of the program, as specification 25 §12.6 lists the settings, is a name
  where the document writes it as a quoted text without an escape, on one
  line; the reading that the hover makes gives each text of the document with
  its bytes, an element of a list too. The server resolves the name, by its
  setting's rule (specification 25 §12.6), in the program of the document's
  project: the server's analysis of a source of the project whose settings
  govern the document, or, where none governs it, of the nearest folder above
  the document that holds a source that the server reads, with every
  declaration of the project's sources and libraries
  (`trust_ide::variable_paths::ProgramPaths`). The document stays out of the
  analysis. A hover on the name answers with the hover at the declaration of
  what it names, the variable or member, or for an array's element the array,
  with the range of the whole name; Go to Definition answers with the
  declaration's place. A name that names nothing, or names what its setting
  does not take, such as an MQTT `tag` without its program instance, has no
  hover there, and Go to Definition answers nothing.

  Such a name, and one that names an instance, which holds no value of its own,
  is underlined: a diagnostic with the name's range, the source `truST`, the
  code `config.variable`, the severity and message of specification 25 §12.6,
  given beside the runtime's refusal of the document and as it is given: to a
  client that does not pull diagnostics, published when the document opens
  and each time it changes; to one that pulls them, in the answer to a pull.
  A `simulation.toml`, which the runtime does not check, has its underlines
  alone, given as a checked document's are: published when it opens, each
  time it changes and, as an empty list, when it closes. Another
  configuration document whose settings name no variable, such as
  `fleet.toml`, has none, and nothing is published for it.
  A document that names a variable waits for the first pass of the
  workspace's indexing before its diagnostics are given; one in a folder of
  which the server reads no source has no underline. To a client that does
  not pull diagnostics, the server publishes again the diagnostics of each
  open document that names a variable after a change of the program: a source
  that opens, changes or closes, a change of the files on disk, of the
  workspace folders or of the editor's settings, and once more each time the
  workspace's indexing, which such a change may start in the background, has
  read the sources again, as it publishes the open sources' diagnostics
  again. The resolution gives how far
  a name names something (`ProgramPaths::resolve_prefix`) and what a step
  that names an instance is an instance of (`PathPart::instance_of`), which
  the messages say. For a plant's command source or feedback target in
  `simulation.toml` it also gives the declared type of what the name names
  (`ProgramPaths::type_of`), whose starting value the runtime's own rule
  takes or refuses (`trust_runtime::simulation::plant_converts`), and after
  `pid:` whether the instance is of a block, by the block's name with its
  namespaces, or of one derived from it (`ProgramPaths::is_instance_of`), and
  whether it has a member, which the runtime's own rule asks
  (`trust_runtime::simulation::is_plant_controller`).
- **Patterns over the names of program variables.** A text of a list of
  `runtime.toml` that holds glob patterns over the names of the program's
  variables, as specification 25 §12.6 lists the lists, is a pattern where the
  document writes it as a quoted text without an escape, on one line. The
  server works out the names that the pattern's server can publish in the
  program of the document's project, found as for a name, by that server's
  own rules (specification 11): it lists the variables that the compiled
  program will have, each global by its name, a namespace's with the names of
  its namespaces, and each variable of a program instance as
  `Instance.Variable` (`ProgramPaths::variables`); gives each its starting
  value (`trust_runtime::starting_values::starting_value`); and asks which
  the server publishes (`trust_runtime::opcua::publishable_names`,
  `trust_runtime::ads::server::publishable_globals`, with the document's
  `symbol_namespace`) and which of those the pattern matches
  (`trust_runtime::opcua::names_matching`,
  `trust_runtime::ads::server::globals_matching`). For an `include` entry it
  lists, below each instance, the members that the instance holds
  (`ProgramPaths::members`), each array with every element
  (`trust_runtime::starting_values::whole_starting_value`), and asks the
  historian's own rules which names it records
  (`trust_runtime::historian::recordable_names`) and which of those the entry
  records in `allowlist` mode (`trust_runtime::historian::included_names`),
  reading `mode` as the runtime reads it
  (`trust_runtime::historian::RecordingMode::named`). A hover on a pattern
  answers with the list of specification 25 §12.6, with the range of the
  pattern within its quotes; hovering the list's key still describes the
  setting. A pattern that matches no name is underlined: a diagnostic with the
  pattern's range, the source `truST`, the code `config.pattern`, the
  severity Warning and the message of specification 25 §12.6, given beside the
  names' underlines, as and when they are given: a document that holds a
  pattern is a document that names a variable in the paragraph above. A
  pattern without its list of names, which specification 25 §12.6 names,
  gets neither a hover of its own nor an underline.
- **The descriptions.** The program that reads a configuration file keeps the
  description of each of its settings beside the field that it reads the
  setting into, as the field's documentation, and gives them as a JSON Schema
  (`schemars`). For these files that program is the runtime, through
  `trust_runtime::config::runtime_toml_schema`,
  `trust_runtime::config::io_toml_schema`,
  `trust_runtime::simulation::simulation_toml_schema`,
  `trust_runtime::ads::ads_toml_schema`,
  `trust_runtime::opcua::opcua_client_toml_schema` and, for `fleet.toml`, which
  the fleet commands read, `trust_runtime::config::fleet_manifest::fleet_toml_schema`.
  `trust.toml`'s readers, the build, a service through `trust-service` and
  `trust-dev service install`, take each key by its name, not into a struct,
  so the build keeps the file's schema beside its readers, as a driver keeps
  its settings' (`trust_runtime::native::rust_pous::trust_toml_schema`), with
  tests that tie its keys to specification 48 Appendix B, RU-63 and RU-66 and
  a service's settings to the list that the build accepts.
  The settings file has two
  readers, and each describes what it reads. The language server, through
  `crate::config::trust_lsp_toml_schema`, describes the structs that it reads
  the file into, with `[package]`, which it reads from the settings file of a
  package that another project uses. The runtime, through
  `trust_runtime::native::settings_file_schema`, describes the keys that it
  reads when it builds and runs the project: `[build] debug` and
  `embed_source`, `[signing] key` and `[project] vendor_profile`. The hover's
  schema holds both: a section or setting that one reader reads has that
  reader's description, and one that both read, such as `[build]` and
  `vendor_profile`, the language server's description and then the
  runtime's. A test fails for a
  setting that has no description, so every setting that the file's schema
  describes has a hover. A setting that takes values of more than one kind,
  such as the `seed` of `simulation.toml`, a whole number or the text
  `"random"`, is a choice of those kinds in the schema (`anyOf`), and its hover
  names each. A setting of fixed choices gives its values as a choice of
  constants (`oneOf`), each with what it means as its description; the program
  keeps each list as `Choice` values (`trust_runtime::config::choices`) beside
  the check that reads the setting, and its tests tie each list to the check
  (specification 25 §12.2). A plain list of values (`enum`), such as the bit
  rates of a `can` driver, gives the values without what they mean. A key that
  the program also reads under a second name, such as `driver` for the `name` of an
  entry of `io.toml`'s `[[io.drivers]]`, is described under that name too. A
  table whose keys the schema leaves open, a driver's `params`, is a section
  whose keys the file's schema does not describe: the driver describes them.
  A table whose keys the user names, such as `[dependencies]` of the settings
  file, describes the value under each name (`additionalProperties`): a setting
  below the name is named with it, `dependencies.MyLib.path`, and the name
  itself is described by its value, a section by its settings and a value of
  fixed choices by its values; another name, such as a binding's variable, has
  no hover. A value that is a text or a table, such as a package,
  `MyLib = "../my_lib"` or `MyLib = { path = "../my_lib" }`, is described by
  its table.
  The schema of `simulation.toml` describes the settings of a `[[plants]]`
  entry, of its `[plants.parameters]`, where each key names the models that
  take it (specification 46 §7), of its actuator, in `[plants.actuator]` and
  in each entry of `[[plants.actuators]]`, of each entry of its
  `[[plants.uncertainties]]` and of its `[plants.validity]` (specification 46
  §3.4, §3.5 and §3.7), and of a `[[plant_events]]` entry. The schema of
  `ads.toml` describes a connection's settings and those of its points
  (specification 11, "ADS client configuration and activation"); it calls a
  connection's `points` required, as the runtime refuses a connection without
  points, although it reads a connection that leaves the list out as one
  without points, to name the connection in its message. The schema of
  `opcua_client.toml` describes a connection's settings and those of its
  points (specification 11, "OPC UA client configuration, trust, and one-shot
  operation integrity"). The schema of `fleet.toml` calls each of a runtime's
  four keys required, as the fleet commands load no manifest whose runtime
  leaves one out.
  `trust_runtime::config::io_driver_settings_schema` gives the schema of a
  driver's settings by any name of the driver, as the runtime reads a driver's
  name, and the driver keeps it beside the rules that read its settings, with a
  test that ties its keys to the keys that the driver reads. The reading that
  finds the key at the position also gives the document's string values and
  where each entry of a list is, a `[[...]]` heading up to the next one of the
  same list or an inline table in the list, so that the server finds the
  driver that the key's entry names (specification 25 §12.2).

---

### 7. LSP Protocol

#### 7.1 Supported Capabilities

| Capability | Method | Status | Notes |
|------------|--------|--------|-------|
| Text Sync | `textDocument/didOpen`, etc. | ✅ | Incremental sync with full-change fallback; configuration documents registered at `initialized` (§6.6.12) |
| Diagnostics | `textDocument/publishDiagnostics` | ✅ | Parse + semantic diagnostics (undefined names, type mismatch, invalid assignments); on a configuration document, the settings file's warnings, the runtime's refusal and the underline of a name of a variable of the program (§6.6.12) |
| Pull Diagnostics | `textDocument/diagnostic` | ✅ | Per-file result IDs; unchanged when `previousResultId` matches; the runtime's refusal of an open `runtime.toml`, `io.toml`, `ads.toml` or `opcua_client.toml`, and the underlines of its names of variables of the program, also of an open `simulation.toml`'s (§6.6.12) |
| Workspace Diagnostics | `workspace/diagnostic` | ✅ | Full/unchanged reports per document across indexed workspace; an empty report for a file that left the analysis (§6.2) |
| Diagnostics Refresh | `workspace/diagnostic/refresh` | ✅ | Server requests refresh on config/profile or workspace changes (client-supported) |
| Completion | `textDocument/completion` | ✅ | Scope-aware + member access + parameter-name completion + standard docs; on a configuration document, its headings, keys and values (§6.6.12) |
| Hover | `textDocument/hover` | ✅ | Shows type + qualifiers; on a configuration document, the setting's description, and on a name of a variable of the program, its declaration's hover (§6.6.12) |
| Signature Help | `textDocument/signatureHelp` | ✅ | Call signatures with active parameter |
| Definition | `textDocument/definition` | ✅ | Project-wide (workspace indexed; file watching updates); on a configuration document, a name of a variable of the program goes to its declaration (§6.6.12) |
| Declaration | `textDocument/declaration` | ✅ | Same target as definition |
| Type Definition | `textDocument/typeDefinition` | ✅ | Type/alias definition lookup |
| Implementation | `textDocument/implementation` | ✅ | Interface implementers (project-wide) |
| References | `textDocument/references` | ✅ | Symbol-aware (workspace indexed; no text fallback); work-done progress + partial results when client provides tokens; the parts of the configuration files' names of variables (§6.3.2) |
| Document Highlight | `textDocument/documentHighlight` | ✅ | Highlight reads/writes in current document |
| Symbols | `textDocument/documentSymbol` | ✅ | Flat list |
| Workspace Symbols | `workspace/symbol` | ✅ | Multi-root symbol federation with per-root priority/visibility; only what a source file declares, so no built-in is listed; work-done progress + partial results when client provides tokens |
| File Rename | `workspace/willRenameFiles` | ✅ | Renames single top-level POU/namespace when file stem changes; updates references and USING directives for that namespace (IEC 61131-3 Ed.3, 6.1.2; 6.6.4; Tables 64-66) |
| Rename | `textDocument/rename` | ✅ | Symbol-aware; workspace edits; renames the declaring file when renaming the single primary POU whose identifier matches the file stem (IEC 61131-3 Ed.3, 6.1.2); the parts of the configuration files' names of variables (§6.4.1) |
| Semantic Tokens | `textDocument/semanticTokens` | ✅ | Full + range + delta; classified by symbol kind/modifiers |
| Semantic Tokens Refresh | `workspace/semanticTokens/refresh` | ✅ | Server requests refresh on config/profile changes (client-supported) |
| Folding Range | `textDocument/foldingRange` | ✅ | CST-based region folding |
| Selection Range | `textDocument/selectionRange` | ✅ | CST-based hierarchical selection ranges |
| Linked Editing | `textDocument/linkedEditingRange` | ✅ | Identifier-linked ranges in document (IEC 61131-3 Ed.3, 6.1 identifiers) |
| Document Link | `textDocument/documentLink` | ✅ | Links for `USING` directives and `trust-lsp.toml` path entries (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66) |
| Inlay Hints | `textDocument/inlayHint` | ✅ | Parameter-name hints for positional calls (IEC 61131-3 Ed.3, 6.6.1.2.2; Table 71) |
| Inline Values | `textDocument/inlineValue` | ✅ | Constant/enum references show initializer text; runtime values surfaced via debug control for locals/globals/retain when configured (IEC 61131-3 Ed.3, 6.5.1–6.5.2; Tables 13–14); running values of the active controller (§7.1.3) |
| Code Lens | `textDocument/codeLens` | ✅ | Reference count lenses for POU declarations |
| Call Hierarchy | `textDocument/prepareCallHierarchy` | ✅ | Incoming/outgoing call graph for POU declarations |
| Type Hierarchy | `textDocument/prepareTypeHierarchy` | ✅ | Class/FB/interface supertypes + subtypes (IEC 61131-3 Ed.3, 6.6.5) |
| Formatting | `textDocument/formatting` | ✅ | Indentation + spacing + alignment + wrapping (configurable) |
| Range/On-Type Formatting | `textDocument/rangeFormatting`, `textDocument/onTypeFormatting` | ✅ | Line-based formatting using document formatter |
| Configuration | `workspace/didChangeConfiguration` | ✅ | Settings stored (formatting/indexing); project config file is separate |
| Workspace Folders | `workspace/didChangeWorkspaceFolders` | ✅ | A folder added while the server runs is a project; a removed one is no project any more (§7.6) |
| Code Actions | `textDocument/codeAction` | ✅ | Quick fixes for unused symbols, missing END_* / RETURN, call style conversion, namespace disambiguation, implicit conversion, etc. |
| Execute Command | `workspace/executeCommand` | ✅ | `trust-lsp.moveNamespace` for namespace relocation across files (IEC 61131-3 Ed.3, 6.6.4; Tables 64-66); `trust-lsp.projectInfo` surfaces build flags, targets, and library dependency graph; the five Devices & Connections commands `trust-lsp.devicesView`, `trust-lsp.devicesAct`, `trust-lsp.devicesBrowse`, `trust-lsp.devicesSearch` and `trust-lsp.devicesClose` reach the panel engine (specification 25 §5.15) |

##### 7.1.1 Position Encoding and Line Boundaries

truST supports the mandatory LSP UTF-16 position encoding and advertises
`utf-16` in the initialize result. Incoming and outgoing positions, ranges,
text edits, and semantic-token starts and lengths count UTF-16 code units. A
supplementary-plane scalar therefore contributes two character units.

The line index recognizes all LSP 3.17 line endings: LF (`\n`), CRLF
(`\r\n`), and bare CR (`\r`). Each sequence advances exactly one line and its
terminator bytes are not addressable as positions. A character value beyond
the line length clamps to the line end, as required by the
[LSP 3.17 Position contract](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#position).

##### 7.1.2 Progressive Results and Interactive Latency

When a references or workspace-symbol request supplies a partial-result token,
truST sends each non-empty result chunk through `$/progress` using that exact
token. The final request response is empty after streaming so a client cannot
count the same locations or symbols twice. Without a partial-result token, the
complete result remains in the final response.

Runtime-assisted inline values are an optional interactive enhancement, not a
reason to block the editor. Their endpoint is the `[runtime] control_endpoint`
of `trust-lsp.toml`, else the editor's `runtime.controlEndpoint` setting, else
the runtime that a debug session of the document's workspace folder attached
to while that session lasts (`trust-lsp.attachedRuntime`, specification 25
§6.8), else the simulator that a launch started for the folder: the endpoint
and token that the language server named for that folder
(`trust-lsp.simulatorControl`, specification 25 §6.8) and keeps for the
session; the innermost folder when folders nest, and of two attach sessions
of one folder the later. The editor names only the attached endpoint. The
language server finds the runtime of the folder's project, the folder or its
`bundle` folder (specification 25 §6.7), as `trust-runtime ctl --project` does
(specification 11 §6.8.0a: `TRUST_CTL_TOKEN`, its endpoint file, the token it
publishes, or the control token of its `runtime.toml`) and sends that token
only when that runtime's endpoint is the attached one; otherwise it asks
without a token. No token crosses the
protocol, and a configured token never reaches the simulator or the attached
runtime (27 November 2026: an attach session showed no runtime values, since
the language server had no endpoint for it). Connect, read, and write operations against the
endpoint use a 250 ms I/O bound. An unavailable,
silent, or malformed endpoint produces no runtime-derived inline values and
returns within that bound; static inline values remain independently
available. This timeout behavior is tooling policy, not IEC program semantics.

The endpoint scheme is exactly `tcp://`, plus `unix://` on Unix platforms,
with a nonempty address/path after configuration-level trimming. Each
newline-delimited JSON request starts at ID 1 and increments monotonically,
uses `type = "debug.scopes"` or `type = "debug.variables"`, carries the exact
frame or variables reference in `params`, and includes `auth` only when a
nonblank configured token exists. An empty response, malformed JSON, missing
required response fields, `ok = false`, or absent result fails the current
runtime snapshot without exposing partial data.

The scopes result must contain one unambiguous, nonzero reference for each
advertised known scope. Known names are case-insensitive `locals`, `globals`,
`retain`, and `instances`; unknown scopes are ignored. Each requested
variables result must contain a valid array of string name/value pairs. Names
are trimmed, blank names are discarded, and duplicate names retain their first
value. A variable with members, a nonzero `variablesReference` such as a
function block instance whose value is its type's name (`TON`), has no value
of its own and shows none; its members are values. If any advertised locals/globals/retain scope cannot be fetched, the
entire runtime snapshot is rejected rather than mixing values from different
runtime observations.

Instance selection is deterministic. Owner hints are considered in caller
order, case-insensitively: an exact qualified `type#instance` prefix wins,
then an exact type name, then a unique unqualified base-name match. Ambiguous
base-name matches select nothing. If no hint selects and exactly one instance
exists, that instance is used; multiple unmatched instances are ignored.
Selected instance variables supplement locals, while explicit locals win on
duplicate names. Instance or optional-scope absence is not itself an error.
Authentication tokens and returned variable values are never written to
diagnostic or debug logs.

##### 7.1.3 Running Values

When the PLC runs, the active Structured Text editor shows values beside the
visible variables. Moving focus to Live Values keeps the last active source
monitored while it remains visible. Closing that source clears the annotations.
This applies to the Simulator launched with Start, a managed
runtime and a connected controller, including while a debugger is attached.
At a debugger stop or breakpoint the running annotations clear and only the
paused frame supplies inline values (§7.1.2). Continue resumes running values.
A late reply cannot restore values from a previous editor, program session or
execution state. Stop, disconnection and switching targets clear the old
values. The setting `trust.runtime.showInlineValues` controls running values.

The editor asks `trust-lsp.runTargets` for `runningValues` on its visible
lines, one request at a time, the next 250 ms after an answer. Rust resolves
the current session and its read authority. An online read uses the window's
matching connection. A launch uses only the simulator assigned to that
workspace folder (§7.1.2). A managed runtime uses its own authenticated link.
A debugger attached to the target does not prevent reading a running PLC.
A missing or mismatched session must never fall back to another controller.
Only the debug frame of the selected controller takes precedence when its
scan is held. A debugger focused or paused on a different controller cannot
supply or hide the selected controller's values. For a managed or connected
controller, Rust matches the attachment by its control endpoint. When there
is no matching attachment, the controller's authenticated read link still
supplies running values.

The language server chooses the variables and the paths by which the runtime
names them (specification 10 §11.1.2 and §11.1.3):

1. a global, a program's `VAR_GLOBAL` among them, and the global that a
   `VAR_EXTERNAL` names: the global's name, after the namespaces that hold its
   declaration;
2. a variable of a program that one program instance runs: `<instance>.<name>`,
   the instance that the configuration names or, in a project without a
   configuration, the program's own name;
3. nothing else: not a variable of a program that several instances run, nor
   one of a function block, a class, a function or a method, whose instance or
   call the source does not tell; not a temporary; not a constant, whose
   initial value the static inline values show (§7.1); not a variable that
   holds no single value, such as a structure, an array, a reference or an
   instance.

It reads them with one `variables.read` of at most 256 paths (specification 11
§6.8.1, "Reading variables") over that controller's link. Viewer access is sufficient. A
path that the running program does not hold as an elementary variable, as when
the source was changed after the program was downloaded, refuses the whole
request with the path's name: the language server reads again without that
path, at most eight times for one request, so the values of the variables that
the running program holds stay shown. The answer is `{ ok: true, connected:
false }` when the window is not connected to the target; else `{ ok: true,
connected: true, values }`, each value a `range` and its `text`, ` = ` and the
value; or `{ ok: true, connected: true, failure }`, the failed read's kind and
message as Live Values reports one (specification 25 §4.4), when the read got
no answer or was refused otherwise.

A value is shown as an IEC 61131-3 literal of the type that the source declares
(§6.3.3, Tables 5 to 9): `TRUE` or `FALSE`; an integer or a bit string in
decimal; a real number with its decimal point, or `NaN`, `Infinity` or
`-Infinity`; `T#1500ms` or `LT#…`; `D#2026-12-16`, `TOD#08:30:00.000`,
`DT#2026-12-16-08:30:00.000` or their long forms; a text in single quotes, a
double-byte text in double quotes, with their `$` combinations; and an
enumeration's value by its enumerator's name. A value whose JSON form does not
fit that type, because the running program declares the variable otherwise, is
not shown.

#### 7.2 Document Synchronization

- Incremental sync using `TextDocumentContentChangeEvent` ranges.
- Full-document replacement is supported when the change range is omitted.
- An incremental range whose start or end line is outside the current document,
  or whose start follows its end, is rejected without changing the last valid
  buffer. Because `didChange` is a notification, the server logs the reason and
  sends `window/showMessage` with a full-resynchronization recovery action
  instead of returning a request error.
- Range and on-type formatting use the same LF, CRLF, bare-CR, and UTF-16 line
  model as synchronization and navigation, and preserve the document's line
  ending in emitted edits.

##### 7.2.1 Document Close and Durable Project Truth

`textDocument/didClose` discards the server's unsaved buffer for the closed
URI. Closing a document never writes that buffer to disk and never treats its
contents as durable project state.

- When the URI resolves to a readable file that a project folder holds, the
  server reloads the file from disk, marks the document closed, and uses those
  bytes as project truth. The project folders are the own source folders and
  the library folders of each workspace folder's project (§7.6: `include_paths`
  or the root, `[[libraries]]`, `library_paths` and the resolved
  `[dependencies]`), compared where they resolve on disk.
- Any other document leaves the project index: a URI that is not a file URI, a
  file that cannot be read, and a file outside every project folder. A file
  opened from another folder belongs to the project only while it is open, as
  TypeScript's and Python's language servers treat a file outside their
  project, so that the closed project is the one `trust-lsp check` and the
  build see. Until 13 November 2026 such a file kept its declarations in the
  project until the server restarted, and a `PROGRAM Main` in it collided with
  the project's own `Main`. Only `didOpen` brings such a file back: a diagnostic
  pull (`textDocument/diagnostic`) for a document the server holds no text for
  reads it from disk only when a project folder holds it, and otherwise answers
  an empty report. VS Code pulls a closing document's diagnostics once more,
  sending that pull before `didClose`, and the server takes it after the close
  when the pull waits for the first index pass.
- Closing invalidates semantic, semantic-token, and diagnostic caches that
  could retain the discarded contents. Dependent files are recomputed against
  the reloaded or removed durable source. It also cancels semantic work started
  from the discarded buffer; cache writers verify that request generation while
  holding the cache lock, so a late result cannot repopulate an evicted cache.
- For push diagnostics, the server publishes an empty diagnostic list for the
  closed URI. A dependent file never receives an empty-success result merely
  because a document closed.
- When the close changed the project, because the document left it or its
  discarded buffer differed from the file, the server refreshes the
  diagnostics of the open documents: it asks a pull-diagnostic client to pull
  again (`workspace/diagnostic/refresh`) and publishes each open document's
  recomputed diagnostics to a push client. VS Code's client pulls another
  document's diagnostics again only when asked, so a diagnostic computed from
  the discarded state, such as a duplicate declaration of a file that left the
  project, would otherwise stay until that document's next edit.

This lifecycle is an LSP/project-state contract. It does not define IEC
program execution or an IEC 61131-3 deviation.

#### 7.3 Semantic Token Types

| Token Type | Usage |
|------------|-------|
| keyword | All ST keywords |
| type | Type names |
| variable | Variable names |
| property | Property names |
| method | Method names |
| function | Function names |
| parameter | Parameter names |
| number | Numeric literals |
| string | String literals |
| comment | Comments |
| operator | Operators |

#### 7.4 Semantic Token Modifiers

| Modifier | Usage |
|----------|-------|
| declaration | At declaration site |
| definition | At definition site |
| readonly | CONSTANT variables |
| static | VAR_STAT variables |
| modification | Write to variable |

#### 7.5 Formatting

- Indentation and token-based spacing normalization (operators/separators).
- VAR block `:` alignment across declarations.
- Assignment alignment for `:=` and `=>` within aligned blocks (range formatting expands to align pasted statement lists).
- Keyword casing (upper/lower/preserve), spacing style (spaced/compact), end keyword indentation (aligned/indented), and max line length are configurable; `vendor_profile` presets default indent width, spacing, and end keyword style for common IDEs.
- Block comment lines are left unchanged; line comments and pragma lines preserve inline spacing.
- String literal and pragma lines are excluded from assignment alignment and wrapping to preserve lexical content (IEC 61131-3 Ed.3, 6.1; Tables 4–7).
- Line endings are preserved (LF vs CRLF).
- Line-wrapping at commas honors `maxLineLength` and avoids comment/pragma/string lines (IEC 61131-3 Ed.3, 6.1; Tables 4–7).
- Range formatting expands to the nearest syntactic block (e.g., VAR blocks, IF/CASE loops, POU/method/property bodies) to avoid partial-block drift.
- VAR alignment respects manual grouping: blank lines or comment/pragma lines split alignment groups to preserve intentional spacing and comment anchors.
- Formatting config keys: `indentWidth`, `insertSpaces`, `keywordCase`, `spacingStyle`, `endKeywordStyle`, `alignVarDecls`, `alignAssignments`, `maxLineLength`.
- Vendor preset defaults (overrideable via config): `codesys`/`beckhoff`/`twincat`/`mitsubishi`/`gxworks3` use 4-space indents with spaced operators; `siemens` uses 2-space indents with compact operator spacing; all align `END_*` keywords by default.

#### 7.6 Project Configuration & Workspace Indexing

- **Projects.** A project config file is `trust-lsp.toml`, `.trust-lsp.toml`, or `trustlsp.toml`. The workspace
  folders are the folders that the client names when the server starts and those that it adds while the server runs
  (`workspace/didChangeWorkspaceFolders`). A folder that it removes is no project any more, nor is a project below it:
  their configurations go at once, and their files leave the analysis, but the open ones (§7.2.1) and those that a
  remaining project holds. The root of each workspace folder is a project, with the documented defaults when it holds
  no config file, and so is every folder below it that holds a config file, except a library folder that a project
  holds below its own folder and names: a `[[libraries]]` folder, a `library_paths` folder or a `[dependencies]`
  package that resolves. Such a folder is the project's library and no project of its own, though it holds a config
  file, as a package holds its manifest; its files follow the project's configuration, as an outside library's do
  (§7.6.4), and of its manifest only its package and its dependencies are read. A folder below it that holds a config
  file is a project of its own again, and a dependency that does not resolve leaves its folder a project (30 November
  2026: an example's `[dependencies]` package in a folder of its own became a project of its own, whose function
  blocks the check reported as unused although the example used them). A file belongs to the deepest project folder
  that holds it, so one workspace folder may hold any number of projects: a folder of examples, a repository, a user's
  folder of several PLC projects. A file outside every project folder belongs to the project whose library folder
  holds it (§7.6.4), and a file that no library folder holds either, a file opened from another folder, belongs while
  it is open (§7.2.1) to the root project of the first workspace folder.
- **Each project is analyzed on its own**, as each PLC project of a TwinCAT or CODESYS solution is compiled on its
  own: a file's names resolve among the files of its own project and of the project's library folders (below),
  never among another project's files (§10.2), and its configuration (`[diagnostics]`, `stdlib`, its library
  folders) is its own project's. A library folder's files that belong to a project nested below that folder are
  not the library's. Two projects that both declare `PROGRAM Main` do not collide, and completion, hover,
  references and rename in one project never reach another. A nested project's `vendor_profile` does not change
  the language rules, which follow the workspace folders' configurations (below).
- The server finds the projects when it indexes a workspace folder, and again when a config file is created, changed
  or deleted, and when the client adds or removes a workspace folder; a file it indexes or opens later is placed in
  its project before it is analyzed. A file watcher can miss a config file written at once into a new folder, or its
  removal, so the server also judges the folders of a document that opens, after the first index pass, with the
  configurations it holds and as the indexing judges them: up to a folder that the indexing skips or reaches through a
  symbolic link. When they hold a config file that no project has yet and that no project names as its library, or no
  longer hold the config file of the document's project, it indexes again, once for the documents that it judges while
  a pass waits; it loads no configuration for the judgement. A project folder made while the server runs therefore
  forms at the latest when one of its files opens after its config file was written (30 November 2026: the snippet
  test's folder stayed in the root project for 30 s when VS Code reported no event for its new `trust-lsp.toml`).
- A changed configuration takes effect at once. When the server indexes again after a config file changed, a
  document that is not open and that no project folder of the new configurations holds leaves the project, as a
  closed document outside every project folder does (§7.2.1): the files of a `[[libraries]]` entry, a
  `library_paths` folder or a dependency that the configuration no longer names. An open document stays while it is
  open. The open documents' diagnostics are then refreshed, so a name that only the removed library declared is
  reported, and it resolves again when the entry comes back. A file that the file watcher reports created or changed
  is indexed only when a project folder holds it, as the workspace indexing does, so a removed library's file that
  changes stays out. Until 27 November 2026 a removed library kept its
  declarations until the server restarted.
- `[project]` supports `include_paths` (the project's own source folders), `library_paths` (library folders, indexed like `[[libraries]]` entries named after their folder), `vendor_profile` (language rules + formatting presets), and `stdlib` selection.
- `vendor_profile` selects the language rules of the whole analysis (diagnostics, hover, completion, `trust-lsp check`), and the runtime build, the debugger and the runtime's web IDE take the same rules from the project's `vendor_profile`, with the conversion rules it selects (docs/specs/07-standard-functions.md section 2.10):
  - `iec`, `siemens`, `mitsubishi`, `gxworks3`, an empty name or none: IEC 61131-3 as truST reads it.
  - `codesys`, `beckhoff`, `twincat`: the IEC rules with CODESYS's departures, each recorded in `docs/IEC_DEVIATIONS.md`: function block members public by default (DEV-028), a function block's or program's body assigning its own inputs (DEV-029), a program reached by its name (`Program.member`, `Program.action()`, `Program();`, DEV-030), references dereferenced without `^` (DEV-031), a named actual without a value leaving the input unbound or discarding the output (DEV-032), a declared `STRING` length or array bound that names an initialized variable (DEV-033), `ON`, `NULL` and `SET` as names (DEV-034), a `VOID` function (DEV-043), a function block call's positional actuals that skip its outputs (DEV-044), a `STRING`'s element read as the `BYTE` at its offset (DEV-046), an interface declaring an inherited prototype again (DEV-047), a derived function block's variable named like a base's `VAR_TEMP` variable (DEV-063), and a derived function block's method overriding its base's by its name, without `OVERRIDE` (DEV-064). Its conversion rules depart as DEV-036 and DEV-045 record.
  - The editor, HMI authoring and project build resolve the same profile
    names. The selected language determines conversions (IEC 61131-3 §6.6.2.5.2,
    Tables 22–27). Selecting an export destination leaves that language intact.
  - A misspelled profile keeps the IEC rules in the editor and reports `C006`.
  - With several workspace folders the analysis follows the `vendor_profile` of the highest-priority folder's configuration (`[workspace] priority`).
  - Vendor extensions that change no valid IEC program are accepted under every profile: textual actions called by name, `REF=`, the `REFERENCE TO` spelling, `THIS^` and `SUPER^` (specification 04), `EnumType.Member`, enum-typed subscripts, `RETAIN PERSISTENT` and `TYPE … EXTENDS` on structures.
- `stdlib` profiles: `full` (default), `iec` (IEC standard functions/FBs only; Tables 22–36, 43–46), `none` (no standard library completions/hover), or an explicit allow-list array.
- When `vendor_profile` is set and no explicit stdlib allow-list/profile is provided, the server defaults to the IEC profile for completions/hover.
- `[[libraries]]` entries include `name`, `path`, and optional `version` for external library indexing.
- `[native]` (a library's): `crate = "<folder>"` names the folder, relative to the library's root, of the Cargo crate that holds the library's code (specification 52 RC-20, specification 48 RU-90). The build reads it for each library that the project selects; a project's own crate is its `rust/` folder (specification 48 RU-06).
- `[dependencies]` supports local and git package references:
  - local: `Name = "path"` or `Name = { path = "...", version? = "..." }`
  - git: `Name = { git = "<url-or-local-repo>", rev? = "...", tag? = "...", branch? = "...", version? = "..." }`
- Intended usage split:
  - `[dependencies]` is for reusable truST ST packages that participate in source resolution, `trust-runtime build`, and `trust-dev test --project`.
  - `[[libraries]]` is for external/indexed library trees, stub packs, and attached vendor docs used for compatibility/indexing.
- Dependency pinning/lock behavior:
  - `rev`/`tag`/`branch` pin git dependencies explicitly.
  - `build.dependencies_locked = true` requires explicit pinning or a matching lock entry.
  - Resolver snapshots pinned sources to `build.dependency_lockfile` (default `trust-lsp.lock`) for reproducible resolution.
  - `build.dependencies_offline = true` disables clone/fetch and resolves from local cache + lock only.
- Basic supply-chain trust policy is configurable via `[dependency_policy]`:
  - `allowed_git_hosts = ["example.com"]` allow-list (empty = any host).
  - `allow_http` (default false), `allow_ssh` (default false).

##### Dependency graph, trust, and lock integrity

Dependency identity is nonblank, trimmed, and case-insensitive throughout the
complete transitive graph. Declaration order does not affect resolution or
diagnostics. A manifest entry sets exactly one nonblank source: a path string
or `path` table entry, or a nonblank `git` URL. Path entries cannot carry git
selectors. Git entries may carry at most one nonblank `rev`, `tag`, or
`branch`. Optional versions are trimmed, nonblank exact package-version
constraints; truST does not silently coerce version syntax.

Local paths resolve relative to the manifest that owns the entry and are
canonicalized before identity comparison, lock recording, or indexing. The
resolved target must be a readable directory. A missing dependency manifest
is permitted for a source-only package and yields an unspecified version; a
present unreadable or malformed manifest is `L001` and the invalid package is
not exposed as a resolved library.

Resolution is transitive and deterministic. Each canonical
case-insensitive dependency identity resolves to exactly one canonical source
and one compatible version requirement. A second declaration for the same
identity with another source is `L003`. The build names both folders, even when
one dependency selects the other. A conflicting required/resolved version
is `L002`. Self-dependencies and longer cycles are `L004`, with the cycle path
reported. A cycle, conflict, malformed entry, missing source, or invalid
manifest never produces a partially authoritative library entry for the
affected identity. Independent valid graph components remain available and
retain their own diagnostics.

`trust-lsp.lock` schema version `1` records every resolved dependency in
case-insensitive deterministic name order. Path entries record the canonical
path. Git entries record the exact URL and full resolved commit. Locked mode
requires a matching entry for every unpinned source, including local path
identity; a missing entry, unsupported lock version, source-kind mismatch,
canonical-path mismatch, URL mismatch, malformed lock, or empty revision is
`L006` and blocks that dependency. Explicit git pins must resolve to the same
commit as a matching locked entry when locked mode is enabled.

Unlocked resolution writes a new lock only after the entire graph resolves
without issues. Publication is atomic: create parent directories, write and
flush a sibling temporary file, then replace the destination. A failed encode,
write, flush, or rename preserves the previous lock byte-for-byte and emits
`L006`. Locked and offline resolution never rewrites the lock. A custom
`build.dependency_lockfile` path is resolved relative to the project root.

Offline mode performs no clone, fetch, checkout that changes the cached
worktree, or other network access. It requires the named cache plus a matching
full commit from the lock or explicit revision and reports `L007` when the
source or revision is unavailable. Normal online mode may populate or refresh
the deterministic `.trust-lsp/deps/git/<sanitized-name>-<url-hash>` cache.
Cache directory names are stable across processes and do not contain path
separators or credentials.

Local paths and `file://` git URLs are local sources. HTTPS is enabled by
default. Plain HTTP and SSH/SCP syntax require their explicit policy flags.
When `allowed_git_hosts` is nonempty, host comparison is
case-insensitive and accepts the exact host or its subdomains only; suffix
lookalikes are rejected. User information and ports do not change the host
identity, bracketed IPv6 hosts are parsed as one host, credentials are never
copied into diagnostics or cache names, and unknown URL schemes are `L005`.
Trust rejection happens before clone, fetch, cache creation, or lock mutation.

The stable resolver codes are:

- `L001`: missing/unreadable source, manifest, or source operation;
- `L002`: package-version mismatch;
- `L003`: conflicting source declarations for one dependency identity;
- `L004`: dependency cycle;
- `L005`: malformed dependency entry or rejected source policy;
- `L006`: lock schema, identity, content, or publication failure; and
- `L007`: offline cache or revision unavailable.

- `[[libraries]]` can declare `dependencies` (array of `{ name, version? }`) to model library graphs; missing dependencies or version mismatches are reported as config diagnostics.
- Library/dependency graphs report missing references (L001), version mismatches (L002), conflicting declarations (L003), and dependency cycles (L004).
- Library files are API surface for the unused-symbol warnings (specification 28 §1). A project's library folders are its `[[libraries]]` folders, its `[project] library_paths`, and its resolved `[dependencies]` packages, transitive ones included; its own source folders are its `include_paths`, or its root when none are set. For each file, the deepest folder that holds it among the project's own source folders and its library folders decides. When that folder is a library folder, the file is library surface: it never receives W001, W002, or W009, in the editor and in `trust-lsp check` alike, while every other diagnostic stays on. A library file outside the workspace folder follows the project whose library it is (§7.6.4). An own source folder wins over an equally deep library folder, so a library entry equal to an own source folder (`[[libraries]] path = "."` in a project without `include_paths`, or a library at an include path) exempts nothing. A library folder that holds the project, as `Plant = { path = "../.." }` holds a Plant example, exempts the library's other files but not the project's own. Folders and files are compared component by component after resolving symbolic links, junctions, and short names, a missing file or folder through its deepest existing folder, so every spelling of one folder is the same folder. No library entry is refused for where its folder lies. A library that is a project of its own, a folder that holds a config file and that no project holding it names (a library beside the projects that use it), is judged in its own project, where its files are that project's own sources and every warning is on; a library folder that the project holding it names is that project's library (§7.6).
- `[[libraries]]` can declare `docs` (array of markdown files) to attach vendor library documentation to hover/completion. Each file uses `# SymbolName` headings followed by doc text.
- `[workspace]` controls multi-root federation: `priority` orders root results for workspace symbol search, and `visibility` (`public`, `private`, `hidden`) filters which roots participate when querying (private roots only appear for non-empty queries) (tooling behavior, non-IEC).
- `[build]` exposes project compile flags (`flags`), `defines`, and optional `target`/`profile` defaults. `debug` (a Boolean, `true` when absent) chooses the native program image that `trust-runtime build --target` compiles: `false` builds a release image without debug hooks (specification 44 §13.2); `profile` does not choose the image. The language server reads no other meaning into `debug`. `embed_source` (a Boolean) decides whether that image holds the text of the project's sources (specification 44 §5.3): absent, an image for a computer holds it and an image for a chip does not; the language server reads no meaning into it.
- `[signing]` `key` names the file of the project's signing key, relative to the project folder, that the tools sign the project's program images with: an Ed25519 key in PKCS#8 PEM, alone or with an SLH-DSA-SHA2-128s key in PKCS#8 PEM, with which they sign with both (specification 44 §5.11); the file must exist. Without it they sign with the user's own key in truST's configuration folder (specification 44 §5.11). The language server reads no meaning into `[signing]`.
- `[[targets]]` describes target profiles (`name`, `profile`, `flags`, `defines`) surfaced to LSP clients for toolchain selection.
- `[indexing]` budgets (`max_files`, `max_ms`) bound large workspace indexing.
- `[indexing]` cache options: `cache` (default true) enables persistent index caching across sessions; `cache_dir` overrides the cache location. Cache reuse checks file metadata and stored content hashes.
- `[indexing]` memory budget controls: `memory_budget_mb` caps closed-document index memory (MB) and `evict_to_percent` defines the LRU eviction target; evicted documents are reloaded on demand when accessed.
- `[indexing]` adaptive throttling: `throttle_idle_ms`, `throttle_active_ms`, `throttle_max_ms`, and `throttle_active_window_ms` pace background indexing based on recent editor activity and observed per-file work.
- `[runtime]` supports `control_endpoint` and optional `control_auth_token` for debug-assisted inline values; a repository `control_endpoint` is contacted only with the repository `control_auth_token` (never the editor's token), and the editor's `controlAuthToken` setting is sent only to the editor's own `controlEndpoint` setting. Without either endpoint, inline values reach the simulator of the document's workspace folder (§7.1.2), so a project names no endpoint for a debug session.
- `[diagnostics]` toggles warning categories (`warn_unused`, `warn_unreachable`, `warn_missing_else`, `warn_implicit_conversion`, `warn_shadowed`, `warn_deprecated`, `warn_complexity`, `warn_nondeterminism`, `warn_numeric_hazards`) for vendor-dialect alignment (IEC 61131-3 Ed.3 §6.4.2; §7.3.3.3.3). Cyclomatic complexity warnings (W008) use a default threshold of 15; unused warnings (W001/W002/W009) cover variables, parameters, and top-level POUs; numeric hazard warnings (W013/W014) cover floating-point equality and literal zero divisors.
- `[diagnostics].rule_pack` presets safety-focused defaults (e.g., `iec-safety`, `siemens-safety`, `codesys-safety`, `beckhoff-safety`, `twincat-safety`, `mitsubishi-safety`, `gxworks3-safety`); explicit `warn_*` keys override pack defaults. `[diagnostics].severity_overrides` can promote specific warning codes to error severity (W004 missing ELSE per IEC 61131-3 Ed.3 §7.3.3.3.3; W005 implicit conversion per §6.4.2; W010 TIME/DATE nondeterminism per §6.4.2; W011 direct variables per §6.5.5; W014 literal division/modulo by zero guard).
- `[diagnostics].external_paths` lists JSON diagnostics payloads from external linters (optional per-diagnostic fix data yields quick-fix actions).
- Vendor diagnostic defaults: `siemens` disables Missing ELSE (W004) and implicit conversion (W005); `codesys`, `beckhoff`, `twincat`, `mitsubishi`, and `gxworks3` keep all warning categories enabled unless overridden in `[diagnostics]`.
- `[telemetry]` (opt-in) records aggregated feature usage + latency to JSONL (`enabled`, `path`, `flush_every`); payloads include event names and durations only (tooling behavior, non-IEC).
- Indexing progress is reported via `window/workDoneProgress` when supported by the client.
- Workspace indexing runs in the background; adaptive throttling yields between files to keep interactive edits responsive (tooling behavior, non-IEC).
- Stdlib selection currently filters standard function/FB docs and completions (IEC 61131-3 Ed.3, Tables 22–36, 43–46).

##### Configuration normalization and bounded values

Configuration diagnostics use a stable `C` namespace:

- `C001`: the selected configuration file cannot be read or parsed;
- `C002`: an unknown standard-library profile fell back to `full`;
- `C003`: a configured numeric bound was outside its documented domain, or
  the throttle tuple was incoherent, and normalization fell back to a safe
  documented value or tuple;
- `C004`: an unknown workspace visibility fell back to `public`;
- `C005`: a diagnostic severity override has a blank code or unknown severity and was ignored; and
- `C006`: the `vendor_profile` is not one of `beckhoff`, `codesys`, `gxworks3`, `iec`,
  `mitsubishi`, `siemens` or `twincat`. The server keeps its defaults for it, while the
  tools that run the project (`trust-runtime`, `trust-dev test`, debug sessions,
  `trust-harness --project`) refuse it because it selects the conversion rules
  (docs/specs/07-standard-functions.md section 2.10).

Configuration filename precedence is `trust-lsp.toml`, then
`.trust-lsp.toml`, then `trustlsp.toml`. An absent file produces the documented
defaults. A present unreadable or malformed file is not partially applied:
the server retains the selected config path, uses the complete safe default
model, and reports the parse/read failure through the configuration diagnostic
surface.

Every textual scalar is trimmed. Empty optional strings become absent.
Path lists discard empty entries, resolve relative entries against the project
root, preserve absolute entries, and deduplicate canonical identities while
retaining first-declaration order. The same normalization applies to include,
library, documentation, external-diagnostic, cache, telemetry, and lock paths.
`indexing_roots` uses explicit include roots instead of the workspace root,
then adds resolved libraries once; without includes it uses the workspace root.

The standard-library profiles are canonical lowercase `full`, `iec`, and
`none`. An explicit allow list is trimmed, removes blank entries, and
deduplicates names case-insensitively in first-declaration order. `none`
produces an explicit empty allow list. An unknown named profile uses `full`
and emits a configuration diagnostic rather than silently disabling symbols.
When no explicit selection exists, the vendor fallback described above is
applied by the feature filter.

Indexing optional budgets, memory budgets, and telemetry `flush_every` are
positive when present. Invalid zero values use their documented defaults or
become unbounded as appropriate and emit a configuration diagnostic.
`evict_to_percent` is normalized to `1..=100`. Throttle delays satisfy
`idle <= active <= max`; the activity window is positive. Invalid
relations use the corresponding default tuple atomically so one bad field
cannot create an incoherent mix. An out-of-range eviction percentage or an
incoherent throttle tuple emits `C003` so this replacement is visible to the
user. Disabling the cache makes
`index_cache_dir()` return none even when a path is configured.

Workspace visibility is case-insensitive `public`, `private`, or `hidden`;
unknown text falls back to `public` with a configuration diagnostic. Private
roots answer only nonempty queries and hidden roots answer none. Target names
are nonblank and case-insensitively unique. Build target/profile, target
profile, flags, and defines are trimmed; blank values are removed and list
values deduplicated in first-declaration order.

Diagnostic rule-pack names and override codes are normalized
case-insensitively. Safety packs establish their complete baseline first,
vendor-specific pack adjustments apply next, and explicit `warn_*` booleans
and severity overrides apply last. Override aliases are `error|err`,
`warning|warn`, `info|information`, and `hint`. Blank codes or unknown
severities are ignored with a configuration diagnostic; accepted codes are
stored uppercase, with exactly one severity stored per normalized code. When
multiple raw override keys normalize to the same code, entries within the
alias and trimmed-canonical groups are applied in raw-key lexical order, and
the trimmed canonical uppercase group is applied after all aliases.
Consequently, the lexical-last alias wins an alias-only collision, while a
trimmed canonical uppercase key always wins when one is present. This is a
truST LSP configuration rule and does not change IEC program semantics.

Telemetry is disabled by default. Enabling it without a path selects
`.trust-lsp/telemetry.jsonl`; an explicit path is retained even while disabled
so later enablement is stable. Runtime control endpoint and token values are
trimmed, with blank values treated as absent. Configuration orientation and
debug output expose only whether a token exists, never its value.

##### 7.6.1 Workspace coordination and helper projections

The first-index-pass signal is a one-way latch. A waiter that subscribes before
completion remains blocked until the pass is marked complete or the bounded
deadlock timeout expires. Marking completion is idempotent, and a waiter that
subscribes after completion returns immediately.

Background workspace requests acquire the configured background permit before
their work begins, so the default single-permit lane serializes them. Closing
the limiter disables admission blocking rather than preventing the already
supported background operation from running.

Library documentation is cached by workspace configuration. Repeated reads
under an unchanged configuration reuse the same parsed map. Reapplying
workspace configuration invalidates the entry and the next read observes the
current documentation contents.

The command wrapper and its `ServerContext` implementation project identical
`projectInfo` results for the same workspace state. IDE source helpers preserve
the following deterministic projections used by commands and refactors:

- a variable declaration's declared type is the trimmed text after `:` and
  before an initializer or terminator, including aggregate type text;
- exact symbol ranges resolve to their owning variable declaration and carry
  that declared type;
- source text selected by a valid range is trimmed; and
- extending a range to its line end preserves its start and includes the
  trailing LF or CRLF when one is present.

These are truST tooling contracts. They do not add IEC language semantics.

##### 7.6.2 UTF-16 text positions and incremental changes

Document positions use zero-based lines and UTF-16 code-unit columns, as
required by the LSP default position encoding. The line index recognizes LF,
CRLF, and lone CR as line terminators, excludes terminator bytes from line
text, and represents a trailing terminator with a final empty line. An offset
inside a multi-byte scalar moves to that scalar's start. An offset inside any
line terminator maps to the preceding line end; an offset beyond the document
maps to end-of-file. Supplementary Unicode scalars count as two UTF-16 units.

Position-to-offset conversion rejects a line outside the document. A column
inside a supplementary scalar selects the scalar's start, and a column beyond
the line defaults to the line end, matching the LSP position rule. Conversions
at every scalar boundary and at end-of-file round-trip. UTF-16 length
calculation clamps byte inputs to scalar boundaries and returns zero for an
empty or reversed interval.

Incremental changes are applied in declaration order, and each range is
interpreted against the text produced by all preceding changes. A range-less
change replaces the complete document and can be followed by another
incremental change. Insertion, deletion, single-line replacement, and
multi-line replacement preserve all untouched bytes and line-ending style.
An out-of-range start or end line and a start after the normalized end fail
closed with a stable typed error. The caller receives no partially updated
document when any change in a batch is invalid.

This is the LSP text synchronization contract. It does not alter IEC source
semantics.

##### 7.6.3 Persisted and external-input integrity

The persistent index cache is an optimization, never semantic authority.
`index.json` has an explicit schema version. An absent, unreadable, malformed,
or unsupported-version file loads as an empty current-version cache. A cache
hit requires the current file to exist, be readable UTF-8, and match the
recorded size, modification time, and content hash; metadata equality alone is
insufficient. Updating unchanged content refreshes its disk signature without
duplicating the entry. Removal and retention operate on normalized path
identities. Saving publishes one complete JSON document and must not destroy a
previous valid cache if serialization or replacement fails. Cache failure may
cost performance but cannot change diagnostics, symbols, or language results.

Library documentation files use CommonMark-style ATX headings (`#` through
`######`, with required whitespace) as symbol boundaries. Heading text is
trimmed and indexed case-insensitively; prose before the first valid heading,
blank headings, and headings with an empty body do not create entries. Body
line order and paragraph breaks are preserved with surrounding blank space
trimmed. A later declaration of the same symbol replaces the earlier one,
including declarations from later configured files. Missing, unreadable, or
non-UTF-8 documentation files contribute no entries and do not erase entries
already read from other files. Lookup is ASCII-case-insensitive.

Library graph identities and dependency references are ASCII-case-insensitive
after configuration normalization. Graph node order follows configuration
order. An absent dependency emits `L001`; an explicit version requirement with
no exact configured match emits `L002`; conflicting declarations of one
library identity emit one deterministic `L003`; and each distinct dependency
cycle, including a self-cycle, emits one deterministic canonical `L004`.
Unversioned requirements accept any configured version. Duplicate dependency
edges and duplicate declarations do not duplicate issues. Issue ordering is
stable: conflicts, missing/version issues in configuration order, then
canonical cycles.

Each configured external-diagnostics JSON file is one atomic input document.
It is either a top-level list or an object with a `diagnostics` list. An
unreadable, malformed, or schema-invalid document contributes nothing rather
than partially applying entries. Each entry must select a target using `uri`
when present, otherwise a path resolved against the project root; invalid URIs
and entries for another document are ignored. LSP ranges are zero-based and
preserved exactly. String severity values are trimmed before
ASCII-case-insensitive matching and accept
`error|warning|info|information|hint`. Numeric severity values accept LSP
values `1..=4`. An absent or invalid severity defaults to warning. Source
defaults to `external`. String codes remain strings. Optional fix data
preserves its title, replacement text, and optional replacement range. File and
entry declaration order determine diagnostic order.

Telemetry is disabled unless explicitly opted in and records only aggregate
event identities and duration statistics. The event vocabulary is stable and
contains no source text, URI, workspace path, symbol, diagnostic message,
runtime endpoint, authentication token, or user identifier. Durations are
whole milliseconds, clamped to `u64`, with saturating count and total and exact
minimum/maximum. Events aggregate by identity until the positive flush
threshold is reached or an explicit flush, disable, sink-path change, or
threshold change occurs. Each successful flush appends exactly one JSONL
record and clears the aggregate. Empty flushes do not create records. A failed
open, directory creation, or write retains the aggregate for retry rather than
silently discarding it. Switching or disabling a sink first attempts to flush
the old aggregate; a failed flush remains observable and must not be replaced
as though publication succeeded.

These cache, documentation, graph, external-diagnostic, and telemetry rules
are truST product contracts outside IEC 61131-3. They do not define PLC
language semantics.

##### 7.6.4 Server-state lifecycle and cache contract

A newly constructed server state has no documents, workspace folders, workspace
configurations, library-document entries, semantic tokens, diagnostics, or
call-hierarchy results. Client capability flags are false, configuration is
JSON `null`, activity age is the never-recorded sentinel, and the document and
semantic-request generations begin at one. `Default` and `new` establish the
same state. A `Document` records UTF-8 content size in bytes, not Unicode scalar
count.

Workspace folders and client configuration are stored as owned snapshots;
mutating a returned value cannot alter server state. Capability flags are
independent. Pull diagnostics are selected only when the client supports both
pull diagnostics and diagnostic refresh. Workspace configuration has one entry
per root, with replacement on the same root. The primary configuration is the
highest numeric workspace priority. URI lookup chooses the deepest root that
holds the document's path as the client names it, compared component by
component without resolving links, regardless of primary priority, and returns
no configuration outside all registered roots.

Diagnostics extend that lookup to a project's library files outside every
registered root, as a dependency outside the project folder is (the OSCAT
examples' `OscatOop = { path = "../../../../libraries/oscat/oop" }`): a source
file outside all registered roots that lies in a library folder of a
registered project is diagnosed under that project's configuration, with its
`[diagnostics]` settings, severity overrides, external diagnostics and the
library-surface rule of §7.6. The folders and the file are compared as §7.6
compares them, after resolving links. When library folders of several
projects hold the file, the deepest folder decides, then the higher
`[workspace] priority`, then the root URI that sorts first. Every other lookup
still returns no configuration for such a file. Each project's own and library
folders are resolved once, when its configuration is set; a document is
resolved only for a project with library folders and for a file outside every
registered root.

Document state follows these fail-closed rules:

- opening creates or promotes one tracked open document and updates the semantic
  project under the URI's source identity;
- indexing never overwrites an open editor buffer, and re-indexing identical
  closed content is a no-op;
- updating an unknown or non-open document is a no-op and must not create an
  untracked semantic-project source;
- closing an unknown document and removing an unknown document are no-ops;
- URI, file-ID, and document lookups remain bidirectionally consistent for
  tracked documents; and
- configuration-scoped file-ID projection includes path sources under that
  configuration's indexing roots and excludes sources outside them.

Disk deletion and indexing share one source-membership contract (tooling behavior,
not a change to IEC 61131-3 Ed.3 §6.5.2.2 duplicate-declaration rules):

- watcher subscriptions include directory deletions, not only ST/configuration
  filenames; a deleted directory removes its indexed descendant sources, including sources
  whose closed document text was evicted from memory; eviction drops cached text
  but retains the registered URI and stable file identity until membership is
  removed. Deletion uses that identity even when the path or its symlink alias
  no longer exists or has changed target. Directory removal matches registered
  URI descendants as well as canonical source descendants; sibling sources are
  unaffected;
- a workspace reindex reconciles sources proven missing on disk even when the
  collected file list is empty or the indexing budget truncates the pass; absence
  from that collected list alone is not evidence of deletion;
- a reindex preserves open unsaved buffers and sources whose disk state cannot
  be determined, and never replaces an open buffer with cached disk contents;
- document and semantic-project membership transitions commit together under a
  consistent lock order; a close racing deletion cannot leave an orphan source;
- a disk indexing result cannot reintroduce a file already deleted before that
  result commits. Reusing a POU name in a new scaffold after deleting its old
  project therefore does not import the deleted declaration.

Every committed project-text mutation advances the document generation once
and clears both call-hierarchy caches. No-op lifecycle notifications do neither.
Call-hierarchy reads return owned snapshots, so caller mutation cannot alter a
cached response.

Semantic request tickets are monotonically increasing generations. Starting or
explicitly cancelling a request invalidates every older ticket. A cancelled
ticket cannot insert or replace semantic-token or diagnostic cache state.
Accepted semantic-token writes receive a new result ID and replace the URI's
token snapshot. Diagnostic writes reuse a result ID only when both content and
diagnostic hashes match; a change to either hash creates a new result ID.

Editor activity changes the never-recorded sentinel to a nonnegative elapsed
age. The database callback holds a read view of the same project whose sources
are managed by document lifecycle operations. These state-management rules are
truST tooling behavior and do not alter IEC 61131-3 language semantics.

---

#### 7.7 Command-line check (`trust-lsp check`)

`trust-lsp check [--project DIR] [--format text|json] [--file PATH]... [--deny-warnings]`
runs without an LSP client. It loads `DIR` as a workspace folder exactly as
`initialize`/`initialized` do (`ProjectConfig::load`, `index_workspace`) and reports, per
indexed file, the result of the same `collect_diagnostics_with_ticket` path that answers
`textDocument/diagnostic`, and for the project's configuration file (`trust-lsp.toml`) the
diagnostics the editor shows for it (`L001`–`L007` and the configuration warnings), so CI
output and editor diagnostics agree; a broken library or dependency configuration fails the
check. `--file` narrows the report to the named source files. Text output is
`path:line:column: severity[code]: message` (one-based; columns in UTF-16 code units as in
LSP), sorted by path and position, with a summary on stderr. `path` is relative to `DIR`
and written as the platform writes paths (`src\Main.st` on Windows). JSON output is one
object: `version`, `project`, `files` (the source files checked), `errors`, `warnings`, `diagnostics[]` (`path`,
`line`, `column`, `endLine`, `endColumn`, `severity`, `code`, `message`). A `--file` that
is not one of the project's indexed source files, or a project without source files, is a
usage error: nothing is checked and the command names the file or directory. Exit status
`0` without errors, `1` with errors (or warnings under `--deny-warnings`), `2` on usage or
I/O errors.

#### 7.8 Command-line project command (`trust-lsp command`)

`trust-lsp command <command> [--project DIR]` runs one project command without an LSP
client, for a tool that needs the same project knowledge or makes the same project edit as
the editor does (Control Studio's loop setup and Keep in project, Specification 35 §0.1a,
B1 and B6.5). It reads the command's one
argument as a JSON object from standard input, loads `DIR` (default: the current folder)
exactly as `trust-lsp check` does (7.7), answers the argument through the same handler that
answers `workspace/executeCommand`, and writes that handler's JSON answer to standard
output as one line. The project is read from disk: the argument's `open` texts are refused,
because no editor is attached. The answer is the editor's own: edits are returned, never
applied, so the caller writes them. The commands it runs are those that only read the
project and answer facts or an edit: `trust-lsp.hmiBindings` (the compiled project's
control catalog and process image), `trust-lsp.controlKeepParameters` and
`trust-lsp.hmiEquipment`; another command is a usage error. Exit status `0` when the handler answered (an answer
with `ok: false` included), `2` on a usage error, an unreadable argument or an I/O error,
with the reason on standard error.

#### 7.9 Shutdown and Exit

`exit` ends the language server's process at once, with exit status `0` when `shutdown`
came before it and `1` otherwise (LSP 3.17, "Shutdown Request" and "Exit Notification").
The process waits neither for its standard input to close nor for analysis that is still
running, so a client that keeps the pipe open after `exit` still sees the server end.
(21 November 2026: the server kept running after `exit` for as long as its client kept
the pipe open: tower-lsp's server stops at the next message or at the end of its input.)

#### 7.10 Server Log

The language server logs to standard error, which an editor shows as the server's output:
its own events at `INFO` (`WARN` for `trust-lsp check` and `trust-lsp command`), and
Salsa's query events at `WARN` unless `RUST_LOG` names `salsa`. `RUST_LOG` adds
directives as tracing's `EnvFilter` reads them. A line that cannot be written, as when the
editor has closed the pipe, is dropped, and the server goes on. The server never logs the
messages it receives or sends (specification 43, AT-08). (21 November 2026: Salsa logged each query it
executed at `INFO`, about 5,600 lines for ten edited documents.)

### 8. Runtime & Debugger

The workspace includes a runtime and debug adapter used for executing and testing ST programs.
The authoritative specifications for these components are:

- `docs/specs/10-runtime-semantics.md`

#### 8.1 Runtime

- Runtime execution is defined by the ST runtime specification, including task scheduling,
  process image semantics, retain behavior, and fault handling.
- Production runtimes are started via the CLI using the project folder (runtime bundle format)
  format (`trust-runtime` or `trust-runtime run --project`). `trust-runtime build` writes the
  project's program image `program.tpi` (specification 44).

#### 8.2 Debugger

- Debug adapter behavior follows DAP and the ST debugger specification.
- Breakpoints and stepping are statement-based and use source locations from the compiler.

---

### 9. Error Handling

#### 9.1 Error Categories

```rust
enum DiagnosticSeverity {
    Error,      // Prevents compilation
    Warning,    // Potential issue
    Info,       // Informational
    Hint,       // Style suggestion
}

struct Diagnostic {
    range: TextRange,
    severity: DiagnosticSeverity,
    code: DiagnosticCode,
    message: String,
    related: Vec<RelatedInfo>,
}
```

#### 9.2 Error Codes

| Code | Category | Description |
|------|----------|-------------|
| E001 | Syntax | Unexpected token |
| E002 | Syntax | Missing token |
| E003 | Syntax | Unclosed block |
| E101 | Name | Undefined variable |
| E102 | Name | Duplicate declaration |
| E103 | Name | Cannot resolve type |
| E201 | Type | Type mismatch |
| E202 | Type | Invalid operation |
| E203 | Type | Incompatible assignment |
| E208 | Type | Interface conformance |
| W001 | Warning | Unused variable |
| W002 | Warning | Unused parameter |
| W003 | Warning | Unreachable code |
| W005 | Warning | Implicit conversion |

---

### 10. Performance Requirements

#### 10.1 Latency Targets

| Operation | Target | Maximum |
|-----------|--------|---------|
| Keystroke response | < 16ms | 50ms |
| Completion list | < 50ms | 200ms |
| Go to definition | < 20ms | 100ms |
| Find references | < 100ms | 500ms |
| Full file diagnostics | < 200ms | 1000ms |

#### 10.2 Memory Targets

| Metric | Target |
|--------|--------|
| Per-file overhead | < 10x source size |
| Idle memory | < 100MB |
| Large project (100 files) | < 500MB |

**What one file's analysis holds.** A file's analysis holds its own declarations and the declarations of the
project's other files that it names, with the declarations those need in turn, never a copy of the whole project: a
file's memory grows with what it uses, not with the size of its project.

- A declaration at the top of a file or directly inside a namespace is imported when the file writes its name, or a
  name the declaration makes visible everywhere: an enumeration's values, and the global variables and constants of
  a configuration or resource. Every namespace is imported, so that `USING` and qualified names find it.
- An imported declaration brings the declarations that it names outside its statement bodies (the types of its
  members, its bases and its interfaces), and those bring theirs in turn.
- Completion, the learner's suggestions and rename's conflict check read every declaration of the project for each
  request (§6.1.2, §6.4.1).
- Whether a `VAR_CONFIG` entry completes a variable's incomplete address (specification 03 §5) is answered for the
  whole project, since the file of a function block names neither the program nor the configuration. The answer keeps
  which variables are completed, not the declarations on the way to them. So it is an answer for a declaration, not
  for each instance of it: the build alone reports an instance without an entry whose declaration has one for
  another instance, a structure's component, an instance in `VAR_STAT` and one of a library's block.

Two files that declare the same name are reported where the name is declared or used; a file that neither declares
nor uses the name does not report it.

**Projects of the analysis.** The analysis groups the files into projects. A file belongs to one project and is
analyzed among the files of its own project and of that project's libraries and dependencies, never among another
project's files: another project's declarations neither resolve, collide, complete nor rename in it, and the
project-wide parts of the analysis (types, constants, the unit index and the owners of globals) are each project's
own. A library that is a project of its own (§7.6) is judged in its own project, which does not see the projects
that use it. The library's own project
collects the declarations of the library's files once, and every project that uses the library reads them from
there, so a library's memory does not grow with the number of projects that use it; a library that can reach a
project using it, as mutual libraries can, is collected in that project too. The server forms the projects (§7.6);
until it does, every file belongs to one project.

#### 10.3 Optimization Strategies

1. **Incremental parsing** - Salsa invalidation on changed files (file-level granularity)
2. **Cross-file dependency tracking** - Salsa queries recompute only affected dependents
3. **Indexing budgets** - `max_files` / `max_ms` limits for large workspaces
4. **Expression-level type cache** - Cache `type_of` results by expression hash + scope, invalidated when symbol tables change
5. **Adaptive background indexing** - Per-file throttling based on recent editor activity and observed indexing cost
6. **Memory budgets** - Closed-document eviction with on-demand reload when over memory budget
7. **Progress reporting** - Work-done progress notifications during indexing
8. **Request prioritization** - Background workspace scans (`workspace/symbol`, `workspace/diagnostic`, cross-file references) are concurrency-limited to keep interactive requests responsive

---

### 11. Testing Strategy

#### 11.1 Test Categories

##### 11.1.1 Unit Tests

- Lexer token output
- Parser tree structure
- Type checker rules
- Symbol resolution

##### 11.1.2 Integration Tests

- Full file parsing
- Cross-file references
- LSP protocol compliance + golden handler responses
- Neovim and Zed editor smoke gates MUST verify that every exact Rust test
  filter names a discovered `trust-lsp` test before executing it. A missing or
  stale filter that selects zero tests MUST fail instead of being reported as
  editor workflow coverage.
- Performance harness (ignored by default): hover/completion/rename budgets + large workspace indexing (Section 10 targets)
- VS Code extension integration tests for completion, formatting, and code actions (IEC 61131-3 Ed.3 §6.1-6.3; Tables 4-9; §6.5.2.2)
- Stdlib coverage check: ensures all IEC standard function/FB names appear in `docs/specs/coverage/standard-functions-coverage.md` (IEC 61131-3 Ed.3, Tables 22–36, 43–46)

##### 11.1.3 Snapshot Tests

- Parser output (insta)
- Diagnostic output
- Completion / signature / formatting results

#### 11.2 Test Corpus

```
tests/corpus/
├── declarations/
│   ├── variables.st
│   ├── types.st
│   └── functions.st
├── expressions/
│   ├── arithmetic.st
│   ├── logical.st
│   └── comparison.st
├── statements/
│   ├── if.st
│   ├── case.st
│   ├── for.st
│   └── while.st
├── function_blocks/
│   ├── basic.st
│   ├── inheritance.st
│   └── interfaces.st
└── errors/
    ├── syntax_errors.st
    └── type_errors.st
```

#### 11.3 Fuzzing

- AFL/libFuzzer for parser robustness
- Grammar-aware fuzzing for valid-ish input

#### 11.4 Benchmarks

- Large file parsing (10K+ lines)
- Completion response time
- Memory usage under load
- Benchmark evidence must record whether the runtime binary was built as a portable/generic release or with host-native CPU tuning.
- Official/shared release artifacts must remain portable; host-native builds (for example `-C target-cpu=native`) are opt-in benchmark/tuning artifacts only and must not be treated as the default cross-host baseline.

---

### 12. Current Implementation Status

#### 12.1 What's Implemented

- **Lexer**: Complete token set for IEC 61131-3 ST
- **Parser**: ST constructs parsed per specs (including ACTION blocks and AT addresses)
- **Symbol Table**: Scope-aware with namespaces and cross-file resolution
- **Type Registry**: Elementary, generic, and user-defined types (STRUCT/UNION/ENUM/ARRAY/STRING[n])
- **Hover**: Full implementation with type and qualifier display
- **Go to Definition**: Project-wide navigation (workspace indexed)
- **Document Symbols**: Flat list of declarations
- **Debugger (DAP)**: Core DAP adapter with breakpoints, stepping, scopes, variables, evaluate, logpoints

#### 12.2 Known Limitations

1. **Workspace**
    - Workspace indexing runs on initialize; on-disk changes are tracked via file watching when supported by the client (otherwise require reload)

2. **LSP**
    - Formatting does not wrap/reflow lines beyond operator spacing + VAR alignment
    - Folding ranges are coarse (node-based regions)
3. **Debugger**
    - VS Code extension wiring exists, but the manual test plan is still pending
    - Stepping is statement-level only; expressions are not single-stepped
    - Debug evaluation is restricted to side-effect-free expressions and a small pure stdlib whitelist
    - Hot reload is implemented via a custom request and supports per-resource
      reloads with retained globals preserved across warm restart
    - I/O write/force/release supports both input and output areas through the
      DAP/control bridge. Attach-mode runtimes use explicit Live Values custom
      requests (`stIoWrite`, `stIoForce`, `stIoRelease`) instead of
      `setExpression`


---

### Appendix A: IEC 61131-3 Operator Precedence

| Precedence | Operators | Associativity |
|------------|-----------|---------------|
| 1 (lowest) | OR | Left |
| 2 | XOR | Left |
| 3 | AND, & | Left |
| 4 | =, <> | Left |
| 5 | <, >, <=, >= | Left |
| 6 | +, - | Left |
| 7 | *, /, MOD | Left |
| 8 | ** | Right |
| 9 (highest) | NOT, -(unary), +(unary) | Right |

---

### Appendix B: Type Hierarchy

```
ANY
├── ANY_DERIVED
│   ├── ANY_ELEMENTARY
│   │   ├── ANY_MAGNITUDE
│   │   │   ├── ANY_NUM
│   │   │   │   ├── ANY_REAL
│   │   │   │   │   ├── REAL
│   │   │   │   │   └── LREAL
│   │   │   │   └── ANY_INT
│   │   │   │       ├── ANY_SIGNED
│   │   │   │       │   ├── SINT
│   │   │   │       │   ├── INT
│   │   │   │       │   ├── DINT
│   │   │   │       │   └── LINT
│   │   │   │       └── ANY_UNSIGNED
│   │   │   │           ├── USINT
│   │   │   │           ├── UINT
│   │   │   │           ├── UDINT
│   │   │   │           └── ULINT
│   │   │   └── ANY_DURATION
│   │   │       ├── TIME
│   │   │       └── LTIME
│   │   ├── ANY_BIT
│   │   │   ├── BOOL
│   │   │   ├── BYTE
│   │   │   ├── WORD
│   │   │   ├── DWORD
│   │   │   └── LWORD
│   │   ├── ANY_STRING
│   │   │   ├── STRING
│   │   │   └── WSTRING
│   │   ├── ANY_DATE
│   │   │   ├── DATE
│   │   │   └── LDATE
│   │   └── ANY_DATE_AND_TIME
│   │       ├── DT
│   │       └── LDT
│   └── USER_DEFINED
│       ├── STRUCT
│       ├── ENUM
│       ├── ARRAY
│       └── FUNCTION_BLOCK
└── ANY_POINTER
    ├── POINTER TO ...
    └── REF_TO ...
```

---

### Appendix C: PLCopen XML Interchange (ST-Complete)

Runtime exposes an ST-complete PLCopen XML profile through `trust-runtime plcopen`:

- `trust-runtime plcopen profile` prints the supported profile contract.
- `trust-runtime plcopen export` exports ST project content to PLCopen XML.
- `trust-runtime plcopen import` imports supported PLCopen ST project content into `src/`:
  - ST POUs (`PROGRAM`, `FUNCTION`, `FUNCTION_BLOCK`)
  - supported `types/dataTypes` subset (`elementary`, `derived`, `array`, `struct`, `enum`, `subrange`) materialized as generated `TYPE` declarations
  - project model declarations in `instances/configurations/resources/tasks/program instances`
  - CODESYS/e!COCKPIT vendor dialect constructs (import):
    - derived names with `REFERENCE TO` / `POINTER TO` prefixes project to native
      pointer/reference declarations (the analyzer owns auto-deref and `REF=` semantics);
      array dimension bounds pass through verbatim as constant expressions
    - `datatypeinheritance` addData (`<Extends>Base</Extends>`) emits `TYPE x EXTENDS y`;
      an unprojectable marker skips the dataType fail-closed (`PLCO404`)
    - `pouinheritance` addData emits `EXTENDS`/`IMPLEMENTS` on FUNCTION_BLOCK
      declarations (synthesized headers and raw ST bodies alike)
    - project-level `<Interface>` objects import as declaration-only `INTERFACE`
      blocks (METHOD signature stubs with their `VAR_INPUT`, `VAR_OUTPUT` and
      `VAR_IN_OUT` sections in that order, `EXTENDS` honored, properties rendered as
      METHODs)
    - `globalVars` container qualifiers (`retain`/`persistent`/`constant`) carry into
      the rendered `VAR_GLOBAL` header
    - e!COCKPIT `MixedAttrsVarList` attributes views and identical whole-list
      duplicate copies are merged into the primary list (`PLCO223`) instead of
      multiplying into `_N.st` files
- `trust-runtime plcopen import` emits a migration report at
  `interop/plcopen-migration-report.json` with:
  - discovered/imported/skipped POU counts
  - imported type/project-model counts (`imported_data_types`, `imported_interfaces`, `discovered_configurations`, `imported_configurations`, `imported_resources`, `imported_tasks`, `imported_program_instances`)
  - source coverage (% imported/discovered)
  - semantic-loss score (weighted from skipped POUs + unsupported nodes/warnings)
  - compatibility coverage summary (`supported_items`, `partial_items`, `unsupported_items`, `support_percent`, `verdict`)
  - structured unsupported diagnostics (`code`, `severity`, `node`, `message`, optional `pou`, `action`)
  - applied vendor-library shim summary (`vendor`, `source_symbol`, `replacement_symbol`, `occurrences`, `notes`)
  - per-POU entry status (`imported` or `skipped`) and skip reasons

Current ST-complete contract:

- Namespace: `http://www.plcopen.org/xml/tc6_0200`
- Profile: `trust-st-complete-v1`
- Supported POU body: `ST` text bodies for `PROGRAM`, `FUNCTION`, `FUNCTION_BLOCK`
- Supported `dataTypes` baseType subset: `elementary`, `derived`, `array`, `struct`, `enum`, `subrange`
- Supported project model: `instances/configurations/resources/tasks/program instances`
- Source mapping: embedded `addData` payload + sidecar `*.source-map.json`
- Export header: `fileHeader/@creationDateTime` is the time of the export in UTC as an
  `xsd:dateTime` (`2026-11-30T10:32:44Z`), the type TC6 XML gives it, and `contentHeader/@name`
  is the name of the project's folder, however the command names that folder (`--project .` and
  `--project ..` included; the path is read lexically, so a symbolic link keeps its own name)
- Export warnings: the export warns, with the source's path and line, about each top-level
  declaration of `src/` that it leaves out: a class, an interface, a namespace, an action, a
  configuration whose name does not follow `CONFIGURATION` on its line, and each type of a `TYPE`
  block whose name it does not export (`type 'Limit' left out of the PLCopen export`). It reads a
  `TYPE` block whose `TYPE` and `END_TYPE` stand on lines of their own, a declaration per line or
  over several lines; a comment, `//` or `(* ... *)` closed on its line, is no part of a
  declaration. It also warns about each data type outside the supported subset; the data types
  and configurations that it exports draw no warning
- Unsupported nodes: reported as diagnostics and preserved via vendor extension hooks where applicable
- Vendor-variant import aliases:
  - `PROGRAM`/`PRG` -> `program`
  - `FUNCTION`/`FC`/`FUN` -> `function`
  - `FUNCTION_BLOCK`/`FB` -> `functionBlock`
- Vendor ecosystem detection heuristics for migration reports:
  - `codesys`, `beckhoff-twincat`, `siemens-tia`, `rockwell-studio5000`,
    `schneider-ecostruxure`, `mitsubishi-gxworks3`, fallback `generic-plcopen`
- Vendor-library baseline shim catalog includes selected alias normalization
  (e.g., Siemens `SFB3/4/5` -> `TP/TON/TOF`) with per-import diagnostics.

Deliverable 5 parity fixture gate:

- CODESYS ST fixture pack (`small`/`medium`/`large`) with deterministic expected
  migration artifacts under:
  - `crates/trust-runtime/tests/fixtures/plcopen/codesys_st_complete/`
- Schema-drift parity regression test:
  - `crates/trust-runtime/tests/plcopen_st_complete_parity.rs`

Round-trip limits and known gaps are documented in
`docs/guides/PLCOPEN_INTEROP_COMPATIBILITY.md`.

### Appendix D: References

1. IEC 61131-3:2013 - Programmable controllers - Part 3: Programming languages
2. PLCopen - Technical Committee 6 (XML)
3. CODESYS Online Help - https://help.codesys.com
4. Beckhoff InfoSys - https://infosys.beckhoff.com
5. rust-analyzer Architecture - https://github.com/rust-lang/rust-analyzer/blob/master/docs/dev/architecture.md
