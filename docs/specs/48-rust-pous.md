# 48 — Rust in truST projects

- **Status:** 0.1, approved by the owner on 15 November 2026 ("approved"), with the decisions of §21;
  written from the owner's decisions of that day (below) against the compiled runtime of
  specification 44. 0.2, 17 November 2026: how the bundle provides the SDK's procedural macros
  (RU-74, §21 decision 1), decided under the owner's delegation of that day. 0.3, 19 November 2026:
  how `trust-dev service install` puts a service under the computer's service manager (RU-64, §21
  decision 14), decided under the owner's delegation of 18 November 2026. 0.4, 19 November 2026:
  the Windows service's program, a copy of trust-dev in the service's own folder, its log, its
  `service.toml` and its virtual account's access (RU-64). 0.5, 20 November 2026: a service is built
  with the user's own Rust, and the bundle carries only the SDK a program is built with (RU-12,
  RU-61, RU-62, RU-76), as the owner decided that day. 0.6, 21 November 2026: what a sequence's
  `s.all` and `s.race` wait for, by IEC §6.7.5, and the state an `s.all` keeps (RU-71, RU-72),
  decided under the owner's standing delegation ("do whats most professional and best for the user
  and us"). 0.7, 21 November 2026: child sequences, when one runs and where its state is (RU-71,
  RU-72), decided under the same delegation. 0.8, 21 November 2026: how an online change tells that
  a sequence's wait points or locals changed, through its state's `shape_<signature>` (RU-71,
  RU-73). 0.9, 21 November 2026: a child sequence's parameters (RU-71, RU-72, RU-73), decided under
  the same delegation. 0.10, 21 November 2026: child sequences as members of `s.all` and `s.race`
  (RU-72), decided under the same delegation. 0.11, 21 November 2026: `trust-dev rust bench`'s
  cases, its run and its record, what makes a measurement current and what a `production` build
  does with it (RU-48, Appendix B), decided under the same delegation. 0.12, 23 November 2026: what
  a cycle trace holds, its start state and the recorded image's tables among it, how it is recorded
  on demand and by the flight recorder, and how a replay starts another build from it and compares it
  (RU-59, RU-60, Appendix C), decided under the owner's delegation of 22 November 2026 ("do whats
  most professional and best for us and the users"). 0.13, 24 November 2026: the flight recorder's
  start state, the memory and forces as the cycle before its first cycle left them, and where a
  fault's trace starts after a record that did not fit (RU-59), decided under the same delegation.
  0.14, 24 November 2026: one rule that sizes a recording's rooms to the memory a runtime has, and a
  chip serving an ended trace's file part by part from its records (RU-59, "Memory"), decided under
  the same delegation. 0.15, 24 November 2026: the memory a chip can give a recording, its free heap
  less what it keeps beside any program (RU-59, "Memory"), decided under the same delegation. 0.16,
  25 November 2026: a method call made between two cycles keeps the wall clock's readings it made,
  and a replay gives them back to it (RU-59, RU-60, Appendix C.6), decided under the same delegation.
  0.17, 25 November 2026: a chip's flight recorder, its two recordings each sized to half the
  memory a recording would have (RU-59, "Memory"), decided under the same delegation. 0.18,
  4 December 2026: the service of `examples/rust_service` offers the hybrid post-quantum key
  exchange first over `https` (RU-88), after the owner's decision of that day to move truST's
  connections to it (specification 11, 6.9.6). 0.19, 16 December 2026: the WebAssembly target of
  specification 44 §4.4 builds a project with Rust POUs as every other target does, under the same
  checks (RU-04, RU-45, RU-82), after the owner's decision of that day that the WebAssembly runtime
  is generic, decided under the owner's delegation of that day ("Do whats best and most
  professional"). 0.20, 18 December 2026: the crates of the libraries a project selects, their
  sources and their lock (RU-06, RU-20, RU-41 to RU-44, RU-79, RU-90 to RU-92), as specification 52
  RC-20 asks, decided under the owner's delegation of that day. 0.21, 18 December 2026: library code
  in Rust, a block family's declaration, records, calls, budgets and staging bounds, and its tests
  (RU-93 to RU-97), under the same delegation. 0.22, 23 December 2026: calls through function
  pointers count for the rule on recursion (RU-18), no crate's library takes a name by which the
  checks know another crate, and these checks hold for a library of any crate type (RU-20), and
  in-outs and references stand in structures and lists of the crate (RU-29), under the same
  delegation. 0.23, 23 December 2026: what counts as `unsafe` code and in which files the build
  looks for it (RU-20, RU-43), which cargo configuration a build takes (RU-10, RU-75), and no copy
  in the place of a crate that the SDK is built from (RU-12), under the same delegation. 0.24, 22
  December 2026: the build finds the members that library code names, and the kernel alone finds a
  misuse (RU-93, RU-95, RU-97); a member's type names its family and whether it is optional, and a
  method receives its records and its context apart (RU-93 to RU-95), under the same delegation.
  0.25, 22 December 2026: what the attributes of a block family take and refuse, exactly (RU-93 to
  RU-95), under the same delegation. 0.26, 22 December 2026: a changing `static` of a WebAssembly
  module is read from the linker's map, so that a project with several constant tables in Rust
  builds for that target too (RU-45). 0.27, 22 December 2026: what the build refuses in a library's
  crate and in how its families belong together (RU-90, RU-93), that no crate uses what the SDK
  keeps for generated code (RU-20), that a refusal of library code names the library (RU-45), and
  where the build lists the budgets of library code (RU-96), under the same delegation. 0.28, 23
  December 2026: cargo gets the crates that the joined lock pins and no others, from the folders of
  whoever pins them (RU-10, RU-75, RU-91), and a crate of the project without a Rust POU settles what
  two libraries lock otherwise (RU-92), under the same delegation. 0.29, 23 December 2026: a module
  has no constant that holds addresses, on any target (RU-13), and the build names who uses one
  (RU-45); a measured time counts every file that the program's Rust code comes from (RU-48); a
  replay gives back whole what a link wrote (RU-60); what two locks select for one crate (RU-92); and
  the SDK's staging and its test kernel come with step 3 of specification 52 (RU-95, RU-97), under
  the same delegation.
- **Owns:** Rust as a language of truST projects: Rust functions, function blocks and programs that
  run in the scan; projects written in Rust whose Structured Text configuration is generated
  (Rust-first projects); Rust services that run beside a runtime; the SDK crates; how the build
  compiles Rust into the program image; the rules every Rust POU keeps; what the tools do for Rust.
- **Builds on:** specification 44 (the build, the program image, the kernel), whose module the Rust
  code compiles into; specification 04 (POU declarations), 18 (configurations, resources, tasks),
  10 and 11 (runtime semantics, the control link), 25 (VS Code), 22 (developer workflows and tests),
  34 (devices). Every behaviour those specifications give a POU holds for a Rust POU unless a section
  below says otherwise.
- **Background:** `docs/internal/design/rust-support-architecture-spec-v1.md` ("v2.4, Rust-first",
  July 2026) was written for the bytecode runtime. Its product case, its three tiers and its two
  doors carry over (§1, §3); its native-module ABI, its WebAssembly form, its marshalling layer and
  its bytecode evidence do not, since a Rust POU now compiles into the same module as the generated
  Structured Text (§3).
- **Standard:** IEC 61131-3:2013, cited as "IEC §x.y". IEC §4.3 allows "a programming language other
  than one of those defined in this standard" for "a function, function block type and methods";
  a Rust PROGRAM goes beyond it (§7, `docs/IEC_DEVIATIONS.md` DEV-048).
- **Crates:** `trust-plc` (the SDK of Rust POUs), `trust-plc-macros` (its attributes),
  `trust-plc-decl` (the reader of Rust POUs that the attributes and the build share, RU-24),
  `trust-service` (the SDK of services), `trust-sim` (machine simulation in `cargo test`), and the
  existing trust-hir, trust-runtime (the build), trust-runtime-core (the kernel), trust-plc-abi,
  trust-plc-lib, trust-lsp, trust-dev, the VS Code extension.

## Owner requirements

The owner's decisions, which this specification carries out:

- "We shall add rust support in the structured text code" (15 November 2026).
- "We shall not have web assembly" (15 November 2026): Rust in the scan is native code only,
  compiled into the program's module. There is no WebAssembly form, no sandbox engine in the kernel.
- "The webassembly runtime must be generic" (16 December 2026): the WebAssembly target of
  specification 44 §4.4 runs every program a project builds, so a project's Rust POUs compile into
  that target's module as into a CPU's. The whole module of that target is WebAssembly, the
  generated Structured Text with them; a Rust POU still has no WebAssembly form of its own, and no
  runtime has a sandbox engine for Rust (RU-04).
- "In the spec we shall have all tiers, it MUST be a complete spec" (15 November 2026): Rust
  functions and function blocks in the scan, Rust programs on tasks, and Rust services beside the
  runtime are all specified in full.
- Rust-first projects, "Include now" (15 November 2026): a project written in Rust, without
  hand-written Structured Text, is specified and built with the tiers.
- `unsafe` in Rust that runs in the scan: "Forbidden" (15 November 2026).
- The user's own Rust installation: "Own Rust optional" (15 November 2026): every build uses truST's
  bundled toolchain; a user's own Rust serves only rust-analyzer and `cargo test`, never a build.
- A Rust service is built with the user's own Rust ("agree", 20 November 2026, to the recommendation
  that a service, an ordinary Rust program for the computer, is built like any Rust program): it
  links the computer's standard library with the computer's linker, which the bundle does not carry
  and truST cannot ship (RU-61).
- "remember that we need good documentation and good examples" (22 November 2026), and for every
  feature "A user guide in the docs site, written as steps" and "Each crate's API reference gets
  examples that run as tests" (22 November 2026; RU-89).
- Earlier decisions that hold: "the user shall not have to install rust by himself" (27 October
  2026, specification 44 NX-08); boards work exactly like trust-runtime (16 October 2026): a Rust POU
  runs on every device a program runs on; "we MUST follow the IEC standard" (22 October 2026):
  Rust POUs keep the call model, the data types and the faults of IEC 61131-3 as specification 44
  carries them out.

## 1. Decision and scope

**RU-01. One program, two languages.** A project's POUs may be written in Structured Text or in
Rust. A Rust POU is compiled by the pinned compiler into the same module as the Structured Text
(specification 44 §3), runs on the same kernel, in the same memory areas, under the same scheduler,
faults, retain, online change, debugging and monitoring. There is no second runtime, no dynamic
loading and no interface between modules: the program image is still one module (specification 44
NX-03).

**RU-02. Three tiers.** Rust code reaches a running machine in one of three ways, which the tier of
its call site decides:

| Tier | Rust code is | Called by | Time |
|---|---|---|---|
| 1, `inline` | a `FUNCTION` or a `FUNCTION_BLOCK` (with its methods) | Structured Text or Rust, inside the scan | part of the calling task's activation (§10) |
| 2, `cyclic` | a `PROGRAM` | a task of the configuration, every activation | its own place in the task's program list (§10) |
| 3, `service` | a program of its own, beside a runtime | itself; it reads and writes the runtime's variables over the control link | none in the scan: the scan sees the service's values with their age (§13) |

Tiers 1 and 2 run in the scan and keep every rule of §5. Tier 3 is an ordinary Rust program: none of
the scan's rules applies to it, and it can never stop, slow or break a scan.

**RU-03. Two ways to start a project.** A Structured Text project gains Rust POUs in a crate of its
own (§4, the ST-first door). A Rust-first project is a crate whose Rust POUs and whose manifest,
`trust.toml`, are the project; the build generates its Structured Text configuration (§14). Both are
compiled by one path (§9) and run alike.

**RU-04. Out of scope.** Not part of this specification, and refused where a project tries them: a
WebAssembly form of a Rust POU apart from its program's module, and a sandbox engine for Rust in a
runtime (on the WebAssembly target of specification 44 §4.4 a Rust POU compiles into that target's
module as on every target, RU-82); Rust code written inside a `.st` file; dynamic loading of Rust
code; a module that is built apart from the program image and loaded beside it; `unsafe` code in the
scan (§5.8); the heap and the Rust standard library in the scan (§5.7); a Rust POU that extends a
Structured Text function block or class, or that Structured Text extends (§6.6).

**RU-05. The standard.** A Rust function, function block or method is a POU of IEC §4.3's "other
programming language": its declaration is Structured Text that the build generates (§6.1), its
interface, call and data types are the standard's, and only its body is Rust. A Rust program's body
is Rust too, which IEC §4.3 rule 4 does not allow; DEV-048 records the deviation (§7).

## 2. Terms

- **Rust POU:** a function, function block, method or program whose body is Rust, declared to
  Structured Text by a generated declaration (§6.1).
- **The project's crate:** the Cargo package that holds a project's Rust POUs (§4). It is compiled
  into the program's module; it is not a module of its own.
- **The scan crate graph:** the crates that generated layer 3 depends on for the module's target,
  as cargo resolves them without development dependencies: the project's crate when there is one,
  the crates of the selected libraries (§4.4), layer 1, the SDK and every crate these depend on,
  which all run in the scan and keep the rules of §5.
- **SDK:** `trust-plc` and `trust-plc-macros`, the crates a Rust POU is written with; `trust-service`
  for services; `trust-sim` for machine tests.
- **Generated declarations:** the Structured Text declarations the build writes for the project's
  Rust POUs, `src/generated/rust_pous.st`, which every Structured Text tool reads (§6.1).
- **Layer:** one of the three groups the build compiles a project in (§9.2): the Structured Text that
  Rust calls, the project's crate, and the rest of the Structured Text.

## 3. Architecture

```
Engineering computer                                            Device
┌──────────────────────────────────────────────────────────┐    ┌──────────────────────────┐
│ ST sources            the project's crate (Rust POUs)    │    │ Kernel (spec 44 §8):     │
│   │                     │                                │    │  the same loader, check, │
│   │   trust-plc-decl: generated declarations ────┐       │    │  scheduler, areas,       │
│   ▼                                             ▼       │    │  faults, retain, online  │
│ trust-syntax, trust-hir: one checked program (ST + decl.) │    │  change, debugging       │
│   ▼                                                      │    │                          │
│ generator (spec 44 §6): layer 1 crate  ─► project's crate│ ─► │ one program image        │
│                          (ST that Rust calls)   ▼        │    │ (spec 44 §5)             │
│                          layer 3 crate (the rest of ST,  │    │                          │
│                          entries, configuration)         │    │                          │
│   ▼                                                      │    │                          │
│ pinned rustc + rust-lld (bundle, §16): one module, LTO   │    └──────────────────────────┘
│ image builder: tables, INIT, symbols, signature          │
└──────────────────────────────────────────────────────────┘
       services (tier 3): own processes ──── control link (spec 11 §6.8) ──── runtime
```

The build of specification 44 §3 gains three steps, numbered here into its six:

1. **Declarations.** Before the semantic model, the build writes the generated declarations from
   the project's crate (§6.1), and in a Rust-first project the configuration from `trust.toml` (§14).
   trust-hir then checks the project, the generated Structured Text with it, as today.
2. **Layers.** The generator splits the project's Structured Text into layer 1, the POUs that Rust
   code calls and what they call, and layer 3, the rest (§9.2), and writes each as a crate.
3. **Compilation.** The pinned compiler compiles layer 1, then the project's crate when there is
   one against layer 1 and the SDK, and the crates of the libraries the project selects (§4.4),
   then layer 3 against them,
   and links one module with link-time optimization
   (specification 44 §4.5). The checks of §9.4 run on the linked module before the image is built.

Everything after that is specification 44's: the image, the deployment record, the loader, the
kernel. A device cannot tell a Rust POU from a Structured Text POU, except through the symbol
table's language mark (§6.4).

## 4. The project's crate

### 4.1 Where it lies

**RU-06.** In a Structured Text project the crate lies in the folder `rust/` of the project, a Cargo
package with `rust/Cargo.toml` and its sources in `rust/src/`. In a Rust-first project it is the
project folder itself, `Cargo.toml` and `src/` beside `trust.toml` (§14.1). A project has at most
one such crate. A project without one has no Rust of its own, and the crates of the libraries it
selects are built all the same (RU-90); a project with neither builds as today, without cargo.

**RU-07.** `trust.toml` at the project's root names the crate and the project's Rust settings. In a
Structured Text project it is optional and holds only `[rust]` and `[services]`; in a Rust-first
project it is required and holds the configuration too (§14.2). Its schema is Appendix B.

### 4.2 The crate's manifest

**RU-08.** The crate is a library (`[lib]`, crate type `rlib`), edition 2024, without a
`[[bin]]`. It depends on `trust-plc` at exactly the version of the truST release that builds it
(`trust-plc = "=0.42.0"` for truST 0.42.0); `trust-runtime new` and Create Project write that line,
and the build refuses another version with the version it needs. For `trust-plc.workspace = true`
the build checks the requirement in `[workspace.dependencies]`, also for a library's crate (RU-90).
The crate's root carries `#![cfg_attr(not(test), no_std)]` and `#![forbid(unsafe_code)]`.
The build refuses a crate without them, naming the line to add.

**RU-09. Dependencies.** The crate may depend on other crates, from crates.io or vendored into the
project (`cargo vendor`), with `Cargo.lock` committed. Every crate of the scan crate graph keeps
§5.7 and §5.8: it builds without the standard library and without `alloc`, and it holds no `unsafe`
code. The build refuses a dependency whose sources hold `unsafe` code, naming the crate, the file
and the line (§9.3). A crate of the graph has no build script and no procedural macro: both run
code on the engineering computer while a project builds, which a PLC project's build does not allow
(§17); the build refuses one, naming it. The SDK and the crates it is built from are the exception:
the toolchain bundle carries their sources, reviewed with each release (§16), and the SDK's own
`unsafe` is the interface crate's (specification 44 §6.9). A crate that does not build for one of
the project's targets fails the build for that target (§18).

**RU-10. The lock.** The build uses `Cargo.lock` as it lies, beside the project's crate or, for a
crate of a cargo workspace, beside the workspace's manifest, where cargo writes it: it never changes
the lock and never resolves a version on its own. It pins the graph to the project's lock and the
libraries' locks and then compiles with `--frozen` (RU-92). It downloads nothing: it takes a crate from the folders of
downloaded crates that the project's cargo configuration names, as `cargo vendor` prints it (RU-75), and
fails when none of them holds the crate, naming the crate and `cargo vendor`.
A crate below a workspace is a member when the workspace's `members` name it or when the root package
or a member takes it by its path, directly or through other such crates, as cargo has it.
For a member the build ignores a lock beside it. Any other crate keeps its own lock, also when it
lies below the workspace's folder.

### 4.3 The SDK

**RU-11.** `trust-plc` is the only crate a Rust POU needs. It re-exports what specification 44 gives
a module, behind safe types: `Cx` (the activation's context), `Fault`, the IEC data types of §6.2
(`Str<N>`, `WStr<N>`, `Time`, `Date`, `Tod`, `Dt` and the rest), `InOut<T>` and `Ref<T>` for
`VAR_IN_OUT` and `REF_TO` (the value of a Structured Text interface is its binding, RU-39), the standard functions and function blocks of the program library (`trust_plc::std`,
the same code `trust-plc-lib` gives Structured Text), the checked arithmetic of §5.3, and the
attributes of `trust-plc-macros` (§6). It holds no `unsafe` code of its own; the `unsafe` of a module
stays in `trust-plc-abi` (specification 44 §6.9). `Cx` is the SDK's own type: it gives a Rust POU the task's
logical time and the wall clock (RU-16) and records the faults the POU returns, and it keeps the
kernel interface's context (specification 44 §8.2) to itself, so that no Rust code reaches the
statement budget, the call depth, the breakpoints or the kernel's pointers, which the generated code
and the kernel keep. The generated code gives each call of a Rust POU a `Cx` made from the kernel's
context and takes back the record of the fault the call returns, the statement budget that the
Structured Text it calls spent (RU-38), which only the generated bindings run on that context, and
the numbers that this Structured Text's calls gave their own variables (specification 44 §7.3).

**RU-12.** Each truST release publishes `trust-plc`, `trust-plc-macros`, `trust-service` and
`trust-sim` to crates.io at the release's version, with the crates they are built from
(`trust-plc-abi`, `trust-plc-lib`, `trust-plc-decl`, `trust-runtime-client`), once the release is
verified (specification 24, "Publishing the SDK's crates"; `trust-sim` joins when it is built). Its
toolchain bundle (§16) carries the sources of the SDK a program is built with: `trust-plc` and
`trust-plc-macros` with the crates they are built from. The build always compiles the bundle's copy:
the project's `Cargo.toml` names the version, the build patches those crates to the bundle's sources,
and a project builds without crates.io when its other dependencies are vendored. A copy of one of
them that the project's cargo configuration puts in its place, as the list `paths` does, is refused,
naming the crate and where the copy lies. `trust-service`,
`trust-runtime-client` and `trust-sim` are not in the bundle: a service and a machine test are built
with the user's own Rust (RU-61, RU-58), which takes them from crates.io. A user's own `cargo` resolves the same version
from crates.io for rust-analyzer and `cargo test` (§16.3). The SDK's crates name each other at the
release's exact version (`=<version>`, beside their paths in the workspace), which the version bump
moves (`scripts/bump_version.py`), so that `cargo package` writes each crate as crates.io and the
bundle take it.

**RU-89.** The SDK's documentation is its API reference on docs.rs, and its examples are tests. Each
attribute of `trust-plc-macros` and the crate page of `trust-plc` show their use in a whole program,
written as a project writes it (through `trust_plc::prelude`) and called as a unit test calls it
(RU-56), with the values it must give worked out by hand; the crate pages of `trust-service` and
`trust-runtime-client` show how a program reaches a runtime. CI runs the documentation examples of
every crate RU-12 publishes (`cargo test --doc`), so that no example drifts from the API it shows. An
example that needs a running runtime or service is compiled and not run (`no_run`).

### 4.4 The crates of libraries

**RU-90. A library's crate.** A library carries its code as a Cargo crate in its own folder, which
its `trust-lsp.toml` names, relative to the library's root, as `[native] crate = "<folder>"`
(specification 52 RC-20). The crate is part of the library: it is versioned, copied and pinned with
the library's Structured Text (specification 14, "Dependency graph, trust, and lock integrity"). So
the build follows links and refuses a folder outside the library's, and one without a `Cargo.toml`.
- **Which crates the build compiles:** the crate of every library the project selects, the libraries
  its `[dependencies]` name and the libraries they depend on, whether or not the project has a crate
  of its own. A library without `[native]` has no Rust.
- **Its manifest:** as RU-08 asks of the project's crate: a library (`rlib`), edition 2024, without
  a `[[bin]]`, with `#![cfg_attr(not(test), no_std)]` and `#![forbid(unsafe_code)]` at its root. It
  depends on `trust-plc` with a requirement that the version of the truST release building it meets,
  such as `trust-plc = "0.46"` for every 0.46 release, so that a patch release breaks no library.
  The build refuses a crate that breaks one of these, naming the library, the crate and the rule,
  and for `trust-plc` the version it has.
- **What it holds:** the block families of the library (specification 44 §8.11), declared as §4.5
  says, which generated layer 3 calls (RU-42). It calls no Structured Text, and it is no Rust POU:
  the build refuses a Rust POU, or a type declared for Structured Text, in a library's crate, and a
  block family in a project's. RU-09 holds for its dependencies.
- **The order:** the project's dependencies list the libraries (specification 44 NX-23) in the order
  of their names in lower case, compared byte by byte, each library once, whether the project names
  it or another library depends on it. Two libraries whose names differ in case alone would have no
  order: they are two sources of one dependency, which the build refuses (specification 14).

**RU-91. Sources.** A build needs no network for a library's crate (RU-75). The crate takes its
`Cargo.lock` from the folder RU-10 names. Its own folder holds, in `vendor/`, the sources of every
crate that lock pins from a registry or a git repository, as `cargo vendor` writes them, with their
checksum files.
- **One replacement for each source:** the build assembles in its own folder one directory of
  sources for each registry and one for each git repository and reference, from the project's
  vendored sources (RU-10) and the libraries', and one replacement configuration that every cargo
  command of the build uses. They hold each crate that the joined lock pins (RU-92) once, and no
  other, so that cargo can choose no other. A crate comes from a folder of whoever's lock pins it, the
  project or a library; when none of these holds it, the build fails as RU-10 says, and for a library
  it names the library, whose author can add the crate.
- **The files that were vendored:** the build takes the files that a crate's checksum file lists, and
  compares each with its checksum. A file that differs, or a list without the crate's files, fails the
  build, naming the file: a changed crate belongs into a folder of its own, which `[patch]` names.
- **One content for each version:** two copies of one version of one crate from one source fail the
  build when their checksum files give one file two checksums, naming the crate, the version and both
  folders. A file that only one of them lists is no difference: another version of `cargo vendor`
  leaves other files out.
- **A git repository's crate:** `cargo vendor` writes no commit beside its copy of one, and the lock
  has no checksum of it. So the build takes the copy of the crate's name and version, and cannot see
  that a lock was updated without a new `cargo vendor`.
- **The bundle's crates:** the SDK's crates and the crates.io crates the bundle carries for it
  (RU-74) are always the bundle's: the build never takes them from a vendored folder.

**RU-92. One lock for the graph.** The build never changes a lock of the project or of a library
(RU-10). It makes the lock of the scan crate graph in its own folder (RU-43) in two stages.
1. **The pins.** It reads the project's `Cargo.lock`, when the project has a crate, and each
   library crate's `Cargo.lock`, leaving out development dependencies and the crates that are always
   the bundle's (RU-91). The build matches each dependency by package name, source and version
   requirement, taking these from the workspace when the crate inherits the dependency.
   A pin is a crate's name, source and version, with its checksum from a
   registry or its full commit from a git repository, whose source is its address and the reference
   the manifest asks for.
    - Two pins of one crate from a registry whose versions cargo treats as one (they agree up to
      their leftmost nonzero number, as `1.2.0` and `1.5.3`, or `0.4.1` and `0.4.7`, do) disagree
      when they differ in version or checksum.
    - All crates of one git repository and reference come from one commit, whatever their names
      and versions: two pins from such a source with different commits disagree.
    - When the project's lock pins that crate in that range, or that git source, its pin is taken
      for the whole graph, if it meets every requirement whose locked selection it replaces, together
      with the requirements that already select it, and for a git source supplies every crate the
      graph needs from it. Otherwise the build refuses, naming the
      crate or the source, both pins and the libraries whose locks name them, and says that a crate
      of the project that depends on the crate at the version it chooses settles it (RU-06). That
      crate needs no Rust POU: beside the crate of a library, the build takes the project's either way.
    - Two pins of one version with two checksums are refused whatever the project pins: one of them is
      not the registry's crate.
    - Each lock's selections are kept: the crate that each non-development dependency of a locked
      crate resolves to, replaced only by the project's pin that settles a disagreement.
    - Two locks can select different versions of one dependency for the same crate, where its
      requirement takes several of them. Then the project's selection counts for the whole graph. Two
      libraries' that differ are refused, naming the crate, the dependency, the versions and the
      libraries, and saying that a dependency of the project's crate on that crate settles it.
    - A dependency that a manifest, a `[patch]` or `paths` gives a folder is taken from that folder,
      whatever a lock says of it.
2. **The graph.** It writes a lock of the chosen pins and lets the bundle's cargo complete it,
   offline, in its own folder for the generated package, which adds the generated and path packages
   and the dependencies between them. A pin that does not meet what a crate asks for fails the build
   here, with cargo's report and the libraries' pins that the project's replace. The build then
   compares the completed lock with the one that it wrote, before anything compiles:
    - a crate that gets another crate of a registry or a git repository than its lock's selection
      (kept or replaced as stage 1 says), with another version, checksum or commit, fails the build,
      naming both: a lock beside a manifest is out of date. So does a crate of the bundle resolved to
      another copy than the bundle's (RU-12);
    - the accepted lock is then fixed: every later cargo command of the build runs with `--frozen`,
      so none can change it.

The image's crate table holds each crate once, by its name, version and kind of source
(specification 44 §5.12). The build refuses a graph with two crates that the table cannot tell
apart, such as the crates of two libraries with one name and version, naming both crates and the
libraries they come from.

### 4.5 Library code in Rust

**RU-93. A block family.** A library's crate declares each of its block families (specification 44
§8.11) as a Rust type with the attribute `#[trust_family]` of `trust-plc-macros` and an
implementation of the trait `Family` of `trust-plc`, and lists them at its root with
`trust_plc::families!` in the order the kernel runs them (NX-23):

```rust
use trust_plc::family::prelude::*;

trust_plc::families!(Sockets);

/// Comm's TCP and UDP blocks: one family, as one engine serves them.
#[trust_family(name = "sockets", version = 1, max_instances = 1000)]
#[kinds(Client = "Comm.TcpClient", Server = "Comm.TcpServer", Udp = "Comm.UdpSocket")]
#[needs(net = 1)]
#[budget(exchange = "20us", operation = "200us", lifecycle = "1ms")]
#[stages(largest = 200, exchange(family = 0, Client = 768, Server = 1536, Udp = 768),
         retire(Client = 512, Server = 1024, Udp = 512), renumber = 16000)]
pub struct Sockets;

/// The members of `Comm.TcpClient` that the exchange uses.
pub struct Client;

#[members(kind = Client)]
impl Client {
    pub const ENABLE: In<Sockets, bool> = In::new("Enable");
    pub const PORT: In<Sockets, u16> = In::new("Port");
    pub const CONNECTED: Out<Sockets, bool> = Out::new("Connected");
    pub const TX: Buf<Sockets> = Buf::new("TxBuffer");
    pub const RESULT: Optional<Out<Sockets, u32>> = Optional::new("SockResult");
}

impl Family for Sockets {
    type Shared = Listeners;
    type Instance = Socket;

    fn exchange<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault> {
        for id in cx.instances() {
            if KINDS & Self::CLIENT != 0 && cx.kind(id) == Self::CLIENT {
                records.record_mut(id).wanted = u8::from(cx.read(id, Client::ENABLE)?);
            }
        }
        Ok(())
    }
    // operation, renumber, stop and retire likewise.
}
```

- **What it declares**, with the attributes that stand below `#[trust_family]` on a `pub` type
  without generic parameters:
  - `name`: the family's name, not empty and unique in its library, the second field of
    `FAMILIES`; the first is the library's name in its `trust-lsp.toml`;
  - `version`: the version of its records (specification 52 RC-24), from 1, and with
    `converts_from` the oldest version its `convert` accepts, below its own;
  - `max_instances`: the most instances it serves, when it has a limit, such as Comm's 1,000; the
    build refuses a program with more, naming the family, the count and the limit (NX-24);
  - `#[kinds]`: 1 to 64 distinct kinds, each the qualified name of a function block type that the
    library's own Structured Text declares; the build refuses one that the project or another library
    declares, and names its file. A kind's number is its place in this list (NX-24), whether
    the program has an instance of it or not. No kind derives from another kind of any family, and
    no two families claim one kind (NX-34);
  - `#[needs]`: each system family its code calls and the oldest version of it that the code
    needs, for the whole family or for one kind (`#[needs(Server: net = 2)]`), by the name of its
    component (specification 34 Appendix H.3) with `_` for each `-`, such as `ethernet_frames`; the
    build refuses a name that is no system family's. The build gathers them from the families and
    kinds the program instantiates, the highest version of each, as the image's needs (specification
    44 §5.15), and refuses a target that does not implement them (specification 52 RC-43);
  - `#[budget]` and `#[stages]` (RU-96).
- **Its members:** an `impl` with `#[members(kind = ...)]`, one for each kind, names the members of
  the kind that the exchange uses, each once and as a constant, and holds nothing else: `In<F, T>`
  for a member it reads, `Out<F, T>`
  for an output or an internal variable it also writes (NX-26), with `F` the family and `T` the Rust
  type of the member's IEC type (§6.2), and `Buf<F>` for an in-out member `ARRAY[*] OF BYTE`, such as
  Comm's buffers (specification 49 §2 item 5). For a member of an enumeration or a subrange, `T` is
  the Rust type of its base type, and for an array of several dimensions an array of arrays, the
  first dimension outermost. A number that the exchange writes to such a member is checked first: one
  that the enumeration does not declare or that lies outside the subrange ends the call as a mistake
  of the library, and nothing is written (specification 44 NX-26). `Optional<...>` around one of them
  names a member that
  only a type derived from the kind has, as SysSocket's blocks have `SockResult` beside Comm's
  members (specification 52 RC-23): the compiler refuses its use before the code has asked whether
  the instance has it (RU-95). The build
  reads these declarations from the crate's sources, as it reads a Rust POU's (RU-24), and checks
  them against the library's Structured Text and the program's types. It refuses, naming the
  family, the kind and the member:
  - a member that the kind does not have, unless it is optional;
  - a `T` that is not the member's type;
  - an `Out` that names an input, an in-out member or a constant, or a `Buf` that names anything
    but an in-out `ARRAY[*] OF BYTE`.

  It checks every kind that a family declares, also one that the program has no instance of. So a
  library whose code and declarations disagree fails its build, not its run. An optional
  member that a block has with another type or section is not the library's but the program's own,
  such as a variable `SockResult : BOOL` in a block that a program derives from Comm's
  (specification 49 §14 item 2): library code meets that block as one without the member, and the
  build warns, naming the block and the member. These constants
  are the only way library code names a member. The build finds the number of each of them in every
  type that the program's instances have (specification 44 NX-25) and writes these numbers into
  generated layer 3, so that no scan searches for a name. A constant that the build has not read
  would take another member's number, so the compiler proves that there is none: `#[members]` leaves
  the text of its declaration in the compiled crate, and generated layer 3 compares it with the text
  of what the build has read. An attribute that is imported under another name, or an `impl` that a
  macro writes, therefore fails the build.
- **Its methods:** `exchange`, `renumber`, `operation`, `stop` and `retire`, which the compiler asks
  of every family. `convert` is the one method of a trait of its own, `Converts`, which a family
  implements exactly when it declares `converts_from`: the compiler refuses the one without the
  other.
- **How they belong together:** the generated code names a family's type by its path from the crate's
  root, which is `pub` as a Rust POU's is (RU-22), and a crate gives a type's name to one family. The
  build refuses a type with `#[trust_family]` that `families!` does not list or that this path does
  not reach; a name in the list that no such type has, or that stands there twice; two families of
  one type name or one `name`; an `impl` with `#[members]` of a family or a kind that the crate
  does not have, or of a kind whose members another `impl` names; and a kind without such an `impl`.
  The list is the macro by its path `trust_plc::families!`: a crate, also a project's, may have a
  macro `families!` of its own.

**RU-94. Its records.** `Family::Shared` and `Family::Instance` derive `State` of `trust-plc`, a
trait that library code implements only through its derive; `()` is the shared record of a family
that has none. A `State` type is a structure with `#[repr(C)]` alone, without generic parameters,
whose fields are integers, `f32`, `f64`, the SDK's `Handle` (a `#[repr(transparent)]` `u32`), fixed
arrays of these and other `State` types, with no padding between or behind them: its compile fails
for another field and for a gap, which the author fills with a field of its own. So any bytes are a
value of the type, and bytes that are all zero are the starting state
(NX-23). The build takes each record's size as the target compiles it and one alignment for both,
the larger of theirs, 1, 2, 4 or 8, for `FAMILIES`; the SDK finds each record at NX-23's offsets.
Only the interface crate (specification 44 §6.9) turns the kernel's bytes into records, and it lends
at most one mutable borrow of a record at a time, so library code holds no `unsafe` (RU-20).

**RU-95. The calls.** Generated layer 3 turns each call of the kernel into a call of one method,
with the family's records and a context that lends what that call may use, for the call only (NX-25).
Every context gives `instances()`, the family's instances in the order of NX-24, whatever their
kinds; `kind(id)`, an instance's kind as its bit; `now_ns()`, the runtime's monotonic time when the
call began; and `fault` (below). A record can keep an instance's number, and `instance(number)`
gives the instance back, or none for a number that no instance has.

| Method | The kernel's call | Its records | Its context also gives |
|---|---|---|---|
| `exchange` | the exchange (NX-26), `call` bits 0 and 1 | to read and write | `read` of a member and `write` of an `Out`; `member` (below); `buffer`, which binds an instance's `Buf` for the call to a token with its length, and `buffer_read` and `buffer_write` of its bytes from an offset; `stage` (below); `wake`; `continues`, the number of the running program's instance that an online change continued in an instance, or none; `first_since_start` and `first_since_change`; `logical_ns`, the cycle's logical time |
| `renumber` | the exchange with `call` bit 2 (NX-26, NX-29) | the new program's, to read and write | `continues`; `close`, which stages a handle of the family's own in form 4 |
| `operation` | the operation (NX-27) | to read and write | `called_for`, whether a reason holds for the call; `run_at`, when it must run next: of the times that one call names, for several instances, the earliest; `more`; the system families |
| `stop` | the lifecycle's Stop (NX-29) | to read | `stage` (below); at a stop, a restart or a removal, the system families |
| `retire` | the lifecycle's Retire (NX-29) | to read | `retired`, the instance it retires; `stage` (below) |
| `convert`, of `Converts` | the lifecycle's Convert (NX-29) | the new program's, to read and write | `previous`, the running program's records as the types that they had in its version, found by an instance's number; `previous_version`; `continues` |

- **The order across kinds:** the exchange serves its instances in their order, whatever their kinds
  (NX-26), so that two blocks whose buffers overlap see each other's effects as today. A kind's own
  path sits under a test of its bit of `KINDS` (below).
- **Optional members:** `member` gives an optional member as an instance has it, for `read` or
  `write`, or `None` when the instance's own type does not have it, which is neither a fault nor a
  misuse.
- **Staging:** `stage` puts a link's state, an event or a link's removal into the family's queue
  (NX-28), for an instance or for the family. Step 3 of specification 52 adds it, with a type for the
  record of each form: until then a runtime has nowhere to show one, and code that stages does not
  compile.
- **Records beside calls:** a method receives its records and its context apart, so that a call of the
  kernel passes the bytes of a record on without a copy. The records lend one record at a time to
  write, and none beside it.
- **Buffers:** `buffer` gives the kernel's results 8 to 12 (`NULL`, no variable, another generation,
  an area that keeps nothing, outside its area) as a `BufferError`, which the family reports as its
  block's result, as Comm's `NoBuffer` (specification 49 §7), never as a fault. A token is valid
  during its call only, and no record can keep one.
- **Results and faults:** each method returns `Result<(), Fault>`. `cx.fault(code, instance, detail)`
  makes a fault with the instance that it concerns, or none, and three numbers of detail, which the
  generated glue leaves in the call's fault record (specification 44 §8.2), the instance's number in
  `stmt`, or `0xFFFF_FFFF` for none (NX-32). A call has one such record, so a method returns the
  fault that it made last. The SDK hands every call on to the kernel, whose checks
  find a misuse (NX-25), such as a member of another kind or a record that does not fit the queue.
  Such a call does nothing and returns an error, and the kernel ends the entry's call with the
  misuse's fault whatever the method returns.
- **The kinds as constants:** every method is generic over `const KINDS: u64`, whose bit `k` is set
  when the program has an instance of kind `k`. Generated layer 3 instantiates it with the
  program's set, so code under a test of a kind's bit is linked only when the program has that kind
  (RU-42). The family's type has one constant for each kind that `#[kinds]` names, which holds that
  kind's bit: `Sockets::CLIENT`, the kind's name in capitals, with `_` before each capital that
  follows a small letter or a digit (`TCP_CLIENT` for a kind `TcpClient`).
- **Handles across an online change:** `convert` keeps in the new shared record every handle of the
  family's own and what `renumber` needs to decide whether a continued instance still uses it, also
  the handles that kinds absent from the new program left, since `convert` cannot stage. `renumber`
  stages each handle that no continued instance needs, once, in form 4, before it drops what its
  records held about it (NX-26, NX-29).
- **The system families:** the context of a call that receives them (NX-25) gives each system
  family that the family needs (RU-93) as a typed table, of the version the runtime offers, at
  least the one needed. A call that receives none by design (the exchange, renumbering, Retire,
  Convert, and a Stop while an online change is prepared) has no such method; that differs from a
  runtime that lacks one, whose program specification 52 §7 refuses before it runs. Step 3 of
  specification 52 adds `net`'s table.

**RU-96. Budgets and staging bounds.**
- **Budgets:** `#[budget]` names, for the exchange, the operation and the lifecycle, the longest one
  call may take on the slowest of the project's targets, as RU-46 asks of a Rust POU; a family
  without them is refused. The build adds the exchange's budget of each family that the program
  instantiates to the Rust work of every task (RU-47), since the exchange point runs in every cycle
  before the tasks; `build.json` lists them all, also those of the operation and the lifecycle,
  whose calls run outside the tasks (specification 11 §6.8.1d).
- **Staging bounds:** `#[stages]` names `largest`, the most bytes of one record the family stages,
  before any rounding (the field of `FAMILIES`), at least 1, and at least 4 when the renumbering
  call stages. The other bounds are in bytes of the queue, each record's length rounded up to 8 and
  8 more, which `trust_plc::family::queued(len)` computes, and 0 where `#[stages]` names none: for
  `exchange`, `retire` and `stop`, the most that one call stages for the family as a whole
  (`family`) and for one instance of each kind; and `renumber`, the most the renumbering call
  stages, which covers every handle of the family's own that its records can hold, as `convert`
  carries them from every version it accepts (RU-95), `queued(4)` = 16 bytes each, whatever the
  running program's instances. With `n[k]` the program's instances of kind
  `k`, the build sizes the queue as NX-28 asks, in 64 bits with checked arithmetic:

  ```text
  exchange.family + Σ n[k] × exchange[k]
  + Σ n[k] × (retire.family + retire[k])
  + stop.family + Σ n[k] × stop[k]
  + renumber
  ```

  and at least `queued(largest)`. A family whose queue passes `0xFFFF_FFFF` bytes, or whose largest
  record passes `0x0FFF_FFFF` (specification 44 NX-28), is refused.

**RU-97. Tests of library code.** A library's author tests a family with their own `cargo`
(RU-56): `trust_plc::family::test`, with `std`, holds a kernel of its own that runs the family's
methods on instances that the test declares, with their kinds, members and buffers, and keeps what
they stage, under specification 44 §8.11's rules. It refuses what the build refuses and ends a call
with a misuse as the kernel does, naming the function, the argument and the member. Step 3 of
specification 52 provides it, with a `net` of its own for the operation. Until then the SDK has no such
module: the author tests a family's own functions with `cargo test`, and the family as a whole in a
program that instantiates its blocks.

## 5. The rules of Rust in the scan

The generated Structured Text keeps these rules by construction (specification 44 §6.1, §7.5,
§8.6); a Rust POU keeps them by the SDK's types and the build's checks (§9.4). Each rule names what
breaks it and what the build or the kernel does then.

### 5.1 Memory

**RU-13.** A Rust POU's state lies in the program's areas: a function block's or a
program's variables in its instance (`P`, and `R` for its retained ones), a function's locals on the
task's stack, exactly as for Structured Text (specification 44 §7.1). A Rust POU keeps no `static`
that changes (a `static` with interior mutability, a `static mut`), allocates nothing and keeps no
reference beyond its call. The build refuses a changing `static` in the scan crate graph, naming it
(§9.4); the heap does not exist (§5.7). The code of a library's block families keeps this rule too:
its state lies in its records alone (RU-94), in the library area (specification 44 NX-23).

The constants of a module hold no address either. A device places the module where it has room, and an
address in a constant would have to be set there, in memory that a chip runs from its flash; a host that
runs the WebAssembly target's module sets none (specification 44 §9.3). A table of texts
(`const NAMES: [&str; 4]`), a table of functions, a `dyn` value and what `write!` and `format_args!` make
are such constants. The build refuses them for every target and names the Rust POUs and functions that use
one (§9.4). The forms without an address are a `match` that gives the text or calls the function, and the
type itself in place of `dyn`; the build keeps the compiler from making a table of such a `match`
(specification 44 §4.5).

### 5.2 Faults, never panics

**RU-14.** A Rust POU returns `Result<_, Fault>`. `Fault` carries one of
specification 10 §10.2's stable codes, with the detail specification 44 §8.6 gives each, or the
code `RustFault` (Appendix A of specification 44, added by this specification) with a number the POU
chooses and two numbers of detail, which `trust_plc::rust_fault(cx, number, first, second)` makes:
`return Err(rust_fault(cx, 7, level, limit))`. A fault ends the scan as a fault of Structured Text does:
the kernel latches it, applies the output policy and reports it with the Structured Text statement
that called the Rust POU, the Rust POU's name and its fault (§11.3). A Rust POU never panics:
specification 44 §8.6 refuses a module whose code references the panic machinery, and the build
names the Rust function that does (§9.4). Indexing, `unwrap`, `expect`, `/` and `%` on integers,
`<<` past the width and slicing out of range can panic in Rust; the SDK gives each a form that
returns the fault instead (`get`, `ok_or(Fault::...)`, §5.3), and the build's message names the
form to use. Nor does the code of a library, whose faults RU-95 describes: the build refuses its
panics as a POU's, naming the function and the library.

### 5.3 Arithmetic

**RU-15.** Structured Text faults on integer overflow, division by zero and a real
result that is not finite (specification 44 §6.5). Rust wraps or panics instead. A Rust POU that
wants the standard's behaviour uses `trust_plc::checked`: `add`, `sub`, `mul`, `div`, `rem`, `neg`
and `abs` on every integer type are the program library's own operations, which the generated
Structured Text calls, and return its faults: `Overflow` for a result outside the type (the code of
specification 44 §6.5's integer overflow), `DivisionByZero` and `ModuloByZero`; the real operations
return `Overflow` for a result that is not finite. Plain
`+`, `-` and `*` on integers are compiled with Rust's overflow checks off, as the module's flags have
them (specification 44 §4.5), and wrap; the build cannot see a POU's intent, so the choice is the
POU's and the SDK's documentation says what each gives.

### 5.4 Time

**RU-16.** A Rust POU reads time only from `Cx`: the task's logical time
(`cx.now()`, specification 11 §5.2.1), the task's interval (`cx.interval()`: its `INTERVAL`, the
resource's cycle interval for a program without a task, and `T#0s` for a task that only its
`SINGLE` variable starts and outside a task, specification 44 §8.2) and the wall clock through the
kernel function specification 44 §8.2 gives (`cx.wall_clock()`). It never reads a clock of its own, never
waits and never sleeps; `core` gives it none. This keeps the scan's results a function of its inputs
and logical time (specification 44 NX-04), which §12's replay needs.

### 5.5 Determinism

**RU-17.** A Rust POU computes the same results on every device for the same inputs
and logical times (specification 44 NX-04). Integer and IEEE 754 operations give that by
themselves. The elementary functions (`sin`, `exp`, `sqrt` and the rest) come from
`trust_plc::math`, the program library's pure-Rust `libm`, never from a target's own: a call of a
function of the target's library whose results IEEE 754 does not fix (`sin`, `exp`, `log`, `pow` and
the rest) is refused by the build (§9.4), while those it rounds exactly (`sqrt`, `fma`, `floor`,
`fmod` and the rest) give one result everywhere. A Rust POU has no source of
randomness but a seeded generator it keeps in its instance (`trust_plc::Rng`).

### 5.6 No recursion

**RU-18.** A Rust POU's code calls nothing that calls it again: the build finds
the cycles of the linked module's call graph (specification 44 §8.5) and refuses one through a Rust
function, naming the functions of the cycle. A function's direct call of itself, which the assembler
resolves inside the function's own section without a call relocation (specification 44 §6.4), is
read from its call instruction: on x86-64 and RISC-V from the function's instructions read one after
the other from its start, so that no constant or part of another instruction is taken for a call.
On AArch64, ARM and Thumb, whose functions may keep constants among their instructions, every
aligned word (AArch64, ARM) or halfword (Thumb) is read as a possible `bl`, which counts only when
its offset leads exactly to the function's start; a function of an ARMv7 module is read as Thumb
code when its symbol's lowest bit is set, as for the builtins that `compiler_builtins` takes from
LLVM's compiler-rt (specification 44 §4.4), and as ARM code otherwise.
A call through a function pointer counts as a call of every function that it can reach by its result
and parameter types (specification 44 §8.5). So a recursion through one is refused as well, and so is
one that the types do not exclude although the program would never run it, since the build could not
give it a bound. The refusal names the functions that make such a call; a `match`, a generic parameter
or a direct call says which function is meant.
Structured Text's bounded recursion (specification 44 §6.4) stays Structured Text's.

### 5.7 No standard library, no heap

**RU-19.** The scan crate graph builds against `core` only, the
part of the standard library the toolchain bundle carries for every module target (specification
44 §4.6). `std` and `alloc` do not exist there: a crate that needs them fails to compile for the
module, naming the crate. A crate's own tests may use `std` (`#![cfg_attr(not(test), no_std)]`).

### 5.8 No `unsafe`

**RU-20.** No crate of the scan crate graph holds `unsafe` code, except the SDK's interface crate
(specification 44 §6.9). `unsafe` code is what the compiler's lint `unsafe_code` names: the keyword,
and what can stand without it, the attributes `no_mangle`, `export_name` and `link_section`, which
give an item a name or a place of its own in the module, and the macro `global_asm!`, which writes
machine code into it. The project's crate and each library's crate forbid it at their root (RU-08,
RU-90), and the build refuses every other crate of the graph whose sources hold it (§9.3). A Rust
POU reaches the program's memory, its references and the kernel only through the SDK's safe types. A
crate of the graph outside the SDK depends on the SDK through the crates RU-12 publishes for
projects (`trust-plc`, `trust-plc-macros`, `trust-service`, `trust-sim`), never on the crates they
are built from (`trust-plc-abi`, `trust-plc-lib`, `trust-plc-mem`, `trust-plc-decl`): their
functions serve the generated code and trust what it gives them, as the interface crate's `run`
trusts the kernel's context it is handed. The build refuses such a dependency, naming both crates
(§9.3). For the same reason no crate outside the SDK names what `trust-plc` keeps for the code that
its macros and the build write, whose names begin with two underscores, such as `__private`: the
build refuses a crate that is built with the SDK and whose sources hold one of these names, naming
the place.

A function's name in the linked module begins with the name of its crate's library, by which the
checks on the module know whose it is (§9.4, specification 44 §8.5). So no crate of the graph outside
the SDK is a library with the name of a crate of the SDK, of the generated code (`trust_module`,
`trust_st`) or of `core`, `alloc` or `compiler_builtins`. The build refuses one, naming the crate and
the library (§9.3). Both rules hold for a library of any crate type, such as `rlib` and `cdylib`.

### 5.9 Work per activation

**RU-21.** Specification 44's statement budget (NX-10) counts Structured
Text statements and loop passes; Rust code is not counted. A Rust POU's work is bounded by its
declared budget (§10), checked at build and on the device, and its elapsed time by the watchdog
(specification 44 NX-11) as every task's is. A Rust loop that does not end stops its task until the
watchdog's fault; the build cannot prove that a Rust loop ends, so §10's measured evidence is what a
production deployment relies on.

## 6. Rust functions and function blocks (tier 1)

### 6.1 Declarations

**RU-22.** A Rust POU is a Rust item with an attribute of `trust-plc-macros`:

```rust
use trust_plc::prelude::*;

/// Exponential moving average of one input.
#[trust_fb(name = "FILTER_EMA")]
#[budget("15us")]
pub struct FilterEma {
    #[input] pub x: f64,
    #[input] #[init(0.1)] pub alpha: f64,
    #[output] pub y: f64,
    primed: bool,
}

impl Body for FilterEma {
    fn body(&mut self, _cx: &mut Cx) -> Result<(), Fault> {
        if !self.primed {
            self.y = self.x;
            self.primed = true;
        } else {
            self.y += self.alpha * (self.x - self.y);
        }
        Ok(())
    }
}

/// The larger of two inputs, limited to a maximum.
#[trust_function(name = "MAX_LIMITED")]
#[budget("2us")]
pub fn max_limited(_cx: &mut Cx, a: i32, b: i32, limit: i32) -> Result<i32, Fault> {
    Ok(a.max(b).min(limit))
}
```

`#[trust_fb]` declares a function block, `#[trust_function]` a function, `#[trust_method]` a method
of a Rust function block (§6.5) and `#[trust_program]` a program (§7). `name` is the POU's
Structured Text name, an IEC identifier (IEC §6.1.2), unique in the project with its namespace
(`name = "Motion.AXIS_CONTROLLER"`, IEC §6.9). `#[budget]` (RU-46) stands below or above the
POU's attribute.

The program's generated code calls a Rust POU from another crate with one layout and one
signature, so the attribute refuses, at the part that breaks the rule: an item that is not `pub`;
a function block that is not a struct with named fields, or has generic parameters; a function
that is `const`, `async`, `extern` or generic, whose first parameter is not its context
`&mut Cx`, whose other parameters are not a name with its type, or whose result is not
`Result<T, Fault>` with `T` of §6.2's types, or `()` for a function without a result (IEC
§6.6.2.2 rule 2, Table 19 feature 1a). A variable's Structured Text name is its field's or
parameter's, an IEC identifier; two names that differ only in case are one name in Structured
Text and are refused. An IEC identifier is no reserved word of Structured Text in any case
(specification 01 §3, IEC §6.1.2), so no POU, type, namespace, variable, field, parameter or
enumeration value of a Rust POU is named by one; nor by `NULL`, `ON` or `SET`, which only the
CODESYS profile takes as names (docs/IEC_DEVIATIONS.md DEV-034), since a Rust POU's declarations
hold under every profile. The attribute refuses a reserved word where the name stands (`at` is a
reserved word of Structured Text: rename the variable), so that no declaration it writes fails to
parse or to check. A function block's struct gains `new()`, its starting values (RU-26),
and `call(&mut self, cx)`, its call as the kernel makes it (RU-28), which a unit test uses
(RU-56).

**RU-23. The generated declaration.** For every Rust POU the build writes its Structured Text
declaration into `src/generated/rust_pous.st` (a Rust-first project's into
`src/generated/trust/rust_pous.st`, §14.1): the POU's kind, name, variable sections, types and
initial values, marked by the attribute `{attribute 'rust'}` before its keyword, the CODESYS
form of truST's other declaration attributes (specification 02 §3.1), and without a body. The
variables keep their order in the Rust item, which is their order in the instance (RU-27): a
new section starts where the section or the retention changes. A name with namespaces is
declared inside a `NAMESPACE` for each (IEC §6.9). An initial value is written as a
Structured Text literal of the variable's type (IEC §6.3.2, Table 5: `1.0E300`, `2.0` for a
real given as `2`):

```text
(* GENERATED by trust-runtime from rust/src/filter.rs - do not edit *)
{attribute 'rust'}
FUNCTION_BLOCK FILTER_EMA
VAR_INPUT
    EN : BOOL := TRUE;
    x : LREAL;
    alpha : LREAL := 0.1;
END_VAR
VAR_OUTPUT
    y : LREAL;
END_VAR
VAR
    primed : BOOL;
END_VAR
VAR_OUTPUT
    ENO : BOOL;
END_VAR
END_FUNCTION_BLOCK
```

trust-hir checks the project with these declarations as with any other: a Structured Text call of a
Rust POU is checked against them, the language server's hover, completion, references and rename
read them (specification 14). A POU marked `{attribute 'rust'}` has no statements, its body being
the Rust item; trust-hir reports a statement in one, and the attribute on a declaration that is not
a function, function block or program, as the error E310. A rename of a Rust POU from the
Structured Text side is refused with the advice to rename it in Rust, where its name lives.

**RU-24. Writing them.** `trust-dev rust declarations` writes the generated declarations from the
crate's sources, without compiling them: it reads the attributed items with the reader the
attributes use (`trust-plc-decl`), so the declarations and the compiled code agree by
construction. It writes the project's other generated Structured Text with them: a Rust-first
project's configuration (RU-67) and the services' heartbeats (RU-63). The VS Code extension runs it
when it opens the project and when a `.rs` file or the `trust.toml` of the project is saved, and
shows a failure with its report; the build runs it first (§3, step 1) and fails when a committed file differs from what
it writes, naming the command, so a project whose generated files are out of date never builds.

### 6.2 Data types

**RU-25.** A variable of a Rust POU has one of the types specification 44 §6.2 maps, written in
Rust as the SDK names them:

| IEC type | Rust type in a Rust POU |
|---|---|
| `BOOL` | `bool` |
| `SINT` … `LINT`, `USINT` … `ULINT` | `i8` … `i64`, `u8` … `u64` |
| `BYTE`, `WORD`, `DWORD`, `LWORD` | `Byte`, `Word`, `Dword`, `Lword` (bit strings, not integers) |
| `REAL`, `LREAL` | `f32`, `f64` |
| `TIME`, `LTIME` | `Time`, `LTime` |
| `DATE`, `LDATE`, `TOD`, `LTOD`, `DT`, `LDT` | `Date`, `LDate`, `Tod`, `LTod`, `Dt`, `Ldt` |
| `CHAR`, `WCHAR` | `Char`, `WChar` |
| `STRING[n]`, `WSTRING[n]` | `Str<n>`, `WStr<n>` |
| an enumeration | a Rust `enum` with `#[trust_enum]` and explicit values |
| `ARRAY[a..b] OF T` | `Array<T, A, N>`: the `N` = b − a + 1 elements, indexed from `A` as Structured Text indexes them |
| a structure | a Rust `struct` with `#[trust_struct]`, every field of a type of this table |
| a structure, an enumeration, a type with named values or an interface of the project's Structured Text | its binding, `st::POINT`, `st::MODE`, `st::I_RUN` (RU-39) |
| a function block instance | a field of a function block's type, Rust or Structured Text (§8) |
| `REF_TO T` | `Ref<T>`; a reference to a function block or class instance of the project's Structured Text, `Ref<st::TON>` (RU-39) |
| `VAR_IN_OUT` of `T` | a function's or a method's parameter `InOut<T>`; a function block's field `#[in_out]` of type `Ref<T>` (RU-29) |

The SDK's `Date`, `Tod` and `Dt` and their long forms hold what the areas store (milliseconds since
1970-01-01, a time of day's since midnight, nanoseconds for a long form), which `from_millis` and
`as_millis`, or `from_nanos` and `as_nanos` for a long form, make and give, and are built, split and
moved by a duration with the program library's code, as `CONCAT_DATE`, `SPLIT_DT`, `ADD_DT_TIME`
and the other functions of IEC §6.6.2.5.12 and §6.6.2.5.13 (Tables 36 and 37) are in Structured
Text, with their faults: `from_ymd`, `ymd` and `day_of_week` of a date, `from_hms` and `hms` of a
time of day, `new`, `from_parts`, `parts`, `date` and `tod` of a date and time, `checked_add`,
`checked_sub` and `since` where Structured Text adds, takes away and subtracts them.

`Str<n>` and `WStr<n>` (`Str` alone is `Str<80>`, as `STRING` is `STRING[80]`) are values the POU
owns, its text and its length, which the generated code reads from the instance's string and writes
back, its length and the 0 after its text as Structured Text's writes leave them (DEV-039). A write
into one (`set`, `from_text`) keeps the longest prefix of whole characters its capacity holds, as
every write of Structured Text does (specification 10 §2.3.1); `as_bytes`, `as_str`, `as_units` and
`chars` read it.

`Array<T, A, N>` names its length rather than its upper bound because Rust's constant generics
cannot compute a length from two bounds (stable Rust refuses `[T; B - A + 1]`); `Array<f64, 1, 10>`
is `ARRAY[1..10] OF LREAL`, and `Array<Array<i16, 1, 3>, 1, 2>` is `ARRAY[1..2] OF ARRAY[1..3] OF
INT`. `get` and `get_mut` give the element at an index or `None` outside the bounds, never a
panic; `as_slice` and `iter` give the elements in order.

An enumeration is a Rust `enum` whose variants hold no data, each with an explicit value within
`INT`, that derives `Clone` and `Copy` and is marked `#[trust_enum(name = "MODE")]`, its name a
Structured Text type's as `#[trust_fb]`'s is a POU's (RU-22). The generated declarations declare it
before the POUs, without `{attribute 'rust'}` since it has no body:

```text
(* GENERATED by trust-runtime from rust/src/modes.rs - do not edit *)
TYPE
    MODE : (Off := 0, Auto := 1, Manual := 5);
END_TYPE
```

a closed enumeration (specification 02 §3.1) whose values are the variants' names and values. A
variable of it holds one of its values, as Structured Text's rules keep it to; a value none of its
variants has, which only a write through a pointer can leave, reads as its first variant, the type's
default (IEC §6.4.4.2). A Rust POU's variable of one of the crate's types names it by its Rust name,
which the declarations write as the type's Structured Text name; a name that no type of the crate
has is refused when the declarations are written.

A structure is a Rust `struct` with named `pub` fields, each of a type of this table and with its
initial value as a variable's (`#[init]`, RU-26), that derives `Clone` and `Copy` and is marked
`#[trust_struct(name = "POINT")]`. The generated declarations declare it before the POUs as a
structure of Structured Text with its fields in their order (IEC §6.4.4.6):

```text
(* GENERATED by trust-runtime from rust/src/geometry.rs - do not edit *)
TYPE
    POINT :
    STRUCT
        x : LREAL;
        y : LREAL := 2.0;
    END_STRUCT;
END_TYPE
```

A variable of it starts at its fields' initial values, the structure's default. The generated code
reads it from the structure as it lies in its area into the Rust value, field by field, an array of
structures element by element, and writes it back so (RU-28); it builds the value by the struct's
path, which is `pub` through its modules or re-exported at the crate's root as a POU's is (RU-22).

A field of another Rust type is refused at the declaration with the table's types. Generic types
(IEC §6.4.3) are not declared by a Rust POU; a Rust function may be generic in Rust only when it is
not a POU.

**RU-26. Initial values.** A variable's initial value is given by `#[init(...)]` with a literal of its
type, which the generated declaration carries as the variable's Structured Text initializer, so the
build computes it into the starting memory (specification 44 §7.4) as for Structured Text. A variable
without `#[init]` starts at the type's default (IEC §6.4.2, Table 10). The literal of a bit string
is an integer within its bits (`#[init(0x0F)]`, declared `16#0F`), of a `CHAR` an ASCII character or
a byte (`'A'`, `b'\xE9'`), of a `WCHAR` a character of one UTF-16 code unit, of a `TIME` or an
`LTIME` an IEC duration in a string (`#[init("T#1.5s")]`, declared `T#1s500ms`; IEC §6.3.4), of a
`STRING[n]` or a `WSTRING[n]` a text whose UTF-8 bytes, or UTF-16 code units, `n` holds
(`#[init("pump 1")]`, declared `'pump 1'` with `$` and the quote as `$$` and `$'`, a control
character as `$` and its code, and every other character as itself; IEC §6.3.3, Table 7), of an
array a list of its leading elements, each an initial value of its element's type, the others at
their default (`#[init([1, 2, 3])]`, declared `[1, 2, 3]`; specification 10 §2.3), of an
enumeration one of its variants (`#[init(Mode::Auto)]`, declared `Auto`), and of
a date, a time of day or both, or a long form of one, an IEC literal of its kind in a string, its
prefix short or long (`#[init("D#2024-02-29")]`, `#[init("TOD#12:30:15.25")]`,
`#[init("DT#2024-02-29-12:30:15")]`; IEC §6.3.5, Table 9), naming a date and a time of day that
exist, in whole milliseconds or, for a long form, nanoseconds, and declared with its type's own
prefix (`DATE#2024-02-29`, `LTOD#12:00:00.000000001`). A Rust
POU has no code that runs at a restart: its starting values are its declared values, as the
standard's are.

### 6.3 The instance and the call

**RU-27. Where an instance lies.** A Rust function block's instance is laid out by specification 44
§7.2 like a Structured Text instance: the variables in declaration order, with the alignment of
their types, its retained variables (`#[retain]`) in `R`, the rest in `P`. The generated
declaration is the layout's source, so the symbol table (specification 44 §5.7) names every variable
of a Rust instance, its type and its offset: Live Values, the debugger's variables, the HMI, the
services, retain and online change see a Rust instance as they see any other (§11).

**RU-28. The call.** A Structured Text call of a Rust function block is the standard's call (IEC
§6.6.3.4): the caller writes the inputs, the block's body runs, the caller reads the outputs. The
body sees its instance as the Rust struct it declared: the SDK copies the instance's variables from
the area into the struct before the body and copies the struct's variables back after it returns
`Ok`. Of a variable whose address another one's overlaps (specification 03 §5), only the elementary
values that the body changed go back, in the order of their declarations, each in one step with what it
shares (specification 44 §7.7): one that the body left alone may be older than what the body gave
another of its variables there, or than what code that it called wrote. On `Err` the variables the body
changed stay as the area held them before the call, and the
fault ends the scan (RU-14). A function is called with its inputs by value and its in-outs as
`InOut<T>`, and returns its result; it has no instance.

**RU-29. In-outs and references.** A function's or a method's in-out is the caller's variable itself
(IEC §6.6.1.2.2, specification 44 §7.3), which may be a variable of the caller's frame: an
`InOut<'_, T>` for the length of the call, whose `get()` reads the variable and `set(value)` writes it.
A function block's in-out keeps the reference of its last call (specification 44 §7.3), as a
Structured Text block's does: a field `#[in_out]` of type `Ref<T>`, which the call sets and the body
reads but never rebinds. A `Ref<T>`, of such an in-out or of a `REF_TO` variable or input, reads and
writes the variable it names through the SDK, `get(cx)` and `set(cx, value)`, which make the checks
specification 44 §6.5 makes: null (`NullReference`), the area, the offset and the extent and the
generation, or that the call whose variable it names still runs (`ReferenceLifetime`), and the type the reference names (`TypeMismatch`). `Ref::NULL` is
`NULL`; a reference is copied and compared as Structured Text's is (specification 44 §7.3). A write
through an in-out or a reference is made at once, as Structured Text's is, so a fault after it leaves
it written, while the instance's own variables stay as they were (RU-28). When the variable written so
lies at an address that another variable's overlaps (specification 03 §5, 44 §7.7), the other one holds
the value at once after a write through a `Ref`, and after one through an `InOut`, whose `set` has no
context, once the call has ended, also with a fault; within that call it may still have its old value. A function's or a method's
in-out of a string is the caller's string, which the CODESYS profile lets be of any capacity of its
family, as it lets a Structured Text function's (`docs/IEC_DEVIATIONS.md` DEV-035): `get()` reads its
text as an assignment to the in-out's own type does and `set(value)` writes as an assignment to the
caller's string does, each cut to the longest prefix of whole characters the target holds
(specification 10 §2.3.1). An in-out and a reference are values like any other: the crate's own
structures, arrays and lists hold them. A Rust POU takes no
reference of its own variables, which lie in its struct while it runs, not where a reference names
them.

**RU-30. EN and ENO.** A Rust function and function block have `EN` and `ENO` as specification 04
§EN/ENO gives every POU: `EN` = `FALSE` skips the body, and the body sets `ENO` through
`cx.set_eno(false)`; a body that returns a fault ends the scan whatever `ENO` says. A POU offers
them by declaring them (IEC Table 18's explicit form), so the generated declaration gives each Rust
POU the input `EN : BOOL := TRUE` before its own variables and the output `ENO : BOOL` after them;
the generated code moves the Rust item's variables by name, so its layout of them is the
declaration's (RU-27). An enabled call starts the context's `ENO` `TRUE`, and the generated code
writes it into the output when the body returns `Ok`, with the POU's result and outputs. A unit test
reads it with `cx.eno()`.

### 6.4 In the symbol table

**RU-31.** The symbol table marks each POU's language, Structured Text or Rust, by its
declaration's `{attribute 'rust'}` (RU-23), and the generated declaration names a Rust POU's source
file. A tool that shows a POU's source opens the Rust file for a Rust POU, at the item where the
build's reader of the project's crate finds it (§11.1).

### 6.5 Methods and interfaces

**RU-32. Methods.** A Rust function block has methods (`#[trust_method]` on a function of its `impl`
block), which IEC §4.3 lets another language program: inputs by value, in-outs as `InOut<T>`,
outputs as the method's `&mut` parameters, a result, access specifiers `PUBLIC`, `PRIVATE`,
`PROTECTED`, `INTERNAL` (IEC §6.6.5.9) as an attribute, `PUBLIC` when none is given. The generated
declaration carries each method's declaration without a body.

A method is a `pub fn` of an `impl` block of the block's struct, in the project's crate, with
`#[trust_method]` and its `#[budget]` (RU-46), named in Structured Text by its Rust name (an IEC
identifier, RU-22). Its parameters are `&mut self`, the instance, then the context `cx: &mut Cx`,
then its inputs by value, its in-outs as `InOut<'_, T>` (RU-29) and its outputs as `&mut T`, each
a name with its type, in the order of its declaration; its result is `Result<T, Fault>` with `T` of
§6.2's types, or `Result<(), Fault>` for a method without a result. `#[trust_method(private)]`,
`(protected)` and `(internal)` give its access specifier. A call of the method runs as the block's
body does (RU-28): on a copy of the instance's variables, which replaces them when it returns
`Ok`, as its outputs and its result reach the caller then; its outputs start at their types'
defaults, as a method's do at each call; on `Err` the instance stays as it was and the fault ends
the scan. The generated declaration carries each method after the block's variables, in the order
of the crate's `impl` blocks and their functions.

**RU-33. Interfaces.** A Rust function block may implement Structured Text interfaces
(`#[trust_fb(implements = "I_RUN, I_RESET")]`, IEC §6.6.6): the build checks that it has a method
of each prototype with its signature, and a call through an interface reaches the Rust method as it
reaches a Structured Text one (specification 44 §6.4, the dispatch by class id). A Rust POU holds
a value of an interface as a variable of the interface's binding, `#[input] pub runner: st::I_RUN`,
and calls its methods through it, `self.runner.START(cx)?`, as a call through the interface does
(RU-39).

`implements` names the interfaces separated by commas, each a Structured Text name with its
namespaces (IEC §6.1.2, §6.9) and each once; `#[trust_fb]` alone takes it, as a function implements
no interface. The generated declaration carries them in their order, `FUNCTION_BLOCK COUNTER
IMPLEMENTS I_COUNTER`, so the build checks the block as it checks a Structured Text block: a
prototype without the block's method, a method of another signature and one that is neither
`PUBLIC` nor `INTERNAL` are error E208 at the generated declaration, and so is an interface with a
property, which a Rust block cannot have (RU-34). An instance of the block is then assigned to a
variable of the interface, and the admission counts a call through the interface as the most Rust
work among the methods it can reach (RU-47).

### 6.6 What a Rust POU is not

**RU-34.** A Rust function block does not extend a function block or class (`EXTENDS`), and no
Structured Text function block or class extends a Rust one: an instance of a derived type lies as its
base's instance first (specification 44 §7.2), with bodies and methods that the generator binds and
dispatches across both, which a body in another language cannot join. The build refuses either with
this reason. A Rust POU has no `ACTION`s and no `PROPERTY`s (specification 04); a method gives the
same.

## 7. Rust programs (tier 2)

**RU-35.** A Rust program is a struct with `#[trust_program]` and `impl Body` as a function block
has, with `#[input]`, `#[output]`, internal and `#[retain]` variables. Its generated declaration is
a `PROGRAM` marked `{attribute 'rust'}` without a body. A configuration runs it like any program:
an ST-first project names it in its `CONFIGURATION` (`PROGRAM Axis WITH Fast : AXIS_CONTROLLER;`,
IEC §6.8.1, Table 62), a Rust-first project in `trust.toml` (§14.2). Its instance lies in the
instance area, retained variables in `R`, and its program connections (IEC Table 62 features 8 and
9) bind its inputs and outputs to directly represented or global variables as for a Structured Text
program. It has no in-outs, which its connections do not bind here, and no `EN` or `ENO`, which no
program has (RU-30); the generated code reads its variables from where the instance and the retained
area hold them before its body and writes them back when the body returns `Ok`, as a block's
(RU-28), and its budget counts once for each activation of its task (RU-47).

**RU-36. The deviation.** IEC §4.3 rule 4 requires a program's declaration to "use the mechanisms
defined for the IL, ST, LD, or FBD language"; a Rust program's declaration does (it is the generated
Structured Text declaration), but its body is Rust, which the rule does not allow for a program as
it allows it for functions, function blocks and methods. DEV-048 in `docs/IEC_DEVIATIONS.md` records
this, by the owner's decision of 15 November 2026 that Rust programs are part of truST.

**RU-37.** A Rust program has no methods of a program (specification 04 §4) and no `VAR_TEMP`; its
body's locals are Rust locals on the task's stack.

## 8. Calling Structured Text from Rust

**RU-38.** A Rust POU calls Structured Text functions and function blocks of the project and of its
libraries, and holds Structured Text function block and class instances as fields:

```rust
#[trust_fb(name = "TANK_GUARD")]
pub struct TankGuard {
    #[input] pub level: f64,
    #[output] pub alarm: bool,
    hysteresis: st::HYSTERESIS,          // a Structured Text function block of the project
}

impl Body for TankGuard {
    fn body(&mut self, cx: &mut Cx) -> Result<(), Fault> {
        self.hysteresis.input.IN = self.level;
        self.hysteresis.call(cx)?;
        self.alarm = self.hysteresis.output.Q;
        Ok(())
    }
}
```

**RU-39. The bindings.** The build generates the crate `trust_st` (layer 1, §9.2), a library named
`st`, with a Rust function for each Structured Text function the crate calls and a Rust struct for
each Structured Text function block type it holds, whose fields are the block's inputs and outputs
and whose `call(&mut self, cx)` is the standard's call, as RU-38's example makes it. It lies in the
project's `build/trust_st/`, outside version control (the folder's own `.gitignore` says so):
`trust-dev rust declarations` and every build write it, and the extension writes it when it opens the project and when its sources change, so
rust-analyzer and `cargo test` find it (§16.3); its code is the same for every target and image: the
debugger's statement hooks (specification 44 §13) are its cargo feature `hooks`, which the build turns
on for a debug image, and a `SIZEOF` of an address follows the pointer width of the target it is
compiled for. Every writer takes the project's build lock once and holds it until the build
or the writing of the declarations ends (specification 11 §6.8.1d). A crate that
calls Structured Text names it in `[dependencies]`, `trust_st = { path = "../build/trust_st" }`
(`build/trust_st` in a Rust-first project), and the build refuses a crate that writes `st::` without
it, naming the line, as it names RU-08's. The crate names each Structured Text POU it calls,
`st::SCALE(cx, x)` or `use st::{SCALE, HYSTERESIS};`, which tells the build what layer 1 holds;
`use st::*`, which hides them, is refused. A POU or a data type in a namespace (IEC §6.9), as a
library's are, has its binding in a module of the namespace's name, nested for a namespace in
another: `st::Motion::MOVE_BY(cx, axis, d)`, `st::Motion::AXIS`, `use st::Motion::{MOVE_BY, AXIS};`.
A path names the longest of its prefixes that names a POU or a data type, so `st::MODE::RUN` names
the enumeration `MODE`. A crate's own `st`, a `mod st` or an `… as st`, is what
its `st::` names, as Rust resolves it, so such a crate calls no Structured Text; one that also names
the bindings is refused at its own `st`, which Rust could not tell from them. A call runs the Structured Text on the kernel's context
that the SDK's `Cx` keeps, so its statements count against the activation's budget and stop at
their breakpoints (RU-52); no Rust code reaches that context (RU-11, RU-20). A Structured Text function
block held by a Rust instance lies inside the Rust instance in the area, as a nested instance lies
in a Structured Text one (specification 44 §6.2), so the symbol table, Live Values and online change
see it. It is the Rust POU's own variable, a field `name: st::X` (`st::Motion::X` for a block in a
namespace) of a function block or a program without `#[input]`, `#[output]` or `#[init]`, not an array of blocks (a reference to one is a `Ref<st::X>`, below); a
function, a method and a structure hold none; rustc refuses one elsewhere, as a held block's or
class's binding is no `trust_plc::Value`, which the binding of a structure, an enumeration, a type
with named values or an interface is. Each call of the Rust POU reads the block's inputs
and outputs from its instance into `input` and `output`; `call` gives the instance `input`, runs
its body and takes its outputs into `output`; when the Rust POU returns, `input` goes back to the
instance, as Structured Text's assignment of an instance's input does, and `output`, which only the
block writes, does not. An input whose address another variable's overlaps goes to the instance, at a
call and when the Rust POU returns, where the Rust POU changed it since the block last had it (RU-28).

A binding passes each value as the Rust type of RU-25's table that a Rust POU's variable of its
type has, an array of several dimensions, `ARRAY[1..2, 1..3] OF INT`, as the array of arrays of
them, `Array<Array<i16, 1, 3>, 1, 2>`, which lies as specification 44 §6.2 lays it out. A
function's parameters follow `cx` in the order the function declares them: its inputs
by value, its in-outs as `InOut<'_, T>` (RU-29), which the function's writes reach as Structured
Text's do, also when it faults, and its outputs as `&mut T`, which take its outputs when it
returns; its result is the binding's `Result<T, Fault>`. A held block's inputs and outputs are the
fields of `input` and `output`, by their Structured Text names, and its in-outs fields of `input` of
type `Ref<T>` (RU-29), which `call` gives the instance as Structured Text's call binds an in-out
(specification 44 §7.3); one left `NULL` ends the scan where the block reads it, as Structured
Text's does. A held block's `PUBLIC` methods (IEC §6.6.5.4; Table 48 features 5a to 5d: a method
is `PROTECTED` unless it says otherwise), its own and those it inherits, are methods of its binding,
`self.meter.ADD(cx, 1.5)?`, whose parameters and result pass as a function's do: such a call gives
the instance `input`, runs the method on the instance as Structured Text's call of it does (IEC
§6.6.5.4.4), and takes the instance's outputs into `output`; layer 1 holds each of them. A class
instance (IEC §6.6.5) is held as a block's is, its binding without `call`, as a class has no body:
its `PUBLIC` methods are what the Rust POU calls. A structure, an enumeration or a
type with named values of the project's Structured Text has a binding of its own in layer 1 when a
call or a held block passes it or the crate names it: `st::POINT`, a Rust struct of its fields, each
`pub`, named as Structured Text declares it and of the type this table gives it; `st::MODE`, a Rust
enum of the enumeration's values, each with its value; and `st::LIGHT`, a Rust struct of one value of
the base's type in this table, since a type with named values holds every value of its base
(IEC §6.4.4.3.1, specification 02 §3.2), with each named value as its constant, `st::LIGHT::RED`;
an enumeration that gives two of its names one value, which a Rust enum cannot hold, has this form
too.
Each derives `Clone`, `Copy`, `Debug` and `PartialEq`, an enumeration and a type with named values
also `Eq`, so that a `match` names their values, and its `Default`, which is also its
`trust_plc::Declared` default, is the value a variable of the type starts at: the declared initial
values of a structure's fields and the declared initial value of an enumeration or a type with named
values, else its first value (IEC §6.4.4.2.2, §6.4.4.3.2, §6.4.4.6.2, Table 11; specification 44
§6.7). The crate makes and reads their values to pass them, `st::POINT { X: 1.0, Y: 2.0 }`,
`st::MODE::RUN` or `st::LIGHT::RED`; a value of an enumeration that none of its values has, which
only a write through a pointer can leave, reads as its default, as one of the crate's enumerations
does (RU-25). A structure or an enumeration that the crate declares (RU-25) and a call or a held
block passes has such a binding too, `st::POINT` beside the crate's own `Point`, since layer 1,
compiled before the crate, cannot name the crate's type: the crate converts its values into the
binding's and back, a structure field by field and an enumeration value by value.

An interface of the project's Structured Text (IEC §6.6.6) has a binding of its own in layer 1 when
the crate names it or a call, a held block or another binding passes it: `st::I_RUN`, the value of
a variable of the interface, which is a reference to an instance that implements the interface, or
`NULL` (IEC §6.6.6.5.1), and lies as a reference (specification 44 §6.4, §7.3). It derives `Clone`,
`Copy` and `Debug`; its `Default`, also its `trust_plc::Declared` default, is `st::I_RUN::NULL`, the
value such a variable starts at; `is_null()` tells `NULL`; and two of its values are equal when they
name the same instance or are both `NULL`, as Structured Text compares them (IEC §6.6.6.5.1). It is
a `trust_plc::Value`, so a Rust POU holds it in any of its variables, `#[input] pub runner:
st::I_RUN` among them, which a Structured Text caller gives an instance (`runner := PUMP_1`), and
a call or a held block passes it as any value. A block or class instance that the Rust POU holds or
names through a reference is a value of each interface its block or class implements:
`st::I_RUN::from(&self.pump)` is the reference to it (IEC §6.6.6.5.1). Each method of the interface and of the interfaces
it extends (IEC §6.6.6.6) is a method of the binding, `self.runner.START(cx, 10)?`, whose parameters
and result pass as a function's: the call reaches the method that the class of the instance it names
has, as Structured Text's call through the interface does (IEC §6.6.8; specification 44 §6.4), and a
`NULL` value or one that names no instance ends the scan with the fault Structured Text's call has
(IEC §6.6.6.5.2; specification 44 §6.5). Layer 1 holds each method that such a call can reach
(RU-40), so the build refuses the binding of an interface that a Rust function block implements
(RU-33), naming the chain, since layer 1 is compiled before the crate.

A reference to a function block or class instance of the project's Structured Text, `REF_TO TON`
(IEC §6.4.4.10.1), is a `Ref<st::TON>` (RU-25) in any variable of a Rust POU and in what a call or a
held block passes; a Structured Text caller gives it `REF(timer)`. Its `get(cx)` gives the block's
binding, which names the instance the reference names, with its inputs and outputs as they are;
that binding's `call` and its `PUBLIC` methods run on the instance as Structured Text's call through
the reference does, the body or the method of the instance's own class when a block derived from
the one referenced has its own (IEC §6.6.8; specification 44 §6.4), and what the Rust POU writes
into `input` reaches the instance when `call` or a method gives it. `get` of `NULL`, or of a
reference that names no instance, ends the scan with the fault of Structured Text's dereference
(specification 44 §6.5). Such a reference has no `set`, as an instance is no `trust_plc::Value`.
Layer 1 holds the block's body, or its body's dispatcher, and the methods its binding calls (RU-40).

**RU-40. What can be called.** `st::` names the project's Structured Text functions, function
blocks and classes, its interfaces and its structures, enumerations and types with named values, those the crate declares
among them (RU-39): a name of none of them, or of a Rust POU, is refused where the crate writes it. The build puts every
Structured Text POU that a Rust POU calls or holds, with every POU those call, into layer 1, compiled
before the project's crate (§9.2); a call through an interface or a reference reaches every method
that can be there (specification 44 §6.4). A POU of layer 1 that calls a Rust POU, directly or
through others, would make the layers a cycle; the build refuses it, naming the chain from the call
(`st::HYSTERESIS at rust/src/tank.rs:14 calls HYSTERESIS, which calls FILTER_EMA (Rust)`). Composition across the two languages in both directions goes through a program's order on
its task and through variables, which the cycle's rules keep consistent (specification 10 §4).

## 9. The build

### 9.1 Steps

**RU-41.** `trust-runtime build` (and every command that builds: `play`, `run`, `trust-dev test`, the
extension's Compile) builds a project with a crate, or one that selects a library with a crate
(RU-90), in these steps, before specification 44's image:

1. **Declarations** (RU-24) of the project's crate and, in a Rust-first project, the configuration
   (§14.3): written, and compared with the committed files; a difference fails the build, naming
   the command. A project without a crate has none.
2. **Check:** trust-hir checks the whole project, the generated Structured Text with it.
3. **Layers** (§9.2): the generator writes layer 1 and layer 3 as crates in the build folder.
4. **Compilation** (§9.3): the bundle's `cargo`, with the lock of RU-92, compiles layer 1, the
   project's crate when there is one, the libraries' crates and layer 3 for each target of the deployment, with
   specification 44 §4.5's flags, and links the module.
5. **Checks** on the linked module (§9.4), then specification 44's image.

### 9.2 Layers

**RU-42.** Layer 1 is every Structured Text POU, data type and global a Rust POU reaches (RU-40),
with everything those reach; the project's crate depends on it as the crate `trust_st`. Layer 3 is
the rest: the Structured Text POUs that call Rust POUs or nothing of Rust, the programs, the
configuration, the entry points and the areas' types; it depends on layer 1, on the project's crate
when there is one, and on the crate of each library the project selects (below). A project in which Rust calls no Structured Text has an empty layer 1. Every global and
every area type lies in layer 1 when a Rust POU names one (§11.2), so that both layers see one
definition of each.

Layer 3 calls the block families of each library's crate (RU-90, specification 44 §8.11). It generates entries only for the families the program
instantiates, and it gives each family's code the kinds the program instantiates as constants of the
build, so that a kind without an instance links none of its code: a program with `Comm.TcpClient`
alone links no server or UDP code, and a program without Comm's blocks links none of Comm's
(specification 52 RC-20). How a library's crate declares its families and receives those kinds is
§4.5's.

### 9.3 Compilation

**RU-43.** The build compiles the scan crate graph with the bundle's `cargo` and `rustc`, offline
when the sources are vendored or cached (RU-10), every crate with specification 44 §4.5's flags.
Before it compiles, the build checks the project's crate when there is one (RU-08), each library's
crate (RU-90) and
the graph as cargo resolves it for the module's target: a crate outside the SDK and the crates the
SDK is built from that has a build script or is a procedural macro (RU-09), or whose sources hold
`unsafe` code (RU-20), or whose library has a name that RU-20 keeps for others, is refused,
naming the crate, and for `unsafe` code the file and the line.

The build looks for `unsafe` code in the text of a crate's files, as the compiler reads it, so a
comment or a string that says "unsafe" is none; no procedural macro of the graph writes code, so a
crate has no other. (The compiler's lint alone cannot do this: it passes over the code that a macro
of one crate writes into another.) Before the compile it looks for the keyword in every Rust file in
the folder of the crate's library. After the compile, before the image, it looks for all that RU-20
names in every file that the compiler read for the crate, as the compiler lists them in its
dependency file: also one outside that folder, which a `path` attribute or `include!` takes in. A
Rust file among these that the build cannot read is refused, naming it. The list does not say how
the crate takes a file, so one whose name does not end in `.rs` counts as code when all of it reads
as what `include!` takes, items or an expression: a README that is the crate's documentation is
none. The name of one of RU-20's attributes counts in an attribute and among the arguments of a
macro, which can make an attribute of it, and `global_asm` counts everywhere, so a crate that has
another use for these names is refused too. The check is for code written in good faith; it does not
find what a crate hides from it on purpose, and which crates a project takes stays the user's
decision. The user's own `cargo` and toolchain are never used (§16).

The generated crate of layer 3 is a cargo package that depends on the project's crate when there is
one and on the libraries' crates, with the SDK's crates patched to the toolchain's sources whatever
version a manifest names (RU-12), and the build compiles from the lock of RU-92. The package and
cargo's target folder lie in the build's folder of the target, `build/native/<target>/` in the
project, which `.gitignore` lists, so a second build compiles only what changed.

**RU-44. Diagnostics.** A Rust compiler error or warning of the project's crate is reported by the
build with its `.rs` file, line, column and message (`rustc`'s JSON diagnostics), and the VS Code
extension shows it in the Problems panel at that place, with the source `truST (rustc)`. A crate
warning does not fail the build; a `-D warnings` of the crate's own does. The build reports no
warning of the crates.io crates that the bundle vendors (RU-74), as cargo reports none of a crate it
takes from crates.io. A compiler error of a library's crate is reported as the project's crate's
are, naming the library too; its warnings are not reported, as a dependency's are not.

### 9.4 Checks on the linked module

**RU-45.** After the link and before the image, the build checks the module and fails with a message
that names the Rust function or item when one breaks a rule, and the library when it is one of a
library's crate:

| Check | How | Message names |
|---|---|---|
| No panic (RU-14) | specification 44 §8.6's check of the panic machinery, then the call graph back from it, through the functions of `core` and `alloc` that call it, to the first function outside them; the generated function of a Rust POU is never inlined, so code of the POU inlined into it is named by the POU | each Rust POU (its file and line) or other function that can panic, what panics, and the form that returns a fault instead (`trust_plc::checked::div`, `get`, `ok_or(...)?`) |
| No changing `static` (RU-13) | the module's writable data sections outside the areas, by symbol; in a WebAssembly module (specification 44 §4.4) every piece of its data outside `.rodata`, by the section and the symbol that the linker's map names | the `static` |
| No constant with addresses (RU-13) | what else lies in those sections and pieces; the constants of the module's LLVM code whose value names a function or another constant | each Rust POU (its file and line) or other function that uses one, and the forms without addresses |
| No recursion through Rust (RU-18) | the call graph's cycles (specification 44 §8.5), with each function's direct call of itself read from its call instruction, and with the calls through function pointers | the cycle's functions, and those that call through a pointer in it |
| No target library math (RU-17) | calls of the target library's inexact functions (`sin`, `exp`, …) outside `trust-plc-lib` | the function and `trust_plc::math` |
| The stack bound (specification 44 §8.5) | the frames of the Rust functions count as the generated ones do, also of those called through a pointer | as today |

## 10. Time

**RU-46. Budgets.** A Rust function, function block or program declares `#[budget("<duration>")]`,
the longest it may take for one call on the slowest of its project's targets. `trust.toml` may lower a
budget for one target or deployment, never raise it. A Rust POU without a budget is refused by the
build: Rust code is not counted by the statement budget (RU-21), so its declared time is the only
bound the build can check.

**RU-47. Admission at build.** For each task the build adds up the declared budgets of the Rust
programs on it and, for each Rust function or function block call in its Structured Text, the
budget times the most calls the scan can make of it: one for a call outside a loop, the bound of a
`FOR` loop with constant bounds times the calls in its body, and no bound for a call inside another
loop. A task whose Rust work, so counted, exceeds its interval, or that calls a Rust POU in a loop
without a bound, gets a warning at build that names the task and the calls; the deployment's
profile (`trust.toml` `[timing] profile`) makes it an error in `production`, a warning in
`development` (the default). The calls are counted through the Structured Text that makes them:
its programs, functions and function blocks, their methods, actions and properties, and the
function block instances the task runs on their own (IEC §6.8.2), each counted as often as the
scan can reach it. A call that can run one of several bodies (a method that a derived type
overrides, a method of an interface, the body of a function block that another extends) counts the
most Rust work among them, since the build knows every type of the program; a call on a variable
that holds an instance of the type itself (one the POU declares, not an input or an in-out, which
a caller fills) or through `SUPER^` runs that type's body. `trust-runtime build` prints each
warning.

**RU-48. Evidence.** `trust-dev rust bench` runs each Rust POU of the project on a device or the
simulator with the inputs of its `#[bench_case]` cases (or the declared initial values) and records
the longest time of each into `trust.toml` `[timing.measured]`, with the device's identity and the
image's hash. A `production` profile requires a measurement no older than the image for every Rust
POU on the deployment's device type, and uses the larger of declared and measured in RU-47's sum.
In detail:

- **Cases.** A Rust function, function block, method or program takes `#[bench_case(...)]`, one
  attribute for each case, below or above its POU's attribute as `#[budget]` is:
  `#[bench_case(x = 1.0e6, alpha = 0.001)]`. The attribute is not called `bench`, as this
  specification first had it: `bench` is Rust's own benchmark attribute, which the prelude's glob
  import cannot shadow. A case gives values to inputs of the POU, a function's or a method's
  parameters and a function block's or a program's `#[input]` fields, and, except for a program,
  whose instances the configuration declares, to its in-outs, whose variable the bench provides;
  each value is written as `#[init(...)]` writes it (RU-26). An input or in-out that the
  case does not name takes its declared initial value, and a POU without a case is measured with
  one case of its declared initial values. The build refuses a case that names anything else, a
  name twice, or a value its type cannot take, at the case's line.
- **The run.** `trust-dev rust bench` builds the project's program with its crate as a debug image,
  in which each Rust POU's longest call is recorded (RU-49), and runs it in the simulator, on the
  computer, or with `--device <endpoint> --target <target>` on a device by stepped scans, whose
  replies give the records (specification 11 §6.8.1), as `trust-dev test` runs the project's tests
  (specification 22). The bench takes `--sources` as the build does (specification 11 §6.8.1d),
  once for each source folder in place of `src/`. On a device, a program's case gives values of the
  kinds a step's inputs carry (a `BOOL`, an integer, a bit string, a real, a `TIME`, an `LTIME` or a
  `STRING`). A value of another kind ends the case as a fault does. Each case calls its POU once a
  scan for 1,000 scans, or `--scans <n>`, on one
  instance, so that a function block keeps its state from one call to the next as on the PLC: a
  function's or a function block's case from a test program the bench generates, a method's on an
  instance of its block at its declared initial values, and a program's on each of its instances,
  those the project's configuration declares or, in a project without one, its one instance
  (specification 04), with the case's inputs written into the instance before each scan of its
  task. The bench measures the methods that Structured Text can call, `PUBLIC` and
  `INTERNAL` ones; a `PRIVATE` or `PROTECTED` method of a Rust function block is called only by
  its block's Rust code, since no Structured Text extends a Rust block (RU-34), so its time is
  part of its caller's and it has no measurement of its own. A POU's measured time is its longest
  call over all its cases. A case whose call ends with a fault measures nothing: the command names
  the case and the fault and records no time for its POU. The command also names each POU whose
  longest call exceeds its budget for the target (RU-46).
- **The record.** For each POU it measured, the command writes the entry of the target it ran on
  into `[timing.measured]`, keyed as `[timing.budgets]` is (a method by its block's and its own
  name, `"AXIS.JOG"`): `longest`, the measured time in nanoseconds; `code`, the hash of the code it
  measured (below), which identifies the image; and `device`, where it ran: `computer` in the
  simulator, and on a device the runtime ID that its `status` reports. The command keeps every other
  entry and every comment of the file. It compares `code` before building the image and before
  writing the record, holding the project's build lock from the second reading until it has written
  `trust.toml`. If they differ, it writes nothing and says that the project's code changed
  while it was measured and to measure again.
- **A current measurement.** `code` is the SHA-256 of what the image is built from: the project's
  Structured Text sources selected for this build (including any chosen with `--sources`),
  the files that its Rust code comes from, the version of the bundle, which
  fixes the SDK, the vendored crates and the pinned `rustc` (§16), and the target. The Rust code is
  that of the project's crate, of its libraries' crates (RU-90) and of each crate in a folder that
  one of these or a cargo configuration of the project names (RU-75), without the toolchain's own:
  of each crate its `Cargo.toml` and the lock of RU-10, every Rust file but those of its `tests`,
  `benches` and `examples`, every file below `src/`, and each other file that a string of these Rust
  files names, as `include_str!("../table.csv")` and `#[path = "../shared/gain.rs"]` do; and with
  them the cargo configurations, and the lock and the manifest of a cargo workspace that the crate
  belongs to. The build follows folder links and counts files named by `include!`, `include_str!`,
  `include_bytes!` and `#[path]` even when their names have no extension. In an include macro,
  `concat!` gives the name by joining its own string literals in order.
  `trust.toml`, which holds the measurements, and where the project lies are no part of
  it. The bench's generated test programs
  and the choice of a debug or a release image are no part of it, so that the image the bench
  measures and the image a deployment builds have the same `code`; a change to any of these files
  makes the measurement older than the image. A build computes it from the same files. The
  deployment's device type is the build's target.
- **Production.** In a `production` profile (RU-47) the build refuses the image when a Rust POU or
  method that the tasks' scans can call, one whose budget RU-47's sum counts, has no current
  measurement for the build's target, and names each such POU and the command that measures it,
  `trust-dev rust bench`, with the build's `--sources` when given and with `--device` and `--target`
  for a device's target. RU-47's sum then takes for each of them the larger of its budget for the
  target (RU-46) and its measured time.
  After compiling and linking, the build computes `code` again and refuses the image if the crate's
  code changed, asking for another build.
  The images that `trust-dev test` and `trust-dev rust bench` build are never deployed, so they need
  no measurement even when they hold no test programs. Their sum takes the budgets. A `development`
  profile neither requires measurements nor uses them.

**RU-49. On the device.** The kernel measures each Rust POU's call time in a debug image and reports a call that exceeds its declared budget as the event
`rust_budget_exceeded` with the POU's name, the time and the budget (specification 11's events),
without ending the scan; the watchdog (NX-11) still ends a scan that overruns the task. The
generated code of a debug image reads the kernel's monotonic clock (specification 44 §8.2,
`clock`) before and after each call of a Rust POU and keeps, in the kernel's record of the POU, its
longest call and its calls over its budget for the image's target (RU-46, with `trust.toml`'s
lowering), which the image's Rust POU table gives (specification 44 §5.13). The generated code
names a POU only by its number in that table, the same in every target's image, so that layer 1
stays one text (RU-39). A release image measures nothing. A POU that runs over its budget in every
scan would displace every other event of the store, as the four events of every scan would
(specification 11, the event store), so the kernel reports a POU's first call over its budget and,
after it, only a call over its budget that is longer than every call of the POU before it;
`tasks.stats` gives each Rust POU's budget, longest call and calls over budget (specification
11).

## 11. Tools

### 11.1 VS Code and the language server

**RU-50.** The language server treats `src/generated/rust_pous.st` as part of the project. The
file is read-only: the extension marks it so for VS Code (`files.readonlyInclude`), which refuses an
edit of it, and its header names the Rust source to change instead. "Go to Definition" of a Rust POU,
or of a method of a Rust function block, opens the Rust item in its `.rs` file, from its attribute
to its name, and "Go to Declaration" its generated declaration. The extension recommends rust-analyzer for a project with a crate and writes
its settings (§16.3); it never needs it.

**RU-51.** Create Project (specification 25 §3.2) offers three starts: a Structured Text project as
today, a Structured Text project with a Rust crate (`rust/` with one example function block and its
call in `Main.st`), and a Rust-first project (§14). `trust-runtime new --rust` and `--rust-first`
make the same.

### 11.2 Debugging and monitoring

**RU-52.** A Rust POU's body is one step for the debugger (specification 44 §13.2): a breakpoint is
set on Structured Text statements only, "step into" a call of a Rust POU steps over it, and a pause
inside a Rust body happens at the next Structured Text statement. The debugger shows a Rust
instance's variables (RU-27) in Variables, Watch and Live Values, where they are written and forced
as any variable is (specification 44 §13.3), with the Rust POU's source as the instance's location.

**RU-53.** A fault in Rust code is reported as specification 44 §8.6 reports a fault, with the
calling statement and, beside it, the Rust POU's name, the fault's code and detail, and for
`RustFault` the number the POU chose. Live Values, the runtime's status and the debugger show it
with these.

**RU-54.** Global variables and directly represented variables reach a Rust POU only through its
interface: inputs, outputs, in-outs, or a program's connections (IEC Table 62). A Rust POU does not
name a global by name: what a Rust POU reads and writes is what its declaration says, which keeps a
Rust POU testable alone (§12) and its effects visible in the generated declaration.

### 11.3 The HMI, services and the control link

**RU-55.** Every variable of a Rust instance is in the symbol table, so HMI bindings (specification
39), the control link's variable reads and writes, the historian and the services (§13) reach it by
its path, as they reach a Structured Text variable.

## 12. Testing a project with Rust

**RU-56. Unit tests in Rust.** The project's crate has Rust tests (`#[test]`), which a user's own
`cargo test` runs on the computer with the standard library (RU-19). `trust_plc::test` gives them a
`Cx` of a simulated task (its logical time, interval and task) and runs a function block's or a
program's call as the kernel does: `let mut fb = FilterEma::new(); fb.x = 1.0; fb.call(&mut cx)?;`. A unit test runs
the POU's Rust code, not the program. `test::task(interval)` is the context of the task 0 at the
logical time 0 with that interval, and `test::advance(&mut cx)` moves its logical time on by the
interval, as the task's next activation does; `test::cx()` is an activation outside a task, at the
logical time 0 with the interval `T#0s`. A function's or a method's in-out takes a variable of the
test's own, a `Cell` of a value of any of its types, a structure's too:
`InOut::new(&Cell::new(point))`, which the call reads and writes as it does the caller's variable
(RU-29). A unit test's context holds no program, whose memory the Structured Text a Rust POU calls
or holds runs on (RU-38, RU-39): such a call ends with the fault `ModuleInternal`, and a test of it
runs the program, a machine test with `trust-sim` (RU-58), as a PLC's unit tests of Structured Text
run in the PLC.

**RU-57. Project tests.** Structured Text test POUs (specification 04) call Rust POUs like any POU and
run with `trust-dev test`, which builds the project with its crate through the bundle and runs the
tests in the simulator (specification 22). A Rust test of the project's crate that needs the whole
program uses `trust-sim` (RU-58).

**RU-58. Machine tests in `cargo test`.** `trust-sim` runs a project's program with its simulated
plant under a Rust test: the test writes and forces values, runs cycles or logical time, reads
outputs and any variable by its path, and sees faults:

```rust
#[test]
fn guard_raises_alarm_above_90() -> trust_sim::Result<()> {
    let mut plant = trust_sim::Project::open("..")?.simulator()?;
    plant.write("P1.level", 95.0)?;
    plant.run_cycles(3)?;
    assert!(plant.read::<bool>("P1.alarm")?);
    Ok(())
}
```

- **The runtime that runs it.** The installed trust-runtime runs the program, in a simulator process
  of the test's own (`trust-runtime simulate`, specification 11 §6.8.1, "Simulator for machine
  tests"): the project's build and its simulation (`simulation.toml`, specification 46) on the
  runtime's own scan loop, as `trust-runtime run --simulation` runs them, with the plants' work
  before and after each scan (specification 46 §2) and the writes, forces, faults and restarts of a
  run. Its logical time moves only when the test asks, so a test gives the same result on every run
  and every computer, and an hour of plant time takes only the time its scans take. `trust-sim`
  holds no runtime code: it is a client of the simulator over the process's standard input and
  output (`trust-runtime-client`), and needs no port, socket or token. Each simulator is a process
  of its own, which ends when the test drops it, so the tests of one `cargo test`, which run in
  parallel, never share one (§21, decision 15).
- **Finding the runtime.** `Project::open` takes the runtime that the environment variable
  `TRUST_RUNTIME` names, else `trust-runtime` on the `PATH`, else the runtime of the newest truST
  extension in the extension folders of VS Code and its editions. It refuses a runtime whose version
  is not `trust-sim`'s own, naming both versions and the runtime's path, since the SDK's crates and
  the runtime are released together (RU-12); a runtime it cannot find is an error that names the
  places it looked. A test may name its runtime instead (`Project::open_with_runtime`), as a CI job
  that builds trust-runtime itself does; that runtime's version is checked alike.
- **The build.** `Project::open` builds the project with `trust-runtime build`, the build the
  extension runs (the generated Structured Text and the project's crate through the bundle), once
  in a test process however many of its tests open the project. A build that fails is the test's
  error, with the build's messages.
- **Time and cycles.** The simulator starts the program cold at the logical time 0. A cycle is one
  cycle of the resource, as `trust-runtime run` runs it: one every `cycle_interval_ms` of logical
  time (`runtime.toml`), with the tasks due then in priority order (specification 10 §4.3) and then
  the programs without a task. `run_cycles(n)` runs `n` cycles; `run_for(t)` runs the cycles due
  within `t` of the current logical time and ends at its end; `now()` is the logical time. The wall clock that `CURRENT_DT` reads is the logical time from
  1 January 1970 UTC, so that it too is the same on every run.
- **Values.** A path names a variable as the debugger and Live Values name it (`P1.level`, a global
  by its name), and a value is a Rust value of the variable's type: `bool`, the integers, `f32` and
  `f64`, text, and `trust_plc`'s times and dates. `write` writes before the next cycle, as the
  debugger's `set` does, and `force` holds a value until `release`, as Live Values' `var.force`
  does, both on the variable's `global:<path>` target (specification 11 §6.8.1, "Variable mutation
  targets"); `read` reads what the last cycle left (`variables.read`). A path that names
  no variable, or a value its variable's type does not take, is an error that names the path, the
  value and the type. `call` calls a method of an instance through an interface its type
  implements, as a screen's command does, and returns the method's result (specification 11
  §6.8.1, `method.call`): a test presses a sequence's Start as the operator does. Its inputs are
  given by name, each a Rust value as `write` takes one (`Inputs::new().with("Setpoint", 21.5)`),
  and an input not given takes its declared initial value; a method without a result returns `()`,
  and a result of another kind than the test asks for is an error that names the method.
- **Faults.** A cycle that faults ends `run_cycles` or `run_for` there, at that cycle's logical
  time, which `now()` then gives, with an error that names the fault and, when the image has them,
  its POU, the statement's file and its line (specification 11, the fault entry), such as `the
  cycle at 5s faulted: division by zero in Main at src/Main.st:17`, and the project's fault policy then acts as in a run (`[runtime.fault]`):
  a halting fault leaves the resource faulted, with its safe state applied for `safe_halt`, until
  the test restarts it warm or cold (a run in the meantime runs no cycle, while `run_for`'s time
  passes), and a test that expects the fault matches the error and reads the values.
- **Documentation and examples.** The crate's API reference shows each of these in a whole example
  that runs as a doc test, and the user guide teaches, step by step, a machine test of a realistic
  example project, whose machine tests CI runs: `examples/room_heating/machine-tests`, a crate of
  the workspace that names trust-sim at the release's version as a user's tests do, which CI's test
  job runs with the trust-runtime its build made named in `TRUST_RUNTIME`. The version bump moves
  that pin with the release, as it moves an example crate's pin of `trust-plc` (RU-08, RU-12).

**RU-59. Cycle traces.** A trace records a resource's cycles so that a replay can run them again
(RU-60). It holds the program's state at its first cycle, and for each cycle everything that came
into the program from outside and what the program put out. The runtime records a trace on demand
(`trust-runtime ctl record`). When `runtime.toml` names a length (`[runtime.trace]
flight_recorder`), it also records always, into a ring that it keeps as the fault's trace when the
resource faults. A trace is a `.trusttrace` file (Appendix C); specification 11 §6.8.1, "Cycle
traces", gives the requests.

- **Its start.** The program's memory at the start of the trace's first cycle, before that cycle's
    writes: the areas of specification 44 §7.1, `%I` to `P`, without the stack. It holds each force
    then in effect with the value the program took for it, also when another force holds over it.
    It also holds the recorded image's tables that name that memory: its area, task, I/O
    binding, symbol and type tables and its string pool (specification 44 §5.5 to §5.8), with which a
    replay carries the state into another build (RU-60).
- **Each cycle.** A trace holds, for each cycle:
    - the cycle's logical time;
    - each task activation in it, in the order the tasks ran, with the task's logical time
        (`TIME()`, the kernel's `now_ns`, specification 44 §8.2). The programs without a task are one
        activation after them (specification 10 §4), of the image's task record for them
        (specification 44 §5.6);
    - every change made to the program from outside before the cycle, in the order the runtime
        applied it, with its source. A change made between two cycles, such as a method call or a
        screen's write (specification 39 §18), is the next cycle's; one made before the trace's
        first cycle is in its start state:
        - a variable's write: the control link's `set`, `var.write` and `variables.write`, a
            screen's write, Control Studio's, a service's (RU-63), the mesh's, a protocol server's
            such as OPC UA's, or a plant's, the measurement it gives a `Control.PID` instance
            included (specification 46 §13.2);
        - a force set or released, on a variable or on an address, in the cycle it is set or
            released before, not in each cycle it holds. The releases come first, once for each
            target released, then the forces set, in the order they hold. A replacement keeps its
            place. A target released and forced again comes last when it is forced again;
        - an address's write: a one-shot write, the control link's `io.write` or Control
            Studio's, or a plant's feedback at an address;
        - a method call, a tool's (`method.call`) or a screen command's (specification 39 §21.2),
            with each input as a Structured Text literal: a tool's as its request gave it, and a
            screen's as IEC 61131-3 writes the value (Tables 5 to 8), an enumeration's value after
            its type's own name and `#` (`Mode#Auto`, §6.4.4.2); and each reading of the wall
            clock (`CURRENT_DT`) that the call made, in order, since a call between two cycles
            reads the clock between them;
    - the input image as the cycle's scan sampled it, and the output image the cycle wrote, `%I`
        and `%Q` whole: the bytes that the program has. Those that the drivers exchange after them
        for the program before an online change (specification 44 §12.2) are no part of a trace;
    - each reading of the wall clock (`CURRENT_DT`) in the cycle, in order. The wall clock is the
        one input from the platform that is not memory (specification 44 §8.2), so a replay gives a
        program what it read;
    - the fault that ended the cycle, if one did.
- **Its identity.** The running image's SHA-256, its sources' hash and its target (specification
    44 §5.2, offsets 32 and 20), the device's identity and platform (`runtime_id`), the runtime's
    version, the resource's name and cycle interval, the runtime's count of cycles at the trace's
    first, the number of cycles, and why the trace ended.
- **On demand.** `trust-runtime ctl record (--cycles <n> | --duration <t>) [--task <task>] [--out
    <file>]` records the next `n` cycles of the resource, or those in the next `t` of logical time.
    With `--task` it counts the runs of that task instead, and still records every cycle until
    then, since a replay needs them all. It writes the trace to `<file>`, by default
    `trace-<UTC date and time>.trusttrace` in the current folder, and prints its path, cycles and
    size; Ctrl+C ends the recording and keeps what it holds.
- **When a recording ends early.** A recording ends early when the resource stops, restarts or
    faults (the faulted cycle is the last), when the program changes online, and when the program
    pauses at a breakpoint, a pause or a step. A scan that a breakpoint or a step held ends a
    recording on demand `paused` with the cycles before it, even when that scan faults. The flight
    recorder starts again after the held scan and keeps no trace of a fault in it.
- **The flight recorder.** With `[runtime.trace] flight_recorder = <n>`, the runtime always keeps
    the last `n` to `2n` cycles. It keeps their records, and the program's state at the first of
    them, which it takes every `n` cycles: the memory and the forces as the cycle before that one
    left them, so that a change made between the two cycles, which the start state of a recording
    on demand holds, is the first cycle's change here. A replay applies it before the first cycle
    either way. A record that does not fit ends its `n` cycles early; the fault's trace then starts
    at the next `n`, since it cannot join cycles across the lost one.
    - When the resource faults, it keeps those cycles up to the faulted one as the fault's trace, and
        `trust-runtime ctl fault-trace [--out <file>]` saves it.
    - A runtime with a folder of its files (specification 11 §6.8.0a) also writes the trace there,
        as `traces/fault-<UTC date and time>.trusttrace`.
    - A chip keeps the trace in its memory until a reset.
- **Memory.** A recording, and the flight recorder at the resource's start, reserve their memory
    before they begin. A runtime that cannot give it refuses the recording, or starts without the
    flight recorder, and names the bytes needed and the bytes it has. A device's limit is reported,
    never cut (specification 34). A trace's records go into that memory between the phases of a
    cycle, which allocate nothing (specification 34 MEM-09). A recording whose records outgrow it,
    as many writes of long texts can, ends `memory_full`. One rule sizes its rooms on every
    runtime: a computer's (64 KiB of changes and 256 wall-clock readings in a cycle, 64 KiB of
    forces at the start, 64 KiB for one written value, and 4 MiB more for the whole recording),
    each at most a share of the memory the runtime has, where it knows it: a sixteenth for a
    cycle's changes and for the forces, a sixty-fourth for a cycle's readings, a thirty-second for
    one value and a quarter for the recording. The memory a chip has for a recording is its free
    heap less what it keeps beside any program (specification 34 MEM-12) and less what an online
    change of the program that runs takes beside it, the program's figure less its stack bound
    (specification 44 §12.3), so that a recording, and the trace it keeps when it ends, never takes
    the working memory the chip needs nor an online change's: a recording whose rooms together
    would need more, as one of many cycles can, is refused before it reserves any, with the bytes
    it needs.
    The free heap is the heap's data regions, which a recording's rooms come from however large
    they are; a chip's program region holds programs only (specification 44 §10.3). The flight recorder's two recordings each take
    the shares of half that memory, so that together they take what one recording would, and a
    recording on demand still fits beside them. A chip thereby records within its memory, and a
    cycle that outgrows its room ends the recording `memory_full` there as on a computer. A chip
    keeps an ended trace's records and serves its file part by part from them, the same file a
    computer writes.
- **Every runtime.** A chip records, keeps and serves traces as a computer does (specification 34
    STATE-08).

**RU-60. Replay.** `trust-dev replay <trace> [--project <path>]` builds the project from its
sources as they are now and replays the trace in a simulator (`trust-runtime simulate`, RU-58),
without the simulation's plants.
The replay starts from the trace's state. It runs cycle by cycle with the trace's logical times,
task activations, changes from outside, input images and wall-clock readings, and compares each
cycle's output image with the trace's (specification 11 §6.8.1, `simulator.replay`).

- **The start.** A build whose area, symbol and type tables and string pool equal the trace's lays its memory out
    as the recorded program did, and takes the recorded memory byte for byte. Another build takes it
    as an online change carries a running program's state into a new one
    (specification 44 §12.2, the copy plan, worked out between the trace's tables and the build's
    image). Every variable the build declares under the same name, with a type that holds its value,
    starts with it; the rest start with their starting values; references follow their variables.
    The report lists what the build could not carry over, as an online change's
    `online_change_value` events do. The trace's forces start in effect.
- **Each cycle.** The simulator runs the trace's cycle at its logical time:
    - It activates the build's tasks of the same names, at the trace's task times, in the trace's
        order. A task the build lacks is reported once and skipped.
    - It applies the cycle's changes from outside before the cycle, as the runtime applied them. A
        method call reads the wall clock as it read it when it was recorded: its readings in
        order, the last one again when the build's call reads the clock more often; a call that
        read none reads the last reading the replay gave. A variable, address or method the build
        lacks is reported once and skipped. A write of part of a variable (C.6, kind 8) writes its
        bytes at their offset and leaves the rest of the variable as it is, when the build declares
        the variable with the type the trace names, compared without case. A build that declares
        another type, or bytes that reach past the variable's end, is reported once and the write
        skipped: bytes laid out for one type would mean something else in another. A whole value that
        a link or library code wrote (C.6, kind 1 from source 8) comes back as its bytes too when the
        variable's type has the same shape in the build (specification 44 §12.2), so that a `NaN` and a
        text of any bytes are what they were. A build that declares another type, or an enumeration's
        values with other numbers, takes it as it takes a tool's write or force, by the rules of an
        online change (specification 44 §12.2). Each enumeration takes the value of the same name in
        the destination type, also in an array or a structure. A text must fit whole and a number
        exactly, also an integer in a `REAL` or `LREAL`. Otherwise the replay skips the write or
        force, leaves the variable as it was and reports the refusal once.
    - It gives the scan the trace's input image, the bytes both images have at the same offsets,
        and the trace's wall-clock readings in order, the last one again when the build reads the
        clock more often.
    - It compares the output image after the cycle with the trace's, by the trace's located output
        variables at their addresses.
- **The result.**
    - **A replay that matches** every cycle prints the cycles it ran and ends with 0.
    - **At the first cycle whose outputs differ,** it reports that cycle and its logical time; each
        output that differs, with its name, its address, the trace's value and the build's; and how
        many later cycles differ too. It ends with 1.
    - **A trace or build it cannot replay** ends it with 2 and the reason.
    - **A trace that ended with a fault** expects the build's fault at the same cycle. A fault in
        another cycle, or none, is a difference. The report names each fault as specification 11's
        fault entry does: the runtime's text, then where the program raised it, ` in <POU> at
        <file>:<line>`. The build's place comes from its own tables; the trace's from the build's
        tables when the build has the trace's sources, whose statements are the recorded ones, and
        otherwise only ` in <POU>`, from the recorded program's symbols, which the trace keeps.
        A trace's fault keeps no detail, so its text leaves out the numbers that a fault's text
        such as `array index 9 out of bounds [1..4]` would hold.
    - **A cycle that a library fault ended** (C.6, sites 1 and 2) is replayed without library code
        (specification 52 RC-50): the replay applies the cycle's changes as recorded, the writes of
        the exchanges before the fault among them, then raises the recorded fault where the runtime
        raised it, at the cycle's exchange point, so that the cycle runs no task, and compares no image,
        since the cycle reached neither the input sample nor the output sample (C.6). The report
        names the fault from the trace's own tables, whatever the build: its library, its family, its
        part and, for an instance, its kind's type and its path (specification 44 NX-32). Since the
        replay raised it as recorded, that cycle is no difference, and the report has a note of it:
        `cycle <n> ended with a fault of library code, raised as recorded: <text> in the <part> of
        <library>/<family>`, then for an instance `, <block> <path>`. The text of a misuse is
        `library code misused a function of the kernel`, since the numbers that name the function
        are not in the trace. The simulator is then faulted as the device was, with the error of the
        recorded code. Its own fault entry, and a recording that runs meanwhile, give the recorded place
        when the build's tables of library code, types and names equal the trace's, and else none, since
        the recorded numbers name something else there.
    - **What was replayed.** The report names it, from the sources' hash and target of the trace and
        of the build (an image's build time makes every build's SHA-256 its own):
        - the same program: the same sources, built for the same target;
        - the same program for another device: the same sources, another target;
        - a changed program.

        For the first two, NX-04 makes every difference a determinism fault or an input the trace did
        not hold, and the report says so.

- **In `cargo test`.** `trust_sim::Replay::open(path)?.run(&project)?` replays a trace in a
    simulator of the project, as RU-58 runs one. It returns `Ok(())` when the outputs match, and
    otherwise an error with the report. A trace from commissioning thereby becomes a test of the next
    change. `sim.fault_trace()?` gives the flight recorder's trace of the simulation's last fault (the
    project's `[runtime.trace] flight_recorder`): the bytes of its `.trusttrace` file, each part's
    CRC-32 and the whole file's SHA-256 checked as `trust-runtime ctl fault-trace` checks them, or
    `None` before a fault. A test that faults on purpose thereby keeps the cycles before the fault,
    and a replay of them shows the fault again.
- **Documentation and examples.** The user guide's machine-test page (RU-58) teaches recording a
    trace of the example `room_heating` and replaying it. The example keeps that trace with its
    machine tests, which replay it in CI, and the guide says how to record it again after a change
    that is meant to change the outputs.

## 13. Rust services (tier 3)

**RU-61.** A service is an ordinary Rust program (`[[bin]]`, the standard library, any crate,
threads, `async`), built with the user's own Rust, which runs on a computer beside a runtime and
reaches it only over the control link (specification 11 §6.8). None of §5's rules applies to it; it
can never stop or slow a scan. Building it takes the computer's standard library and the computer's
linker (Xcode's command-line tools on macOS, a C compiler on Linux, Visual Studio's build tools on
Windows), as any Rust program does: rustup gives the first and names the linker it needs. The
toolchain bundle builds programs only; it carries neither (RU-74), and truST cannot ship the
linkers (owner, 20 November 2026).

**RU-62. The SDK.** `trust-service` gives a service a connection to a runtime through the control
client trust-runtime uses (`trust-runtime-client`, the shared client of specification 11 §6.8), with
the runtime's authentication, and typed access to the program's variables by their paths: read,
write, subscribe (a read at a period the service chooses, of a set of variables in one cycle's
snapshot), with every value's cycle, logical time and quality: a read is specification 11 §6.8.1's
`variables.read`, one completed scan's values of the set, and a write its `variables.write`, of the
variables the service's `writes` names (RU-63), which the next cycle's start writes together. The bindings are generated from the
symbol table of the deployed image (`trust-dev service bindings`), so a service names
`plant::P1::level` and gets an `f64`.

A service connects by its name, `Service::connect("recipe")`: the SDK reads `[services.<name>]` of
the project's `trust.toml`, in the folder `TRUST_PROJECT` names or else the current folder, and takes
its `endpoint`, the service token in its `credentials` file (a path relative to the project,
specification 11 §6.9.6) and its `heartbeat`; `Service::connect_with` takes the same settings from
the service's own code. `endpoint` is optional. Without it the service connects to the endpoint that
the project's running runtime published in its endpoint file (specification 11 §6.8.0a), as every
client finds it there: every running runtime publishes the endpoint it bound, its platform's default
with the free port chosen at its start included, so a project's service needs no endpoint of its
own, and its runtime needs no TCP endpoint and no token in the project's files. The service still
presents its own service token, never the token its runtime generated. Without `endpoint`, a project
whose runtime has published no endpoint file, as when it is not running or could not write the file
(specification 11 §6.8.0a, `control_endpoint_file_unavailable`), is refused with `[services.<name>]
names no endpoint, and no runtime of the project has published one: no endpoint file at <file>`, and
one whose endpoint file does not read with the reason; a service that names its runtime's endpoint
is never sent elsewhere. A connection answers one request at a time. `Service::read` gives one
completed scan's values with the scan's number, its logical time, the resource's state and the
quality, each value read as a Rust value of its declared type (`bool`, the integers, `f32` and
`f64`, `String` and, from a `TIME` or an `LTIME`, `Duration`); `Service::write` writes a set of
values; `Service::subscribe` reads a set at the period the service chooses, each read one completed
scan; `Service::start_heartbeat` sends `service.heartbeat` at the service's `heartbeat` period, naming
that period (`period_ms`), on a connection of its own until it is dropped, so that the service's
own work never delays its heartbeat (RU-63), and its runtime can tell how old its last heartbeat
may be (RU-64; specification 11 §6.8.1a, "Service clients"). A heartbeat that came late, as a slow runtime answers it, is followed one period
later by the next, and the ones it missed are not sent, as a task does not replay missed activations
(specification 10 §4.3); a period of zero is refused. `trust-service` and `trust-runtime-client` are published on crates.io with every
release, at its version, so that a service, which the user's own Rust builds, gets them there
(RU-61).

`trust-dev service bindings <name> --out <file>` writes the bindings of the service `name`: a Rust
module, generated from the symbol table of the image the project's build writes (`program.tpi`), that
names each variable of the program the service can read, so that the compiler checks a service's
paths and types against the program. A program instance is a module named as the configuration
names the instance (`P1`), a global a constant of the file's top module, a structure's or a block
instance's variable a module of its members, at any depth, and each elementary variable a constant
named as the program declares it (`level`), whose Rust type is its declared type's (`bool`, the
integers, `f32` for a `REAL`, `f64` for an `LREAL`, `String` for a string, a character and an
enumeration, `Duration` for a `TIME`, `i64` for a date or a time of day, its count as
`variables.read` gives it), so that `plant::P1::level` reads an `f64`. An array and a
reference are left out, as they hold no single value; a service reads an element by its path. A
variable the service's `writes` names is a `Writable` handle, and only such a handle can be given to
`Service::set`, so that a service whose code writes another variable does not compile. The file
begins with the image's source hash; a build whose image no longer has a variable the bindings name
makes the service's next read of it the runtime's refusal, and running the command again makes the
compiler name it.

**RU-63. Freshness.** Every service in `trust.toml` `[services.<name>]` has a heartbeat variable that
the build declares as a global (`<name>_heartbeat : UDINT`) and the runtime adds one to each time the
service's SDK sends `service.heartbeat` with the service's token (specification 11 §6.8.1), which it
does at the period the service states (`heartbeat = "500ms"`). The globals lie in the generated file `services.st`
(`src/generated/services.st`, in a Rust-first project `src/generated/trust/services.st`): one
`VAR_GLOBAL` with a variable per service, in `trust.toml`'s order. `trust-dev rust declarations`
writes it, and removes it when `trust.toml` declares no service, and the build refuses a project
whose committed file is not what `trust.toml` declares, naming the command (RU-24), whether the
project has a crate or not (RU-07). A service's name is an identifier, so that its global is one.
A service's `writes` lists the variables it may write (`writes = ["Recipe.target", "Line.speed"]`),
by their paths as `variables.read` names them (specification 11 §6.8.1); every other variable is
the program's own. The build refuses a path that names nothing, a constant, an instance or a value
that is not elementary, and a variable that a service gives twice or that two services give, as a
variable has one service that writes it, naming the service and the path. Two paths give one
variable where they reach the same place with the same type: the same variable, member or element,
and also two members of a `STRUCT OVERLAP` at the same relative address, of one type, which share
their storage (specification 02 §3.6), and the same member or element below two such members. The
build keeps one type for each layout and meaning (specification 44 §5.8): a type that names another
type, `Code` of `TYPE Code : WORD; END_TYPE`, is that type, also as an array's element type, and
two subranges of one base with the same bounds are one type, whatever their names. So a member of
`Code` and a `WORD` at one address are one variable, and a member of a subrange of `INT` and an
`INT` there are two. A union's variants are variables of their own (§3.7). The services are read in the order in which
`trust.toml` first names each, and each service's `writes` in its order; the signed
image carries each service's `writes` (specification 44 §5.14), so that a chip holds a service to
them as a computer does. A service without `writes` writes no variable but its heartbeat. A
`[services.<name>]` holds only the settings Appendix B lists, `package`, `heartbeat`, `writes`,
`endpoint` and `credentials`: the build refuses another key, naming the service and the key, as
runtime.toml refuses an unknown key, so that a misspelt setting is never lost. The program library's function block `SERVICE_FRESH` (its
inputs the heartbeat and a timeout, its outputs `FRESH : BOOL` and `AGE : TIME`; specification 08
§5A) is the standard way
a program gates on a service's values; a program decides itself what it does when a service is not
fresh. A value a service writes is never more than the program's input: the scan never waits for a
service.

**RU-64. Running.** A service runs as its own process under the computer's service manager, and the
runtime never starts a service itself. `trust-dev service install <name>` puts the service of
`trust.toml` `[services.<name>]` under the system's service manager and starts it: from then on it
starts at every boot, without anyone logging in, and again 2 s after it ends, as the runtime's own
systemd unit restarts the runtime (`docs/deploy/systemd`). `trust-dev service uninstall <name>`
stops it and removes it. On every computer the service is called `trust-service-<name>`.

- **Rights.** Both commands change the computer's services, which takes root (Linux, macOS) or an
  administrator (Windows): on Windows, the right to create a service at the service manager. Without
  these rights they change nothing and print the command to run with them: `sudo` with trust-dev's
  own path, the project folder and the binary, so that the command needs neither the root account's
  `PATH` nor cargo; on Windows the same command without `sudo`, to run in a terminal opened as
  administrator. `install` checks everything below before it asks for rights.
- **The program.** `install` builds nothing, since under `sudo` a build would leave files of root
  in the project. It runs the binary that cargo's release build of `[services.<name>] package`
  wrote: the project folder holds that package's manifest (`cargo new --bin <package>` in it, or a
  member of the project's own Cargo workspace), and cargo's metadata names the package's one binary
  and its target folder, `<target>/release/<binary>`. It refuses a package the project does not
  hold or holds twice, a package without exactly one binary, and a binary that does not exist,
  naming the build: `cargo build --release --manifest-path <manifest>`.
- **Its settings.** `install` refuses a service whose `credentials` file does not exist, naming
  `trust-runtime ctl service-token <name> --out <file>` (RU-81): it could not connect. The service
  reads its settings itself when it starts: its working folder is the project folder, and its
  environment's `TRUST_PROJECT` names that folder, so that `Service::connect` reads the project's
  `trust.toml`, token and, without `endpoint`, its runtime's endpoint file (RU-62), and a new token
  needs no new install. A service without `endpoint` that starts before its runtime has published
  its endpoint, as at a boot, ends with RU-62's refusal and is started again 2 s later, until its
  runtime runs; a runtime that starts again on another port ends the service's connection, and the
  service finds the new port the same way.
- **Its account.** A service never runs as root or as Windows' LocalSystem. On Linux and macOS it
  runs as the user who owns the project folder, and `install` refuses a project folder of root; on
  Windows it runs as its own virtual account (below).
- **One service of a name.** A computer has one `trust-service-<name>`. `install` refuses it while
  it is installed for another project folder, naming `trust-dev service uninstall <name>`;
  installed for the same folder, it is replaced and restarted, as after a new build.
- **Linux:** a systemd unit, `/etc/systemd/system/trust-service-<name>.service`: `User=` the owner,
  `WorkingDirectory=` and `Environment=TRUST_PROJECT=` the project folder, `ExecStart=` the binary,
  `Restart=always` and `RestartSec=2`, after and wanting `network-online.target`, wanted by
  `multi-user.target`; then `systemctl daemon-reload`, `systemctl enable` and `systemctl restart` of
  the unit. Its output goes to the journal, `journalctl -u trust-service-<name>`. `uninstall` runs
  `systemctl disable --now`, removes the file and reloads.
- **macOS:** a launchd daemon, `/Library/LaunchDaemons/trust-service-<name>.plist`: `Label` the
  service's name, `ProgramArguments` the binary, `UserName` the owner, `WorkingDirectory` and
  `EnvironmentVariables` `TRUST_PROJECT` the project folder, `RunAtLoad`, `KeepAlive`,
  `ThrottleInterval` 2 s, its output and errors appended to `/Library/Logs/trust-service-<name>.log`,
  which belongs to the owner; `launchctl bootout` of an earlier one, `launchctl enable` and
  `launchctl bootstrap system` load it. `uninstall` boots it out and removes the file; the log
  stays.
- **Windows:** a service `trust-service-<name>` that starts automatically and that the service
  manager restarts 2 s after it ends, under its virtual account `NT SERVICE\trust-service-<name>`
  (never LocalSystem). Its program is a copy of trust-dev in the service's own folder,
  `%ProgramData%\truST\services\<name>\`, run as `trust-dev service run <name> --project
  <folder> --binary <binary>`, since an ordinary Rust program does not answer the service manager
  (RU-61). That copy answers the service manager and runs the binary as its child, in the project
  folder and with `TRUST_PROJECT`. It appends the child's output and errors to `logs\<name>.log` in
  the service's folder, stops the child when the service is stopped, and ends with a failure when
  the child ends, so that the service manager restarts it. The copy keeps the service when truST is
  updated, since the extension keeps trust-dev in a folder of each version. The service's folder
  also holds `service.toml` with the project folder and the binary, by which `install` knows the
  folder it was installed for and `uninstall` the access it gave. The virtual account exists while
  its service does: after creating the service, `install` gives it read and execute access to the
  project folder, the binary's folder and the service's folder, and write access only to the
  service's `logs` folder (`icacls`), so that the service cannot replace its own program, and then
  starts it. For a service installed for the same folder it stops the service, replaces the copy and
  the settings, and starts it again. `uninstall` stops the service, takes the access away while the
  account still exists, deletes the service, and removes the copy and `service.toml`; the log stays,
  as on macOS.

Devices & Connections shows a connected service as a client of its runtime, with its name and the
age of its last heartbeat. A service reaches a chip's runtime over the network as any client does;
a service does not run on a chip.

## 14. Rust-first projects

### 14.1 The project

**RU-65.** A Rust-first project is a Cargo package with `trust.toml`, and no hand-written
Structured Text:

```
cell/
  Cargo.toml          the crate (RU-08)
  Cargo.lock
  trust.toml          the configuration: tasks, programs, bindings (§14.2)
  runtime.toml        the runtime, as in every project
  io.toml             the I/O, as in every project
  trust-lsp.toml      the project for the Structured Text tools
  src/
    lib.rs            the Rust POUs
    generated/trust/  GENERATED, committed: rust_pous.st, configuration.st, services.st
  tests/              machine tests (RU-58)
```

`runtime.toml` and `io.toml` are the same files with the same tools as in every project
(specification 11, Devices & Connections): they are not generated, so every tool that edits them
works on a Rust-first project unchanged.

### 14.2 `trust.toml`

**RU-66.** A Rust-first project's `trust.toml` declares what a `CONFIGURATION` declares in Structured
Text (IEC §6.8): the resource, its tasks (`[tasks.<name>]` with `interval` or `event`, and
`priority`), its program instances (`[programs.<name>]` with `type`, the Rust program's name, and
`task`), its global variables (`[globals]`) and the bindings of variables to directly represented
variables (`[bindings]`: `"P1.start" = "%IX0.0"`, IEC's `VAR_CONFIG`). Appendix B gives the schema.

### 14.3 The generated configuration

**RU-67.** The build writes `src/generated/trust/configuration.st` from `trust.toml`: one
`CONFIGURATION` with its resource, `TASK`s, `PROGRAM ... WITH ...` instances, `VAR_GLOBAL` and
`VAR_CONFIG`, in the order `trust.toml` gives them, with the generated-file header. The file is
committed, and the build fails when it differs from what `trust.toml` gives (RU-41, step 1), so a
review sees exactly the configuration that runs. `trust-dev rust declarations` writes it with the
declarations (RU-24). The configuration and its resource bear `[resource] name`, the resource
`ON PLC`; a task is `TASK <name> (INTERVAL := <time>, PRIORITY := <n>)`, its interval a `TIME`
literal in the largest unit that holds it whole, or `TASK <name> (SINGLE := <event>, PRIORITY :=
<n>)` for an `event`, a `BOOL` global; the globals are the configuration's `VAR_GLOBAL`; and each
binding is a `VAR_CONFIG` entry `<instance>.<variable> AT <address> : <type>`, with the type the
Rust program declares. A value that Appendix B's schema does not take, a program that is no
`#[trust_program]` of the crate, a task, a variable or an address that does not exist, is refused at
`trust.toml` with its reason before anything is written. Every Structured Text tool reads it: the language
server, the run targets, Devices & Connections, the HMI Builder and the debugger work on a Rust-first
project as on any project.

**RU-68.** A Rust-first project may hold Structured Text libraries (`trust-lsp.toml`'s dependencies,
specification 19) and call them from Rust (§8), and may hold hand-written `.st` files beside the
generated ones: it is then a project of both languages, built the same way.

### 14.4 The daily loop

**RU-69.** A Rust-first project is worked with the commands of every project: `cargo test` (the
user's own Rust, RU-56, RU-58), `trust-runtime build`, `trust-runtime play` or the extension's Start
on the simulator, `trust-dev test`, `trust-runtime deploy` and the extension's run targets. There is
no separate CLI for Rust-first projects.

## 15. Sequences

**RU-70.** A Rust function block or program may run a sequence: sequential logic, which Structured
Text writes as an SFC or a `CASE` machine, written as straight-line Rust with `.await` at the points
where it waits for a later cycle:

```rust
#[trust_program(name = "PALLETIZER", sequence = "run")]
#[budget("80us")]
pub struct Palletizer {
    #[input] pub part_present: bool,
    #[input] pub gripper_closed: bool,
    #[output] pub close_gripper: bool,
    #[output] pub active_step: Str<16>,
}

#[trust_sequence]
impl Palletizer {
    async fn run(&mut self, s: &mut Seq) -> Result<(), Fault> {
        loop {
            s.step(&mut self.active_step, "WAIT_PART");
            s.until(|me: &Self| me.part_present).await;
            s.step(&mut self.active_step, "GRIP");
            self.close_gripper = true;
            s.until(|me: &Self| me.gripper_closed)
                .within(Time::from_millis(s, 2_000)?)
                .await?;
            s.wait(Time::from_millis(s, 500)?).await;
            self.close_gripper = false;
        }
    }
}
```

**RU-71. What it is.** `#[trust_sequence]` is a restricted sequence language with Rust's syntax, not
Rust's `async`: the attribute validates the body and lowers it to a state machine. No Rust future is
stored, no executor runs, and nothing waits inside a scan: each activation runs the sequence from its
wait point to its next one and returns. The sequence's state is a variable of the instance, `_seq`,
after the POU's own variables: its wait point `point` (0 at the top, then the wait point's number,
RU-72), the logical time `began` of the activation that began the wait, `done` when the body holds
an `s.all` (RU-72), `shape_<signature>` in the POU's state, which tells an online change whether the
sequence or one of its children changed (RU-73), and each local of the body, a variable of the same name and type, so that a local keeps its
value from one activation to the next. A local names its type (`let count: i16 = 0;`),
which the attribute cannot infer, and takes no name of the state's own fields in any case: `point`,
`began`, and `done` in a body that holds an `s.all`. The name
`_seq` takes the one leading underscore that an IEC identifier may have (IEC §6.1.2; two in a row
are not allowed, so `__seq` could not be declared). The state is in the symbol table: the debugger's
Variables view shows it, and `variables.read` and the HMI read it by its path,
`<instance>._seq.point` (Live Values lists only variables with an address, specification 25 §4.3).

How the Rust declares it: an attribute reads only its own item, so the struct's attribute cannot see
an `impl` block, and an attribute on a function inside one cannot declare a type. The struct
therefore names its sequence, `sequence = "run"` (as `implements` names what its methods provide,
RU-33), and `#[trust_sequence]` stands on the `impl` block that holds the `async fn`. The attribute
on the block declares the state's type, `<struct>Sequence`, a structure of `point`, `began` and the
locals; the struct's attribute adds `_seq` of that type as the POU's last variable, refuses a
variable of its own named `_seq` in any case, and implements `Body` by running the sequence, so the
POU has no `impl Body` of its own and each activation, a program's or a block's call alike, runs
the sequence. `s` is the POU's context (`Seq` is `Cx`): plain code passes it where a function or a
block call needs the context. Between two wait points a local is an ordinary variable of the
function: the activation reads it from `_seq` when it begins and writes it back when it reaches its
next wait point, and a fault discards the activation's changes with the rest of the instance's
(RU-28). A body that returns starts again at its top at the next activation, as a program's body
runs at each activation; a sequence that must stop waits at its end (`loop { s.next_cycle().await;
}`).

The generated declarations (RU-23) declare `_seq` as the POU's last variable, an internal one of
the structure `<POU>_SEQ` in the POU's namespace, whose fields are `point : UINT`, `began : TIME`,
`done : WORD` when the body holds an `s.all`, `shape_<signature> : BOOL` in the POU's state, and the
locals with their
types; the program's code builds the state from `<struct>Sequence` and
writes it back as it does any structure of the crate (RU-25), so that type must be reachable as
the POU is: a POU re-exported from a private module re-exports its state's type beside it. Each
child sequence (RU-72) has a state of its own, laid out as the POU's sequence's (`point`, `began`,
`done` when its body holds an `s.all`, and its locals), in a field of `_seq` named as the child,
after the POU's sequence's locals and in the order of the block's `async fn`s, its parameters before
its locals: the debugger shows `<instance>._seq.fill.point`. Its type is `<struct>Sequence<Child>` in Rust, the child's name in
upper camel case (`PalletizerSequenceFill`), and the structure `<POU>_SEQ_<CHILD>` in the generated
declarations, the child's name in capitals (`PALLETIZER_SEQ_FILL`). The declarations' writer
refuses a POU whose `sequence` no `#[trust_sequence]` block of its struct holds or names a child
sequence of it, and a block whose sequence no POU runs, each at its place.

**RU-72. Wait points.** The body awaits only the SDK's wait points: `s.next_cycle()`, `s.until(pred)`
(true at the start of a later cycle), `s.wait(t)` (the task's logical time advanced by `t`),
`s.all(...)` and `s.race(...)` of these, a child sequence of the same instance, and `.within(t)`
on any of them, which faults with `RustFault` when the wait outlasts `t` in logical time. A wait
begins at the activation that reaches its wait point, which then returns, and completes at a later
activation, never at the one that began it: `s.next_cycle()` at the next activation, `s.until(pred)`
at the first later activation at whose start `pred` holds, and `s.wait(t)` at the first activation
whose logical time is at least `t` after the one that began it. A wait point's number is its place
among the body's wait points, from 1.

`s.all(..)` and `s.race(..)` take two to sixteen members, each `s.next_cycle()`, `s.until(pred)`,
`s.wait(t)` or a child sequence with its arguments, `self.fill(s, ..)`, which all begin with the wait
point, and each member completes as it would alone: a plain wait at a later activation, a child when
it returns.
`s.all` completes at the activation at which the last of its members completes, a member that has
completed staying complete, as simultaneous sequences evolve each on its own and converge once each
has reached its end (IEC §6.7.5, Table 61, features 4a and 4b): `s.all(s.until(a), s.until(b))`
waits for `a` and for `b`, each at an activation of its own, where `s.until(|me| me.a && me.b)` waits
for one activation at whose start both hold. `s.race` completes at the first activation at which one
of its members completes, the first of them in the members' order when several do, as a selection of
sequences takes the first of its transitions that holds from left to right (IEC §6.7.5, Table 61,
feature 2a). `let won: u16 = s.race(..).await;` keeps that member's number, from 1, in the local
`won`. The state of a sequence whose body holds an `s.all` has `done : WORD` after `began` (RU-71):
the members of the `s.all` that the sequence waits at that have completed, bit 0 for the first, and 0
at every other wait point.

A child that is a member runs as part of its wait point. The activation that reaches the wait point
starts each child member in the members' order, from its top with its arguments, as a child awaited
alone starts, and each later activation that checks the wait point resumes each child member that has
not returned, in the members' order with the plain members. So `s.all(self.left(s), self.right(s))`
runs two child sequences side by side, as an SFC's simultaneous sequences of several steps each run
(IEC §6.7.5, Table 61, features 4a and 4b), and `s.race(self.fill(s), s.until(|me| me.stop))`
abandons the filling where it waits when the stop comes first: a child that loses a race is not
resumed, keeps what it last wrote, and starts at its top the next time it is awaited. A child member
that returns at the activation that began the wait point has completed there: an `s.all` all of whose
members do completes at once, and an `s.race` completes at once with the first child member in order
that does, starting no member after it. A child is a member of one `s.all` or `s.race` once at most,
as it has one state.

A child sequence is another `async fn` of the same `#[trust_sequence]` block, which takes the context
and, after it, parameters of the types a local takes (`async fn move_to(&mut self, s: &mut Seq,
target: f64) -> Result<(), Fault>`), and which a sequence of the block awaits as a wait point of its
own with an argument for each parameter, `self.move_to(s, 25.0).await?;`: the child's fault is the
fault of the sequence that awaits it. A parameter is a variable of the child's state, as a local is:
the activation that reaches the wait point evaluates the arguments once, before the child starts,
and sets the parameters from them, which keep their values across the child's waits. A child runs as a call would: the activation that reaches the wait
point runs the child from its top to its first wait point, and the sequence that awaits it goes on
at the activation at which the child returns, at once when the child returns without waiting, so
moving part of a sequence into a child changes nothing about when anything happens. While the child
waits, the sequence that awaits it waits at that wait point, which began at the activation that
reached it, for its `.within(t)` (`self.fill(s).within(t).await?`). Each time it is awaited, a child
starts at its top with its state as a restart leaves it (RU-73), its parameters then set. The POU's
sequence, which its struct names (RU-71), is the one `async fn` of the block that no other awaits,
and takes no parameter, as its POU's activation runs it; every other is a child, and no sequence
awaits itself, directly or through other children, as each sequence has one state.

`.within(t)` faults at the first activation whose logical time is more than `t` after the one that
began the wait, a wait of exactly `t` being still in time, with the wait point's number as the
fault's number and `t` and the time waited, in milliseconds, as its two numbers (Appendix A), as an
SFC names the step that overran its time. It stands last before `.await` and limits the whole wait
point, the members of an `s.all` or an `s.race` together. An activation that resumes a wait checks
`.within(t)` first: a wait that would complete more than `t` after it began faults, as it came too
late. It then checks the wait, an `s.all`'s members that have not completed and an `s.race`'s until
one completes, in the members' order. A wait point's arguments, `t` and the predicate, are evaluated
at each activation that checks them. A predicate is a plain function of the instance, without a wait
point. A wait point stands as a statement of its own (`s.wait(t).await;`, `....within(t).await?;`,
`let won: u16 = s.race(..).await;`). The attribute refuses any other `.await`, an `.await` inside
another expression, an `async` block or closure, a future of another crate, a loop that can run
without reaching a wait point (a child sequence counts as one only when every way through it waits
before it returns, an `s.race` only when every child member does, and an `s.all` when one of its
members does), a `for` loop with a wait point in it (its iterator would have to survive the
wait), an `if let` or a `while let` with a wait point in it (its binding would have to live across
the wait), a labelled block with a wait point in it (its `break` would leave the wait behind), a
`break` with a value out of a loop that holds a wait point, an `s.all` or an
`s.race` with fewer than two members or more than sixteen, a member that is not `s.next_cycle()`,
`s.until(..)`, `s.wait(..)` or a child sequence or that has a `.within` of its own, a child that two
members of one `s.all` or `s.race` await, a value from a wait point other than
`s.race`, a local of `s.race`'s member number whose type is not `u16`, a local without its type, two
locals of one name in one sequence, a local that takes a name of the state's own fields (RU-71), a
parameter of the POU's sequence, a child's parameter that is not one name with its type or that
takes the name of a local or of the state's own fields, a child awaited with another number of
arguments than it has parameters, a child awaited without `?`, a call `self.name(s, ..)` that names
no `async fn` of the block, a sequence that awaits itself, directly or
through other children, two `async fn`s of a block that no other awaits, a child whose name is no
IEC identifier, is a reserved word, begins with an underscore or names a field of the state of the
POU's sequence (`point`, `began`, `done`, a local, another child) in any case, and a variable of the
POU named `_seq` in any case, each with its place in the body.

**RU-73. Restarts and changes.** A cold or warm restart starts every sequence at its top, as an SFC
starts at its initial step (IEC §6.7); a sequence that must resume keeps its progress in retained
variables of its own and reads them at its top. An online change keeps a sequence's state when the
changed code has the same wait points (each named by `s.step` or, unnamed, by its order) and the same
locals across them, and otherwise starts the sequence at its top and says so in the change's report
(specification 44 §12).

The state's member `shape_<signature> : BOOL` carries this, with no rule of its own in the change:
`<signature>` is eight hexadecimal digits of the 32-bit FNV-1a hash of the lines of the POU's
sequence and then of each child sequence in the block's order, each child's after a line `child
<name>`. A sequence's lines are a line per wait point, `wait <step>` with its step's name or `wait
#<number>`, a line per parameter of a child, `parameter <name>: <type>`, and a line per local, `local
<name>: <type>`, each name in small letters and each type its IEC type, in the body's order, each line
ending in a line feed.
The member starts `FALSE`, and an activation that finds it `FALSE` starts the sequence at its top,
with the state as a restart leaves it, and sets it. A change carries it by its name, as any variable
(specification 44 §12.2): when the wait points and the locals are the same, so is its name, and the
state goes on as the change carried it; when they changed, the member is new, `FALSE`, which the
change's report lists as a new variable, `<instance>._seq.shape_<signature>`, and the sequence's next
activation starts it at its top, its children's states with it. Only the POU's state has the member:
a change of a child starts the whole sequence at its top, as the sequence that awaits the child
evaluated the child's arguments when it started it and would not evaluate them again.

## 16. The toolchain and the user's own Rust

### 16.1 The bundle

**RU-74.** The toolchain bundle (specification 44 §4.6) gains, for every computer platform:
`cargo` of the pinned release; the SDK's procedural macro library (`trust-plc-macros`), which the
release builds for that platform with the pinned compiler, a Linux platform's against glibc 2.28 so
that it loads on every Linux the packages support (specification 24); the sources of the SDK crates and of
every crate they are built from, vendored, with their hashes in the bundle's manifest; and, for each
module target, the output of the build scripts of those crates (today `libm`'s only), which the
release records when it builds the program library for that target. The build gives `rustc` the
macro library as an external crate of the bundle's copy of `trust-plc`, which takes its macros from
it instead of from a dependency, and gives `cargo` each recorded output in place of its build
script, as cargo's build script override. The bundle's copies differ from crates.io's only in their
manifests: such a crate's has the `links` key that names the output, and every copy's allows the
crate's warnings, which cargo caps for a crate it takes from crates.io but not for a path
dependency, as the copies are to the build (RU-44). So a build compiles and links
nothing for the computer itself and needs no linker of the computer's: by RU-09 the SDK's macros
are the only procedural macros of the scan crate graph and the crates the SDK is built from the
only ones with build scripts, so the computer runs only the bundle's compiler and the macro library
inside it. A user's own `cargo` (RU-56, RU-77) builds the same SDK from crates.io, its macros as an
ordinary dependency and its build scripts run, so both expand the same macro code and configure the
same library code. The module targets keep only `core` and `compiler_builtins`: the scan has no `std` and no
`alloc` (RU-19). The release records the bundle's new size as NX-08 records today's.

**RU-75.** The project's crate and its dependencies are built with the bundle's `cargo` and
compiler only; the build never runs a `cargo` or `rustc` of the user's, and never touches the
user's `rustup`, `CARGO_HOME` or global configuration: it gives its `cargo` a home of its own in
truST's data folder, the folder `cargo-home` of the installed bundle (of the folder
`TRUST_TOOLCHAIN` names, for a development toolchain), and an environment without the user's
cargo settings: without `CARGO` and the `CARGO_` variables, which cargo reads as configuration,
and without `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER` and
`RUSTC_BOOTSTRAP`. Cargo also reads the configuration (`.cargo/config.toml`) of the folder it runs in
and of every folder above it, the user's home folder among them. So the build runs it in the
computer's root folder; a configuration there or in that home, which would count for every project,
fails the build, naming the file.

The project's cargo configuration counts even when only a library has Rust code.
Of the project's own cargo configuration, in the project's folder and in the crate's (`rust/`),
whose settings win over the project's, the build takes what says where crates come from: each folder
of downloaded crates that a `[source]` names as its `directory` (RU-91), the table `[patch]`, the
list `paths` and the `index` of each registry in `[registries]`, as they stand in the file itself,
not in one that it includes. It leaves out a patch of a crates.io crate that it takes from the
bundle (RU-12), which counts for the user's own `cargo`. Its other settings, such as a profile,
compiler flags or a wrapper, are for the user's own `cargo` (§16.3): what a program is compiled with
is specification 44 §4.5's.

The bundle's copies of the SDK and of the crates.io crates it is built from, and the folders that
the project's own files name, are all such a build takes from outside the project and its libraries,
so its `cargo` needs no registry.

### 16.2 Without the user's own Rust

**RU-76.** A user without Rust builds, runs, tests (`trust-dev test`), debugs and deploys a project
with Rust POUs as any project. What needs the user's own Rust is said once, when a project with a
crate is opened: rust-analyzer's help while editing `.rs` files, and `cargo test` (RU-56, RU-58).
Building a service needs it too (RU-61).

### 16.3 With the user's own Rust

**RU-77.** The project's `rust-toolchain.toml`, which Create Project writes, names the pinned Rust
version and the module targets, so a user's `rustup` gives rust-analyzer and `cargo test` the
compiler the build uses. The extension writes the project's rust-analyzer settings: the crate, the
`trust_module` configuration of a module (specification 44 §4.5) off for analysis, and checks with
`cargo check` of the computer's target. A difference between the user's Rust and the pinned version
gives a warning in the extension, never a different build. A crate that calls Structured Text finds
its bindings in `build/trust_st/` (RU-39): a fresh clone needs one `trust-dev rust declarations` or
one build before the user's own `cargo test`, which the extension does when it opens the project.

## 17. Security

**RU-78. Code that runs while building.** A project's build runs no code from a crate outside the
SDK: the scan crate graph has no build scripts and no procedural macros but the SDK's (RU-09), and
the build reads a crate's sources only with the compiler. A service's crates may have both: a
service is built apart from the program (RU-61).

**RU-79. Supply.** `Cargo.lock` pins every crate with its checksum (RU-10); the program image's
crate table (specification 44 §5.12), which its signature covers, and its deployment record
(specification 34 §5.1.1, section 9) list the scan crate graph, the crates of the selected libraries
and the crates they are built from included, every crate's name, version, source and checksum (none
for a path crate, for which `Cargo.lock` pins none), so a deployed image says which Rust code it
holds. The list holds the crates the audit below checks. `trust-dev rust audit` checks the graph
against the RustSec advisory database when the computer can reach it, and against a copy of it
otherwise.

The audit reads the scan crate graph as the build reads it, from cargo's metadata of the build's
package (RU-20), for each module target (specification 44 §4.4), and checks every crate of it but
the project's crate and the packages the build generates, by its name and version, against each
advisory of the database for a crate of that name. An advisory names a version that matches none of
its `patched` and none of its `unaffected` requirements, which are semantic versioning's
requirements as cargo reads them; a withdrawn advisory names none. For each advisory that names a
crate of the graph, the command prints the advisory's id, the crate's name and version, the
advisory's title and its patched versions, and, for an informational advisory, its kind
(`unmaintained`, `unsound` or `notice`). It fails when a vulnerability, an advisory that is not
informational, names a crate of the graph; an informational one is a warning. A project without a
crate of its own and without a library crate has nothing to check. The database is the repository
`rustsec/advisory-db` on GitHub: the command downloads its current state and keeps it in
`advisory-db/` of truST's data folder (specification 44 §4.6), in place of the copy it kept before.
When the download fails, it checks against the kept copy and says when that copy was downloaded;
without one it fails. `--db <folder>` checks against a copy of the repository in a folder, as a
computer that never reaches GitHub is given it, and downloads nothing.

**RU-80. The image.** A program with Rust POUs is one image, signed as every image is (specification
44 §5.11); a device installs and runs it only as specification 44 §10.2 allows any image. Nothing of
the Rust code is loaded apart from the image.

**RU-81. Services.** A service authenticates on the control link with credentials of its own, a
service token that an Admin creates for the service's name (`trust-runtime ctl service-token`,
specification 11 §6.9.6), with the role it needs: a service that only reads gets a role that reads,
Viewer when none is asked for. A service token does not expire, so that a service that runs
unattended keeps its connection; creating it again replaces it.

## 18. Devices

**RU-82.** A Rust POU runs on every device a program runs on, as the owner's rule of 16 October 2026
requires: the ESP32-C6, the STM32U5A9, the computers and the WebAssembly target of specification 44
§4.4. The build compiles the scan crate graph for each target of the deployment (specification 44
§4.4); a crate that does not build for a target fails that target's build, naming the crate and the
target. A Rust POU computes the same results on each (RU-17); the C6's floating point is the
compiler's software arithmetic, with the same IEEE 754 results.

**RU-83.** The memory figure (specification 44 §10.4) counts the Rust code and the Rust instances,
so a device whose program memory the Rust code exceeds refuses the image as it refuses any image
that does not fit. Services run on computers only (RU-64).

## 19. Online change, retain and restarts

**RU-84. Online change.** A change of Rust code is a change of the program's module, which
specification 44 §12 installs as any change: the copy plan carries each variable of a Rust instance
to the new program by its path and type, as it carries a Structured Text variable (§12.2), a
variable that is new starts at its declared value, and a variable whose type changed follows §12.2's
rules. A sequence keeps its state as RU-73 says.

**RU-85. Retain.** A Rust POU's `#[retain]` variables lie in `R` and are retained as Structured Text's
retained variables are (specification 44 §11, specification 11 §6.7).

**RU-86. Restarts.** A cold restart gives a Rust instance its declared values (RU-26), a warm restart
its retained ones; a Rust POU runs no code at a restart, and its sequences start at their tops
(RU-73).

## 20. Verification and milestones

### 20.1 Tests

**RU-87.** Every requirement above has a native test that names it and the wrong behaviour it would
catch (specification 22, `trust-test-authoring`), among them:

- the build refuses, each with its message naming the item: a crate without `no_std` or without
  `forbid(unsafe_code)`; a dependency with `unsafe`, a build script or a procedural macro; a crate
  that needs `std` or `alloc`; a panicking operation; a changing `static`; recursion through Rust;
  the target's math; a Rust POU without a budget; stale declarations or configuration; a cycle
  between the layers; `EXTENDS` across the languages;
- a Structured Text call of a Rust function block writes its inputs, runs its body and reads its
  outputs, and a fault from Rust leaves the instance as it was and ends the scan with the calling
  statement and the Rust POU's name;
- the symbol table names a Rust instance's variables, and Live Values, the debugger and the HMI read
  and write them;
- an online change carries a Rust instance's variables, and a retained variable survives a warm
  restart;
- a Rust POU and its Structured Text twin compute bit-identical outputs on each module target;
- a sequence's lowering, its wait points, `.within`, its refusals and its restart;
- a Rust-first project's generated configuration, its tools and its build;
- a service's typed access, its heartbeat and `SERVICE_FRESH`;
- a trace's recording, its format and its replay.

### 20.2 Examples

**RU-88.** The release ships three runnable examples, each with a README that teaches one thing
(owner, 30 October 2026): `examples/rust_function_block` (a Structured Text project with one Rust
function block), `examples/rust_first_cell` (a Rust-first project with a sequence and machine tests)
and `examples/rust_service` (a service with its heartbeat gate). Their pictures come from captures
(specification 22, "Docs Captures"). `examples/room_heating` gains machine tests of its two loops
against its plant and a cycle trace recorded from a run of it, replayed as a regression test (the
owner, 22 November 2026: "machine tests for room_heating plus a trace recorded from it and
replayed"). A user runs them as the example's README says, and CI runs them too, so that they
cannot go stale. The service of `examples/rust_service` fetches its price with ureq on rustls with
the aws-lc-rs provider, so that a source reached over `https` gets the hybrid post-quantum key
exchange X25519MLKEM768 first, as truST's own connections do (specification 11, 6.9.6), and the
service's crate leaves out ureq's default provider, ring, which offers classical key exchange only.
Its README says why, and a test of the service checks what its fetch offers.

### 20.3 Milestones

Each milestone is a set of small pull requests (owner, 31 October 2026), accepted by its tests in CI:

| Milestone | Content |
|---|---|
| R1 | Tier 1: the SDK's types, `#[trust_fb]`, `#[trust_function]`, `#[trust_method]`, the generated declarations, the build of the project's crate, §9.4's checks, the symbol table's language mark, budgets and §10's admission, the fault `RustFault`, unit tests, `rust_function_block` |
| R2 | Tier 2: `#[trust_program]`, DEV-048 |
| R3 | Calls of Structured Text from Rust: the layers and the bindings (§8) |
| R4 | Rust-first projects: `trust.toml`, the generated configuration, Create Project, `rust_first_cell` |
| R5 | Services: `trust-service`, the heartbeat, `SERVICE_FRESH`, `trust-dev service`, `rust_service` |
| R6 | Sequences (§15) |
| R7 | `trust-sim`, cycle traces and replay (§12) |
| R8 | The bundle of §16 in the release, `trust-dev rust bench` and `audit`, the documentation and a course lesson |

## 21. Decisions for the owner

The owner's decisions of 15 November 2026 are above. The draft took the decisions below within
them, and the owner approved them with the draft on 15 November 2026 ("approved"):

1. **The bundle grows** by `cargo` and, for each computer platform, the SDK's procedural macro library
   that the release builds (RU-74), which a build of a Rust crate with dependencies needs. The draft
   had the computer's own standard library instead, with which `cargo` would have compiled the
   macros on the computer; that needs the computer's own linker, which a computer without Rust may
   lack (macOS without Xcode's command-line tools has none). The owner delegated the choice on 17
   November 2026 ("do whats most professional and best for the user and us"), and the prebuilt
   library was chosen over the build expanding the attributes itself, which would have pointed the
   compiler's messages into rewritten files instead of the user's own lines. A build script of a
   crate the SDK is built from (`libm`'s) needs that linker too, so under the same delegation the
   bundle carries each script's output for every module target, which cargo takes in its place.
2. **The SDK goes to crates.io** at every release, beside the bundle's copy (RU-12), so that a user's
   own `cargo` finds it for rust-analyzer and `cargo test`; the release workflow publishes it.
3. **`unsafe` is forbidden in every crate of the scan**, dependencies included, not only in the
   project's own code, and no third-party build scripts or procedural macros (RU-09, RU-20, RU-78).
   This rules out crates such as `heapless`, which hold `unsafe` code.
4. **Rust calls Structured Text through layers** (§8): a chain that would call back into Rust is
   refused rather than supported.
5. **The debugger does not stop inside Rust code** (RU-52): Rust bodies are one step; a native
   debugger of Rust code is outside this specification.
6. **No inheritance across the languages, no actions or properties in Rust** (RU-34).
7. **A Rust POU reaches globals only through its interface** (RU-54).
8. **Every Rust POU declares a budget**, and a `production` deployment needs measured times (§10).
9. **A Rust-first project's `trust.toml` holds only the configuration**; `runtime.toml` and `io.toml`
   stay hand- and tool-edited, not generated as the July plan had it (§14).
10. **No `trust` command of its own** (the July plan's D24): the commands go into trust-runtime and
    trust-dev.
11. **Sequences** (the July plan's D18) are part of this specification (§15).
12. **Cycle traces and replay** (the July plan's D17) are part of this specification, and serve every
    project, not only those with Rust (§12).
13. **Rust programs are a recorded IEC deviation**, DEV-048 (§7).
14. **Services run under the computer's service manager**, never started by the runtime, and never on
    a chip (RU-64). How `trust-dev service install` does it was delegated on 18 November 2026 ("do
    whats most professional and best"), compared with the runtime's own systemd unit, which an
    operator installs by hand, and with tools that put a program of the user's under the service
    manager (cloudflared's and ngrok's `service install`, the GitHub Actions runner's `svc.sh
    install` with its Windows service host): the command installs and starts the service at system
    level, so that it runs after a boot without a login, rather than only writing the files and
    printing the commands; it needs root or an administrator and otherwise names the command that
    has them; it builds nothing and takes the release binary; and the service runs as the project
    folder's owner, or a virtual account on Windows, never as root or LocalSystem.

15. **Machine tests run the installed runtime in a simulator process of their own** (RU-58), not
    in the test's own process as the draft had it. A program runs on trust-runtime's scan loop with
    its simulated plants (specification 46), which `trust-runtime` holds and which cannot be
    published to crates.io with its dependencies; a `trust-sim` that ran the program in the test's
    process would run it without its plant, or would need the runtime published. A process of the
    test's own runs the very runtime that runs the project in VS Code, needs nothing of `trust-sim`
    but the control client, and costs the start of a process for each simulator. The owner
    delegated the choice on 22 November 2026 ("do whats most professional and best for us and the
    users").

## Appendix A — Fault and event

| Name | Code | Detail |
|---|---|---|
| `RustFault` | 20 in `trust-plc-abi` (specification 44 Appendix A, kernel interface version 6), stable code `runtime_rust_fault` (specification 10 §10.2), `RTSEXCPT_UNKNOWN` in `__TRY` (specification 06 §15) | the POU's number, then two numbers of its choice; a sequence's `.within` gives the wait point's number, then its limit and the time waited in milliseconds (RU-72); the calling statement names the Rust POU |
| event `rust_budget_exceeded` | specification 11's events | the POU's name, the measured time, the budget |

## Appendix B — `trust.toml`

```toml
[rust]
crate = "rust"                  # the crate's folder inside the project; "." in a Rust-first project

[timing]
profile = "development"         # or "production" (RU-47)
[timing.budgets]                # lower a POU's budget for a target (RU-46)
"FILTER_EMA" = { "riscv32imac-unknown-none-elf" = "40us" }
[timing.measured]               # written by `trust-dev rust bench` (RU-48)
"FILTER_EMA" = { "riscv32imac-unknown-none-elf" = { longest = 31250, code = "9c41…", device = "a3f0c2d9" } }

[services.recipe]               # tier 3 (§13): the global recipe_heartbeat (RU-63)
package = "recipe-service"      # the Cargo package of the service
heartbeat = "500ms"
writes = ["Recipe.target", "Recipe.speed"]   # the variables the service may write (RU-63)
endpoint = "tcp://127.0.0.1:47800"  # optional: without it, the endpoint the project's runtime publishes (RU-62)
credentials = "secrets/recipe.token"   # mode 600, never in version control: `trust-runtime ctl
                                       # service-token recipe --out secrets/recipe.token` (RU-81)

# A Rust-first project only (§14.2):
[resource]
name = "Cell"
[tasks.Fast]
interval = "10ms"
priority = 1
[programs.Pal1]
type = "PALLETIZER"
task = "Fast"
[globals]
LineSpeed = { type = "REAL", init = "1.5" }
[bindings]
"Pal1.part_present" = "%IX0.0"
"Pal1.close_gripper" = "%QX0.0"
```

## Appendix C — `.trusttrace`

A trace (RU-59) is one file, little-endian, laid out as the program image is (specification 44
§5.1, §5.3): a header, a section table, and sections that each start at a multiple of 8 bytes. Each
section has its CRC-32 (ISO-HDLC) in the section table, so a reader names a damaged section by
itself. Values lie at their declared sizes (specification 44 §7.2). A text inside a cycle is its
length in 2 bytes and its UTF-8 bytes; a string of `META` and `SYMS` is an offset into `STRS`.

### C.1 Header (64 bytes)

| Offset | Bytes | Field |
|---|---|---|
| 0 | 8 | Magic `TRSTT001` |
| 8 | 4 | CRC-32 of bytes 12 to the end of the section table |
| 12 | 2 | Format version: 1, or 2 when the recorded image holds library code (specification 44 §8.11) |
| 14 | 2 | Reserved, 0 |
| 16 | 8 | Total length of the file |
| 24 | 4 | Section count |
| 28 | 4 | Reserved, 0 |
| 32 | 8 | Offset of the section table |
| 40 | 24 | Reserved, 0 |

Version 2 differs from version 1 only in the sections `IFAMILIES`, `IKINDS` and `IINSTANCES` (C.2)
and in the last word of a cycle's fault record (C.6). A reader of version 1 refuses a trace of
version 2, so that it never takes a library fault for a statement's; a reader of version 2 reads
both. A runtime writes version 1 for a program without library code.

### C.2 Sections

The section table has one 32-byte entry per section:

- the id (4);
- the flags (4), 0;
- the offset (8);
- the length (8);
- the CRC-32 of the section's bytes (4);
- reserved (4).

The sections follow the order of the table below, and the cycles their own order. A reader refuses
a trace whose header, section table or required section is damaged, and names which. A damaged
`CYCL` ends the trace before that cycle, and the reader notes it.

| Id | Section | Required | Content |
|---|---|---|---|
| 1 | `META` | yes | The trace's identity (C.3) |
| 2 | `STRS` | yes | The string pool of `META` and `SYMS`: NUL-terminated UTF-8, starting with the empty string |
| 3 | `SYMS` | yes | The located variables (C.4) |
| 4 | `STAT` | yes | The start state (C.5) |
| 104, 106 to 110 | `IAREAS`, `ITASKS`, `IIOBIND`, `ISYMBOLS`, `ITYPES`, `ISTRINGS` | yes | The recorded image's sections whose ids are 100 less (specification 44 §5.3), byte for byte |
| 120 to 122 | `IFAMILIES`, `IKINDS`, `IINSTANCES` | in version 2 | The recorded image's sections 20 to 22 (specification 44 §8.11), byte for byte |
| 5 | `CYCL` | no | One cycle (C.6), once for each, in order |

### C.3 `META`

| Offset | Bytes | Field |
|---|---|---|
| 0 | 32 | The running image's SHA-256 |
| 32 | 32 | The image's sources' hash (specification 44 §5.2, offset 32) |
| 64 | 4 | The image's target id (specification 44 §5.2, offset 20) |
| 68 | 4 | Why the trace ended: 1 `complete`, 2 `stopped`, 3 `resource_stopped`, 4 `restarted`, 5 `faulted`, 6 `program_changed`, 7 `paused`, 8 `memory_full` |
| 72 | 8 | The resource's cycle interval, in nanoseconds |
| 80 | 8 | The runtime's count of cycles at the trace's first |
| 88 | 8 | The number of cycles |
| 96 | 8 | The UTC time the recording began, in milliseconds (informational) |
| 104 | 4 | The runtime's version (string) |
| 108 | 4 | The device's identity, `runtime_id` (string) |
| 112 | 4 | The platform (string) |
| 116 | 4 | The resource's name (string) |
| 120 | 4 | The task whose runs the recording counted (string), 0 for none |
| 124 | 4 | Where the trace comes from: 1 a recording on demand, 2 the flight recorder |

### C.4 `SYMS`

A record count (4) and a reserved word (4) come first. Then follow 24-byte records, one for each
located variable of the recorded image, in the order of its I/O binding table. A variable at a
hierarchical address, such as `%QX1.2.4`, lies in no process image (specification 44 §5.6) and has no
record:

| Offset | Bytes | Field |
|---|---|---|
| 0 | 4 | The variable's path, as the debugger names it (string) |
| 4 | 4 | Its type's name (string) |
| 8 | 1 | Its area: 1 `%I`, 2 `%Q`, 3 `%M` |
| 9 | 1 | Its bit, 0 to 7, for a `BOOL` of one bit; 255 otherwise |
| 10 | 2 | Reserved, 0 |
| 12 | 4 | Its byte offset in the area |
| 16 | 4 | Its size in bytes |
| 20 | 4 | Reserved, 0 |

### C.5 `STAT`

An area count (4) and a reserved word (4) come first. Then follows each area of specification 44
§7.1 but the stack, by id: its id (4), its length (4), and its bytes, padded to a multiple of 8.
A variable at a hierarchical input address holds the value sampled at that address when the
recording starts, before the first cycle's writes (specification 44 §5.6).
Last come the forces in effect: a count (4), a reserved word (4), and each force as a change of
kind 2 or 5 (C.6).

### C.6 `CYCL`

| Offset | Bytes | Field |
|---|---|---|
| 0 | 8 | The cycle's logical time, in nanoseconds |
| 8 | 4 | The number of activations A |
| 12 | 4 | The number of changes C |
| 16 | 4 | The number of wall-clock readings W |
| 20 | 4 | Flags: bit 0 when the cycle faulted |
| 24 | 16 × A | Each activation: the task's index in the recorded task table (4), reserved (4), the task's logical time in nanoseconds (8) |
| … | 8 × W | Each reading: the UTC time in milliseconds, as `CURRENT_DT` encodes it (8) |
| … | | The C changes. Each has its kind (1), its source (1), reserved (2), the length of its data (4), and its data, padded to a multiple of 8 |
| … | | The input image: its length (4), reserved (4), its bytes, padded to a multiple of 8 |
| … | | The output image: its length (4), reserved (4), its bytes, padded to a multiple of 8 |
| … | 16 | When the cycle faulted: its fault record's code (4, specification 44 §8.6), POU id (4) and statement id (4); in version 2 its site (4): 0 a scan's statement, 1 the exchange and 2 the operation of library code (specification 44 §8.11, NX-32), whose POU id is then the family's index in `IFAMILIES` and statement id the instance's number in its family (`0xFFFF_FFFF` for none), and whose code is 0, a fault from outside the program, for the watchdog's fault of an operation; in version 1 reserved (4), 0 |

In version 2, a cycle that a library fault ended (site 1 or 2) has no activation and no wall-clock
reading; it holds the changes from outside and the writes of the exchanges that came before the
fault, and its input and output images are empty (length 0), since the cycle reached neither the
input sample nor the output sample. A reader treats as damaged (C.2) a cycle of version 2 whose site
is not 0, 1 or 2; a cycle of site 1 or 2 with an activation, a reading or an image; and one whose
family is not in `IFAMILIES` or whose instance is outside the family's range of `IINSTANCES`, where
`0xFFFF_FFFF` stands for the family as a whole.

A change's kind and data:

| Kind | Change | Data |
|---|---|---|
| 1 | a variable's write | its path (text), its type's name (text), its value's bytes at the declared size (a length of 4, then the bytes) |
| 2 | a force set on a variable | as 1 |
| 3 | a force released on a variable | its path (text) |
| 4 | an address's one-shot write | the area (1: 1 `%I`, 2 `%Q`, 3 `%M`), the bit (1, 255 for whole bytes), the number of a hierarchical address's components after its first (2, 0 for a flat address), the byte offset or that first component (4), the bytes (a length of 4, then the bytes): the address's bytes as the write left them, or for a bit one byte, 0 or 1; then each further component (4) |
| 5 | a force set on an address | as 4 |
| 6 | a force released on an address | the area (1), the bit (1), the number of further components (2), the byte offset or the first component (4), the size (4), then each further component (4) |
| 7 | a method call | the instance's path, the interface's qualified name and the method's name (texts), the number of inputs (2), each input's name and Structured Text literal (texts), the number of the wall clock's readings the call made (2), and each reading: the UTC time in milliseconds, as `CURRENT_DT` encodes it (8) |
| 8 | a write of part of a variable (specifications 49 §11 and 50 §10) | its path (text), its type's name (text), the offset within the variable of the first byte written (4), and the bytes written (a length of 4, then the bytes); a replay writes those bytes there and leaves the rest of the variable as it is |

Until 23 December 2026 a trace kept the first component of a hierarchical address and its bit alone, so
that a replay changed the flat address of that byte. A reader from before then refuses a change of a
hierarchical address, whose data is longer than it expects, and reads every other trace.

A change's source: 1 the control link (the debugger, Live Values and `ctl` among its clients), 2 a
screen, 3 Control Studio, 4 a service, 5 the mesh, 6 a protocol server, 7 a plant, 8 a link (the
runtime's own writes into the Comm library's blocks and the buffers they name, specification 49
§11, and into the globals that an EtherNet/IP connection's points bind, specification 50 §10). A
variable's path is the path the debugger names it by, a member of an instance included, whatever
form the request named it in.

A later version may store a cycle's images as their differences from the cycle before, and record
that in the section's flags, as the image's `INIT` may be run-length coded (specification 44 §7.4).

## Appendix D — The July plan and this specification

| July plan (v2.4) | Here |
|---|---|
| D14 one compile path, two doors | kept; one crate, not one pipeline of modules (§3) |
| D15 timing admission with graded evidence | kept as declared and measured budgets (§10); the `static_stbc` and `wasm_fuel` grades are gone |
| D16 crate admission | kept, stricter: no `unsafe`, no build scripts, no third-party macros (§4.2) |
| D17 record and replay | kept (§12) |
| D18 sequences | kept (§15) |
| D19 typed I/O | `[bindings]` of `trust.toml` and the program connections (§14.2, RU-35) |
| D20 `trust-sim` | kept (RU-58) |
| D21 SDK `trust-plc` | kept |
| D22 no Rust-to-ST calls | replaced: Rust calls Structured Text through layers (§8) |
| D23 precompiled packages | dropped: Rust is built from source with the program |
| D24 a `trust` CLI | dropped (§21, item 10) |
| D25 SDK on crates.io | kept, with the bundle's copy for every build (RU-12) |
| D26 deploy targets | Devices & Connections, as today |
| module ABI, `cdylib`, marshalling, digest chain, WebAssembly | gone: one module, one image, no WebAssembly form of a Rust POU (owner); on the WebAssembly target the program's one module is WebAssembly (RU-04) |
