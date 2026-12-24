# 44 — Native execution: compiled programs and the kernel

- **Status:** 0.103 (0.1 approved by the owner on 22 October 2026, "implement the checklist"; 0.2 to
  0.9 make exact what the implementation of milestones M1 and M2 decided within that design,
  Appendix B; the kernel interface version 2 of 0.7 approved by the owner on 23 October 2026; the
  release images of 0.10 and the M5 request context chosen by the owner on 23 October 2026; the
  recursion bounded by a call depth and the interface version 3 of 0.11 and the cheaper checks of
  0.12 chosen by the owner on 23 October 2026; 0.13 from the runtime defects lane the owner set on
  23 October 2026; 0.14 makes exact the debugger of milestone M3 within the approved design; 0.15
  works the copy plan of an online change out on the device and keeps a changed image in memory, as
  specification 34's online change requires; 0.16 gives the C6 a program region in its heap so that
  a debug image changes online and a change can follow a change, which the bench found it could
  not; 0.17 has computers run compiled programs with the chips' cycle, §8.8; 0.18 has a computer's
  services and protocol clients reach them through the symbol table, §8.8; 0.19 builds the debug
  expressions that the owner's decision of 18 October 2026 has the tool compile, §13.2; 0.20
  completes the checks at install, §10.2, and has the tools sign with the user's own key unless the
  project names one, so that no private key lies in a project folder, §5.11; 0.21 makes the toolchain
  bundle exact and has the tools install it into truST's data folder, which the extension and
  `trust-runtime` share, §4.6; 0.22 deletes the bytecode engine and the STM32F407 firmware, §15
  (the owner, 24 October 2026: "n11, delete it"), and accepts the comparison with RuSTy at the
  numbers measured, §14.3 (the owner, 24 October 2026: "n12, its approved. we can optimize
  later"); 0.23 compiles the constructs the deleted engine ran and records the format additions
  they need, Appendix B, approved by the owner on 25 October 2026 ("if its professional and
  according to iec then i trust you"); 0.24 compiles several instances of one program type and the
  program connections of IEC 61131-3 Table 62, which the owner chose on 25 October 2026; 0.25 gives
  the ESP32-C6 a wall clock that the computer sets, the time source the owner chose on 25 October
  2026; 0.26 compiles the directly represented variables that bodies name, which IEC permits;
  0.27 overlaps structures and arrays as IEC's own example does; 0.28 gives 80 KiB of the C6's
  program region to the Wi-Fi radio's RAM code, §10.3, for the network the owner had decided on 25
  October 2026, "do whats professional"; 0.29 counts in the memory figure what a load really keeps,
  which the C6 bench found the figure left out, §10.4; 0.30 signs with Ed25519ph, so that a chip
hashes an upload as its parts arrive, §5.11; 0.31 compiles the initial values of arrays of
instances, structures that hold an instance and the CODESYS conversion rules of specification 07
§2.10, and keeps the variables of instances as IEC 61131-3 §6.5.6.2 and the decision of 23
October 2026 say; 0.34 compiles the result of a call that is a reference wherever a reference
goes, which the scan of the example projects found missing on 26 October 2026; 0.35 refuses
non-finite real inputs and writes past the process images; 0.36 gives the debugger its writes and
forces back on compiled programs, §13.2; 0.37 ships the toolchain bundle inside the VS Code
extension, as the owner asked on 27 October 2026, §4.6; 0.38 makes a computer's copied module the
instructions an ARM CPU fetches, §10.3; 0.39 keeps every instruction of an AArch64 module off
`x18`, §4.4, §4.5; 0.40 compiles the CODESYS vendor conversions of specification 07, §6.8;
0.41 compiles their round 2, §6.8; 0.42 reports a recursion beyond the call depth with an error of its
own, §6.4, Appendix B; 0.54 has the kernel interface version 6 with the fault code `RustFault` of
specification 48, approved by the owner with that specification on 15 November 2026, Appendix A;
0.56 the version 7 with the running task's interval that specification 48 RU-16 gives a Rust POU,
§8.2),
  with the six
  decisions of its report: `NEW` and `__DELETE` outside this profile (§1), Ed25519 (Ed25519ph since 0.30) with unsigned
  images accepted on an empty trust list (§5.11), interface calls by `match` (§6.4), the
  non-preemptive scheduler in v1 (§16), sources embedded on computers only (§5.3), and the request
  name `bytecode.reload` kept (§12.1).
- **Owns:** how a project is compiled on the engineering computer into native code for the device it
  goes to; the program image that carries it; the kernel that runs it on every device; the memory,
  fault, retain, online-change, debugging and monitoring contracts of that kernel; the toolchain the
  tools carry; the numbers each milestone must reach.
- **Replaces:** specification 12 (the STBC bytecode) and the loading, preparation and virtual-machine
  parts of specification 34 (§5.2 compiler-free preparation, §5.4, §6.1, MEM-14, the four execution
  paths of PERF-05). Specification 34's platform, scheduling, fault, retain, deployment and online
  change behaviour (§7 to §11) holds unchanged unless a section below says otherwise. Specifications
  10, 11, 13 and 18 keep their behaviour; their references to bytecode read as references to the
  program image.
- **Standard:** IEC 61131-3:2013, cited as "IEC §x.y". Every behaviour of a program is the standard's;
  this specification decides only how the standard is carried out. Restart behaviour follows IEC
  61131-1 as IEC §6.5.6 refers to it.
- **Crates:** trust-hir (unchanged), trust-runtime (the build), trust-runtime-core (the kernel),
  trust-runtime-services, the platform crates and firmware, trust-debug, the VS Code extension.

## Owner requirements

The owner's decisions of 22 October 2026, which this specification carries out:

- "What we want is a plc that can run plc programs": the reference workload is a real plant program,
  `examples/vat_pasteurizer`, and every number in this specification is measured on it.
- "I want the state of the art": programs are compiled to native code on the engineering computer, as
  CODESYS, TwinCAT and RuSTy do; the runtime kernel is one Rust kernel on every device.
- "We must be better than RuSTy": the generated code is as fast (the same LLVM), smaller in RAM, and
  the product is complete: kernel, online change, retain, debugging over the control link, IDE.
- "We shall not have any spike, we shall implement this directly"; "we must specify everything
  exactly so we don't run around in circles": this document is exact where exactness decides
  behaviour, and every milestone is accepted by numbers.
- "Can they get the Rust toolchain automatically": yes, §4.6.
- "Remember, we MUST follow the IEC standard": §6 maps every construct to the standard's section.
- The hardware stays what the owner has: the ESP32-C6 and the STM32U5A9, and the owner's computers.
- Earlier decisions that still hold: boards work exactly like trust-runtime (16 October); no read-out
  protection, the program stays readable on the device (22 October); online change keeps every value,
  "flickering outputs is shit" (19 October); variables lie at their declared size in flat blocks
  (19 October); Stop and Start on every runtime (16 October).

## 1. Decision and scope

**NX-01. Where the work is done.** The engineering computer compiles a project into machine code for
the CPU of the device it is deployed to, resolves every name to an address, lays out every variable,
computes every initial value it can, builds the symbol table, and signs the result. The device checks
the result and runs it from where it lies. The device never decodes, resolves or lays out a program.

**NX-02. One kernel.** The kernel, `trust-runtime-core` with the shared services, is one Rust crate
set that runs on every device: the ESP32-C6 and the STM32U5A9 firmware, trust-runtime on Linux,
Windows and macOS, and the simulator in VS Code. Every behaviour below holds on every device. A
device differs only in its platform adapter (specification 34 §7) and its sizes.

**NX-03. One program image.** A build produces one program image per resource and target CPU. The
image is the only thing a device loads. It carries the code, the constants, the starting memory, the
sizes of the memory areas, the tasks, the I/O bindings, the symbol and type tables, the statement
table, the retain map and the signature (§5).

**NX-04. Same results everywhere.** A program computes bit-identical results on every device for the
same inputs and logical times (§9).

**NX-05. Scope.** Structured Text as specifications 01 to 09 define it, with truST's extensions named
there (POINTER TO, UNION, STRUCT OVERLAP, PROPERTY, ACTION, edge-qualified inputs, test POUs). Ladder
and the visual editors compile through ST as specification 17 says. SFC stays as `sfc-profile.md`
says. Not part of this profile: `NEW` and `__DELETE` (specification 29), since a program owns no heap
(§7.1); a project that uses them is refused at build with a diagnostic.

**NX-06. What is kept and what goes.** Kept: trust-syntax, trust-hir and the LSP; the language
specifications; the standard functions and function blocks (their semantics and their Rust
implementations, moved into the program library, §6.9); the flat memory areas and their layout rules
(§7); the I/O drivers and process image; the retain store and checkpoint log; the program store and
its slots; the control link and protocol; Live Values, the debugger and VS Code; the ST test corpus.
Removed at M4 (§15, 24 October 2026): the STBC format and encoder, the device's decoder, validator
and preparer, the virtual machine and its compact, kinded and register paths, the legacy formats
(checklist C8), the engine-internal tests of those parts, and the STM32F407 firmware and its
adapter, which ran the bytecode engine only.

## 2. Terms

| Term | Meaning |
|---|---|
| Project | The ST sources with `runtime.toml`, `io.toml` and `trust-lsp.toml` (specification 19). |
| Build | `trust-runtime build`, or Build in VS Code: project → program image. |
| Program image, image | The file a device loads (§5). One per resource and target. |
| Module | The native code inside the image: the compiled program and its library. |
| Kernel | The runtime without any program: scheduler, I/O, retain, store, link, services. |
| Kernel interface | The fixed set of functions and records through which a module and the kernel talk (§8.2). Versioned. |
| Area | One flat block of program memory: inputs, outputs, markers, globals, retain, instances, stack (§7.1). |
| Symbol table | The list of every named variable with its type, area and offset (§5.7). |
| Statement table | Every statement's file, lines and POU, by statement id (§5.9). |
| Copy plan | What an online change copies from the running program to the new one, worked out by the device from both images (§12.2). |
| Target | A CPU and its Rust target triple (§4.4). |
| Toolchain bundle | The pinned Rust compiler, linker and target libraries the tools carry (§4.6). |
| Reference workload | `examples/vat_pasteurizer` (§14.1). |

## 3. Architecture

```
Engineering computer                               Device (every platform)
┌─────────────────────────────────────────┐        ┌──────────────────────────────────────┐
│ ST sources                               │ image  │ Program store (flash slots A/B)       │
│  → trust-syntax, trust-hir (unchanged)   │ ─────► │   the image, read where it lies       │
│  → program model (unchanged)             │        │ Kernel                                │
│  → generator: typed Rust source (§6)     │        │   loader and checker (§10)            │
│  → rustc + rust-lld, pinned (§4)         │        │   scheduler, cycle, process image     │
│  → image builder: tables, init memory,   │        │   retain, faults, watchdog            │
│    symbol table, signature (§5)          │        │   online change (§12)                 │
│ Tools: deploy, online change, debugger,  │        │   debugging and monitoring (§13)      │
│   Live Values                            │◄─────► │   control link and services           │
└─────────────────────────────────────────┘        │ RAM: the areas and the stack (§7)     │
                                                   └──────────────────────────────────────┘
```

The build's steps and their outputs:

1. **Semantic model.** trust-hir checks the project as today. A project with an error does not build.
   The generator reads each POU's statements from the syntax tree with what trust-hir's type checker
   recorded of them: the type of every expression and the symbol every name, member and call resolved
   to (`FileAnalysis::resolved_symbols`), so that it resolves no name itself. The declarations (types,
   POUs, variables, configuration, tasks) come from the harness's lowering, which for this build
   lowers no statement. The program model carries no expression types and is not the generator's
   input.
2. **Layout.** The generator lays out every variable in its area by the rules of §7.2 and assigns
   every statement an id in source order.
3. **Generation.** The generator writes one Rust crate: the areas as `#[repr(C)]` types, every POU as
   a function, every check the standard requires (§6). It also writes, for every symbol, a
   compile-time assertion that the Rust layout puts the variable at the offset the symbol table
   names (§6.3), so the two cannot disagree.
4. **Compilation.** The pinned rustc compiles the crate together with the program library
   (§6.9) for the target, with the fixed flags of §4.5, into a position-independent module.
5. **Image.** The image builder extracts the module's code and read-only data, computes the
   starting memory (§7.4), writes the tables, computes the memory figure (§10.4) and reserves the
   image's signature (§5.11), which the tools that deploy the image fill in.
6. **Record.** The deployment record of specification 34 §5.1.1 is written, naming the image's
   hash (§10.1).

### 3.1 Shared program generation

The compiler prepares the checked declarations, statement identifiers, layout, generated
entries and initial values before linking. Programs and task bindings keep their declaration
order (IEC 61131-3 §6.8.2, Table 62). The same preparation serves a project written entirely in
Structured Text and a project with Rust POUs (specification 48 §9). Preparation preserves the
project's conversion profile, direct addresses, test instances, recursion checks and debug setting.
Computing the starting bytes (§7.4) precedes linking. In a native build, layer-one generation and
the Rust budget checks still precede computing those bytes.

The generator takes the calling convention (§8.3) and the need for the freestanding memory
functions (§4.5) from the output it is preparing. The same convention applies to program,
lifecycle and tool entries. The computer targets link `trust-plc-mem`. The microcontroller
targets use their compiler's built-ins. An output that uses WebAssembly has the C calling
convention and compiler built-ins, and its image names §4.4's WebAssembly target. The image
checks, signatures and stack analysis treat it as they treat a CPU target's image, and each
loader admits only its own target.

## 4. The build and the toolchain

### 4.1 Inputs and outputs

`trust-runtime build --project <dir> --target <device or triple>` reads the project and writes into
the project's build directory: `program.<target>.tpi` (the image), `deployment-record.bin`,
`install.<target>.bin` (the `TRSTA002` container of the image and its record, of the first install
sequence, which `trust-runtime ctl install` installs on a device, specification 34 §5.1 and §11.2),
`symbols.json` (the symbol, type and statement tables as JSON, for tools that do not read the
image), `build.json` (the memory figure and the numbers of §10.4) and, when `--emit-source` is
given, the generated Rust crate for inspection. The target is a device from Devices & Connections
(whose capabilities give its triple and kernel interface version, specification 34 COMPAT-02) or a
triple of §4.4. Without `--target`, the build targets the computer it runs on.

### 4.2 Determinism of the build

**NX-07.** The same project, target and toolchain bundle produce the same image bytes, apart from
the build time in the header and the signature. The generator sorts everything it emits by source
order or by name; the compiler runs with one code unit and fixed flags; the image builder writes
tables in defined orders. CI builds the reference workload twice and compares.

### 4.3 What the build checks

Beyond trust-hir's diagnostics, the build refuses with a diagnostic naming the construct and line:

- a variable, string, array or instance whose size exceeds an area's maximum (§7.6);
- an area total that exceeds the target's declared program memory (§10.4), with both numbers;
- a static call chain whose stack bound exceeds the target's task stack (§8.5), with both numbers;
- a task set the kernel cannot schedule (specification 18 §3);
- `NEW`, `__DELETE`, or a construct the generator does not map (§6.1), as a build error, never as a
  silent fallback.

### 4.4 Targets

| Device | CPU | Rust target | Floating point | Code model |
|---|---|---|---|---|
| ESP32-C6 | RV32IMAC, 160 MHz | `riscv32imac-unknown-none-elf` | software (`REAL` and `LREAL`) | position-independent, medium-any |
| STM32U5A9 | Cortex-M33, 160 MHz | `thumbv8m.main-none-eabihf` | hardware single (`REAL`), software `LREAL` | position-independent, Thumb |
| Linux, Windows x86-64 | x86-64 | `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc` | SSE2 | position-independent |
| Linux, macOS ARM64 | AArch64 | `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin` | hardware | position-independent |
| Linux ARMv7, 32-bit | ARMv7-A with VFPv3-D32: Cortex-A7, A8, A15, A17, the A9 with NEON; ARMv8-A in its 32-bit state | `armv7-unknown-linux-gnueabihf` | hardware VFPv3 (`REAL` and `LREAL`) | position-independent, ARM (A32) with the builtins' Thumb-2 divisions |

On the computer targets the module is built `#![no_std]`, with `panic = "abort"`, without the
operating system's C library, and linked by rust-lld into a freestanding position-independent
module, the same form as on the chips (§5.3). The kernel maps it into executable memory itself
(§10.3). No system linker, Visual Studio or Xcode is needed on any computer.

One module serves every computer of a CPU: the x86-64 module is built for
`x86_64-unknown-linux-gnu` and the AArch64 module for `aarch64-unknown-linux-gnu` on Linux, Windows
and macOS alike, since a freestanding module calls nothing of the operating system. The interface
names the calling convention instead of taking the operating system's: `extern "sysv64"` on x86-64
and `extern "C"` elsewhere (AAPCS64 and Apple's arm64 convention agree for the interface's
signatures, which pass everything in registers). The AArch64 module reserves `x18`, which macOS
reserves and may overwrite when it switches threads: no instruction of the linked module names it,
neither the generated code nor the libraries it links (§4.5) nor the compiler's own functions it
takes in. Its atomic operations are its own instructions (`-outline-atomics`): the compiler's outline
atomics, its default on `aarch64-unknown-linux-gnu`, ask the C library (`getauxval`) which
instructions the CPU has, which a freestanding module cannot call, and its link failed on them (a
Rust POU's `AtomicU32` on macOS, 15 November 2026).

The ARMv7 module, for Linux on a 32-bit ARM CPU with hardware floating point (owner, 10 December
2026, issue #1128: "this year but finish the hover work first"; checklist G553), is built for
`armv7-unknown-linux-gnueabihf` with that target's own features and nothing added
(`+v7,+vfp3d16,+thumb2,-neon` in rustc 1.99): ARMv7-A in the ARM (A32) instruction set, VFPv3
floating point, no NEON instruction and no integer divide instruction, which the Cortex-A8 lacks.
Its divisions call the compiler's own functions (`__aeabi_idiv`, `__aeabi_uidiv`,
`__aeabi_ldivmod`, `__aeabi_uldivmod`), which it links from `compiler_builtins`. That library's
functions written in C and assembly, which it takes from LLVM's compiler-rt, the 32-bit divisions
among them, are Thumb-2 code, and its functions written in Rust are ARM code. The module's ARM
code calls a Thumb function with `blx`, which the linker makes, so a linked module holds both
instruction sets: a function is Thumb code where its symbol's lowest bit is set, and ARM code
otherwise. Its interface is `extern "C"`, on this target
the ARM procedure call standard's variant that passes floating-point values in VFP registers; its
addresses take 4 bytes, as the chips' do; and its 64-bit atomic operations are the CPU's own
exclusive pair of instructions (`LDREXD`, `STREXD`). No Windows or macOS release runs on this CPU,
so the module serves Linux alone.

The target's features name VFPv3 with 16 double-precision registers (`vfp3d16`), and yet the code
that rustc gives for the target, the module's own and that of the prebuilt `core` and
`compiler_builtins` that the bundle carries, uses all 32 of VFPv3-D32 (rustc 1.99, 11 December
2026). The module therefore runs on a CPU that has them: an ARMv7-A with NEON, which always has
them (the Cortex-A7, A8, A15 and A17, and the A9 with NEON), and an ARMv8-A in its 32-bit state
(AArch32), such as a Raspberry Pi 3, 4 or 5 under a 32-bit Linux. A CPU with only 16 of them
(VFPv3-D16), such as NVIDIA's Tegra 2 or Marvell's Armada 370, runs no truST, whose own programs
are built for the same target: `trust-runtime` started on one ends at once, with status 1 and an
error that names the missing registers, rather than at the first instruction that uses them. It
knows such a CPU by Linux's `vfpv3d16` (`HWCAP_VFPv3D16`, bit 14 of `AT_HWCAP` in the auxiliary
vector), which a 32-bit ARM kernel gives a VFPv3 or VFPv4 with 16 registers and never one with 32,
and starts where Linux names neither it nor `vfpd32` (bit 19): a 32-bit kernel older than `vfpd32`
names neither for 32 registers, and a 64-bit ARM kernel names neither for a 32-bit program (on a
Raspberry Pi 5, 11 December 2026: `neon`, `vfpv3` and `vfpv4`). It starts too where the auxiliary
vector cannot be read.

**WebAssembly.** The target `wasm32v1-none` (`trust-runtime build --target wasm32v1-none`, or
`wasm`) compiles a project for a WebAssembly host with the bundle's WebAssembly target (§4.6). Its
program image is §5's with three differences. The header's target field holds the four bytes
`WASM` in file order, outside the CPU numbers of the table above, and its addresses take 4 bytes.
`CODE` holds one position-independent WebAssembly module: rust-lld links it as a shared module
(`--experimental-pic`, `--shared`) that imports its linear memory and its function table
(`--import-memory`, `--import-table`), so that the host places it in memory the host chooses. All
its data is one segment, placed at the address that the host gives. The entry at
index `i` of `ENTRY` is the module's exported function `trust_entry_<i>`, of type `(i32) -> i32`,
which takes the address of the kernel context (§8.3); its `code_offset` is `i`, never an address,
and the image check refuses any other. The build takes the stack bound (§8.5) from the linked
module's functions and calls, and refuses a module that can panic. It then checks the module, with
its linker names removed, by the rules a WebAssembly host's runtime checks it by before the host
binds it (NX-18), with the same code (`trust_runtime_core::native::wasm_module`), and refuses one
that breaks a rule with `a WebAssembly host would refuse the program: <reason>`: an image the build
accepts is never refused for its module at install. A project with Rust POUs builds for this
target as for every other (specification 48 RU-82): the project's crate compiles into the module as
a library a host instantiates, with the same flags, and the build checks the linked module by
specification 48 §9.4, reading a `static` that changes from the linker's map (`--Map`), which names
each piece of the module's one data segment. No computer or chip of the table above loads such an
image.

### 4.5 Compiler flags

Fixed for every target, in the toolchain bundle's manifest, and recorded in the image header:

```
-C opt-level=2 -C codegen-units=1 -C lto=fat -C panic=abort -C relocation-model=pic
-C overflow-checks=off (the generator emits the standard's checks itself, §6.5)
-C debuginfo=0 -C remark=prolog-epilog (each function's frame, §8.5)
-C target-cpu=<fixed per target> -C target-feature=<fixed per target, §9>
-C linker=rust-lld -C linker-flavor=ld.lld, linked with --pie --no-dynamic-linker -nostdlib
--emit-relocs and a linker script that puts CODE at address 0 and RODATA after it
-C relro-level=off (also for the libraries: a module has no dynamic linking)
--cfg trust_module
--emit=llvm-ir beside the link, for a project with Rust code (§8.5)
-C jump-tables=no for a project with Rust code: the compiler would make a table of addresses of a
`match` that chooses a text (specification 48 RU-13)
```

No `-Z` flag is used: the build runs on stable rustc only. The module is linked as a static
position-independent executable, so that an absolute address anywhere in it would be a dynamic
relocation, which the image builder refuses (§5.3); a module that links has none. The linker
script discards what a module never reads: the unwind tables (`.eh_frame`, `.eh_frame_hdr` and, on
ARMv7, `.ARM.exidx` and `.ARM.extab`), comments and notes. A module aborts on a panic and unwinds
nothing, and the ARMv7 `compiler_builtins`, which is built to unwind, names in its tables a
personality routine (`rust_eh_personality`) that no module has: its link failed on them (11
December 2026). The program
library and the interface crates are compiled for each target with the same relocation model, abort
on panic and embedded bitcode, so that link-time optimization takes in what the program calls, and
for AArch64 with the module's `-C target-feature=+reserve-x18,-outline-atomics` (§4.4): link-time optimization keeps
each function's own target features, so a library built without it kept values in `x18`, and on
macOS a program computed a wrong value or crashed at random (found 6 November 2026). rustc 1.99
warns that the feature will no longer be accepted this way and names the unstable `-Zfixed-x18`
(rust-lang/rust#116344); a toolchain on which the warning has become an error keeps `x18` reserved
by another stable means before it is adopted, and the test that reads an AArch64 module's machine
code for the register holds either way. The
ELF's symbols are kept for the image builder, which reads the entry points' offsets from them; the
image carries none of them. (`-C llvm-args=-stack-size-section`, which 0.1 named, is accepted by
stable rustc and has no effect: rustc sets that option itself only for `-Z emit-stack-sizes`.)

A module calls `memcpy`, `memmove`, `memset`, `memcmp` and `bcmp` for a large copy, fill or
comparison. A chip's target builtins hold them; a computer's module, which links no C library,
takes them from the `trust-plc-mem` crate of the toolchain, which takes part in the link-time
optimization and loops with volatile accesses, so that the compiler never turns a loop back into a
call of the function it defines. On x86-64 the prebuilt `core` makes the compiler call these and
the arithmetic helpers through the global offset table, with a relocation the linker does not
relax; the image builder relaxes each such load of a function the module defines, as the linker
relaxes `R_X86_64_GOTPCRELX` (a `call` and a `jmp` become direct, a `mov` a `lea`), and accepts
the global offset table only when nothing reads it after and its relocations are its own.

### 4.6 The toolchain bundle

The bundle includes the WebAssembly target `wasm32v1-none` beside the CPU targets of §4.4.
The same per-file hash checks, program library version and offline installation apply. The
manifest names the triple once. It includes the compiler's `core` and `compiler_builtins`,
the program library, its interface and their dependencies. WebAssembly uses the built-ins for
memory operations. A build of the bundle refuses an incomplete target. A development folder
can still request a specific list of targets. This addition changes no device identifier or
CPU calling convention. It carries the same implementation of Structured Text and the standard
functions (IEC 61131-3 §6.6.2.5 and §7.3).

**NX-08.** The tools carry the compiler. The VS Code extension carries the bundle of its platform
in its package, beside its tools in `bin/`, and installs it with no download (owner, 27 October
2026: "this complete toolchain must be shipped in our vs code extension. the user shall not have to
install rust by himself"): in the background as soon as a window with a truST project opens, so that
the first Start need not wait for it (owner, 23 December 2026), and at the latest before the first
build that needs it. `trust-runtime` installed on
its own installs the same bundle, beside its tools or downloaded from truST's release server, on
the first build that needs it once the person agrees, and never silently: in a terminal the build
asks first, naming where the bundle comes from, its size and its folder; without a terminal, as
in a script or CI, the build fails with the advice to run `trust-runtime toolchain install`,
unless `--install-toolchain` on `build`, `play` or `run` gives the consent. The extension keeps
its own consent flow: it installs the bundle with `trust-runtime toolchain install` before a build
that needs it.
There is one bundle per computer platform: rustc and rust-lld of the pinned version, `rust-std` for the targets of §4.4, the program library
and interface crates (§6.9, §8.2) of the kernel version with the crates they link (`libm`, `ryu`,
and `trust-plc-mem` for the computers' targets, §4.5), for each target a `LIBRARY` file naming its
program library, `trust-plc-lib <version>` (§5.2), and a manifest with every hash. The bundle
is installed into truST's own data folder (the user's own Rust installation, if any, is never used
or touched), verified against its manifest before use, and needs no administrator rights. The
bundle file is about 185 to 285 MB, which the extension's package carries, and the installed bundle
about 605 to 835 MB, by the platform (linux-armhf, the largest: 282 MB and 831 MB on 12 December
2026, since its compiler links LLVM into both the compiler's library and rust-lld, where the other
platforms' compilers share one LLVM library, and rustup's ARMv7 compiler folder also holds 17
procedural macro libraries of the compiler's own build, about 68 MB, which `lib/*.so*` takes
although the compiler loads none of them; linux-x64: 241 MB and 739 MB with the ARMv7 module target,
which takes 61 MB of it, on 11 December 2026; before, 222 MB and 676 MB with what a project with
Rust POUs builds with, 44 MB of it unpacked, cargo 35 MB of that, on 17 November 2026; before,
207 MB and 632 MB, and linux-arm64 180 MB, on 27 October 2026, where 0.1 estimated 250 MB and
600 MB).
For sites without internet, `trust-runtime` installs the same bundle from a file, as the
extension's "Install toolchain from file" command does. The
bundle's version is the kernel's: a kernel update that changes the interface version (§8.2) comes
with a new bundle, and the tools say "rebuild needed" for every project (§10.2).

The bundle is built from the official Rust release of the pinned version. The pinned version is
recorded in `rust-toolchain.toml` of the repository and in each image's header; CI builds the
bundle and the kernel from the same version.

**The bundle.** A bundle is a gzip-compressed tar archive, `trust-toolchain-<platform>.tar.gz`,
for each platform the release builds the tools for: `linux-x64`, `linux-arm64`, `linux-armhf`,
`darwin-x64`, `darwin-arm64` and `win32-x64`. Its files lie at the archive's root:

- `bin/rustc` and `bin/rust-lld` (`rustc.exe` and `rust-lld.exe` on Windows) of the pinned release,
  with the libraries the compiler loads: `lib/*.so*` on Linux, `lib/*.dylib` on macOS, `bin/*.dll`
  on Windows;
- for each module target of §4.4, `riscv32imac-unknown-none-elf`, `thumbv8m.main-none-eabihf`,
  `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` and `armv7-unknown-linux-gnueabihf`,
  the parts of `rust-std` that a
  freestanding module links, `core` and `compiler_builtins`, in `lib/rustlib/<target>/lib/`, where
  the compiler finds them beside itself;
- for each module target, the interface and program library crates and the crates they link, with
  `LIBRARY`, in `lib/<target>/`;
- what a project with Rust POUs builds with (specification 48 §16, RU-74): `bin/cargo`
  (`cargo.exe` on Windows) of the pinned release; the SDK's procedural macro library, built for the
  platform with the pinned compiler, in `macros/`; the SDK's crates as `cargo package` writes them
  for crates.io, in `sdk/<crate>/`; and the crates.io crates they are built from, in
  `vendor/<crate>/`, with `vendor/build-scripts.toml`, the output of their build scripts for each
  module target. The build's `cargo` keeps its home in the installed folder's `cargo-home/`, which
  is not part of the bundle (specification 48 RU-75);
- `lib/wasm32v1-none/COMPONENTS`: the components of the release's WebAssembly module (specification
  34 Appendix D.6), one `<name> <version>` per line, ordered by name, the list that the module
  reports in its `capabilities`, against which the build checks a `--target wasm` project's needs
  (specification 34 §5.1.1);
- `manifest.json`: `format` (1), `trust` (the truST version, the kernel's), `platform`, `rustc`
  (the pinned version), `program_library` (`trust-plc-lib <version>`), `targets`, and `files`,
  every other file of the bundle with its `path` (with `/`), `bytes`, `sha256` (lowercase
  hexadecimal) and `executable`.

`trust-runtime toolchain bundle <folder> <archive>` writes a bundle from a development toolchain
folder (`scripts/native/build_toolchain_libraries.sh`): it copies the files above from the
compiler's own folder and from the folder's `lib/`, writes the manifest and packs the archive. The
compiler is the folder's `bin/rustc`, a link to rustup's pinned rustc, or else `rustc` on the path,
the same release: a Windows folder has no `bin/`, since `rustc.exe` runs only beside its own
libraries, so a Windows computer that builds from source installs the bundle it writes. A bundle
carries the compiler of its own platform's computers, and the command refuses a folder whose
compiler names another host in `rustc -vV`, naming both: `x86_64-unknown-linux-gnu` for
linux-x64, `aarch64-unknown-linux-gnu` for linux-arm64, `armv7-unknown-linux-gnueabihf` for
linux-armhf, `x86_64-apple-darwin` for darwin-x64, `aarch64-apple-darwin` for darwin-arm64 and
`x86_64-pc-windows-msvc` for win32-x64. The release builds each platform's bundle on that
platform with the release's own `trust-runtime`; it packs the bundle into that
platform's VS Code extension
as `bin/trust-toolchain-<platform>.tar.gz`, publishes it among the release's assets and lists it
in the release's `SHA256SUMS`.

GitHub has no runner for linux-armhf, so a linux-x64 runner builds its bundle. The runner's own
compiler of the pinned release builds the folder's `lib/`, `sdk/` and `vendor/`; the folder links
rustup's ARMv7 compiler of that release (the script's `TRUST_TOOLCHAIN_RUSTC`), which builds the
procedural macro library in `cross`'s ARMv7 image (specification 24); and the release's own ARMv7
`trust-runtime` writes and installs the bundle. These ARMv7 programs run under QEMU's user
emulation. From the same libraries the ARMv7 compiler links the same module as the runner's own
compiler, byte for byte, for every target of §4.4 (12 December 2026). The bundle is not built in an
ARMv7 container, where every program would run under the emulation: on a 64-bit Linux the emulation
gives a 32-bit program the 64-bit positions of an ext4 folder's entries, which a program built
without large-file support cannot read (`EOVERFLOW`), and cargo's git library read none of its
checkouts' folders (12 December 2026). An ARMv7 computer's own Linux gives such a program 32-bit
positions.

**Where the tools find it.** `TRUST_TOOLCHAIN`, when set, names the toolchain folder, a development
checkout's, and nothing is downloaded. Otherwise the tools use the bundle of their own release in
truST's data folder of the user (`$XDG_DATA_HOME/trust`, else `~/.local/share/trust`, on Linux;
`~/Library/Application Support/trust` on macOS; `%LOCALAPPDATA%\trust` on Windows), in
`toolchains/<truST version>/`. The extension and `trust-runtime` share the folder, so that one
download serves both; 0.1's "the extension's private folder" would have downloaded it twice.

**Installing.** `trust-runtime toolchain install`, and the first build that needs the toolchain,
install the bundle that lies beside the tools' own program, `trust-toolchain-<platform>.tar.gz` in
the extension's `bin/`, as `--from` does. Tools that carry none download
`trust-toolchain-<platform>.tar.gz` and `SHA256SUMS` of the release `v<truST version>` from
`https://github.com/johannesPettersson80/trust-platform/releases/download/`, checks the archive's
SHA-256 against its line in `SHA256SUMS`, unpacks it into a new folder beside its destination,
checks every file against the manifest (its size and SHA-256; no file missing, none extra, no
path outside the folder) and the manifest against this release and platform, and only then moves
the folder into place, so that a stopped or failed install leaves no toolchain the tools would
use. `--from <file>` installs a bundle file in the same way, without the download and without
`SHA256SUMS`. `--carried` installs only the bundle beside the tools: it downloads nothing, and does
nothing when there is none, or when `TRUST_TOOLCHAIN` names a toolchain. Two installs at once take
turns on a lock file in `toolchains/`; an install that finds the bundle in place says so and does
nothing, and every install first removes what a stopped one left. `--json` writes one JSON object per
line for the extension: `{"event": "download", "bytes": <n>, "total": <n or null>}`,
`{"event": "unpack", "bytes": <n>, "total": <n>}` with the part of the archive that is unpacked, first
0 and last all of it, `{"event": "verify"}`, `{"event": "installed", "folder": <path>}` or
`{"event": "failed", "error": <text>}`.
`trust-runtime toolchain status` names the toolchain the tools use, where it is and its version,
or that none is installed (`--json`: `{"installed": <bool>, "folder": <path or null>, "source":
"TRUST_TOOLCHAIN" or "installed" or null, "trust": <version or null>}`).

**When none is installed.** `trust-runtime toolchain status`, and every command that needs the
toolchain and finds none, `trust-dev test` among them, name it once, in one sentence with what
installs it: ``the truST toolchain <version> is not installed: `trust-runtime toolchain install`
installs it, from the bundle beside the tools or downloaded (about 185 to 285 MB, once)``. A build
without a terminal ends the sentence with `` ; or build again with `--install-toolchain` ``
(27 November 2026: `trust-dev test` said ``the tests need the toolchain: the Rust toolchain: the
truST toolchain 0.44.1 is not installed: …``, and the build and `toolchain status` began with
``the Rust toolchain: ``).

**When.** `trust-runtime build`, and every command that builds as it does (`play`, `run` of a
project without a program, `fleet start`), installs the bundle when it finds none, saying so on
the standard error; a build whose install fails fails with its reason. The extension runs
`trust-runtime toolchain install --carried --json` when a window with a truST project opens. Its
progress stands in the status bar, and its failure is not reported there, since the next build tries
again and says why. Before a debug launch, the extension waits for that installation when it is under
way, asks `trust-runtime toolchain status` and, when no toolchain is installed, runs
`trust-runtime toolchain install --json` with its progress shown; when the install fails, the
launch goes on, its build fails with the reason (NX-16), and the extension offers "Install
toolchain from file". A simulator Start's time limit for its launch counts from the end of this
check and install, so that a long install never fails a Start (specification 25 §5.10). A Compile installs it the same way when its check names the toolchain
missing, with the issue code `toolchain` (a project's Rust crate is checked with the
toolchain's cargo, specification 11 §6.8.1c), and then checks again: the Start that a failed
Compile holds back would otherwise never reach its launch's install. The commands "truST: Install Toolchain" and "truST: Install
Toolchain from File" install it at any time.

## 5. The program image

**Specification 52.** Its step 2 adds the section of the image's needs (RC-42).

### 5.1 General

The image is one file, `TRSTI001`, little-endian, every section aligned to 8 bytes, at most the
size of a program slot on the device it is built for. Its layout is fixed so that a device reads it
where it lies in flash (the C6 through its MMU window, the U5A9 directly, a computer from a mapped
file) without copying: every table is an array of fixed-size records, every string is in the string
pool at an offset, every offset is relative to the start of the image.

### 5.2 Header (128 bytes)

| Offset | Bytes | Field |
|---|---|---|
| 0 | 8 | Magic `TRSTI001` |
| 8 | 4 | CRC-32 (ISO-HDLC) of bytes 12 to the end of the section table |
| 12 | 4 | Total length L of the image |
| 16 | 2 | Image format version, 6 (0.13: the 16-byte retain map of §5.10; 0.32: a function block's or class's base and interfaces in the type table, §5.8; 0.35: a symbol's `noinit` and `hide` marks and a global's owner, §5.7, and a member's `hide` mark, §5.8; 0.57: the crate table, §5.12, in version 5, which release 0.43.0 reads; 0.58: the Rust POU table, §5.13, and 0.59: the service table, §5.14, in version 6) |
| 18 | 2 | Kernel interface version (§8.2) the module was built against |
| 20 | 4 | Target id (§4.4: 1 rv32imac, 2 thumbv8m.main-hf, 3 x86-64, 4 aarch64, 5 armv7) |
| 24 | 8 | Build time, Unix seconds (informational, excluded from NX-07) |
| 32 | 32 | SHA-256 of the project's sources: each source's label (§5.3), a zero byte, its text and a zero byte, in the order of the labels, so that the same sources give the same hash on every computer; the settings are identified by the deployment record (§10.1) |
| 64 | 32 | Rust compiler version string, NUL-padded (for example `1.95.0`) |
| 96 | 16 | Program library hash: the first 16 bytes of the SHA-256 of `<library> <triple>`, the program library the module linked as the toolchain's `LIBRARY` file names it (`trust-plc-lib <version>`, §4.6) and the target triple of §4.4 |
| 112 | 4 | Section count |
| 116 | 4 | Offset of the section table |
| 120 | 4 | Flags: bit 0 set when the image has no statement hooks, a release image (§13.2); bit 1 set when the program reads the platform's wall clock (`CURRENT_DT`, §8.2), so its deployment record requires the capability (§10.1; specification 34 §5.2); bit 2 set when the program converts with the CODESYS conversion rules that its project's `vendor_profile` selects (specification 07 §2.10), clear for the IEC rules, which a running program keeps (§12.1); the other bits zero |
| 124 | 4 | The offset plus one in `STRINGS` of the `RESOURCE` name the program's `CONFIGURATION` declares; zero when it declares none. A computer refuses to run the image, at `play` and `validate`, for a `runtime.toml` that names another resource, compared without regard to case, as specification 10 §4.7 selects resources; a program without a `CONFIGURATION`, or with the placeholder resource `RESOURCE`, runs under the name it is given |

### 5.3 Sections

The section table has one 16-byte entry per section: id (4), flags (4), offset (4), length (4).
Each id appears at most once; a required section that is absent refuses the image. `CODE` starts at
a 64-byte boundary of the image, the largest alignment a module's code or data needs on a target of
§4.4, and a container keeps the image at such a boundary in its slot.

A table section (`ENTRY`, `AREAS`, `TASKS`, `IOBIND`, `SYMBOLS`, `TYPES`, `STMTS`, `RETAIN`,
`FILES`, `CRATES`, `RUSTPOUS`, `SERVICES`, `FAMILIES`, `KINDS`, `INSTANCES`, `NEEDS`) starts with its record count (4) and a reserved word (4), then holds that many records of
its fixed size; data its records name follows the records and is named by offsets from the
section's start: the task table's program list (4-byte entry indexes) and the type table's details.
`STRINGS` starts with the empty string, at offset 0.

| Id | Section | Required | Content |
|---|---|---|---|
| 1 | `CODE` | yes | The module's executable code, position-independent. Entered only through the entry table. |
| 2 | `RODATA` | yes | The module's read-only data: constants, lookup tables, string literals. Placed by the linker at a fixed distance after `CODE`, so no relocation exists; the image builder verifies that the module has no relocation records. |
| 3 | `ENTRY` | yes | The entry table (§5.4). |
| 4 | `AREAS` | yes | The area table (§5.5). |
| 5 | `INIT` | yes | The starting memory of the globals, retain and instance areas (§7.4). |
| 6 | `TASKS` | yes | The task table (§5.6). |
| 7 | `IOBIND` | yes | The I/O bindings (§5.6). |
| 8 | `SYMBOLS` | yes | The symbol table (§5.7). |
| 9 | `TYPES` | yes | The type table (§5.8). |
| 10 | `STRINGS` | yes | The string pool: NUL-terminated UTF-8 strings, referenced by offset. |
| 11 | `STMTS` | yes | The statement table (§5.9). |
| 12 | `RETAIN` | yes | The retain map (§5.10). |
| 13 | `FILES` | yes | The file table: for each source file its label (specification 12 §7.5.1.4's label rule, kept) as a string offset, then where its text lies in `SOURCE`, its offset and its length in bytes, the offset `0xFFFF_FFFF` in an image without `SOURCE`. |
| 14 | `SOURCE` | no | The text of each source file as written, before the build adds anything to it, so that its SHA-256 is the file's and the header's hash (§5.2) is of these texts: the texts one after another in the order of `FILES`, whose records name where each lies. Present when the project's `[build] embed_source` in `trust-lsp.toml` (specification 14) is true, which is its default on a computer, false on a chip; a build without a project takes its target's default. With it a tool can tell which of a project's files differ from the program a runtime runs, and read that program's sources without the project. |
| 15 | `MEMFIG` | yes | The memory figure (§10.4): 8-byte fields as `build.json` names them, the ninth the bytes of one call level (§8.5). |
| 16 | `SIGN` | no | The signature (§5.11). Always the last section. |
| 17 | `CRATES` | no | The crate table (§5.12), present whenever the project or a library it selects has a Rust crate (specification 48). |
| 18 | `RUSTPOUS` | no | The Rust POU table (§5.13), in a debug image whose module holds the project's Rust crate. |
| 19 | `SERVICES` | no | The service table (§5.14), in an image whose project's `trust.toml` lets a service write variables (specification 48 RU-63). |
| 20 | `FAMILIES` | no | The family table (§8.11, NX-23), in an image whose module holds library code (specification 52). |
| 21 | `KINDS` | no | The kinds of the block families (§8.11, NX-24), present with `FAMILIES`. |
| 22 | `INSTANCES` | no | The instances of the block families (§8.11, NX-24), present with `FAMILIES`. |
| 23 | `NEEDS` | no | The needs (§5.15): the system families that the module's library code calls, in an image whose library code needs one (specification 52 RC-42). |

### 5.4 Entry table

One 16-byte record per entry point: kind (4: 1 program body, 2 cold-init, 3 warm-init, 4 method for
tools, 5 exit, 6 change exit, 7 change init, 8 change reinit, 9 change start, 10 library exchange, 11 library operation, 12 library
lifecycle; 13 is kept for the library diagnosis, §8.11 NX-31), index (4: the program
instance's number in the configuration for a program body, the index of its tool symbol (§5.7) for a
method for tools, for a change exit or a change init the index of the top-level variable's symbol
times two, plus one for a copied variable, for a change reinit the index of the variable's symbol,
for an entry of library code the index of its block family in `FAMILIES` (§8.11), or 0), code offset (4,
relative to `CODE`, with the Thumb bit on a Thumb target), reserved (4). A task's record lists the
program bodies it runs, in order, so that the kernel observes each program's call as today's
runtime does. Each program instance has its own program-body entry, also when several share one
program type, whose body takes the instance's variables; the entry makes the instance's
connections to globals and constants around the body (specification 18 §2.4). The
kernel calls an entry point by its offset through the calling convention of §8.3 and never jumps
anywhere else in `CODE`. An entry of library code takes the context of §8.11 in place of `Cx`.

A method for tools, a tool entry, is the call of one method of an interface on a live instance
between scans (§13.3). Release and debug images alike have one for each method `M` of each interface
`I` that a laid-out function block or class type implements, itself, through a base or through an
interface that extends one (IEC §6.6.6.4), `M` declared in `I` or in an interface `I` extends, whose
parameters are inputs only (`VAR_INPUT`; no `VAR_OUTPUT`, no `VAR_IN_OUT`) and none of them a
function block instance or an `ARRAY[*]`, which a call passes as the caller's own variable (§6.4);
with or without a result, a property's `GET` and `SET` among them (§6.4). An `EN` input is no input
of the call: it reads TRUE whenever the method runs (specification 10 §7.5). The entry reads the
call block that its tool symbol names at the start of the stack area (§5.7, §7.1): `THIS`, the
instance as a value of `I`, the reference of kind instance that a variable of `I` holds (§7.3); the
mask `__GIVEN` of the inputs given; and each input. It gives each input that the mask does not mark
the initial value the interface's declaration of `M` gives it, as a call through `I` that leaves the
input out gives it (IEC §6.6.1: a method's inputs start from their initial values at each call);
calls `M` through `I`'s dispatcher on the instance, so that the instance's class binds the call as a
call through an interface reference binds it (§6.4), a derived type's override included; and writes
`M`'s result, when it has one, into the block. No function block body runs. Its records follow the
initializations' in the entry table, in the order of the interfaces' declarations and of each
interface's methods, its own first.

### 5.5 Area table

One 24-byte record per area, in the fixed order of §7.1: id (4), length in bytes (8), alignment (4),
flags (4: bit 0 retained, bit 1 holds the starting memory from `INIT`, bit 2 read-only to the
program), offset of its starting memory in `INIT` (4). The lengths are what the device must
provide in RAM; the kernel refuses an image whose lengths exceed its program memory (§10.4).

### 5.6 Task table and I/O bindings

The task table carries specification 18's resource metadata in fixed records: one 40-byte record
per task: name (string offset, 4), interval in nanoseconds (8), priority (4), the `SINGLE`
variable's symbol index or `0xFFFF_FFFF` (4), program count (4), offset of its program list (4,
into a list of entry indexes), flags (4), reserved (8). Programs without a task (background
programs, specification 10 §4) form the record with priority `0xFFFF_FFFF`. The test programs of a
test image (specification 22) are program instances with their entries, which no record lists: a
test's invocation (`cycle.step`'s `run`) runs one, and no start of the image does. `IOBIND` carries one
record per `VAR_CONFIG` binding and each `AT %…` declaration: symbol index (4), direct address
as specification 10 §9.2 parses it (area 1, size 1, byte offset 4, bit 1, kind 1), flags (4).
A declaration in a function block, a class, a structure or a union has one record for each variable that
holds one of the type, at any depth (specification 03 §5): its symbol is the member's own
(`Main.Lamps[2].Lit`, §5.7), by which the list of the inputs and outputs and a recording name the
address. Where two members have one name, as a base's `PRIVATE` variable may have, the record of the one
that the name does not find has the symbol of the variable that holds them, and its offset is the member's
in it. The records follow the declarations: the globals, each followed by what it holds, in the members'
order (a base's first) and the elements' (row-major); the `VAR_CONFIG` entries; each program instance's
variables in the same way; the inputs and outputs that the configuration connects to an address.
A directly represented variable that a body names (`x := %IX0.1;`, IEC §6.5.5.1) is a global of
its address's own name, `%IX0.1`, of the size's type, with one record as a global declared `AT` it
has (specification 03 §5).
A hierarchical address (`%IX1.2.3`, IEC §6.5.5.2) binds one elementary variable: its kind is 1 and
the byte offset's place holds the offset in `STRINGS` of the address as the declaration spells it.
A slot of the kernel's hierarchical image, 8 bytes per such address, stands there for a process image:
it holds the value at the address and no driver fills it. Every variable bound there has storage of its
own (§7.7), which the scan samples from the slot and publishes to it as it does with an image's; Live
Values and a test write and read the slot by its address; and an online change carries the values at the
addresses both programs bind. The kernel refuses, before a scan samples anything, an input or marker value that is
no declared value of its variable's enumeration (`IoDriver`, specification 32 §5), and an input whose
bound `REAL` or `LREAL` leaf holds bits that are no finite number (`IoDriver` `typed REAL
process-image value must be finite`, or `LREAL`; specification 11, "Floating-point boundary admission
policy"), so that no task sees it and no value is put in its place. The input image is as long as the
program's input area and the output image as its output area: a write at an address past them is
refused as one past the marker area is, and the sample copies the area's length.
A located structure or array is one record per leaf, each at its own address (specification 10
§2.5): the flags carry the leaf's codec in bits 0 to 6, 0 for its bytes as they are and 1 for a
`TIME` that the wire carries as a double word of unsigned whole milliseconds, in bit 7 whether a
declaration gives the leaf an initial value (§7.7; written for a program whose variables overlap at
their addresses), and the leaf's offset in its variable from bit 8. The kernel builds its process image and task state from these records
as it does today from `RESOURCE_META`.

### 5.7 Symbol table

Sorted by canonical name (IEC §6.1.2: identifiers are case-insensitive; the canonical name is the
name in capital letters, so a lookup is one binary search), one 32-byte record per symbol:

| Bytes | Field |
|---|---|
| 4 | Canonical full name, string offset (`PLANT.COUNTER.VALUE`) |
| 4 | Display name, string offset (`Plant.counter.value`, as declared) |
| 4 | Type index (§5.8) |
| 1 | Area id (§7.1); 0 for a symbol that holds no storage (a program root, a POU) |
| 1 | Flags: bit 0 retained, bit 1 constant, bit 2 input, bit 3 output, bit 4 in-out, bit 5 program root, bit 6 FB or class instance, bit 7 directly addressed |
| 1 | More flags: bit 0 marked `{attribute 'noinit'}` (§6.7; specification 10 §4.8); bit 1 hidden by `{attribute 'hide'}` or its POU's `{attribute 'hide_all_locals'}`, or added to a program instance by truST (below), which the lists of variables a reader browses leave out (specification 10 §4.8); the other bits zero |
| 1 | Owner of a global (control-studio-runtime-protocol annex E2.3): 0 none known, as for a variable that is no global, one that programs of several tasks write, directly or through the POUs their calls reach, or one that a method an interface's call may run writes; 1 to 127 the task at that index less one of the task table (§5.5), whose programs are the only ones that write it, through their bodies or their calls; 128 a global no program writes; 129 a global only programs outside every task write. A member of a global carries its global's. The build takes it from trust-hir's analysis of the programs' writes along their calls, which W012 uses too (specification 28 §6) |
| 4 | Offset in the area |
| 4 | Size in bytes (the whole variable, padding excluded) |
| 4 | Parent symbol index, or `0xFFFF_FFFF` for a global, a program or a POU |
| 4 | POU id for a POU symbol; for a program root the program instance's number, the index of its body's entry (§5.4); for a variable the POU that declares it, `0xFFFF_FFFF` for a global |

Every variable the program declares has a symbol, members of structures and instances included,
so that Live Values, the HMI, OPC UA, Modbus and the debugger find any `a.b.c` by one lookup of its
canonical name, and browse by parent. A path with indices (`Main.Pumps[2, 1].Running`) is found
by the longest part of it that the symbol table names and then through the type table: each further
name a member of a structure, union, function block, class or program instance (a derived block's
inherited members included, its hidden `__BASE` and `__CLASS` not), and each index list an element
of an array in row-major order within its declared bounds; an index list of an open array's type
(the sentinel bounds of §5.8) names nothing, as its elements and their bounds are the caller's
array's (§7.3); a path outside the program is refused with its reason. A member inside an array that is
marked `noinit` has a hidden symbol at each element's path (`Main.Meters[1].Count`) for the restart
(§6.7), and one at an address has it for its binding (§5.6). The lists of variables reach them through the
array as usual, once. A walk of the type table finds
every function block and class instance where it is declared, the elements of an array of instances in
row-major order. A function block's and a class's instance also holds its methods' `VAR_STAT` variables
(specification 01 §3), an inherited method's too: they are members of its type named
`__STAT::<owner>::<method>::<name>`, and a function's are globals named `__STAT::<function>::<name>`, the
owner with its namespace. A variable of a function's or a method's `VAR` or of `VAR_TEMP` that is declared
at an address, which is one variable for all calls (specification 03 §5), is such a global too, named
`__STAT::<function, program or block>::<name>` or `__STAT::<owner>::<method>::<name>`. A path and a walk lead into them under these names, and the lists of
variables leave them out. (Until 23 December 2026, checklist G940, no walk led into a function block's:
a TCP, UDP, S7, EtherNet/IP or link block in a method's `VAR_STAT` exchanged nothing and reported no
error, and an alarm there was never shown.) A path has at most 32 steps after its variable's name, and a
walk goes as deep. The private state of a library block, which no program
declares (a timer's start time, the memory of `R_TRIG`, IEC §6.6.3.5.3), is in the type table's
member list, for its layout, and has no symbol, as the runtime does not name it either. A program
instance also holds what its program does not declare: each method's `VAR_STAT` variables
(specification 01 §3), named `__STAT::<program>::<method>::<name>`, and each edge-qualified input's
trigger (specification 10 §7.9), named `__TRIG_<input>`. They have symbols, through which an
online change carries their values by name (§12.2), and are hidden (more flags, bit 1), as no
declared name begins with `__` (IEC 61131-3 §6.1.2): the debugger's lists and the OPC UA server
leave them out (specification 10 §4.8). (Until 14 December 2026, checklist G664, they were not
hidden: the debugger listed them among a program's locals, and the OPC UA server published a
method's `INT` static that an `expose` pattern matched.) Frame variables (`VAR` of functions and methods, `VAR_TEMP`)
have symbols with area 7 (stack) and the offset in their frame, for the debugger only.

A debug image (§13.2) has one POU symbol for each POU whose code it holds: a program type's body,
a function block's body, a method and a function. Its canonical name is `@` followed by the POU's
canonical name (`@COUNTER.ADVANCE`), which no variable's name can be, so that a variable's lookup
never finds a POU; its display name is the POU's declared name, its area 0, its type the type its
instance has (the program's or the function block's type; `0xFFFF_FFFF` for a function), and its
POU id the one the statement table's records carry (§5.9). The frame variables of a function or a
method, its result, its inputs and its locals, follow as symbols named `@` and the POU's canonical
name and their own (`@SUMTO.N`), whose parent is the POU symbol, whose POU id is the POU's, and
whose offsets are those of the POU's frame, which the generated function lays out as a
`#[repr(C)]` structure in a debug image. A release image has neither, as no debugger reads it.

Release and debug images alike have a tool symbol for each method `M` of each interface `I` that a
laid-out function block or class type implements (§5.4), a tool entry's or not. Its canonical name
is `@TOOL.` followed by `I`'s canonical name, a dot and `M`'s (`@TOOL.LIB.IRUN.START` for
`Lib.IRun.Start`), which no variable's name can be; its display name is `I`'s and `M`'s declared
names (`Lib.IRun.Start`), its area 0, its type `I`'s, its size the bytes of its call block (0
without one), its parent and its POU id `0xFFFF_FFFF`. When `M` has a tool entry, the entry's index
is the tool symbol's, and the tool symbol's children name the parts of the call block, with area 7,
their offsets in the block and their types: `THIS`; `__GIVEN`, the mask, an array of bytes from
index 0, one bit per input and at least one byte, bit k mod 8 of its byte k div 8 marking the k-th
input in the order of the inputs' offsets, which is their declaration order; each input by its name,
flagged as an input; and the result by `M`'s name. The block is laid out as a structure of these
parts in this order (§7.2), a structure the generated code asserts as it asserts every other (§6.3).
The mask's name begins with `__`, as no identifier does, so that no input's name is it; `THIS` is a
keyword, and the result's name no input's. A method without a tool entry has its tool symbol without
children: a tool's call of it is refused (§13.3). A build in which another symbol has the name of a
tool symbol or of one of its parts, as a debug image's POU symbols of a namespace or a block named
`TOOL` could, fails and names the symbol, since a tool's call writes the parts its symbol names.

### 5.8 Type table

One 24-byte record per type: kind (4: an elementary type 1 `BOOL`, 2 `SINT`, 3 `INT`, 4 `DINT`, 5
`LINT`, 6 `USINT`, 7 `UINT`, 8 `UDINT`, 9 `ULINT`, 10 `REAL`, 11 `LREAL`, 12 `BYTE`, 13 `WORD`, 14
`DWORD`, 15 `LWORD`, 16 `TIME`, 17 `LTIME`, 18 `DATE`, 19 `LDATE`, 20 `TOD`, 21 `LTOD`, 22 `DT`, 23
`LDT`, 24 `CHAR`, 25 `WCHAR`; or 100 enumeration, 101 subrange, 102 array, 103 structure, 104 union,
105 string, 106 wstring, 107 reference, 108 pointer, 109 FB, 110 class, 111 interface, 112 alias,
113 program), name (string offset, 4,
or 0), size (4), alignment (4), detail offset (4, into a type detail list), count (4). The detail
list holds, per kind: an enumeration's values (name offset, value i64); a subrange's base type, by
its kind, and bounds (i64, i64); an array's element type and dimensions (lower, upper i64 each, the
lower at most the upper and at most `i64::MAX` below it); a structure's, union's, FB's or class's
members (name offset, type index, byte offset, flags: the symbol flags of §5.7 in bits 0 to 7, and
bit 9 for a member hidden by `{attribute 'hide'}` or its type's `{attribute 'hide_all_locals'}`,
which a list of members leaves out; specification 10 §4.8); a string's capacity; a reference's
target type; an alias's base type. A function block's or class's members
are followed by the type it extends (4, its index, or `0xFFFF_FFFF` without a base), the number of
interfaces it implements (4) and each interface's declared name (string offset, 4 each): every
interface it implements itself, through a base or through an interface that extends one (IEC
61131-3 §6.6.6.4), so that a tool finds the instances of a block and of the blocks derived from it,
and the instances that implement an interface, without the sources; a standard function block has
no base and no interface. A function block's or class's members are followed, before its base, by
the aliases of its properties whose GET only returns one of its variables, its own or one it
inherits (`Prop := Var;`, a `VAR_IN_OUT` excepted), as CODESYS monitors such a property
(specification 11). Its properties
include those it inherits. A call of a property's GET reaches the nearest block that declares a GET
of it, and a call of its SET the nearest block that declares a SET of it, so of a property that a
block declares again, the alias is the nearest GET's, and a GET that does more hides its base's
alias. Each alias is the property's name with that variable's type, offset and flags and the flag
`MEMBER_ALIAS` (bit 8 of the member's flags), and `SYMBOL_CONSTANT` too unless the SET that a write
of the property reaches is declared by the alias's own block and only assigns that variable
(`Var := Prop;`), so that no write goes around a SET that a derived block declares again. The
variable is the one that the GET's own block names (§6.4): of an inherited property, its base's,
even where a derived class declares a variable of the same name, as it may where the base's is
`PRIVATE`. A variable that the GET's block inherits is the one that trust-hir resolves the GET's
name to (§3); a base's `PRIVATE` variable, which the GET cannot name (specification 09 §5.4), is
none, and a name that resolves to no variable of the block or of a block it extends, a global's
for one, makes no alias (5 December 2026, G417: CODESYS monitors a property whatever its GET
reads, so where its variable is declared makes no difference). The record's count includes them. A name lookup finds an alias, so that a read of the
property reads the variable and a write writes it; the values, the retain store, online change
and the layout skip it. A property whose GET does more is not listed, and a name lookup does not
find it. A `STRUCT OVERLAP` lists its members at
the byte offsets their relative addresses name, so that members share bytes, and a `BOOL` member
that takes one bit of its byte has a `BOOL` record whose count is that bit plus one (any other
record's count of an elementary type is 0); a type with named values of an integer type is its
base's record under its own name (specification 02 §3.2); an open array (`ARRAY[*]`) has the
sentinel bounds `(0, i64::MAX)` in each dimension, and a reference or a pointer to one takes 16 + 16
× rank bytes, the bounds of the array it names after the reference (§7.3). The table carries
enough for a tool to format and write any variable without the sources.

Step 5 of §10.2 checks the table once, record by record and without allocating, so that what reads
an admitted image's types afterwards meets no record that it cannot read. A refusal names the record
(`image TYPES record <n>: <reason>`). It checks that:

- the kind is one of those above, the name 0 or a string of the pool, and the detail lies whole
  inside the section;
- a type takes the bytes of its kind, so that a value is read where it lies and no further: an
  elementary type those of its range, where the count of a `BOOL` is at most 8; a subrange those of
  its base, and an enumeration 1, 2, 4 or 8; a string at least 2 and its capacity, a wide string at
  least 2 and twice its capacity; an interface 16; and a reference or a pointer 16, and 16 more for
  each dimension of an open array that it names (§7.3);
- the name of each member, value and interface is a string of the pool, and the type of each member
  and element, the base of each alias and the target of each reference and pointer is a type of the
  table;
- a member, and an alias of a property, lies with its type's bytes inside the bytes of the type that
  holds it;
- an array has fewer than 2^32 elements, and they lie inside its bytes. An open array has the
  sentinel in every dimension and takes no bytes, and only a reference, a pointer or an alias names
  one: it is the type of no member, of no element and of no variable of `SYMBOLS` or `RETAIN`;
- an alias takes the bytes of its base, and at most 64 aliases lead from one to a type that is none;
- the type that a function block or class extends, its aliases resolved, is one that it may extend
  (specification 04 §5; IEC 61131-3 Tables 40 and 48), a function block or a class for a function
  block and a class for a class, comes before it in the table, so that no type extends itself, and
  has no more bytes than it, as its bytes begin with those of the type that it extends.

How deep values nest, which 64 levels bound, and that no type holds itself, are not checked here:
that takes a walk of the values, not of the table.

### 5.9 Statement table

One 16-byte record per statement id, ids in source order: file index (2), POU id (2), start line
(4), start column (2), end line (4), end column (2). Positions are 1-based as specification 13
reports them. The table is what specification 13's "one resolver on every runtime" reads instead of
`LINE_TABLE`; its answers are unchanged (§13.1).

### 5.10 Retain map

One 16-byte record per retained variable, in the order of specification 11 §6.7: the offset of its
checkpoint key in the string pool (4), its area (4), its offset in the area (4) and the index of its
type (4). The key is the variable's identity of specification 11 §6.7 in its declared spelling: a
global's name, `@program/<program>/<variable>` for a program's variable, and for a retained variable
of a function block or class instance `@global-instance/<holder>/<member path>` or
`@program-instance/<program>/<holder>/<member path>`. A retained global or program variable lies in
the retain area; a retained variable of an instance lies with its instance, in the globals, retain
or instance area. So a checkpoint written by the runtime restores into the kernel and one written by
the kernel restores into the runtime.

### 5.11 Signature

`SIGN` holds the algorithm (4 bytes: 0 unsigned, 2 Ed25519ph, 3 Ed25519ph and SLH-DSA), then the
signer's public keys and signatures. Algorithm 2 takes 100 bytes: the signer's Ed25519 public key
(32) and the Ed25519ph signature (64). Algorithm 3 takes 7,988: the signer's Ed25519 public key
(32), its SLH-DSA public key (32), the Ed25519ph signature (64) and the SLH-DSA signature (7,856).
Algorithm 0 takes either length; the build writes zeros after it. The Ed25519ph signature is Ed25519ph of
RFC 8032 §5.1, the prehashed Ed25519, with the context `truST program image` (19 bytes). The SLH-DSA
signature is HashSLH-DSA of FIPS 205 (Algorithms 23 and 25) with the parameter set
SLH-DSA-SHA2-128s and the prehash SHA-512, in its deterministic form, with the same context. The
deterministic form is the signer's rule, so that signing an image again writes the same bytes;
verification cannot tell it from the hedged form, and a device verifies either. Both sign the
SHA-512 of bytes 0 to the start of `SIGN`, which is always the last section, so the bytes they
cover are the image less `SIGN`. An image of algorithm 3 is signed only when both its signatures
verify, so that on a device that trusts the signer's pair of keys (below) it stays signed while
either algorithm holds: SLH-DSA, whose security rests on hash functions alone, against a quantum
computer that would break Ed25519, and Ed25519 against a fault yet to be found in the younger
SLH-DSA (owner, 4 December 2026, checklist G450). Both rest on the one SHA-512 that they sign. A
device can hash
the signed bytes as they arrive, in the parts of an upload (specification 34 PORT-05), as the
section table (§5.2, §5.3) in the first part says where `SIGN` starts, and its check at an install
or an online change then costs only the signatures' own arithmetic, which for algorithm 3 includes
the SLH-DSA verification, about 2,200 compressions of SHA-256, unless the device verified that
signature too before the check, as a chip does for an online change (below); a device that admits
an image from its store hashes the bytes where they lie. The context keeps a signature over an image from
ever being taken for a signature over anything else the same key signs. Algorithm 1, the pure
Ed25519 of 0.20 to 0.29, is malformed now: a tool signs again what it signed before. The native
build always writes `SIGN`, unsigned (algorithm 0 and zeros) and 100 bytes long. Signing first
makes `SIGN` as long as its algorithm needs, 100 bytes for algorithm 2 and 7,988 for algorithm 3,
at the end of the image, and sets the image's length (§5.2), `SIGN`'s length in the section table
and the CRC to match, so that no byte before `SIGN` moves; the CRC of §5.2 covers the header and
the section table, not `SIGN`.
The tools that deploy sign what they build
(`trust-runtime build`, `trust-dev test --device`, and the programs a tool installs on a device to
step or test it); the simulator (§8.9) and `trust-dev test` on this computer run their images
unsigned. They sign with the project's key (`trust-lsp.toml` `[signing] key = <path>`, relative to
the project folder, which must exist), or else with the user's own key, `signing-key.pem` in truST's
configuration folder (`$XDG_CONFIG_HOME/trust`, else `~/.config/trust`, on Linux;
`~/Library/Application Support/trust` on macOS; `%APPDATA%\trust` on Windows), which the first
signing creates, readable by its owner alone. A private key never lies in the project folder, which
is shared, unless the project names it there (24 October 2026). A key file holds an Ed25519 key in
PKCS#8 PEM, as `openssl genpkey -algorithm ed25519` writes it, with which a tool signs with
algorithm 2, or that key and an SLH-DSA-SHA2-128s key in PKCS#8 PEM, as `openssl genpkey -algorithm
SLH-DSA-SHA2-128s` of OpenSSL 3.5 writes it, in either order, with which a tool signs with
algorithm 3, deterministically. Text outside the PEM documents is explanatory (RFC 7468 §2); any
other document in the file, a key of another algorithm, a second key of either kind, or a PEM
boundary out of place makes it no key file: a line of that text with five dashes, as an indented or
damaged boundary, a `-----BEGIN` line inside a document, an `-----END` line outside one, or a
document without its end, since a document passed over as text would leave a key of both signing
with algorithm 2. A tool checks each image it signs as a device does, against the key's own public
keys, and refuses one that does not verify, such as one signed with a key file whose SLH-DSA public
key does not belong to its private key, rather than report as trusted a key whose images every
device refuses. The first signing creates the user's own key with both, so that a new user's programs
carry the post-quantum signature from the start (checklist G450c, under the owner's decision of
4 December 2026 to sign programs post-quantum). A user's own key that an earlier release created
holds an Ed25519 key alone and keeps signing with algorithm 2: no tool rewrites a key file, since a
key copied to several computers would get another SLH-DSA key on each. Its owner either adds an
SLH-DSA key to the file, keeping its Ed25519 key, so that a device that lists that key's 64 digits
admits its images of algorithm 3 as before, or moves the file away, so that the next signing
creates a new key of both. No tool prints a private key, and `trust-runtime build` reports the
signer's public key as a device's list of trusted keys takes it: 64 hexadecimal digits for an
Ed25519 key alone, 128 for both, the Ed25519 key first.

A device holds a list of trusted keys, each 64 hexadecimal digits, a signer's Ed25519 public key,
or 128, the signer's Ed25519 public key followed by its SLH-DSA public key: a chip in its
`device.toml` (specification 34 TARGET-02) or set over the control link by Admin; a computer in
`[signing] trusted_keys` of the `device.toml` in truST's configuration folder of the user that runs
trust-runtime, read once when it first admits an image. An entry of 64 digits trusts the images its
key signs, with algorithm 2 or 3, so that a device keeps admitting a signer's programs while the
signer moves to algorithm 3; an entry of 128 digits trusts only the images of algorithm 3 that both
its keys sign, which a quantum computer cannot forge (owner, 4 December 2026, G450). An entry of 64
digits names no SLH-DSA key, so it admits an image of algorithm 3 whose SLH-DSA signature verifies
under the key that the image itself carries: a list that trusts a signer by an entry of 64 digits,
alone or beside its pair, protects that signer's images only as far as Ed25519 does. At step 4 of
§10.2 every device refuses an image whose `SIGN` names another algorithm, or has another length
than its algorithm takes (`the program's signature section is malformed`). A device whose list
names keys refuses an image that is unsigned or signed by keys that no entry trusts (`the program is
not signed by a key this device trusts`), judging the keys before it verifies anything, and one
whose signature, or either of whose two signatures, does not verify over its bytes (`the program's
signature does not verify: it was changed after signing`); it reports `signature: trusted` in
`status`, as
does a computer whose `device.toml` cannot be read, which admits no image and names the file's
error. A chip whose list holds an entry it cannot read, such as a key form of a later firmware, or
whose newest settings record, or a sector of its settings, it cannot read (specification 34
TARGET-02), admits no image either
(`the device admits no program, since it cannot read its trusted keys: <why>`, naming the entry or
the record) and reports `signature: trusted`: a list read in part could trust fewer signers than
its owner set, or none, and then check no signature. A device whose list is empty checks no signature: with no key to trust, a signature proves
nothing that the record's hash (§10.2 step 1) does not. It admits signed and unsigned images alike
and reports `signature: none`, so that development needs no setup. An online change is admitted as
an install is, against the same list. A chip reads its list once at boot, so a list that
`device.set` changes applies from the next boot (specification 34 TARGET-02). A chip that trusts
keys does the work of an online change's signature check between scans. Its loop hashes the signed
bytes that have arrived a SHA-512 block (128 bytes) at a time, and once the upload is complete and
they are all hashed, it verifies the SLH-DSA signature of an image of algorithm 3 over that hash in
steps: one that reads `SIGN`, then 267, FIPS 205's 14 FORS trees, the FORS key, and for each of its
7 layers 35 WOTS+ chains and the tree's root, the longest step a layer's root of about 19
compressions of SHA-256. It takes a step only while the next scan leaves time for one more as long
as the last one took. The first pass of its loop with the work after each scan, and each pass while
no program runs, takes one step anyway when no step fits in that pass and the work holds the
requests back (below), so that the work ends however little time the scans leave, each scan then
late by one step at most. Once the upload is complete it holds
the requests back until the work is done, so the request that takes the upload never does it while
the program runs, and the check at the online change's boundary takes the verdict instead of
verifying the signature again: a verdict on the image's own SLH-DSA key over the same hash, and no
other. The verification does not judge the signer, which the check does: an image signed by a key
the chip does not trust is verified too, and then refused. A chip that trusts no key does none of
this work, nor does one whose list holds an entry it cannot read (above), which admits no image. The ESP32-C6 hashes about 12 µs a byte, 50 ms a part
of 4,096 bytes, which, hashed in the request, stalled the scans by that much (S5 bench, 25 October
2026); the pure Ed25519 of 0.20 hashed a 90 KB image in one block of 0.85 s (bench, 24 October 2026),
which an online change took from the running scan. Verified in one go at the boundary, as 0.61 did,
the SLH-DSA signature of an online change held a running program on the ESP32-C6 back by 13
activations of its 10 ms task; in steps between scans, by 3, which the Ed25519ph check at the
boundary takes, as a refused change that loads nothing shows. The change answered after 151 ms
either way (a program whose scans take 0.13 ms, a change of 9,868 bytes signed with both; device
run of 4 December 2026, checklist G450b). Its signature code is built at `opt-level = 3`
in the firmware's profile (`sha2`, `curve25519-dalek` and `ed25519-dalek`), with the precomputed
tables of the base point and `sha2`'s compact rounds: 1.1 KB of code for SHA-256 and 2.2 KB for
SHA-512, where its unrolled rounds take 13 and 42 KB, SHA-512's alone more than the 32 KB cache
through which the chip runs its flash. Both take the same time there: an upload of 17 KB 0.35 s, its
online change 151 ms, and a reset 1.1 s until the program runs (device run of 23 December 2026). Signing is for authenticity and integrity; it hides nothing, and the symbol table and the
optional sources keep the program readable on the device.

### 5.12 Crate table

`CRATES` lists the Rust code the module holds (specification 48 RU-79): every crate of the scan crate
graph of the image's target as the build reads it, from cargo's metadata of its package, except the
project's own crate and the packages the build generates, the crates `trust-dev rust audit` checks:
the crates of the libraries the project selects and the crates they are built from included. An
image whose project has no Rust crate and selects no library with a crate has no `CRATES`. One 44-byte record per crate: the offset of
its name in the string pool (4), the offset of its version there (4), its source (4: 1 a registry, 2
a path, 3 a git repository) and its checksum (32): for a registry crate the SHA-256 of its archive
that the build's lock pins (specification 48 RU-92), for a git crate the 20 bytes of the commit that
its source in that lock names followed by 12 zero bytes, and for a path crate 32 zero bytes, since
`Cargo.lock` pins no checksum for it. The SDK's crates and the crates.io crates the toolchain
carries for them (specification 48 RU-74, RU-75) are path crates to the build, which takes them from
the toolchain's folders; the program library hash of §5.2 names that toolchain's release. The
records are ordered by the bytes of the name, then of the
version, then by the source, each crate once. The table lies before `SIGN`, so the signature covers
it with the module: a signed image says which crates it was built from. The deployment record
carries the same list (§10.1).


### 5.13 Rust POU table

`RUSTPOUS` lists the Rust POUs of a debug image whose module holds the project's Rust crate
(specification 48 RU-49) in the order of their names in capitals, a method's as its block's and its
own joined by a dot. That order gives each POU the number by which the generated code names its
record in `Cx::rust_times` (§8.2), the same in every target's image, since layer 1 is one text
(specification 48 RU-39). One 16-byte record per POU: the offset of its name in the string pool as
Structured Text declares it (4), a reserved word, 0 (4), and its budget for the image's target in
nanoseconds (8), the declared budget with `trust.toml`'s lowering for that target (RU-46). The kernel
makes each POU's record of `Cx::rust_times` from it and names the POU by it. Every Rust POU of the
crate is listed, whether the program calls it or not. A release image measures no call and has no
`RUSTPOUS`.

### 5.14 Service table

`SERVICES` lists each service of the project's `trust.toml` whose `writes` names a variable, the
variables it may write with `variables.write` (specification 48 RU-63), in `trust.toml`'s order. It is part of the
signed image, so that a device holds a service to the variables the project's author allowed, a chip
as a computer, and no record or setting widens them. One 16-byte record per service: the offset of
its name in the string pool (4), the index of its first path in the path list (4), the number of
its paths (4) and a reserved word, 0 (4). The path list follows the records, as the task table's
program list does: the string offset of each path (4 bytes each), each service's paths in the order
`writes` gives them, each path as the project spells it. Every path names one elementary value that is no constant, as a write resolves a path
(§13.3): a global, a program instance's variable, a member at any depth or an array element with
constant indices, whose type is elementary, an enumeration, a subrange or a string. An image without
the table lets no service write a variable.
### 5.15 Needs

`NEEDS` lists the system families that the module's library code calls (specification 52 RC-42), as
the block families that the program instantiates declare them, a declaration for one kind counting
only when the program has an instance of that kind (specification 48 RU-93). One 8-byte record per
system family: the offset of its name in the string pool (4), its component's name in specification
34 Appendix H.3, such as `net`, and the lowest version of it that the program needs (4), the highest
that any of those families declares. The records are ordered by the bytes of the name, each once,
and the section ends with the last. An image whose library code needs no system family has no
`NEEDS`. The table lies before `SIGN`, so the signature covers it: a signed image says what it needs
of the runtime. The deployment record's section 11 lists the same system families, and admission
adds what the configuration needs (specification 34 §5.1.1).

## 6. Code generation

### 6.1 Principle

**NX-09.** The generator maps every construct of specifications 01 to 09 to Rust code whose
behaviour is the standard's, and nothing else. A construct the generator does not map is a build
error. There is no interpreter and no fallback.

The generated crate is `#![no_std]`, has no `unsafe` code of its own (the only `unsafe` is in the
interface crate, reviewed once), uses no heap, and calls nothing outside the program library and
the kernel interface.

### 6.2 Data types (IEC §6.4)

| ST type (IEC §6.4.2, Table 10) | Rust | Bytes | Notes |
|---|---|---|---|
| `BOOL` | `u8` (0 or 1) | 1 | Read as `!= 0`, written as 0 or 1 |
| `SINT`, `INT`, `DINT`, `LINT` | `i8`, `i16`, `i32`, `i64` | 1, 2, 4, 8 | |
| `USINT`, `UINT`, `UDINT`, `ULINT` | `u8`, `u16`, `u32`, `u64` | 1, 2, 4, 8 | |
| `BYTE`, `WORD`, `DWORD`, `LWORD` | `u8`, `u16`, `u32`, `u64` | 1, 2, 4, 8 | bit strings |
| `__XINT`, `__UXINT`, `__XWORD` (extension, specification 02 §1) | `i64`, `u64`, `u64` | 8 | as wide as an address: held as `LINT`, `ULINT` and `LWORD` in 8 bytes on every target, the value extended by its sign (`__XINT`) or by zeros, and written as the same code for every target. A 32-bit target keeps the value in 32 bits by the library's checks, which decide by the width of the target the code is compiled for and leave the value as it is on a 64-bit target: `lib::address_int` and `lib::address_uint`, an `Overflow` outside the type, on the result of an operator or of a standard function, on an assignment, an argument, an output copied to a variable, a function's result, a loop's bounds, step and increment, a literal outside 32 bits and an explicit conversion (`lib::address_int_cut` for the low-order bits that a CODESYS conversion or a bit string keeps), and `lib::address_bits`, the low-order bits, for a `__XWORD`, with `lib::address_not`, `lib::address_shl`, `lib::address_shr`, `lib::address_rol` and `lib::address_ror` for its bit functions (specification 02 §1 lists the places and what is not checked yet); the type table gives them the kinds of `LINT`, `ULINT` and `LWORD` and their own names |
| `REAL`, `LREAL` | `f32`, `f64` | 4, 8 | IEEE 754 binary32/64 |
| `TIME`, `LTIME` | `i64` nanoseconds | 8 | specification 10's temporal storage, kept |
| `DATE`, `LDATE`, `TOD`, `LTOD`, `DT`, `LDT` | `i64` as specification 10 encodes them | 8 | |
| `CHAR`, `WCHAR` | `u8`, `u16` | 1, 2 | |
| `STRING[n]` | `Str<n>`: `u16` length, `[u8; n]` UTF-8 | 2 + n, rounded up to even | `STRING` is `STRING[80]` (specification 02 §6); even, so that each length in an array is aligned. Every write of the text puts a 0 byte after it when its length is below n and leaves the bytes after that 0 as they were (DEV-039) |
| `WSTRING[n]` | `WStr<n>`: `u16` length, `[u16; n]` | 2 + 2n | Every write of the text puts a 0 code unit after it when its length is below n, like `STRING[n]` |
| Enumeration (§6.4.4.2) | the base integer type | | values checked on assignment from an integer |
| Subrange (§6.4.4.4) | the base type | | bounds checked on every assignment (§6.5) |
| `ARRAY` (§6.4.4.5) | `[T; n]`, nested for several dimensions | n × size | bounds checked (§6.5) |
| `ARRAY[*]` (§6.5.3) | a parameter: `abi::Open`, the caller's elements and bounds; a reference or a pointer to one: `abi::OpenRef<R>` | a reference 16 + 16 × R | indexed against the bounds it carries; no variable holds one itself (specification 03 §6) |
| `STRUCT` (§6.4.4.6) | `#[repr(C)] struct` with explicit padding fields | §7.2 | |
| `STRUCT OVERLAP` (§6.4.4.7) | a byte-backed `#[repr(C)]` struct with bit accessors, aligned to the largest power of two, 8 at most, that divides its bytes; a member that is a structure or an array is an `ov::Region` of the bytes in its region type's layout, whose members and elements are views, copied member by member as a whole (§6.4.4.7.1); a member that a reference names is the variable at its bytes (§7.3) | §7.2 | |
| `UNION` (specification 02 §3.7) | a struct holding each variant as a member | | as MEM-12 keeps it |
| `REF_TO T` (§6.4.4.10), interface reference | `Ref` (§7.3) | 16 | its value is `NULL`, `REF` of a variable, a variable or a dereference that holds one, or a call's result of its type, wherever a reference goes (IEC §6.4.4.10.3, Table 12; §7.3) |
| `POINTER TO T` (extension) | `Ref` with kind pointer | 16 | |
| FB and class instance | `#[repr(C)] struct` of its variables, base first | §7.2 | the class id first in a hierarchy that needs one (§6.4) |
| Interface (§6.6.6) | `Ref` of kind instance (§7.3) | 16 | `NULL` until an instance is assigned |

Generic types (IEC §6.4.3) exist only in declarations of standard and library functions; the
generator monomorphizes every call to its argument types.

### 6.3 Areas and symbols in generated code

The generator declares each area as one `#[repr(C)]` type whose fields are the area's variables in
layout order, and emits for every symbol:

```rust
const _: () = assert!(core::mem::offset_of!(Globals, plant) == 16);
const _: () = assert!(core::mem::size_of::<Globals>() == 6_480);
```

so that a mistake in either the layout rules or the symbol table fails the build.

Every variable is a cell (`core::cell::Cell` of its value, a string a cell of its length and cells
of its bytes): a program reads a variable with `get` and writes it with `set` through shared
references, as Structured Text's aliasing needs (a `VAR_IN_OUT` or a `REF_TO` may name a variable the
program also writes by name), in safe Rust and without `unsafe` in the generated crate. A task body
receives shared references to the areas, which the interface crate makes from the kernel's context
for the duration of the entry call (§8.3), and accesses variables as fields:
`w.p.VAT.LEVEL.VALUE.get()`. LLVM compiles such an access to one load or store at a constant
offset, with the aliasing assumptions of C, as every compiler of Structured Text to native code has
them. A type of an area is declared with the interface's `plain_struct!`, which implements the
interface's `Plain` trait only for a `#[repr(C)]` structure whose every field is `Plain`. `Plain`'s
`copy_cells` gives every cell of a value the value of the same cell of another of its type, field
by field and through the cells, which the copy of a function block instance is (§6.2).

### 6.4 POUs (IEC §6.6)

| Construct | Generated form |
|---|---|
| `PROGRAM` (§6.6.4) | an instance struct in the instance area; a body function `fn prog_<name>(cx: &mut Cx, me: &mut <Prog>) -> R`; its task entry calls the body |
| `FUNCTION` (§6.6.2) | `fn f_<name>(cx: &mut Cx, inputs…, in_outs: &mut …) -> Result<T, Fault>`; `VAR` and `VAR_TEMP` are Rust locals, those that something refers to in one structure (§7.3); `EN`/`ENO` as specification 04 §EN/ENO |
| `FUNCTION_BLOCK` (§6.6.3) | an instance struct (`VAR_INPUT`, `VAR_OUTPUT`, `VAR`, `VAR_IN_OUT` as `Ref`, nested instances inline); a body function taking `&mut` instance; a call writes the inputs, calls the body, reads the outputs (IEC §6.6.3.4) |
| `METHOD` (§6.6.5.4, §6.6.7.2) | a function taking `&mut` instance; inputs by value, `VAR_IN_OUT` as the caller's variable, `VAR_OUTPUT` as a place in the caller that the caller copies to the output's variable after the call (IEC §6.6.1.4), an output that something refers to as a variable of the method's own that the method copies to that place as it returns (§7.3); `THIS` is the instance; a call without an instance (`m()`) is a call on `THIS`; `SUPER.m()` is a direct call of the base's method on the instance's base part (IEC §6.6.5.7.3). A method's result of a reference's, a pointer's or an interface's type, `SUPER.m()`'s too, is the value its result variable holds when the call returns (IEC §6.6.5.4.3, rule 8), a reference wherever one goes (§7.3), so that an override's `GetAlarm := SUPER.GetAlarm(Index)` returns the base's alarm. A function block instance given as an input of a method or a function is the caller's instance, whose outputs the callee reads (IEC §6.6.3.4.1, Table 42 feature 9a), as the runtime passes it; a result of a function block's type is a reference to the instance assigned to it, as `THIS` is a reference to the own instance (§6.6.5.7.2), so that `b.SetVolume(10).Build()` calls `Build` on `b`, and an interface it is assigned to names that instance (IEC §6.6.6.5.1); it starts as `NULL`, and one that names a variable of a call that has ended is the fault `ReferenceLifetime` where the program reaches it (§7.3). A function block instance as an input of a function block, and such a result assigned to a variable of the block's type, are not compiled yet (NX-09) |
| `CLASS` (§6.6.5), inheritance (`EXTENDS`, also of function blocks, §6.6.7) | the base struct embedded as the first field, so an instance of a derived type is an instance of its base at the same address; a method the type does not declare is its base's. A name in its methods and its body, and a member named through an instance, is the nearest declaration: the type's own variable before an inherited one, a nearer base's before a farther one. A derived class may declare a variable named like a base's `PRIVATE` one (IEC §6.6.5.5.5 item 1; specification 09 §5.1), and only the base's own methods name the base's (specification 09 §5.4), through the base's part. A call is bound statically when no type derived from the receiver's declared type overrides the method (IEC §6.6.8.5 note); otherwise, and for the body of a function block that a derived type extends, the call is a `match` on the instance's class id, the derived types that override as arms and the declared type's method as the default (§6.6.8.3 to §6.6.8.5). `SUPER()` in a derived function block's body is a direct call of its base's own body on the instance's base part (§6.6.7.2.9, Table 48 10c). `REF` of a derived instance stored in a reference to its base, and a derived instance as the argument of a base's `VAR_IN_OUT`, are the instance's base part |
| `INTERFACE` (§6.6.6), dynamic binding | the build knows every class (closed world): a call through an interface reference is a `match` on the instance's class id over every laid-out type that implements the interface, directly, through a base or through an interface that extends it, each arm a direct call of the method that type reaches; a type that implements no method of the name (an abstract base) has no arm. The class id lies in the first four bytes of every instance of a hierarchy that implements an interface or has more than one type, one id per type, given in the order the types are laid out; the starting memory holds each instance's id, and an instance of a type outside such hierarchies has none. A variable that holds such an instance cannot be a frame variable (a function's or a method's `VAR`, a `VAR_TEMP`): a dynamic call reaches an instance only where it lies in an area, so the build refuses it (NX-09). An interface's value is `NULL`, or the reference of kind instance to an instance or `THIS`; two interface values are equal when they name the same instance. `?=` (Table 52) is a `match` on the class id as well |
| `ACTION` (specification 04 §8) | a method of its POU without parameters, result or variables of its own; an action of a program as a program's method is |
| A program's `METHOD` (specification 04 §4) | `fn pm_<prog>__<name>(cx, w, me: &P_<prog>, mr: &PR_<prog>, inputs…)`: a function on the variables of the program instance it is called on, bound as a method's call; a call by the bare name in the program's body passes the instance that runs the body, `Prog.m()` (CODESYS profile, `docs/IEC_DEVIATIONS.md` DEV-030) the instance of the program's name; its `VAR_STAT` variables are members of the program's instance under hidden names, retained as the program's variables are |
| `PROPERTY` (extension) | its `GET` as a method of the property's name and its `SET` as a method `__set_<name>` of one input; a read of the property is a call of the `GET`, an assignment to it a call of the `SET`, bound as a method call, through an interface too |
| `NAMESPACE`, `USING` (§6.9) | resolved by trust-hir; names are mangled `ns__pou` |
| A program instance declared `RETAIN` (`PROGRAM RETAIN Main WITH Fast : Plant`) | its program type laid out apart, with a body of its own: each of its variables declared without a retention qualifier that is no instance lies in the retain area with the retained ones, and an instance follows its own type's declarations (specification 11 §6.7) |
| A project without a `CONFIGURATION` | each `PROGRAM` as one instance of its own name, without a task, run in every cycle, as the runtime prepares its own build (specification 18 §2.2) |
| Edge-qualified inputs (`R_EDGE`, `F_EDGE`, Tables 40 and 47) | a hidden previous-value byte in the instance and the edge computed at the call, as specification 03 §3 says |
| Test POUs (specification 04) | compiled only by the test build, never into an image |

Calls are direct Rust calls; there is no call table in the program. IEC 61131-3 leaves the recursive
call of POUs and methods to the implementer (§6.6.1.1), and truST runs it, as its bytecode engine
does, bounded by a call depth (the owner, 23 October 2026). The build finds the cycles of the
program's call graph, in which a POU calls each POU its body calls and a dispatcher of §6.4 calls
each method or body it can reach; a call that a body makes to a POU of its own cycle, its own body
included, is a recursive call. A recursive call goes through the library's `recurse`, which takes
one from `cx.depth` before the call runs and gives it back when it returns, with a fault too; one
that finds `cx.depth` at zero ends the scan with `CallDepth` (Appendix A), which the kernel reports
as the runtime error `CallDepthExceeded`, `call depth exceeded`, with the stable code
`vm_call_stack_overflow` that the bytecode engine gave a call beyond its call levels. Every cycle
goes through a body, so every turn of a recursion takes at least one. `recurse` and every body that
makes a recursive call are never inlined (`#[inline(never)]`), so every turn passes through at least
two functions and the link keeps a call relocation for each call of the cycle, from which §8.5
finds it, also where the compiler would otherwise make a function call itself, a call that the
assembler can resolve inside the function's own section without a relocation. The kernel gives each activation the depth its task stack
holds (§8.5); a program without a cycle makes no recursive call and needs no depth.

### 6.5 Checks the generated code makes

Each is the standard's requirement or specification 10 §10's error, and each ends the scan with the
named fault (§8.6) by returning `Err(Fault)` up the call chain; no panic occurs.

| Check | Where | Fault |
|---|---|---|
| Array index within bounds (IEC §6.4.4.5) | every index that is not a constant inside the bounds | `IndexOutOfBounds` |
| Subrange on assignment (IEC §6.4.4.4) | every assignment to a subrange variable from a wider value | `SubrangeViolation` |
| Integer overflow (specification 05 §3: a runtime error) | `+ - * NEG ABS` on integers: `checked_*` | `IntegerOverflow` |
| Real result outside the type (specification 05 §7.1; specification 07 §3) | every real `+ - * /` and `**`: a result that is not finite. In a chain of real `+ - *`, through parentheses and signs, whose operands are literals and variables read where they lie (no dereference, no property, no index but a constant inside the bounds), only the chain's last operation: an infinity or a NaN stays one through `+ - *` and the sign, so the chain faults whenever one of its operations would, in the same statement, before the store, with nothing written or called in between; a chain with any other operand checks every operation | `Overflow` |
| Division and modulo by zero (IEC §6.6.2.5.8) | `/`, `MOD` | `DivisionByZero` |
| Conversion range (IEC §6.6.2.5.2 to §6.6.2.5.7, specification 07) | every `*_TO_*` that can fail, through the library | the library's error |
| String capacity (IEC §6.4.2.2 note, specification 02 §6) | every string assignment and `VAR_IN_OUT` binding: longer strings are cut to the capacity as specification 02 says | none (cut), `StringCapacityExceeded` for the 65,535 maximum |
| Null dereference (IEC §6.4.4.10.3) | every `^`, every call through an interface | `NullReferenceDereference` |
| Reference validity | every `^`: the reference's area, offset, extent and generation, or, for a reference to a call's own variable, that the call still runs (§7.3) | `ReferenceLifetime` |
| Character index of `s[i]` (specification 02 §6) | every character access | `IndexOutOfBounds` |
| `FOR` step zero (specification 10 §10) | every `FOR` with a non-constant step | `ForStepZero` |
| Statement budget (§8.4) | every statement and loop iteration | `InfiniteLoop` |
| Enumeration value on integer-to-enumeration conversion | the library | `TypeMismatch` |

A `BOOL` read from a byte that is neither 0 nor 1 reads as `TRUE`; the generator never writes
another value.

### 6.6 Expressions and statements (IEC §6.6.1, §7.3)

A literal without a type takes the type of where it goes, its sign included: `T0 := -273.15` for a
`REAL` `T0` is the `REAL` nearest -273.15, as the runtime takes it, not an `LREAL` narrowed.
Operators follow specification 05's precedence and the standard's types: integer `/` truncates
toward zero and `MOD` takes the dividend's sign, as Rust's do; `**` through the library; bit-string
operators on the unsigned types; comparisons of strings by the library (byte order); `AND_THEN` and
`OR_ELSE` short-circuit. `IF`, `CASE` (with ranges and enumeration values, as a Rust `match` on
an integer, a bit string, a `CHAR` or an enumeration, and as a chain of tests in source order on
a selector of another elementary type, a text, a real or a time, read once, its labels compared as
`=` compares them),
`FOR` (the bound and step evaluated once, IEC §7.3.3.4.2), `WHILE`, `REPEAT`, `EXIT`, `CONTINUE`,
`RETURN` and `JMP` map to Rust control flow. Each statement begins with the statement hook (§13.2)
and the budget count (§8.4). A release image (§13.2) holds a `FOR` loop's control variable in a
Rust local when nothing in the body but the loop can write it: the variable is a local of the POU or
a variable of its program or function block instance, not a `VAR_IN_OUT` and not one whose address
another variable's overlaps (§7.7), and the body calls
nothing, dereferences nothing, reaches no property and no `VAR_IN_OUT`, and has no `FOR` over the
same variable (trust-hir refuses an assignment to it in the body). The loop writes the variable at
the start of each pass, before the pass's budget count, so the variable holds the pass's value
wherever the scan can end, by the loop's end, an `EXIT`, a `RETURN` or a fault; the body reads the
local, so the compiler checks an index by the variable once in a pass, or not at all where the
loop's bounds keep it inside the array's. No other writer exists: requests and forces write
variables at cycle boundaries only (specification 11, the variable mutation contract), and tasks do
not preempt one another (§16). A debug image reads the variable where it lies, since the debugger
may write it at any statement. Partial access to `ANY_BIT` (`x.%X3`, IEC §6.6.1.3) is a masked
read-modify-write: bit, byte, word and double word n are counted from the least significant end, and
a write changes only the selected bits. A call's `EN` and `ENO` follow specification 10 §7.5: `EN`, when the call
names it, is evaluated first, and a call it disables evaluates no other actual, runs no body,
leaves an instance as it was, gives its declared type's default and writes `FALSE` to a connected
`ENO`; in an enabled call `EN` reads `TRUE` and `ENO` starts `TRUE` in the callee, which may set it
`FALSE`, and reaches a connected `ENO` as an output does. A statement that calls Structured Text, a
property's `GET` and `__QUERYINTERFACE` included, reads every variable that it names before its last
such call into a temporary where it names it, a text, and a structure or an array given as an input,
too: the call changes nothing that was evaluated before it (specification 05 §3, rule 3). An input
of a function block or a program that such a call follows waits in a temporary until every actual
is evaluated. An `ARRAY[*]` input is the caller's array itself (specification 03 §6). The variable
that takes an output is resolved where the call names it, and every output is taken, converted to its
variable's type, before the first of the variables is written (specification 06 §3.1). Direct addresses (IEC §6.5.5) are offsets into the input, output and marker
areas, computed at build; an address outside the configured process image is a build error.

A structure may hold a function block or class instance (IEC Table 11 feature 7a), which its
variable's member path calls and reads (`Line.Feed(Increment := 5)`, `Line.Feed.Total`). A value
that holds an instance (an instance, or an array or a structure that holds one) is copied whole,
as the memory it lies in, by an assignment from a variable of its type or from a function's or a
method's result that is such a structure or array, by an input (an instance
itself given to a function or a method excepted, which is the caller's, §6.4) and by an output of
its type bound with `=>`: every variable of the target, the internal ones and the hidden state of a standard
block (a timer's start, an edge's previous input) included, takes the value of the same variable of
the source (`Plain::copy_cells`, §6.3). The target stays an instance of its own: a reference or an
interface that names the source still names the source (`docs/IEC_DECISIONS.md`, "Copy of a function
block instance"). A copy from a value of another type, a derived block's instance for one, is not
compiled yet (NX-09).

A value of a DUT that `EXTENDS` another (specification 02 §3.5.1) gives its base's part wherever
the base's type is wanted, as an assignment copies it (IEC §6.6.1.2.2): an assignment,
`base := derived`, into a `STRUCT OVERLAP`'s member included, an input of a function, a method or
a function block, and a call's result. The copy assigns the base's fields, member by member, from
the front of the derived value, where they lie (`harness::compiler::struct_extends`); the value's
own fields are no part of it. A string is cut to the capacity it is copied to, as an assignment
cuts it.

### 6.7 Initialization (IEC §6.5.1, §6.5.6)

The build computes the starting memory of the globals, retain and instance areas from the
declarations' initial values (IEC §6.5.1, Table 14) and writes it into `INIT`. A value that depends
on a call or on another variable (a `VAR` initialized by a function call, an FB instance whose
initial state its own method sets) is computed by the cold-init entry, generated code that runs
once at a cold restart after `INIT` is copied in. The warm-init entry initializes the non-retained
variables only. Specification 03's rules on which initializers are eligible are unchanged. The
kernel's restart behaviour is IEC 61131-1's as IEC §6.5.6 refers to it:

- **Cold restart:** every variable takes `INIT`, the retain area too (IEC §6.5.6.2); the cold-init
  entry runs.
- **Warm restart:** every retained variable the retain map names (§5.10) keeps its value, or, at a
  warm restart from the checkpoint, the newest valid checkpoint is restored into them (§11;
  specification 11 §6.7, RETAIN-02); every other variable takes `INIT`, an instance or a reference
  in the retain area too; the warm-init entry runs.
- **Online change:** §12.

At both restarts, once the program has started, every variable whose symbol is marked `noinit`
(§5.7) then takes back the bytes it held before the restart, after the init entry, so that what the
entry wrote into it is replaced (specification 10 §4.8). The start after an install or a power-on
gives it `INIT`, or a retained one its checkpoint, as every variable; an online change carries it
over with the rest (§12).

The exit entry (kind 5, at most one, index 0) leaves the instances before their memory is started
again or replaced. Under the CODESYS profiles it calls `FB_exit` of every instance whose type declares
it, with `bInCopyCode := FALSE`, in the reverse of `FB_init`'s order, leaving out the instances a
declaration marked `{attribute 'no-exit'}` declares (specification 10 §4.8); an image built under
another profile, or one whose types declare no `FB_exit`, has none. The kernel calls it once the
program has run (a scan or a program instance's run since it was built, or an online change took over
a running program's instances; the starts that bring a program up, a power-on start and the start the
runtime was asked for, make none run): first at a cold or a warm restart, before the `noinit` bytes
are taken and the memory is started again, so that what `FB_exit` writes into a `noinit` variable
stays; and before a program that has run is replaced by an installed one (a download), on the old
program: its fault
there does not stop the install, and the new program's event records begin with it. A stop, a
power-off and the end of the runtime's process call nothing. An online change's calls are §12.3's.

Under the CODESYS profiles both initializations end by calling `FB_init` of every instance whose
type declares it, after the `REF` initializers (specification 10 §4.8): `bInitRetains` is `TRUE` in
the cold-init entry and `FALSE` in the warm-init entry, `bInCopyCode` `FALSE`. The inputs after
those two take the arguments of the instance's declaration (`com1 : serialdevice(iCOMnum := 1)`),
which the build works out as it works out initial values. An input that the declaration leaves
out, every input of a bare `com1 : serialdevice;` among them, takes its default, as an input that
any call leaves out does (below; CODESYS's help on methods: an argument "can be omitted", and a
method's variables "are reinitialized each time the method is called"). A scalar input is passed
as a literal of the call; any other input, a string, a structure or an array, by reference to a
value of its type, which the entry makes as a call makes the value of an input it leaves out. An
argument that names a variable and an `FB_init` with outputs are not compiled yet (NX-09). Right
after an instance's own `FB_init`
the entries call its type's methods marked `{attribute 'call_after_init'}` when the block is marked
too (specification 10 §4.8); one with inputs or a result other than `BOOL` is refused at build.

At both restarts the process images keep their bytes; they take `INIT` once, when the program is
constructed. After the initialization, every variable located at `%M` is published into the marker
image, so that the first scan's sample finds the variable's starting or retained value there
(specification 11 §6.7, "Directly represented variables at restart").

The build works the starting memory out from the declarations, with the runtime's evaluator of
initial values on the engineering computer and without constructing or running the program: a
variable's initial value, evaluated as a constant expression that may name a constant, a global
one or one that its program or function block declares, which the build works out first in
declaration order (a constant of a structure among them, which has no value at compile time,
specification 03 §3), else its type's default; an
instance's variables from its type's declarations, its base's first, an initial value given to the
instance's variable (IEC Table 14, `T1 : TON := (PT := T#1s)`) in place of a declared one, also to a
variable the instance inherits (IEC §6.6.5.3), and its class id; each element of an array of
instances from the array's initial value (IEC Table 11 feature 5a, `[(PT := T#1s), 2((PT :=
T#2s))]`), or, when the variable gives none, from the initial value its named array type declares
(feature 5b), in row-major order, `n(...)` repeating what its parentheses hold, an element past the
list at its type's declarations and an entry past the last element ignored (specification 02 §3.4;
`docs/IEC_DECISIONS.md`, 2026-09-28); each member of a structure that holds an instance (feature 7a)
from the structure's initial value, else its type's, else the member's declaration. A name in an
initial value reaches the constant that it names as the language resolves it: without its namespace
inside the namespace or under `USING`, and in any letter case (IEC §6.1.2, §6.9.3, §6.9.4). The
declarations of a function block name its own constants and the global ones, never those of the
program or block that holds its instance (IEC §6.5.2.2), while an initial value given to the
instance in its holder's declaration names the holder's. It writes each
value at the place the program's layout gives it. An initial value that names a variable other than
a constant, or that calls a function block, a method or a user function, is the cold-init entry's to
compute; until that entry carries it, the build refuses it (NX-09). A program built with the CODESYS
conversion rules of specification 07 §2.10 converts by those rules everywhere the build computes a
value: in a body the generator converts (§6.8), and in a declaration's initial value the runtime's
evaluator does, whose standard library carries the program's rules, so the value is the vendor
toolchain's. A conversion in an initial value that names no compile-time constant fails as any
initial value that names a variable does; a type conversion a declaration calls outside an
initial value (an array's bound, a string's length, a task's interval, the program configuration)
is still refused for such a program (NX-09).

A frame starts at each call (IEC §6.5.1, §6.5.2.1, Table 13 3d): a function's or a method's result,
outputs and locals and a program's or a function block's `VAR_TEMP` take their declared initial
value, else their type's default (an enumeration's first value, a subrange's lower bound, a
structure's members' initial values), as the runtime gives them, and an input a call leaves out
takes its default. A frame variable is declared zero; the build computes its starting value at the
program's layout with the runtime's own initialization, and the call sets the parts of it that are
not zero, equal array elements in a row by one loop; a frame variable that holds an instance starts
as the starting memory lays the instance out, element initial values included. An initial value
that names a variable is refused at build (NX-09).

### 6.8 Standard functions and function blocks (IEC §6.6.2.5, §6.6.3.5)

Every standard function of specification 07 and every standard function block of specification 08
is a Rust function of the program library (§6.9), called directly by generated code: `TON` is
`lib::ton(&mut inst.timer, in_, pt, cx.now)` on an instance struct the library defines
(`#[repr(C)]`, laid out by §7.2 and listed in the type table as an FB). The library's behaviour is
the one specification 07, 08 and `docs/IEC_DECISIONS.md` describe today, with the same tests (the
stdlib oracle corpus, the timer trace cases, the counter decisions). Overloaded timers (`TON` on
`TIME` or `LTIME`) are one library function, as both count nanoseconds; under a CODESYS
`vendor_profile` a timer that counts in `TIME` is given the task time cut to whole milliseconds
(specification 08 §5). Text results (`CONCAT`, `MID`) are written into the destination's capacity by
the library; no text is built on a heap.

How the library carries the runtime's rules over, function by function:

- A real function (`SQRT`, `LN`, `LOG`, `EXP`, the trigonometric functions) computes in binary64,
  also for a `REAL`, through the same pinned `libm` as the runtime; a result that is not finite in
  binary64, or in binary32 for a `REAL`, is an overflow (specification 07 §3). `ABS` of a real
  clears the sign bit as `libm`'s `fabs` does, so `ABS(-0.0)` is `0.0`. `EXPT` takes a real base
  and any number as the exponent, converted to binary64; `ATAN2` of two `REAL`s is binary32's.
- A function's inputs are evaluated in their order before it runs, also those `MUX` does not
  select; a formal argument (`LIMIT(MX := 10, IN := x, MN := 0)`) binds by its name, `IN1`, `IN2`,
  … of an extensible function by their numbers.
- `MUX` refuses a selector outside its inputs with `IndexOutOfBounds`, naming 0 and the last
  input; the comparisons chain (`GT(a, b, c)` is `a > b AND b > c`); `ADD` and `MUL` fold from the
  left with the operators' checks; a shift count at or above the width shifts every bit out, a
  rotation counts modulo the width and a negative count is a type mismatch.
- The string functions (`LEN`, `LEFT`, `RIGHT`, `MID`, `INSERT`, `DELETE`, `REPLACE`, `FIND`)
  count characters (DEV-017) and write into a temporary of the sum of their inputs' capacities,
  so that only the assignment that takes the result cuts it, as in the runtime; a result above
  65,535 bytes is refused. `s[i]` reads and writes one character (specification 02 §6).
- The counters count in `INT`, `DINT`, `LINT`, `UDINT` or `ULINT` and stop at the type's limits
  (specification 08 §4); `SR`, `RS`, `R_TRIG` and `F_TRIG` are the standard's bodies, and
  Mitsubishi's `DIFU` and `DIFD` are `R_TRIG` and `F_TRIG`, as the runtime takes them.
- Dates and times hold what the runtime's values hold (specification 07 §9; IEC §6.4.2, Tables
  36 and 37): a `TIME` and an `LTIME` nanoseconds, a `DATE`, a `TIME_OF_DAY` and a
  `DATE_AND_TIME` milliseconds since 1970-01-01, and their long forms nanoseconds. A duration added
  to or taken from a millisecond value counts in whole milliseconds toward zero, and a result
  outside the type is a date and time range fault; a time of day is not wrapped at midnight; two
  dates or times apart, the long forms' sums and a duration scaled by a number are overflows
  outside their type. The calendar functions (`CONCAT_DATE`, `CONCAT_DT`, `DAY_OF_WEEK`, …) count
  days as the runtime does, a component outside its range an overflow, and a `SPLIT_*` converts
  every component to its output's type before it writes any, as the runtime writes them in one
  transaction.
- A number as text is spelled as the runtime spells it (specification 07 §2.8): an integer in
  decimal, a real as the shortest digits that read back as the same binary64 value in plain decimal
  notation with `.0` after a whole number, a `REAL` as the binary64 value it widens to, through the
  runtime's pinned `ryu`. A text is read as the runtime reads it: its Unicode white space trimmed,
  a single `_` only between two digits, an integer with an optional base before `#` and a sign
  after it, in 128 bits and then the destination's type (an overflow outside it), a real by the
  kernel's `read_real`, the runtime's own reader (§8.2; an overflow for one that is not finite); a
  text that spells nothing is a type mismatch. The library reads a text in a copy the size of its
  capacity on the stack.
- A bit string converts to `BOOL` by its rightmost bit (IEC Table 24 rows 4, 8, 12 and 16). Under
  the CODESYS conversion rules of specification 07 §2.10, which the project's `vendor_profile`
  selects and bit 2 of the header records (§5.2), the generated code converts as that section's
  table says: a real to an integer or a bit string through the library's `real_to_int_wrapping`,
  rounded half away from zero (`TRUNC` toward zero) and kept to the low-order bits of the target's
  width; an integer to an integer by its low-order bits; `REAL_TO_DWORD` and `LREAL_TO_LWORD` the
  number so rounded; `DWORD_TO_REAL` and `LWORD_TO_LREAL` the number; a bit string to `BOOL` TRUE
  when it is not zero. A non-finite real is still an overflow. The same rules carry the vendor
  conversions of specification 07 §2.4 and §2.7 (`docs/IEC_DEVIATIONS.md` DEV-036): a `TIME` to an
  integer through the library's `duration_count`, its whole milliseconds (an `LTIME`'s
  nanoseconds) kept to the low-order bits of the integer, a negative duration an overflow;
  `TOD_TO_DWORD` and `LTOD_TO_DWORD` the milliseconds of the day; a `BOOL` as text `TRUE` or
  `FALSE`; an enumerated value as text its value's name, the first name of a value two names
  share, and the decimal number of a value no name has; a `TIME` or an `LTIME` as text through the
  library's `write_duration`, the vendor's measured text (`T#1s500ms`, `T#0ms`, `LTIME#0ns`), in a
  `STRING` of `TIME_TEXT` or `LTIME_TEXT` bytes, the room of the longest. Round 2 of those
  conversions (specification 07 §2.10, `docs/IEC_DEVIATIONS.md` DEV-045) compiles the same way: an
  integer to a `TIME` as a count of milliseconds through its low-order 32 bits, the vendor's
  `TIME` being an unsigned 32-bit count, by the library's `dword_to_time`; `REAL_TO_TIME` and
  `LREAL_TO_TIME` through `real_ms_to_time`, the milliseconds truncated toward zero, a negative
  value no time and a non-finite one an overflow; `DWORD_TO_TOD` through `dword_to_tod`, the milliseconds after
  midnight modulo a day; and a `STRING` (a `WSTRING` as its `STRING`) to an integer or a bit
  string through `parse_int_codesys`, the number at the text's front by the vendor's one parse,
  `_` separating its digits, kept to the low-order bits of the destination, where the IEC rules'
  parse is a type mismatch.
- A character converts by its code: a number or a bit string to a `CHAR` or `WCHAR` by its value,
  a negative one by its bits, an overflow above the type; a `CHAR` to a number by its code and to a
  text as its character in UTF-8; a text to a `CHAR` when it holds exactly one character (a type
  mismatch otherwise, an overflow above U+00FF). `USINT_TO_BCD_BYTE` and the others write an
  unsigned integer as decimal digits of four bits each (an overflow for more digits than the bit
  string holds), `BYTE_BCD_TO_USINT` and the others read them back (a type mismatch for four bits
  above 9).
- `AND`, `OR`, `XOR`, `NOT` and `MOD` are keywords of the language: their function forms are no
  Structured Text, and the operators stand for them.

`tests/native_stdlib.rs` runs each family compiled and in the runtime in lockstep, one call per
scan over edge values and pseudo-random ones, and compares every result and every fault (§14.2).

### 6.9 The program library and the interface crate

- `trust-plc-abi`: the kernel interface (§8.2): `Cx`, `Fault`, `Ref`, the function table. Versioned
  by the kernel interface version. The only crate with `unsafe` in a module.
- `trust-plc-lib`: the standard functions and function blocks, string, date and time operations,
  conversions, and `libm` (the pure-Rust `libm` crate) for `SIN`, `EXP` and the rest. `#![no_std]`,
  no heap, no `unsafe`. Compiled into every module, dead code removed by LTO, so a module carries
  only what it calls. Its version is in the image header.
- Both are published in the toolchain bundle of the kernel version they belong to, and the kernel
  refuses an image built against another interface version (§10.2).

## 7. Memory

### 7.1 Areas

A program's memory is these areas, each one contiguous block of RAM that the kernel owns and gives
the module through `Cx` (§8.3):

| Id | Area | Holds | Starting memory |
|---|---|---|---|
| 1 | `I` inputs | the input process image (`%I`) | zero; the drivers fill it |
| 2 | `Q` outputs | the output process image (`%Q`) | zero, then the configured start values |
| 3 | `M` markers | the marker image (`%M`) | `INIT` |
| 4 | `G` globals | `VAR_GLOBAL` without `RETAIN` | `INIT` |
| 5 | `R` retain | every `RETAIN` variable: globals and program variables (IEC §6.5.6) | the checkpoint at warm restart, `INIT` at cold restart |
| 6 | `P` instances | each program's instance with its variables and nested FB instances, non-retained | `INIT` |
| 7 | stack | the texts a failed assertion of two texts lays there for the kernel (Appendix A), and between scans the call block of a tool's method call (§5.4, §5.7, §13.3); the build gives it the length of the largest such pair and of the largest call block, 0 without either. Function and method frames, `VAR_TEMP` and temporaries lie on the task's stack (§8.5) | zero |

The state of library code lies in the library area (§8.11, NX-22), which is none of these seven:
no scan, initialization or tool entry receives it. A reference to a call's own variable, which lies
on the task's stack and so in no area, holds the number 8 in place of an area's id (§7.3).

`RETAIN` members of a program or FB instance lie in `R`, the rest of the instance in `P`: the
generator splits such an instance into two structs, one in each area, and its code reaches each
member in the right one; the symbol table's parent links join them for the tools. `NON_RETAIN` (IEC §6.5.6) is the default; `PERSISTENT` (extension)
behaves as `RETAIN` and is retained across a cold restart only when specification 11 §6.7 says so.

### 7.2 Layout rules

MEM-12's rules of specification 34 hold unchanged for every type: declared sizes and natural
alignment (at most 8), structures padded to a multiple of their alignment, arrays contiguous,
strings as length and bytes, `STRUCT OVERLAP` and `UNION` as there. An instance of a derived type
lies as its base's instance first, then its own variables (§6.4); the interpreter's flat store keeps
an instance's own variables first, which no compiled program reads. New here: the generator emits
the layout as Rust types and asserts it (§6.3), and a `BOOL` in an array or structure takes 1 byte
(no packing of bits), as MEM-12 says. `SIZEOF` is specification 29's, a constant the build works out
for the target: a reference or a pointer takes the target's address width, 4 bytes on the chips and
on ARMv7, and 8 on a 64-bit computer. A packed structure (specification 02 §3.5.2) keeps this
layout in its storage; its pack mode gives the relative addresses at which it lies in an overlap's
backing and on the wire (`types::pack`), as a structure's declared relative addresses do.

### 7.3 References

A `Ref` is 16 bytes: area id (u8), kind (u8: 0 null, 1 variable, 2 instance, 3 character, 4
pointer, 5 a string's bytes), generation (u16: the generation the reference was taken in, 1 for
every reference that a compiled program takes to a variable in an area), offset (u32: the target's first byte in the area),
extent (u32: the bytes the target spans), position (u32: where the target lies in what the
reference names: the 1-based index of a character reference, the index from 0 of the first byte
that a reference to a string's bytes names, for a pointer the bytes from its object's first byte to
its target, 0 otherwise). A reference to a call's own variable, which lies in no area, holds a number
in place of the generation and the offset, and its dereference is checked by that number (below). Of
any other reference, a dereference checks that the area exists,
that offset + extent lies inside it, and that the generation is the current one; an online change
repoints or nulls references by its copy plan (§12.2). Every reference to a variable in an area
carries generation 1, and the kernel interface of §8.2 carries no generation: the references a
program holds lie in its areas, and an online change repoints each of them into the new program or
makes it `NULL` (§12.2), so none names a variable of a program that no longer runs. The installation
generation of specification 34 UPDATE-04 is the services' (Live Values' instance identities, the
debugger's handles), which an online change advances (§12.3). `REF(variable)` takes the
reference of a variable that lies in an area; `ADR`, `REF=`, a `REFERENCE TO` input and the
`VAR_IN_OUT` of a function block or a program take one to a call's own variable too (below). A reference's value is `NULL`, the reference `REF`
or `ADR` takes, the value of a variable or a dereference that holds one, or the result of a call
whose type is a reference's: a function's, a method's, `SUPER.m()`'s, or a method's called
through an interface, which the call returns in a temporary of the caller; a method's result of a
function block's type is such a value too, the reference to the instance assigned to it (§6.4).
Such a value is assigned, given as an input of a function, a function block or a method, returned
as a result, compared with `NULL` or another reference, dereferenced and taken by `?=` (IEC
§6.4.4.10.3, Table 12 features 2a, 2b, 2c and 4; §6.6.6.7, Table 52 feature 2). An assignment, an
input and a result copy the reference and never dereference it, so that a `NULL` result assigned
to a reference stores `NULL`; only a dereference, `^` or a member or a method reached through the
reference (a chained call's too), reads what it names, and a `NULL` there ends the scan with
`NullReference` (§6.5). A reference to an instance of
a derived type given to a reference of a base type, by an assignment, an input or a result, names
the instance's part of the base type, which lies first in it, with the base type's extent, as
`REF` takes it, so that a dereference as the base finds what it spans; `NULL` stays `NULL`. A
`VAR_IN_OUT` of a function block stores the
reference of the argument of its last call and reads and writes the variable through it, and a
`VAR_IN_OUT` of a function or a method is the caller's variable itself. Under a CODESYS profile
a `REFERENCE TO` input given a variable takes the reference of that variable, as `REF` takes it,
where an assignment would write through the input (specification 06 §3.1; docs/IEC_DEVIATIONS.md
DEV-031); a function block's input keeps it for a later call that leaves the input out. Under a
CODESYS profile an assignment statement into a `REFERENCE TO` given anything but `NULL` writes the
variable the reference names, as `target^ := value` does, rather than the reference (specification
06 §2, rule 5): the value another reference names, `REF(x)` and a call's result that is a reference
among them, and an instance, `THIS` and a call's result of a block's type among them, are copied
there, a text cut to the target's length; a `REFERENCE TO` an array of variable length is rebound
as a `REF_TO` is. Under a CODESYS profile
a string `VAR_IN_OUT` of a function or a method takes a variable of its family, `STRING` or
`WSTRING`, of any capacity (docs/IEC_DEVIATIONS.md DEV-035; the other profiles keep the capacity
equal), as CODESYS takes one for its libraries' `STRING(1)` buffers whose size a further argument
gives. The in-out is then the caller's string seen through the
capacity it declares: reading it reads at most that many characters of the caller's string, and
writing it writes at most that many into the caller's variable, never past the caller's own
capacity when that is smaller. CODESYS writes the declared length even past a shorter variable,
which its help warns of ("the passed string can be manipulated unintentionally"), and reads the
caller's string to its end. `SIZEOF` of the in-out is the size of its declared type. A reference
or an address of the in-out (`REF`, `ADR`), and the in-out given on as an in-out of a function
block or a program, name the caller's string as a variable of the declared type: when the
caller's string holds at least the declared capacity, and with `TypeMismatch` when it holds fewer
characters. A string of another capacity given to an in-out of a function block or a program, or
under `REF` or `ADR`, which keep a reference to a variable of the declared type, is not compiled
yet (NX-09). A `REF` initializer of a
global or a program's variable is set by the cold-start and the warm-start initialization (§6.7),
since the starting memory cannot hold where a variable lies. An interface's reference has kind
instance and the extent of the type it was taken as, which may be a base of the instance's class;
a call through it reads the class id the instance holds, and views the instance as that class's
type where its area holds it, so the class id, not the extent, says what lies there. Two references
are equal when they name the same variable or instance, whatever extent each carries; two pointers
are equal when they point at the same place, whatever object each reaches.

A pointer (kind 4) names the whole object it points into, from the object's first byte to its end
(specification 02 §4.2): its offset is the `T` it points at, its extent the bytes from there to the
end of the object, and its position the bytes from the object's first byte to there. The object is
the variable `ADR` named or, for an element of an array, the array. `ADR(x)` takes `x`'s bytes, its
position 0; `ADR(a[k])` the array's bytes, pointing at element `k` (`lib::reach`); `ADR(p[i])` the
bytes of `p`'s object, pointing at its element `i`. A dereference reaches the `T` at the offset,
which the extent must hold; a reference of any other kind spans exactly its target. `p[i]` takes the
reference to the element `i` places on from the target, or back from it when `i` is negative, each
place the bytes that a `T` takes in an array (§7.2) (`lib::pointer_index`): from minus the whole
`T`s that the position holds to the extent's last whole `T`, with the extent and the position that
are left from there; any other index ends the scan with `IndexOutOfBounds`, its details the index,
the first index and the last index, before any read or write, and a `NULL` pointer with
`NullReference`. `p[i]` of a pointer to a string's bytes (kind 5 and 6, below) moves its character
index by `i` elements, from the string's first element to its capacity. Under the CODESYS profile
`ADR(a)` of an array bound to a `POINTER TO BYTE` is a pointer to the array's first byte with the
array's bytes as its extent, or those of the array that `a` is an element of (docs/IEC_DEVIATIONS.md
DEV-039), which `p[i]` reaches byte by byte.
The binding takes only an array that its storage holds in the bytes of its `SIZEOF` (specification
02 §4.4), which trust-hir decides by the storage's layout (§7.2). Under the same profile `ADR` of any
other value so held, bound to a `POINTER TO BYTE`, and of an integer or a bit string, bound to a
pointer to another of its size, is the pointer to the value's own bytes: what a pointer holds does
not depend on the type it points at, and a dereference reads the bytes as the type of the pointer that
is dereferenced. A pointer to a pointer given where the inner pointer is wanted (specification 02
§4.4) is dereferenced once, and gives `NULL` when it is `NULL`.

Under the CODESYS profile `ADR` of a `STRING` where a pointer to a `BYTE` or a `CHAR`, or to a
one-dimensional array of them, is wanted names the string's bytes (docs/IEC_DEVIATIONS.md DEV-039)
by a reference of kind 5: its offset is the string's first byte, its extent the string's length
and bytes, 2 + its capacity, and its character index the index of its first byte, from 0. Its
dereference as a byte or an array of bytes reaches the bytes from there, as far as the capacity;
another type, or an array longer than the bytes left, is refused with `TypeMismatch`, and an
element past those bytes with `IndexOutOfBounds` (`lib::element_reference`), where CODESYS reads on
into the memory after the string. An element of such a reference, and the reference that `REF`,
`ADR` or an in-out of a function block or a program takes to a byte it names, name the same string
from that byte. A pointer to a `STRING` given where a pointer to a byte or an array of bytes is wanted
is dereferenced and names the bytes of its string so; `NULL` stays `NULL`. Under the CODESYS profile
`s[i]` of a `STRING` is such a byte, at offset `i` from 0
(docs/IEC_DEVIATIONS.md DEV-046): a read gives the byte (`lib::text_byte`), an assignment writes it
and sets the length (`lib::set_text_byte`), and a place of it, `ADR(s[i])`, an in-out or a bit of
it, is the dereference of a reference of kind 5 from byte `i`. `s[i]` of a `WSTRING` is likewise
the `WORD` at offset `i` of its code units (`lib::text_word`, `lib::set_text_word`), and a place of
it is the dereference of a reference of kind 6 (`Areas::refer_text_units`): its extent is the
string's length and code units, 2 + 2 × its capacity, its character index the index of the unit,
from 0, and it is reached as a `WORD`, or as a `UINT` or an `INT`, whose pointers bind one to a
`WORD` as those of a `USINT` and a `SINT` bind one to a `BYTE` (DEV-039), and as no other type. A
write through a pointer to bytes, or to a `WORD` or such an integer that a reference of the two kinds
names, then sets the length that the bytes or code units give the text, as CODESYS reads a string to
its first 0: an assignment, an output, and an in-out of a
function or a function block written through it. A 0 written before the length ends the text
there; a byte other than 0 written over the 0 after the text extends the text to the next 0,
through what an earlier, longer text left, or to the capacity; a byte written after that 0 leaves
the text as it was. A 0 that a text holds of its own, from a literal's `$00`, does not end it: the
text keeps its length, where CODESYS ends it at that 0. An online change makes such a reference
`NULL` (§12.2).

**References to a member of a `STRUCT OVERLAP`** (specification 02 §3.6). `REF`, `ADR`, `REF=` and an
in-out reach a member, or an element of an array in one, as the variable that lies at the bytes it
takes of the backing. The module takes a reference to those bytes, as it takes one to an array's
elements (`Areas::refer_elements`), and dereferences it as the member's type, which checks its extent
and its alignment (`Areas::deref`). The build lets only a member through whose address its alignment
divides in every place that holds the structure: it works out the alignment from that of the
outermost overlap (§6.2), the offsets of the members on the way and the bytes of the elements of
each array on the way. It refuses any other member, a `BOOL` that is a bit, and a structure whose
layout in the backing is not that of its type. A pointer to an element of an array in a backing
reaches the whole array, as any `ADR(a[k])` does, and a `POINTER TO BYTE` takes the array's bytes
from the backing.

**References to a call's own variables.** A call's own variables are the result, the inputs, the
outputs and the `VAR` of a function or a method, and the `VAR_TEMP` of any POU: they exist from the
start of the call to its end (IEC §6.5.2.1, §6.6.2.3, §6.6.5.4.3 rule 9). What a call gets from its
caller by reference stays the caller's variable, and a reference that the call takes to it holds as
long as the caller's variable exists: a `VAR_IN_OUT`, an array of variable length whatever its
direction (specification 03 §6), and a function block instance given as an input (§6.4). IEC
§6.4.4.10.3 lets no program apply `REF` to a call's own variable, and trust-hir refuses it
(specification 02 §4.3). The other ways to take a reference name one as they name any variable: a
`VAR_IN_OUT` of a function block or a program, which IEC §6.6.1.4.1 maps to a variable of a `VAR`,
`VAR_TEMP`, `VAR_IN_OUT`, `VAR_OUTPUT` or `VAR_EXTERNAL` section, `ADR` (specification 02 §4.4),
`REF=` (specification 06) and, under a CODESYS profile, a `REFERENCE TO` input given a variable
(specification 06). Such a reference names its variable as long as the call that owns the variable
runs, in that call and in every call it makes, directly or not. A dereference after that call has
ended is the fault `ReferenceLifetime` (§6.5), before any read or write: the reference never names a
variable of a later call, however often the POU is called again, nor anything else.

- **What the reference holds.** Its area is 8, which is no area of §7.1. Its generation and its
  offset together are one number of 48 bits, the generation the upper 16 bits and the offset the
  lower 32. A call whose own variables something refers to takes, at its start, one number for each
  byte those variables span and one for their end, the numbers in a row, and the reference holds the
  number of its target's first byte: an instance without variables, which spans no byte, has a number
  too that no other call's variable has. Its kind, extent and position are those of a reference into an area, so
  whatever works out one reference from another (`p[i]`, `ADR(p[i])`, a string's bytes) works alike
  on both. The numbers of one call never cross a multiple of 2^32: a call that would cross it starts
  at the multiple.
- **The next number** is `Cx::next_number` (§8.2). It starts at 0 with the program and only the module
  counts it on. The kernel keeps it through every restart, and the program of an online change goes on
  from the running program's before its first entry runs (§12.3), so that a pointer that a variable
  marked `noinit` (§6.7) or an instance's `FB_init` keeps meets its number in no later call. A Rust
  POU's call gives back the count of the Structured Text it called (specification 48 RU-11), and never
  a lower count than the one it got. The count has 64 bits and a reference holds the lower 48, so a
  number comes again after 2^48 others: a pointer that a program keeps without using it for that
  long, 32 days at 100 million numbers a second, could then name a variable of the one call that has
  its number.
- **The record of a call.** A call whose own variables something refers to holds them in one
  `#[repr(C)]` structure on the task's stack, in a release image as in a debug image, and links a
  record into `Cx::frame` while it runs, a fault's return included: a `Frame` (§8.2) followed by where
  the structure lies, its first number and how many it has. The module alone reads what follows the
  `Frame`. Taking a reference looks for the variable's address in the
  areas and then in the records, the innermost first; a dereference looks for the reference's number
  in the records, the innermost first. Every other call links no record in a release image and costs
  nothing more.
- **Which variables these are.** The build knows them from the program: the variable that a
  reference is taken of, or of a part of it, and the variable that is handed on to another POU by
  reference, as a `VAR_IN_OUT`, as an array of variable length, as a string `VAR_IN_OUT` or as the
  instance whose body or method is called, because the called POU may refer to it. An input that the
  called POU copies is not handed on by reference. An output that its POU refers to is a variable of
  the POU's own, with the output's starting value, which the POU copies to the caller's place as it
  returns, after its instances' `FB_exit`.
- **A Rust POU's call** of a Structured Text function or method gives an in-out a value that the Rust
  code holds on its own stack, also where it copies there an in-out of its own (specification 48
  RU-29, RU-39): while that call runs, the value is such a variable too, with numbers of its own.

### 7.4 Starting memory

`INIT` holds the bytes of areas `M`, `G`, `R` and `P` after every initializer the build can compute
(§6.7); a cold-init entry computes the rest. An `instance-path` variable holds its instance's path
there (specification 10 §4.8). The image builder computes `INIT` by the same layout
rules and writes it once; a device copies it with one `memcpy` per area. Its size is the areas'
size, so a program with large zero-initialized arrays still has an `INIT` of that size; a later
version may add run-length coding, recorded in the section flags.

### 7.5 What a program never does

A program allocates nothing, frees nothing, keeps no pointer to kernel memory beyond the scan, and
touches no memory outside its areas and its task's stack. §6.5 and §8.5 enforce this with checks,
and §10.5 with hardware protection.

### 7.6 Maxima

An area is at most 2^32 − 1 bytes; a variable at most 2^31 − 1; a string capacity at most 65,535
(IEC §6.4.2.2 note, specification 02); an array dimension at most 2^31 − 1 elements. A device's
maxima are its program memory (§10.4).

### 7.7 Variables at overlapping addresses

**NX-35.** Variables whose addresses overlap hold one value in the bits that they share
(specification 03 §5). Each has storage of its own, laid out by its type (§7.2), since an image holds
some types otherwise than an area does: a `BOOL` takes one bit there, a `TIME` a double word of
milliseconds. The bits that two of them share are those that their I/O bindings' addresses have in
common (§5.6), each variable's value taken in the form that its address holds.

- **Which they are.** The build knows every address of the image, `VAR_CONFIG`'s among them, and so
  does the kernel, from `IOBIND`. Two records overlap when their addresses have a bit of one process
  image in common, or are one hierarchical address, and they bind two places. At admission the kernel
  lists the records that overlap another, by their places and by their addresses; that is all that it
  keeps for them.
- **Settling** is the one operation. The kernel takes records of the list in an order, and each in its
  turn puts the bits that it shares into every variable that overlaps it, but for those of the records
  that come later in that order. So each still has its own value when its turn comes, and the last one
  counts. A variable keeps its bits that no other one covers. Settling reads and writes the variables
  alone, no image and no value at a hierarchical address; it changes no other variable, allocates
  nothing and never fails.
- **A value that its address cannot hold**, a `TIME` that whole unsigned 32-bit milliseconds cannot,
  has no bits there: it gives the others none. At an output or a marker the scan's publication faults
  on it, at an input the next sample replaces it, as with every such value. A variable that holds one and
  takes some of its bits from another takes the others as zeros. A `TIME` whose milliseconds another one leaves as they are keeps its part of a
  millisecond. An enumeration takes a number that it does not declare, a `REAL` the bits of a NaN: the
  sample refuses both where §5.6 says so.
- **After a write** the generated code calls `share` (§8.2) with the place of what was written: its
  area, offset and length. The kernel settles the records whose variables lie there, in whole or in
  part, in the order of their places. Each counts with its variable's whole value: a byte of a `WORD`
  that a pointer wrote shares the `WORD`.
- **Where the generated code calls it.** After the store of every statement whose target is such a
  variable or a part of one: an assignment, a copy of a structure, an array or an instance, a write of
  a bit or a character, a `FOR` loop's control variable at the start of each pass, an output taken with
  `=>`, a function's or a method's result, and in the start entry the values that a declaration gives an
  instance's variables around its `FB_init` (§6.7). A member of a function block or a class is such a target
  when an instance of its type has such an address. After a write through a reference, a pointer or a
  `VAR_IN_OUT` too, which may name any variable. The build leaves all of it out of a program without
  such variables, so that such a program's code is what it was.
- **The place.** The code finds the area and the offset from the written variable's address, as `REF`
  does (§7.3), whether the statement names the variable or reaches it through a reference, a pointer, a
  `VAR_IN_OUT` or `THIS`. A function's own variable lies in no area, and a place that no record of the
  list has shares nothing.
- **One step.** Nothing lies between a store and its `share`: no statement hook, no count of the
  budget, no other call and no check that can fault. A statement that writes several variables has one
  such step for each, so that neither a fault nor a hold ever finds two of them apart.
- **Rust POUs** (specification 48 RU-29). The SDK shares a write through a `Ref`, which has the call's
  context, as the generated code shares one through a reference, but in every program, since it does
  not know the program: the kernel finds nothing to share. A function's or a method's `InOut`
  writes the caller's variable without the context and lives no longer than its call: the caller's code
  shares each such variable directly after the call, also when it ended with a fault. The variables that
  a Rust body works on as copies go back as specification 48 RU-28 says: of one that overlaps another,
  each elementary value that the body changed, with its `share`.
- **Library code** (§8.11) that writes such a member: the kernel's `write` ends with `share`'s work.
- **At a start** the kernel settles the whole list, in the order of specification 11, "Directly
  represented variables at restart": the records of variables without an initial value, those with one
  (bit 7 of §5.6's flags), and those of the retained variables that a warm restart keeps, each of the
  three in the order of `IOBIND`, which is the declarations'. It does so once the starting memory and
  the retained values lie in the areas, before the start entry (§6.7) runs. A `noinit` variable is among
  the first two there, since its kept value returns only after that entry (specification 10 §4.8). When
  the `noinit` values have returned, the kernel settles the records of all kept variables, the retained
  and the `noinit` ones, in the order of `IOBIND`: they count over what the entry wrote.

## 8. The kernel

### 8.1 Components

The kernel is specification 34's runtime without decoding, validation, preparation and a virtual
machine: the loader and checker (§10), the scheduler and cycle (specification 10 §4, 11 §6.2 and
34 §8, unchanged), the process image and drivers (11 §6.4, 6.5), faults and the watchdog (11 §6.6,
34 §9), retain (11 §6.7, 34 §10), the program store (34 §5.1), online change (§12), debugging and
monitoring (§13), the control link and protocol (11 §6.8, 34 PORT-05) and the services (34 §11.1).
A chip's firmware composes it as today (specification 34 Appendix H.3 components).

### 8.2 The kernel interface

The interface is the `trust-plc-abi` crate: what a module sees of the kernel. It is versioned by
one integer, raised whenever a record or function below changes; the image header carries it and
the kernel refuses a mismatch (§10.2).

```rust
#[repr(C)]
pub struct Cx {
    pub version: u32,            // the interface version the kernel implements
    pub task: u32,               // the running task's index, u32::MAX for none
    pub areas: [Area; 7],        // base pointer and length of each area, §7.1
    pub now_ns: i64,             // the task's logical time, TIME() (specification 11 §5.2.1)
    pub interval_ns: i64,        // the running task's interval, below
    pub budget: u32,             // statements left in this activation, §8.4
    pub depth: u32,              // recursive calls this activation may still make, §6.4, §8.5
    pub stmt: u32,               // the id of the statement being executed, §13
    pub armed: u32,              // not 0 while statements look at their breakpoint bits
    pub breakpoint_bytes: u32,   // the bytes of the breakpoint bits
    pub breakpoints: *const u8,  // one bit per statement id, §13.2
    pub api: *const KernelApi,
    pub kernel: *mut c_void,     // the kernel's own pointer, which only its functions read
    pub frame: *const Frame,     // the innermost linked call frame, §13.2, §7.3; null when none is
    pub fault: FaultRecord,      // the fault that ended the call, written by the module
    pub rust_times: *mut RustTime, // a debug image's record of each Rust POU's calls (§5.13), or null
    pub rust_pous: u32,          // the records at rust_times
    pub next_number: u64,        // the next number of a call's own variables, §7.3
}
#[repr(C)]
pub struct Frame {
    pub caller: *const Frame,    // the calling POU's frame; null for a body the kernel called
    pub pou: u32,                // the POU's id, §5.7, §5.9
    pub call_stmt: u32,          // the caller's statement that made the call
    pub locals: *const u8,       // the frame variables, at their symbols' offsets; null for a body
    pub instance: *const u8,     // the instance the POU runs on; null for a function
}
#[repr(C)] pub struct Area { pub base: *mut u8, pub len: u32 }
#[repr(C)]
pub struct KernelApi {
    pub stop: StopFn,          // a breakpoint hit, a pause or a step: returns 0 to continue, else the fault to raise
    pub debug_write: DebugWriteFn, // applies queued Live Values writes to one variable at a safe point
    pub read_real: ReadRealFn, // reads the real a text spells, as the runtime reads it
    pub wall_clock: WallClockFn, // reads the platform's wall clock, CURRENT_DT
    pub clock: ClockFn,          // reads the kernel's monotonic clock, for a Rust POU's call time
    pub share: ShareFn,          // gives the variables at the written one's address its value, §7.7
}
#[repr(C)] pub struct FaultRecord { pub code: u32, pub stmt: u32, pub detail: [i64; 3] }
#[repr(C)] pub struct RustTime { pub budget_ns: i64, pub longest_ns: i64, pub over: u64 }
```

`StopFn` is `fn(*mut Cx, u32) -> u32`, `DebugWriteFn` `fn(*mut Cx, u32) -> u32`, `ReadRealFn`
`fn(*mut Cx, *const u8, u32, *mut f64) -> u32`, `WallClockFn` `fn(*mut Cx, *mut i64) -> u32`,
`ClockFn` `fn(*mut Cx, *mut i64) -> u32` and `ShareFn` `fn(*mut Cx, u32, u32, u32)`, in the convention
§4.4 names. `share` takes the area's number, the offset and the length of what was written, and returns
no fault (§7.7). `read_real` reads the
real of `STRING_TO_REAL` and `STRING_TO_LREAL` from the text the program library copied, trimmed and
took the separators out of (§6.8), with the runtime's own reader, so that a text reads alike in the
bytecode engine and on every kernel; that reader cannot be compiled into a module, which must not be
able to panic (§8.6). It returns 0 and the value, or the fault's code (`TypeMismatch`).
`wall_clock` gives `CURRENT_DT()` the platform's wall clock (specification 07, "Runtime Clock
Sources"; specification 34 §5.2): the UTC Unix time in whole milliseconds, a `DT` as specification
10 encodes it, or `Overflow` for a time before the epoch or past `i64::MAX` milliseconds. A computer
reads its system clock and the ESP32-C6 its calendar clock (specification 34 TARGET-06, D.2); a
device without a wall clock, the STM32U5A9 until its clock, never runs a program that reads one,
since the program's header says it does (§5.2, flags bit 1), its deployment record requires the
capability and admission refuses it (§10.2), so its kernel's function only returns
`ModuleInternal`. `interval_ns` is the interval of the task whose activation runs, its record's
(§5.6; 0 for a task that only its `SINGLE` variable starts); for the programs without a task, the
resource's cycle interval (specification 10 §4: `runtime.toml` on a computer, the device's settings
on a chip), which the resource gives the kernel; and 0 for a call outside a task, as the start and a
test's invocation are. A Rust POU reads it as `cx.interval()` (specification 48 RU-16).
`clock` gives a debug image the kernel's monotonic clock in nanoseconds, from an origin the kernel
chooses, which no change of the wall clock moves: a computer's monotonic clock, the ESP32-C6's and
the STM32U5A9's system timer; it never fails and returns 0. The generated code of a debug image reads
it before and after each call of a Rust POU (specification 48 RU-49) and updates the POU's record,
`rust_times` at the POU's number in the image's Rust POU table (§5.13): the call's time into
`longest_ns` when it is longer, and a call longer than `budget_ns` counted in `over`; a number at or
past `rust_pous` ends the scan with the fault `ModuleInternal`. The budget is the record's, not the
generated code's, so that the code is the same for every target (specification 48 RU-39). The
kernel makes the records from the table when it loads the image, each with the table's budget and
the rest 0, keeps them for the program's life, and reads them after an activation, whether it
returned or faulted, to report them as specification 48 RU-49 and specification 11's events say. A
release image calls no clock, and its kernel gives it no records. The
interface is version 12 since `share` and bit 7 of an I/O binding's flags (23 December 2026, §7.7:
variables at overlapping addresses); version 11 since the entries and the context of library code
(18 December 2026, §8.11; specification 52); version 10 since `next_number` (22 December 2026, §7.3: references to a call's own
variables); version 9 since the layout of a reference gives a pointer the place of its object's
first byte (16 December 2026, §7.3: a pointer reaches the whole object it points into);
version 8 since `clock` and `rust_times` (18 November 2026, specification 48 RU-49);
version 7 since `interval_ns` (15 November 2026, specification 48 RU-16); version 6
since the fault code `RustFault` (15 November 2026, specification 48 RU-14, Appendix A); version 5
since `wall_clock` (25 October 2026, N11: the bytecode
engine's `CURRENT_DT` moved into compiled programs); version 4 since `Cx` carries the call frames of
a debug image (§13.2, 24 October 2026); version 3 added the call depth of §6.4 (the owner, 23 October
2026);
version 2 added `read_real` (version 1 had two functions; the owner approved version 2 on 23 October
2026). A module records a fault in `Cx::fault` (its code, the statement and up to three numbers: the
index and the bounds, the value and the bounds) and returns its code; no kernel function is called
for it. A statement looks at its breakpoint bit only while `armed` is set, so a statement costs a
store of its id, a decrement of the budget and two branches when no debugger is armed.

Six functions are the whole interface a scan can call. Everything else a program needs (time,
inputs, outputs, markers, retain) is memory the kernel prepared before the scan. The kernel calls
the module only through the entry table. Library code has its own entries and context (§8.11),
which no scan receives.

### 8.3 Calling convention

An entry point is `abi_fn!(*mut Cx => u32)`, in the calling convention of §4.4, returning 0 or a
fault code (§8.6); an entry of library code (kinds 10 to 13) takes a `LibCx` instead (§8.11,
NX-25). The kernel fills `Cx` before each call. Inside the module, functions use the Rust ABI of the pinned
compiler; the module is one compilation unit with LTO, so nothing of its internals is an interface.
A module reads and writes areas only through `Cx`, which the generated code turns into `&mut`
references of the area types for the duration of the entry call.

### 8.4 The statement budget and time supervision

Specification 34's TIME-01 to TIME-07 hold. TIME-08's work-unit model is replaced by:

**NX-10. Statement budget.** The kernel gives each task activation a budget of statements
(`runtime.toml` `[resource] max_statements_per_scan`, default 1,000,000; a chip's descriptor may
lower the maximum). Each statement and each pass through a loop takes one from `cx.budget` before it
runs: a statement before any of its work, a pass of `WHILE` or `FOR` before its test, a pass of
`REPEAT` before its body. One that finds the budget at zero ends the scan with `InfiniteLoop`
instead (specification 10 §10), so an activation runs at most its budget of statements and passes,
and the stores of the statements that ran stay (specification 11 §6.6). This bounds a scan's work
in every program, including a `WHILE TRUE DO` loop, at a cost of one decrement and one branch per
statement. A release image (§13.2) counts the passes through loops only. Outside loops a scan
executes each statement at most once per call, so the budget still ends every loop that does not
end, after another count of work than the debug image of the same program; the depth of calls is
bounded by the task stack (§8.5) in a release image as in a debug image.

**NX-11. Elapsed-time supervision.** The watchdog of specification 11 §6.6 and 34 TIME-04 supervises
each task's wall time as today; a hardware watchdog on the chips as today.

### 8.5 Stacks

Each task runs its activations on the kernel's task stack (one stack in the cooperative scheduler of
v1; one per task when preemption comes, §16). The build computes each task's stack bound: the
compiler's `prolog-epilog` remarks (§4.5) give every function's frame, to which a call on x86-64
adds the 8 bytes of the return address it pushes; the call graph of the linked module (its call
relocations, kept by `--emit-relocs`) gives the deepest chain of each task's programs, in which the
functions of a cycle, the calls of a recursion (§6.4), count once, all their frames together; the
bound is the deepest chain's sum over every entry point of the program's own code, plus 4 KiB for the
kernel functions a statement may call on the same stack (§8.2), plus 25%; the entries of library code
have bounds of their own, computed the same way (§8.11 NX-33). A call is a call relocation of the target
(`R_X86_64_PLT32`, `R_RISCV_CALL`, `R_ARM_THM_CALL`, `R_ARM_CALL`, `R_AARCH64_CALL26` and their
tail-call forms), or a function's direct call of itself, which the assembler resolves inside the
function's own section without a relocation and the build reads from the call instruction
(specification 48 RU-18). An x86-64 instruction that loads a function's address (`lea`, or `mov`
from the global offset table) has a relocation that a call may have too. In a module whose LLVM code
the build reads, as follows, that code says whether a function that it holds is called; the address
of any other function, and every one in any other module, counts as a call.

A call through a function pointer, which only Rust code makes, has no relocation that names its
callee. The build reads these calls, and the direct ones with them, from the module's optimised LLVM
code, which the compiler writes beside the link (§4.5). A call through a pointer counts as a call of
every function whose address the module takes and whose result and parameter types are the call's;
an address and a number of its size count as one type. So the chain through a pointer counts the
deepest function that the call can reach, and a cycle through one is a cycle of the call graph. The
compiler gives two functions with the same code one body, also when an address in one stands for a
number of its size in the other. The body has the types of one of them, hence the rule on addresses,
and the compiler's own list of what a call reaches (`!callees`) is that of one of them, so the build
does not use it. A function may have second names (aliases), and the link may keep one of its names
alone: each stands for the function, in the calls and in the compiler's remarks. The same rule holds
for the functions of a trait object, though a module that keeps their table is refused for its
addresses (§5.3). A call or a function that the build cannot read there refuses the module, and so
does a function of the module that the LLVM code does not hold, other than the target's builtins and
what the linker adds.

- **The kernel's functions** (§8.2) are called through pointers too, and lie outside the module: the
  4 KiB above are their stack. The interface crate calls each in a function of its own that is never
  inlined, in `trust_plc_abi::module::kernel_calls`, by whose name the build leaves these calls out;
  no other crate of the module has this crate's name (specification 48 RU-20).
  Each reads the kernel function's address by a volatile read, which safe Rust has none of, so that
  the compiler gives none of them one body with a function of the project.
- **A Rust POU's in-outs and references** reach their variables through function pointers of the SDK
  (specification 48 RU-29). These functions have one more parameter, three bytes that hold nothing
  (`trust_plc_abi::Reach`), so that by its types such a call reaches a function of the project only
  when that function takes these three bytes too.

(Until 23 December 2026, checklist G903, no call through a pointer was in the call graph: a
recursion through one was built and ended the runtime's process when it used up the stack, and the
bound left out what the pointed-to function took.)

A cycle of the call graph that passes through no `recurse` (§6.4) is a recursion whose depth
no call depth bounds, so its stack has no bound: the build refuses the module, naming the cycle's
functions;
a function the compiler gives no remark for, one of the target's builtins linked outside the
link-time optimization, counts 512 bytes. A recursive call adds at most the frames of one cycle
until the next recursive call, so the bytes of one call level are the largest sum of a cycle's
frames, plus 25%, and 0 for a program without a cycle. The image's `MEMFIG` carries the bound and
the call level; the kernel refuses an image whose bound exceeds its task stack (specification 34
MEM-03: the C6's main stack window), with both numbers, and gives each activation the depth (task
stack − bound) / call level, the recursive calls its task stack holds beyond the bound. Where a
debugger's hold runs the library's operations on the held program's stack (NX-33), their largest
bound is taken off as well, so that a held recursion leaves them their bytes. A computer's
kernel gives as its task stack no more than the stack of the thread it runs a module on.

The kernel checks after every call of an entry point that the call kept clear of the end of the
stack: 256 bytes there, which the platform painted, must be as they were. On a chip they are the
lowest bytes of the main stack's window, inside the headroom that its deepest path keeps
(specification 34 MEM-03); on a computer they lie 128 KiB above the last byte of the 2 MiB of the
scan thread, and of the communication worker (§8.11 NX-27). A program that starts or restarts before
its scan thread runs, or without one, does so on a thread with such a stack too, and so do the
tests, the benches and the conformance cases of the tools. A call that wrote into them ends with the
fault `StackOverflow`, whatever it returned, and the fault policy decides what follows. It names no
statement, because the kernel finds it after the call. What the kernel itself ran there between two
calls is no fault of the program, and a call inside another one, as an operation of a library while
a debugger holds the program, is judged with the outer one. A browser's engine and a computer's
guard page end a call that goes beyond the whole stack. §10.5 adds a hardware guard.

### 8.6 Faults

A fault inside a module is a return value: the generated code returns `Err(Fault)` from every
function up to the entry, which calls `api.fault` with the detail (the index and bounds, the
divisor, the reference) and returns the code. The kernel then does what specification 34 §9
(STATE-03, STATE-04) and 11 §6.6 say: records the fault with the statement id, file and line from
the statement table, latches the fault state, applies the output policy. The runtime's fault
record keeps the statement and its POU as the fault's site (specification 34 MEM-05), and
specification 11's fault entry names the POU, the file and the line when the runtime replies. The statement is the one
being executed when the fault is raised: a debug image's call gives its caller's statement back when
it returns (`cx.stmt = call_stmt`, §13.2), so a fault raised after a call returns, in the statement
that made it, such as a test's failed assertion on a function's result, is that statement's. Fault codes are
specification 10 §10.2's stable codes, numbered in `trust-plc-abi`. A panic in a module cannot
happen by construction (no `unsafe`, no panicking operation in generated code: every slice index is
proven in range or checked, every arithmetic checked); as the last resort the module's panic handler
calls `api.fault` with `ModuleInternal` and spins until the hardware watchdog resets the device
(STATE-05), and the build fails any module whose code references the panic machinery
(`panic_fmt`), which the image builder checks in the module's symbols.

### 8.7 Scheduling and the cycle

Unchanged: specification 10 §4 (tasks by priority then due time, `INTERVAL`, `SINGLE`, background
programs, overruns), 11 §6.2 and 34 §8 (inputs read before the batch, outputs committed after,
CYCLE-01 to CYCLE-06), the logical clock of 11 §5. The scheduler calls a program's entry instead of
interpreting it. SCHED-05's 25 ms trace (specification 34 §14.2) is a mandatory test on every target.

On a chip the resource loop of specification 34 runs a compiled program through its `CompiledCycle`
(trust-runtime-services): the drivers read the inputs, the program samples them, runs its due tasks
by priority and its programs without a task and stages its outputs, the scan's deadline is checked,
the I/O snapshot is published after the output sample, and the drivers drive the outputs. A fault
ends the scan before any output is driven and stays latched until a restart. The loop's observers
see the cycle's start, the input sample, each task's overruns, start and end, the output sample and
the cycle's end in the engine's order (`CycleHooks::on_compiled_phase`), so `status`, `tasks.stats`,
the allocation count and the overrun events report a compiled program's scans. The resource
keeps its sampling grid (specification 10 §4.3): the next cycle is one interval after the nominal
start of the previous one, not after its actual start, so a late wake does not cost an activation;
the reference workload lost one 10 ms activation in about 200 cycles on the C6 before this was so.

### 8.8 On a computer

**NX-14. A computer runs the chips' cycle.** trust-runtime on Linux, Windows and macOS runs a
compiled program with the cycle that a chip runs (§8.7, `CompiledCycle` of trust-runtime-services),
over the kernel's program with the module copied into executable memory (§10.3), so that a scan's
order, its faults, its outputs, the Live Values writes and forces (§13.3), the capture of the
retained values (§11), the debugger's holds (§13.2), an online change (§12) and a stepped scan
(specification 11 §6.8.1) are the same code on every device. The computer gives the cycle its
ports, as a chip's firmware does: its process I/O, the drivers of `io.toml`, which read the input
image and drive the output image; its monotonic clock; its store of the retained values, the retain
file of specification 11 §6.7, in the format the bytecode engine wrote, so that a checkpoint it
wrote restores (§11, §15); the hold of its debugger; and its count of allocator operations.

What the operating system gives a computer stays the computer's, unchanged: the scan thread and its
scheduler (specification 10 §4, 11 §6.2: the cycle grid, the watchdog, the fault policy and its
automatic restarts, pause, stop and start, the time scale of a simulation), the resource commands
it takes between scans, the control server, the web pages, the HMI and the protocol servers on their
own threads, and the program store on disk (specification 34 §5.1). The debugger holds a scan on the
scan thread itself, and the other threads go on serving the control link meanwhile.

Each completed scan publishes the program's state for the other threads when one of them asks for
it: a copy of the program's areas, with the image they belong to and the logical time of the scan. A server reads a variable from the copy through the
symbol and type tables (§13.3); no copy decodes every variable. The HMI, the ADS and OPC UA servers
and the historian read that copy and publish what they publish of an interpreted program: the HMI
each program instance's variables and each global but an instance, by the same ids and paths; the
ADS server the globals, the OPC UA server the globals and then each program instance's own
variables but an instance or a hidden variable (specification 11); the historian each variable by its full name, a structure's members and an
array's elements by their paths and an instance by its members. The ADS and OPC UA clients bind each
point to the global of its name, checked against the global's type when the connection starts and at
an online change (an enumeration, for ADS, by its size, as the type table names no base type), and
exchange it at the boundaries of the scan: a sample is written after the drivers read the
inputs, and an output is read after the scan. The OpenOT telemetry reads
each producer's outputs by their full names (`Main.Producer.ScanRecordCount`) after the scan, and
the output commit deadline is checked after it. An MQTT tag mapping
(specification 32) binds a program instance's variable, `Instance.Variable`, by its name: a variable
the program binds at a process-image address of the mapping's direction keeps that address, and any
other takes the next address past the program's own process image, an output also past those that
the safe state names (specification 32 §5), in bytes that the drivers with mappings read and drive
after the image and that the scan's boundaries copy from and to the variable, a sample
after the drivers read the inputs and an output after the scan. Every other driver gets the
program's own image alone. The bytes of a variable that a
driver fills hold the variable's own value when a scan starts, and the variable takes them only
where the drivers changed them (specification 32 §5). An online change resolves the mappings again
for the changed program, whose tags then lie past its own process image (specification 11 §6.7.1).

**NX-15. The program a computer runs.** `trust-runtime build` without `--target` builds the image of
the computer's own CPU (§4.1) and writes it as the project's program, `program.tpi`, with its
deployment record `deployment-record.bin`; `--target` writes a device's image into the build folder
as §4.1 says. `trust-runtime run` and `play` load `program.tpi`
and admit it against the computer's device (§10.2): its CPU, a program memory without a maximum, a
task stack of 1 MiB, within the 2 MiB of the scan thread, and the statement budget of
`[resource] max_statements_per_scan` (NX-10). A `program.install` of a container whose program entry
is an image (§10.1) writes the same two files, in the project folder or as a new bundle of the
program store; a `bytecode.reload` with an image changes the running program online (§12). An image
of another CPU is refused with §10.2's target text, so the project is built again on the computer
that runs it. `trust-runtime run` starts a project without `program.tpi` without a program, Stopped,
until a program is installed (specification 11 §6.8; specification 34 STATE-08); for a project that
holds the bytecode engine's `program.stbc` and no `program.tpi`, the reason that its `restart` is
refused with is "the project holds program.stbc of the bytecode engine, which this runtime does not
run: rebuild the project with `trust-runtime build --project <dir>`" (§15); a construct the
generator does not compile yet fails the build with its diagnostic, naming the construct (NX-09).
`status` reports `execution_backend: "native"`, and `runtime.execution_backend` in `runtime.toml`
selects nothing: `vm` and `native` load, as a project written before may name them, and any other
value is refused. `trust-runtime fleet start` builds the project as `trust-runtime build` does.

### 8.9 The simulator

**NX-16. The simulator is a computer's runtime.** A `launch` of the debug adapter in VS Code
(specification 13), the simulator, runs the project's program compiled for this computer, as
trust-runtime runs it (NX-14), and debugs it as an `attach` debugs a runtime. The adapter builds the
project as `trust-runtime build` builds it (§4.1; `[build] debug` chooses a debug or a release
image, §13.2), from the sources the launch names (its program's folder or `runtimeRoot` and its
globs), each labelled by its path in that folder (§5.3). The image stays in the project's build
folder: a simulation leaves the project's program (`program.tpi`) as it was. The
adapter runs the image in its own process with a computer's ports, as trust-runtime does: the
resource's scan thread and scheduler at the project's cycle interval (`runtime.toml`, else 10 ms),
the drivers of `io.toml`, retained values kept in memory for the session, and the control server
the panels connect to at the launch's control endpoint; it then connects to that endpoint as an
`attach` does. `stopOnEntry` holds the first statement: the scheduler starts after the breakpoints
and the pause have reached the runtime. Every
request then goes through the control protocol to that runtime: breakpoints, stepping, pause and
continue, the call stack and the variables of §13.2, the Live Values writes and forces and the I/O
panel of §13.3, and the runtime's events, answered by the code that answers them on a trust-runtime
and on a chip. `stReload` builds the project again and changes the running program online with the
new image (§12), keeping a pause as specification 13 keeps it; a build or a change that fails leaves
the running program as it was and says why. Watch expressions, `evaluate`, breakpoint conditions and
logpoints keep working: the adapter compiles them into the portable form of specification 11
§6.13.2, which the runtime evaluates against the published state through the symbol table (§13.2),
so the simulator never does less than the bytecode engine's simulator did. A launch on a computer
without the toolchain installs it first (§4.6); a build that fails, for a construct the generator
does not compile yet too (NX-15), ends the launch with its diagnostic in the debug console.

### 8.10 In a WebAssembly host

**NX-17. The runtime in a WebAssembly host.** `trust_platform_wasm.wasm`, the crate
`trust-platform-wasm` built for `wasm32-unknown-unknown`, is the runtime a chip runs: the shared
resource loop, its services and the kernel (specification 34 §7), with a platform adapter whose ports
are the imports of NX-19. Any host that supplies those imports runs it: a browser, Node.js, an
application that embeds a WebAssembly engine, or a simulator. truST holds the code of no host
product; its own host for JavaScript engines (NX-21) implements this interface and nothing else.
One instance is one device, with one resource, its control link, its storage and its installed
program; several instances in one host are several devices, each in its own memory (specification
34 ARCH-15). In everything else it is a chip: it installs, checks and starts programs (§10), keeps
retained values (§11), changes a program online (§12), debugs it and serves its Live Values (§13),
answers the control protocol under its access rules (specification 11 §6.8, §6.9), keeps device
settings and pairings (specification 34 TARGET-02; specification 11 §6.9.6), and runs on simulation
time when its host asks (specification 46 §6.1). Its process I/O is its host's: the host gives the
input image and takes the output image at each cycle (`inputs`, `outputs`), in place of the drivers
that touch no real I/O, `simulated`, `sim`, `noop` and `none` (specification 46 §6.1 item 5). A
program whose record enables any other driver, `loopback` among them, does not start, with the
reason a chip gives for a driver it does not carry out (specification 34 ARCH-13): `the installed
application uses the <name> driver, which the WebAssembly host does not carry out`. It runs images
built for `wasm32v1-none` (§4.4) and refuses any other with §10.2's target text. `status` names its platform `wasm`, and its identity is
`wasm-` followed by the host's identifier in 16 lower-case hexadecimal digits.

**NX-18. A program in a WebAssembly host.** An image's module (§4.4) runs in the instance's memory
and function table. Before the host sees the module, the instance checks that it:

1. imports only `env.memory`, `env.__indirect_function_table` and, as it needs them, the globals
   `env.__memory_base`, `env.__table_base` and `env.__stack_pointer`;
2. has no start function, no memory or table of its own, and no export `__wasm_apply_data_relocs`
   or `__wasm_call_ctors`, which only a dynamic loader runs: its data needs no relocation and it
   has no constructors;
3. gives its data and table sizes and alignments in a `dylink.0` section, and keeps each active
   data and element segment inside those sizes from its imported base;
4. exports `trust_entry_0` to `trust_entry_<n-1>` for the image's `n` entries, each a function of
   type `(i32) -> i32`. An export whose name is `trust_entry_` and a number is an entry; the build's
   other exports, such as `trust_entry_p0` and `trust_entry_cold`, are left unbound.

A module that fails a check is refused as the image check refuses it (§10.2), before any of its code
runs. The instance then keeps memory for the module's data, aligned as the module asks and at least
to 16 bytes, with the task stack of 1 MiB above it, and asks the host to instantiate the module
(`bind`) with `__memory_base` at the data and `__stack_pointer` at the top of the stack. The host
installs the module's entries in the instance's table in order and returns the slot of the first;
the kernel calls entry `i` through the slot `first + i` with the address of the kernel context
(§8.3). When the program is dropped, at the load of another program or at the commit or refusal of
an online change, the instance frees the program's memory and asks the host to release the module
and its slots (`unbind`). A stopped program stays bound: a `restart` starts it in place unless it
loads a newer program (specification 34 STATE-08). The candidate of an online change has its own
memory and slots, so a refused change leaves the running program as it was. The program shares the
instance's memory and table, so it is trusted as a chip trusts its program: by the installation and
signing rules of §5.11 and §10.

**NX-19. The host interface, version 1.** The instance exports the functions below, its `memory` and
its `__indirect_function_table`, and imports the functions of the module `trust`. The integers are
WebAssembly's `i32` and `i64`, unsigned unless the table says otherwise. A pointer and a length name
bytes of the instance's memory for that call only. The host checks each range, keeps instances apart,
and never calls an instance from inside one of its imports.

| Export | Contract |
|---|---|
| `trust_interface_version() -> u32` | 1, this interface. A host refuses an instance whose version it does not implement. |
| `trust_boot(id: u64, boot: u32, cause: u32, program: u32, checkpoint: u32) -> i32` | Boots the instance, once. `id` is its identity (NX-17). `boot` is the host's boot count, one more at each boot, which transfers and `last_reset` report. `cause` says how the instance before it on the same storage ended, which `status` and `capabilities` report as `last_reset`: 0 `power_on`, the host's first start or a start of its own; 1 `panic`, a trap; 2 `watchdog`, the host's watchdog (`watchdog`); 3 `requested`, the instance's `reset`. `program` and `checkpoint` are the bytes of each program slot and each checkpoint slot, whole units of 4,096 bytes. The instance reads its device settings and starts the installed program warm, as a chip does at power-on, and returns 0; a program that cannot start leaves the resource stopped with the reason, and the call still returns 0. A second call, or arguments the instance cannot use, return a negative value, with the reason through `diagnostic`. |
| `trust_simulation(speed: u32) -> i32` | Runs the program on simulation time at `speed`, 1 to 100 (specification 46 §6.1), from the first scan; `config.set` of `simulation.time_scale` changes the speed later. It is called after `trust_boot` and before the first `trust_poll`, and returns 0; otherwise, or for a speed outside the range, a negative value with the reason. |
| `trust_poll() -> i32` | One pass of the resource loop: it serves the control link, takes the work that is due, runs a scan that is due, and waits (`wait_until_ns`). It returns 0, or a negative value when a port failed. The host calls it again. |
| `trust_resource_state() -> u32` | The resource's state: 1 stopped, 2 running, 3 paused, 4 faulted. 0 before `trust_boot`, and when called from inside an import. |

| Import | Contract |
|---|---|
| `monotonic_ns() -> u64` | Nanoseconds from an origin the host chooses, which never go back. The loop takes its cycle grid and its waits from it. A host that drives its process in steps, such as a co-simulation, may advance it to each wait's deadline at once: the run is then as fast as the host and repeats exactly. |
| `utc_ms() -> i64` | The wall clock in milliseconds since the Unix epoch, signed: negative when the host has none, and the instance then refuses a program that reads the date (§10.2). |
| `wake_count() -> u32`, `wait_until_ns(deadline: u64, observed: u32) -> i32` | `wake_count` counts the host's events for the instance, such as a control frame received. `wait_until_ns` returns 1 at `deadline` on `monotonic_ns`, and 0 at once when the count is no longer `observed` or at an event before the deadline; a negative value is a failure. A host that cannot block returns 0 at once and calls `trust_poll` again at the deadline or at the next event: the loop takes nothing before it is due. While the debugger holds a scan (§13.2), the loop serves the link and waits inside `trust_poll`, so a host that debugs a program blocks there until an event, a browser in a worker. |
| `watchdog(ms: u32) -> i32`, `feed()` | `watchdog` sets the interval of the instance's watchdog from the program's cycle watchdog (§8.4) and returns 0 when the host takes it. `feed` starts the interval again. When an interval passes without a `feed`, the host ends the instance and boots it again, as a chip's watchdog resets the chip; a host that cannot end a call in progress runs the instance in a worker or a thread that it can end. |
| `inputs(ptr, len) -> i32`, `outputs(ptr, len, safe: u32) -> i32` | The process image (specification 34 §9). `inputs` fills the input image of `len` bytes at the start of a scan; `outputs` takes the output image after the scan, with `safe` 1 when it is the safe state of the fault policy. 0, or another value when the host cannot, which faults the scan as a driver's failure does. |
| `receive(ptr, capacity, peer) -> u32`, `send(ptr, len) -> i32` | The control link (specification 11 §6.8), with a chip's frames of at most 8,192 bytes (specification 34 PORT-05): a longer reply is read in parts with `transfer.get`. `receive` copies one request, a JSON line without its line end, and returns its length; 0 when none waits; or its length, above `capacity`, for a request that does not fit, which is answered with an error. The host fills the 19 bytes at `peer`: 0 for a local client, or 4 or 6 for a network client over IPv4 or IPv6, then the address in 16 bytes (an IPv4 address in the first four) and the port, big-endian. The access rules and the control token treat a local client as trust-runtime's local socket and a network client as its TCP client. `send` sends one reply to the client of the last request received and returns 0, or another value when it cannot. |
| `read(area, offset, ptr, len) -> i32`, `write(area, offset, ptr, len) -> i32` | Durable storage, which outlives the instance, in eight areas: 0 and 1 the program slots of `program` bytes each, 2 and 3 the checkpoint slots of `checkpoint` bytes each, 4 and 5 the two sectors of the device settings and 6 and 7 the two of the pairings, 4,096 bytes each. A new area reads `0xff` in every byte. `read` fills `len` bytes from `offset` of `area`, and `write` keeps `len` bytes there as they are, durably before it returns. 0, or another value for a range outside the area or a failure. The host keeps no rule of a flash: the instance programs and erases the areas as a flash does, a program in whole 4-byte units that only clear bits and an erase in whole units of 4,096 bytes back to `0xff` (`crates/trust-platform-wasm/src/flash.rs`), and it alone orders, checks and recovers what the areas hold (§10, §11; specification 34 TARGET-02). |
| `random(ptr, len)` | Fills `len` bytes from a cryptographically secure generator, such as a browser's `crypto.getRandomValues`, Node.js's `crypto.randomFillSync` or the operating system's. Pairing codes and tokens come from it (specification 11 §6.9.6). |
| `bind(code, len, data, stack, slots, alignment, count) -> u32`, `unbind(first: u32)` | `bind` instantiates the module of `len` bytes at `code` (NX-18) with `__memory_base` at `data`, `__stack_pointer` at `stack`, and `__table_base` at `slots` free table slots aligned to `alignment` for the module's own table entries. It installs the module's exports `trust_entry_0` to `trust_entry_<count-1>` in the `count` slots after those, in order, and returns the first of them, or 0 when it cannot. `unbind(first)` releases that module and all its slots, and a later `bind` takes released slots before it grows the table: also those of a `bind` that failed. |
| `reset()` | After the reply to a `device.reset` (specification 34 TARGET-02): the host lets the current `trust_poll` return, ends the instance and boots a new one from the same storage. |
| `diagnostic(ptr, len)` | UTF-8 text for the host's log: why a boot or an export failed. |

**NX-20. Versions and limits of the host interface.** An instance implements exactly one version of
the interface. A change of an export's or an import's signature or contract, or an import added or
removed, is a new version; a change that keeps every signature and contract is none. A host reads
`trust_interface_version` before anything else and does not boot an instance whose version it does
not implement: it reports both versions, as `the instance implements host interface version <n>;
this host implements <m>`, so that a host and a runtime from different releases never run on a
contract that one of them does not keep. A program's module is checked by NX-18, not by this
number.

The instance's memory and function table have no maximum. The instance grows its memory for itself
and for each program's data and task stack, and holds two programs during an online change (NX-18);
the host takes the slots of each module it binds from those released before, and grows the table
for the rest, so that a table holds the slots of the programs bound at once. A host that limits
either sets the limit above the instance's memory after a boot plus twice the largest program's
data and stack. A program whose memory the instance cannot take is refused with `the instance has
no <n> bytes for the module's data and stack`, and one that the host cannot bind with `the host did
not bind the program's module`, each as the image check refuses an image (§10.2); the running
program stays.

A host that blocks in `wait_until_ns` and debugs programs runs each instance where a call can wait
while the host goes on receiving requests: a thread of its own, or in a browser a dedicated worker.
A browser waits with `Atomics.wait` on a `SharedArrayBuffer`, which a page has only when it is
cross-origin isolated (`Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy:
require-corp`), and passes each control request to the worker through that shared memory, so that
`receive` sees a request that arrives while `trust_poll` waits, such as the request that ends a
debugger's hold. A host that cannot block returns 0 from `wait_until_ns` at once (NX-19); it runs
programs as any host does, but a debugger's hold (§13.2) then keeps the call in `trust_poll`
without a request ever reaching it, so such a host does not offer debugging. A host ends an instance
for `watchdog` and `reset` by ending its thread or worker.

**NX-21. The JavaScript host.** truST ships a host for JavaScript engines in
`crates/trust-platform-wasm/js`, which implements NX-19 and NX-20 in any engine with WebAssembly
and BigInt, and SharedArrayBuffer and Atomics for a worker:

1. `trust-host.mjs` holds the host. A `TrustInstance` is one device: it instantiates the runtime's
   module, reads `trust_interface_version` before anything else and refuses another version with
   NX-20's text, and supplies the imports over a storage, a clock and a link that its embedder
   chooses. `MemoryStorage` keeps the eight areas in memory with a flash's rules. A `QueueLink`
   passes requests within one thread and does not block, so an instance on it does not debug; a
   `SharedLink` passes them from the thread that receives them to the instance's worker through a
   ring in a SharedArrayBuffer and wakes it with `Atomics.notify`, and the instance's waits block
   in `Atomics.wait`, so its debugger holds a scan as a chip's does. A request names the 19 bytes
   of its peer, which the access rules read, and the host's own number for its connection, which
   the reply goes to. A request longer than a frame passes by its length alone, and the instance
   refuses it. `runFor` runs an instance on a clock that its host moves from deadline to deadline
   (NX-19, `monotonic_ns`); `runBlocking` runs it in a worker until it asks to be reset.
2. `trust-node.mjs` runs one device on the computer under Node.js 20 or later: its instance in a
   worker thread on a `SharedLink`, its storage in eight files of a folder, created erased, each
   write on the disk before the call returns, a folder whose files have other sizes refused. Its
   identity is `--id`, or else the one the folder keeps, made at random at its first start. It
   serves a local client on its standard input and output with `--stdio`, local clients on
   `--listen unix://<path>` (Linux and macOS, a socket that only its user may open), and network
   clients on `--listen tcp://<address>:<port>`, port 0 taking a free one; each listener's first
   line on the standard error names its endpoint, `listening on <endpoint>`. A reset (cause 3), a
   trap (cause 1) or an interval of the instance's watchdog without a feed (cause 2) ends the
   instance; the host boots a new one on the same storage with that cause and the next boot count,
   and hands it every request that the ended one had not taken. An instance that fails its first
   boot ends the process with status 1 and the reason, since every boot after it would fail alike.
   The end of the standard input that `--stdio` serves ends the device.

### 8.11 Library code

Specification 52 moves the code that only a library needs into the program that uses it (RC-01).
This section is the binary contract between that code and the kernel, which interface version 11
brings (§8.2). What each block family does stays its library's specification's (49, 50 and 51). The
step of specification 52 §10 that moves a family writes here, before its code, what that family
adds: its system families (specification 52 RC-12) and the layouts of the records it stages
(NX-28). A program without library code holds none of what follows and runs as before.

**NX-22. What the image holds.** A block family is the blocks of one library that one engine serves
with one state, as one engine serves Comm's TCP and UDP blocks today (specification 49 §4 to §6).
Its kinds are the function block types it serves, such as `Comm.TcpClient`, `Comm.TcpServer` and
`Comm.UdpSocket`. An instance of a kind is an instance of its type or of a type derived from it,
such as the SysSocket layer's blocks (specification 49 §14). For each family that the program
instantiates, the image holds:
- its record in the family table `FAMILIES` (NX-23), and its kinds and its instances in `KINDS`
  and `INSTANCES` (NX-24);
- its entries (§5.4), each with the family's index: its exchange (kind 10), its operation (kind 11)
  and its lifecycle (kind 12). Kind 13 is kept for the diagnosis of its links (NX-31).

The module holds the code that these entries reach, and the code of no family that the program does
not instantiate (specification 52 RC-20). The families' state lies in the library area: memory that
the kernel owns beside the seven areas of §7.1 and lays out from `FAMILIES` (NX-23).
- It is zero when the program starts: at its first start, at every start after a stop and at a
  restart. Zero is every family's starting state, so a start calls no library code.
- It is never retained, and no scan, initialization or tool entry receives it.

**NX-23. The family table.** One 64-byte record per family:

| Bytes | Field |
|---|---|
| 4 | The library's name, a string of the pool (`Comm`) |
| 4 | The family's name, a string of the pool (`sockets`) |
| 4 | The version of the family's state (specification 52 RC-24) |
| 4 | The oldest version that its lifecycle converts from (NX-29), below its own; `0xFFFF_FFFF` when it converts none |
| 4 | The bytes of its shared record |
| 4 | The bytes of the record of one instance |
| 4 | The alignment of both records: 1, 2, 4 or 8 |
| 4 | The bytes of its staging queue (NX-28) |
| 4 | The bytes of the largest record that it stages (NX-28) |
| 4 | Kept for the diagnosis (NX-31): 0 |
| 4 | The stack bound of its exchange and its lifecycle, in bytes (NX-33) |
| 4 | The stack bound of its operation, in bytes (NX-33) |
| 4 | The index of its first kind in `KINDS` |
| 4 | Its number of kinds, at least 1 |
| 4 | The index of its first instance in `INSTANCES` |
| 4 | Its number of instances, at least 1 |

- **The state block:** the shared record, then the record of each instance in the order of its
  instances. With `S` the shared record's bytes and `R` the instance record's, each rounded up to
  the alignment, the record of instance `i` begins at `S + i × R`, and the block holds `S + n × R`
  bytes for `n` instances.
- **The library area** holds, for each family in the order of the table: its state block; its
  staging queue; and the kernel's records of the family, 64 bytes, then the kind of each instance
  (4 bytes each) and the instance that each continues after an online change (4 bytes each). Each
  part begins at a multiple of 8. These sizes are computed in 64 bits with checked multiplication
  and addition, before any rounding; an image whose library area passes `0xFFFF_FFFF` bytes is
  refused (NX-34).
- **Zero is the start:** library code reads a record that is all zero as its starting state. The
  kernel never calls library code to initialize one.
- **The order:** the families exchange, stop and publish in the order of the table. The build orders
  the libraries as the project's dependencies list them, and a library's families as its code
  declares them, under the build path of specification 48 (specification 52 RC-20). Comm declares
  its families in the order of today's runtime: S7's blocks, then the TCP and UDP blocks, then
  EtherNet/IP's message blocks (NX-26).

**NX-24. Kinds and instances.** `KINDS` has one 16-byte record per kind, the kinds of a family
together, the families in the order of `FAMILIES` and a family's kinds in the order its library's
code declares them: its family's index in `FAMILIES` (4), its function block type's index in
`TYPES` (4), and 8 reserved bytes, 0. A kind's number is its place among its family's kinds, from 0.
Between two images, a kind is the same when its type has the same qualified name (`Comm.TcpClient`),
whatever its number.

`INSTANCES` has one 32-byte record per instance, the instances of a family together, the families in
the order of `FAMILIES`:

| Bytes | Field |
|---|---|
| 4 | Its family's index in `FAMILIES` |
| 4 | Its kind's number |
| 4 | Its path, a string of the pool: the path the debugger names it by (`Main.Client`, `Main.Clients[2]`), from which its library names its link (specification 49 §9: `tcp:Main.Client`) |
| 4 | Its own type in `TYPES`: its kind's type, or a type derived from it |
| 4 | The area that holds it: 4 `G`, 5 `R` or 6 `P` (§7.1) |
| 4 | Its offset in that area |
| 4 | The variable that holds it, an index in `SYMBOLS` (§5.7): a program instance's own variable or a global |
| 4 | Reserved, 0 |

An instance's number is its place among its family's instances, from 0. Every function of this
section names an instance by its number in the family that calls it.

**The instances and their order.** The build lists for a family every instance of its kinds, and of
the blocks derived from them, that the program's variables hold: a variable itself, or the part of
one to which at most 32 steps lead, each into a member of a structure or a block, a method's `VAR_STAT`
among them (§5.7), or to an element of an array. An instance inside another of the family is not listed: the block that holds it runs it.
The build refuses an instance of the family that lies deeper, naming it; today's engines leave such a
block without effect. A derived block may declare a variable with the name of a private one of its
base (specification 09 §5.4): two instances then have one path, and their links one name, as with
today's engines, and a replay gives what either received to the derived block's own, which the path names. The instances come in the order in which today's engines find their blocks:
- those of the program instances in the order of their symbols (§5.7), and then those of the globals;
- those of one program instance, and those of the globals, by area and then by offset.

This order is seen from outside. A family's exchange serves its instances in it, whatever their
kinds, so blocks whose buffers overlap see each other's bytes as they do today, and a port gives its
new clients to its servers in it (specification 49 §5 item 1). A library may give a family the most
instances it serves; the build then refuses a program with more, naming the family, the number and
the limit. Comm's TCP and UDP blocks are at most 1,000, the most that today's runtime serves; it
left those past the 1,000th without effect.

**NX-25. The context of library code.** An entry of library code takes a `LibCx` and returns 0 or a
fault's code (NX-32), as every entry does: `abi_fn!(*mut LibCx => u32)`, in the calling convention
of §4.4 (§8.3). In a WebAssembly host it is an entry like any (NX-18): the export
`trust_entry_<i>`, called with the address of its `LibCx`, and the kernel's functions below are slots
of the instance's function table. The kernel fills `LibCx` before each call, with `deadline_ns` at
`i64::MAX`, `more` and `wake` at 0 and `fault` at zero:

```rust
#[repr(C)]
pub struct LibCx {
    pub version: u32,           // the interface version the kernel implements, 11
    pub family: u32,            // the family's index in FAMILIES
    pub part: u32,              // 1 the exchange, 2 the operation, 3 the lifecycle; 4 is kept (NX-31)
    pub call: u32,              // why the kernel calls: NX-26, NX-27 and NX-29
    pub instance: u32,          // the lifecycle's Retire: the instance it retires; 0xFFFF_FFFF otherwise
    pub instances: u32,         // the family's number of instances
    pub kinds: *const u32,      // each instance's kind, by its number: `instances` of them
    pub now_ns: i64,            // the runtime's monotonic clock of real time when the call began
    pub logical_ns: i64,        // the exchange: the logical time of its cycle; 0 otherwise
    pub state: Area,            // the family's state block
    pub previous: ConstArea,    // Convert: the running program's state block of the family; empty otherwise
    pub previous_version: u32,  // Convert: that block's version; 0 otherwise
    pub request: ConstArea,     // kept for the diagnosis (NX-31): empty
    pub deadline_ns: i64,       // the operation writes when it must run next; i64::MAX for none
    pub more: u32,              // the operation writes not 0 when it has work left that it can do at once
    pub wake: u32,              // the exchange writes not 0 when it gave the operation work
    pub api: *const LibApi,     // the kernel's functions for library code
    pub systems: *const System, // the system families: for the operation and a stop's Stop; null otherwise
    pub system_count: u32,      // the records at `systems`
    pub kernel: *mut c_void,    // the kernel's own pointer, which only its functions read
    pub fault: FaultRecord,     // the fault that ended the call, which library code writes (§8.2)
}
#[repr(C)] pub struct ConstArea { pub base: *const u8, pub len: u32 }
#[repr(C)] pub struct System { pub id: u32, pub version: u32, pub table: *const c_void }
#[repr(C)] pub struct Buffer { pub instance: u32, pub member: u32, pub len: u32 }
#[repr(C)]
pub struct LibApi {
    pub read: abi_fn!(*mut LibCx, u32, u32, *mut u8, u32 => u32),
    pub write: abi_fn!(*mut LibCx, u32, u32, *const u8, u32 => u32),
    pub buffer: abi_fn!(*mut LibCx, u32, u32, *mut Buffer => u32),
    pub buffer_read: abi_fn!(*mut LibCx, *const Buffer, u32, *mut u8, u32 => u32),
    pub buffer_write: abi_fn!(*mut LibCx, *const Buffer, u32, *const u8, u32 => u32),
    pub stage: abi_fn!(*mut LibCx, u32, u32, *const u8, u32 => u32),
    pub continues: abi_fn!(*mut LibCx, u32, *mut u32 => u32),
    pub answer: abi_fn!(*mut LibCx, *const u8, u32 => u32),
}
```

| Function | Its arguments after the context | What it does | Who may call it |
|---|---|---|---|
| `read` | an instance; a member; where to write and the length | Copies the member's bytes; the length is the member's size, as a trace records the member (specification 48 Appendix C.6) | the exchange |
| `write` | an instance; a member; the bytes and their length | Writes a member that is neither an input, an in-out member nor a constant (NX-26) | the exchange |
| `buffer` | an instance; an in-out member `ARRAY[*] OF BYTE`; where to write the `Buffer` | Checks the variable that the member's reference names (NX-26) | the exchange |
| `buffer_read`, `buffer_write` | a `Buffer` of this call; an offset in it; the bytes and their length | Reads or writes that many bytes from the offset; a `buffer_write` is recorded (NX-26) | the exchange |
| `stage` | an instance, or `0xFFFF_FFFF` for the family; a form; the record and its length | Stages a record (NX-28) | the exchange; the lifecycle's Stop and Retire |
| `continues` | an instance; where to write | Writes the number of the running program's instance that the instance continues after an online change (NX-29); 2, none, for an instance that continues none | the exchange; the lifecycle's Convert |
| `answer` | the answer and its length | Kept for the diagnosis (NX-31) | no part |

- **A member's number** is its place, from 0, in the list of the members that the type table gives
  the instance's own type, those it inherits included, each once (§5.8), the first of two with one
  name, which is its base's. A property's alias is no member, and the compiler's own members, whose
  names begin with `__`, such as `__CLASS`, have no number that these functions take, so that library
  code cannot make an object one of another class. The build finds the number of each member that a
  family's code names, in every type that its instances have, and writes it into generated layer 3
  (specification 48 RU-93), so that no scan searches for a name.
- **What each part receives** (specification 52 RC-10): the system families go only to the
  operation and to Stop at a stop or a restart (NX-29). `systems` lists the system
  families that the runtime implements, each with its id, its version and its table. The step that
  brings a system family gives them (specification 52 RC-12: `net` in step 3). No scan,
  initialization or tool entry receives a `LibCx`, and no part of library code receives a `Cx`.
- **The results** (specification 52 RC-11): every function of `LibApi` and of a system family
  returns at once with a `u32`:
  - 0: done;
  - 1, not yet: a system family's work is under way, and the operation asks again
    when the kernel calls it with the reason that its handle is ready (NX-27, NX-30);
  - 2, none: an instance that continues none;
  - 8 to 12: the reference fails a check of `buffer` (NX-26);
  - 256 and above: a cause of a system family, as the step that brings the family lists them.
- **Misuse:** `0xFFFF_FFFF` means misuse and nothing else. It answers a call that only faulty library
  code makes: one that names an instance, a member, a form, a `Buffer` or a handle that the calling
  family or call does not have (a record of form 4 excepted, NX-30); gives a length other than the member's, or bytes past a `Buffer`'s
  end; writes an input, an in-out member or a constant, or a number that the member's type does not
  take, outside a subrange or not declared by an enumeration (NX-26); asks for the buffer of a member
  that is no in-out `ARRAY[*] OF BYTE`; calls a function that its part may not call
  (the table above); stages a record that its form refuses or that does not fit its
  queue (NX-28); or passes a null pointer, other than one with a length of 0. The kernel then ends the
  entry's call with the fault `ModuleInternal`, whatever the entry returns, its detail naming the
  function and the argument (NX-32). A call after the first misuse does nothing and is misuse too,
  so the first one is reported.
- **The detail of a misuse** tells the library's author which call to correct, in three numbers:
  1. the function: its place in `LibApi`, from 1 (`read` 1, `write` 2, `buffer` 3, `buffer_read` 4,
     `buffer_write` 5, `stage` 6, `continues` 7, `answer` 8); for a function of a system family, the
     family's id times 65,536 plus the function's place in the family's table, from 1;
  2. the wrong argument: its place after the context, from 1; 0 when the part may not call the
     function;
  3. that argument's value when it is a number (an instance, a member, a form, an offset or a
     length) or a `Buffer`, whose member's number it is; for the bytes of a `write`, the first number
     in them that the member's type does not take; 0 for another pointer.

  The kernel checks first whether the part may call the function, and then the arguments in their
  order, so the first wrong one is named. A null pointer is the pointer's argument. A length that is
  not the member's, that passes a `Buffer`'s end, that a record's form does not have, or for which
  the queue has no room is the length's; a record whose bytes its form refuses is the record's, and
  a number that the member's type does not take is the bytes', which the kernel reads once their
  length is right. The fault concerns the instance that the call names, when the family has it, and none otherwise
  (NX-32).
- **Pointers:** a pointer with a length of 0 may be null, and the kernel reads and writes nothing
  through it. What the kernel gives in `LibCx` (the context, `kinds`, `state`, `previous`, `request`
  and the tables) is valid during the call only, and library code keeps no pointer past it. Library
  code writes only `state`'s bytes, `deadline_ns`, `more`, `wake` and `fault`, and the kernel reads
  back nothing else; `previous` and `request` are for reading. A pointer that library code passes is
  read or written during the call only. Library code has no `unsafe` (specification 52 RC-22): the
  SDK of specification 48 gives it all of these as borrows of the call.
- **One call of a family at a time:** the kernel never runs two calls of one family's exchange,
  operation and lifecycle at once.

**NX-26. The exchange point.** The kernel exchanges with the families where today's socket engine
exchanges with its blocks (specification 49 §4 item 2; specification 42 §4): after the inputs are
read, and after the input tags, ADS's and OPC UA's inputs and S7's points and blocks; before
EtherNet/IP's connections and message blocks, `Comm.Link` and the input image that a trace records.
Step 6 of specification 52 moves S7 and EtherNet/IP into families, which Comm declares before and
after its TCP and UDP blocks (NX-23), so the order stays. At the exchange point the kernel:

1. quiesces the operations (NX-27); a fault of an operation that it then holds takes effect here
   (NX-32), and the exchange point goes no further;
2. calls each family's exchange, in the order of `FAMILIES`;
3. publishes what was staged (NX-28);
4. lets the operations run again.

The exchange serves its instances in their order (NX-24): it reads their inputs, writes their
results and moves their bytes as its library's specification says (specification 49 §4 to §6). Its
`call` holds bit 0 at the first exchange since the program started, and bit 1 at the first since an
online change (NX-29). Bit 2 marks the call of its own that the preparation of an online change makes on the new
program's state (NX-29): the exchange then only renumbers that state. It rebuilds, in the new order
of its instances and with `continues`, what its shared record holds about them, such as the servers
that share a listener, and drops what concerns instances that nothing continues. It stages, in form
4 (NX-28), each handle of the family's own that no continued instance needs any more, for the kernel
to close at the swap (NX-29). In that call every function of `LibApi` but `continues`, and `stage`
in form 4, is misuse. The exchange works on the blocks only through
`LibApi`:
- **Writes.** `write` writes an output or an internal variable of the instance, never an input, an
  in-out member or a constant. A number outside the member's subrange, or one that its enumeration
  does not declare, in an array one of any element, is misuse, and nothing of the value is written: no
  other code of the program can give the member such a number (specification 10 §2.4). When it changes the member's bytes, the kernel records the change
  while a trace records (specification 48 RU-59): a change of kind 1 from source 8, with the
  member's path, its type's name and its bytes. A write that leaves the bytes as they were is not
  recorded (specification 49 §11). A `TIME` that the member's address cannot hold (§5.6) is not
  written: the member takes the address's value again, as when a client writes one (§13.3).
- **Buffers.** `buffer` reads the reference that an in-out member holds and checks it as today's
  runtime does (specification 49 §2 item 5), in this order: 8 when it is `NULL`, 9 when it names no
  variable, 11 when its variable lies in an area whose variables keep no value between the scans (any
  but `M`, `G`, `R` and `P`), 10 when it carries another generation than this program's references
  (§7.3), and 12 when its extent does not lie inside its area. The area comes before the generation,
  as a reference to a call's own variable has a number in place of one (§7.3). `NoBuffer`'s texts for
  them are the library's (specification 49 §7). A reference that passes gives a `Buffer`, valid in that call:
  the instance, the member and the length in bytes of the variable that the reference names, which
  may be an element of an array or a member (`P1.Rx`, `P1.Frame.Data`, `P1.Rows[2]`). `buffer_read`
  and `buffer_write` check the reference again, and a `Buffer` that then fails, or has another
  length, is one that the call does not have (NX-25).
- **Bytes.** Each `buffer_write` of at least one byte is one change of kind 8 from source 8, in the
  order of the calls: the path and the type's name of the variable that the reference names, the
  offset of the first byte written, and the bytes. A write of no bytes records nothing.
- **Records.** `stage` stages its links' states and its events (NX-28).
- **Its operation.** The exchange calls no system family. It leaves the work that the network does,
  such as opening, sending or closing, in its state for the operation and sets `wake`, and the
  kernel runs the operation right after the exchange point (NX-27). When it ends a connection, as
  Comm's does when `Enable` goes FALSE or the endpoint changes, it records the connection's last
  events from what the operation left in the state, and the operation closes the connection at its
  next call before any other work with it. So nothing that comes after that exchange enters the
  connection's history (specification 49 §8 item 2).

The exchange's time counts in the cycle, under the watchdog (NX-33). While the debugger holds the
program, or while the program is faulted, no scan starts, so no exchange runs. A stepped scan
(`cycle.step`, specification 11 §6.8.1) has no exchange point: it runs a stopped program, whose run has
ended (NX-29), and samples and drives nothing, so no library code runs in it. The blocks keep what the
last exchange wrote, or their starting values after the step's restart.

**NX-27. The operation.** The kernel's communication scheduler calls a family's operation outside
the scans while its program is installed and started: its first call, with reason bit 3, comes after
the program's first exchange point, and after an online change right after the swap (NX-29), also
while the debugger holds the program, and it runs
until the family's Stop, through the debugger's hold and through a fault of the program, as today's
engine keeps its connections through them (specification 49 §4 item 7).
- **Where:** on a computer, on the runtime's communication worker, a thread whose stack is as large
  as the scan thread's (specification 49 §10 item 1), which runs the operations one call at a
  time; on a chip and in a WebAssembly host (NX-17), in the resource loop between the
  scans, where it polls the network (specification 49 §10 item 2).
- **When:** `call` holds its reasons, one bit each:
  - bit 0: a handle of the family became ready (NX-30);
  - bit 1: the deadline that it wrote last has passed;
  - bit 2: its exchange set `wake`;
  - bit 3: its first call since the program started, or since an online change gave it its
    instances (NX-29);
  - bit 4: the policy that a handle of the family was opened under changed (specification 52 RC-13);
  - bit 5: its last call wrote `more`.

  A reason that comes while the operation runs, or while the operations are quiesced, stays, and
  the kernel calls the operation once it may.
- **What it does:** its work for that call, which its library bounds (specification 52 RC-21). It
  reads and writes only its family's state block and calls only the system families, never `LibApi`,
  so what it produces reaches the blocks and the tools through its exchange. It then writes
  `deadline_ns` and `more`.
- **Quiescing:** at an exchange point, a stop, a restart and step 4 of an online change, the kernel
  quiesces the program's operations: it starts no further call of them, waits until the
  calls that run have returned or the supervisor has declared one hung (NX-33), and decides the faults of operations that it holds (NX-32) before
  it does anything else. Reasons that came meanwhile stay. The operations run again when the
  exchange point ends, or when the restart failed or the change is refused, and never again after a
  stop, in the run that a restart ended, nor, for the running program, after an online change's swap.

**NX-28. Staging and publication.**
- **Forms:** a staged record has a form: 1 a link's state, for the link registry (specification 42;
  specification 52 RC-15); 2 an event, for the event store (specification 11; specification 52
  RC-16); 3 the removal of a link; 4, staged only by the renumbering call of an online change, a handle
  of the family's own that the kernel closes at the swap: its number, 4 bytes (NX-26, NX-29). The step that first stages a form writes its layout here before
  its code: for Comm, step 3 of specification 52. Until then no form of a link or an event has a layout, the runtime publishes none, and
  the SDK offers no call that stages one (specification 48 RU-95), so that no library loses a record. The traffic is `net`'s, which queues it beside the
  records, with its pieces' own times and its order among the events, as that step specifies
  (specification 52 RC-14).
- **The queue:** the kernel keeps a family's records in its staging queue in the order they were
  staged, each taking its length rounded up to 8, and 8 bytes more, which hold its instance, its form
  (4 bits) and its length (28 bits). The build sizes each family's queue, from the
  program's instances and what its library declares, for the most that one exchange point stages,
  also when it faults, together with every Retire call and the Stop that may follow it while
  an online change is prepared (NX-29); Stop does not stage again the last records of an instance
  already retired. A new program's queue also holds the records of form 4 that its renumbering call
  stages, one for each handle of the family's own. A record that does not fit is misuse (NX-25).
  So nothing staged is lost (specification 49 §8 item 2), and nothing becomes visible before its
  publication.
- **Publication** is one step, step 3 of the exchange point (NX-26): the kernel makes visible each
  family's records in their order, the families in the order of `FAMILIES`, with the traffic: the links' states in the
  registry, the events in the event store. An event's `time_ns` is the logical time of the cycle at
  whose exchange point the kernel publishes it, or of the stop, the restart or the swap at whose drain
  it does
  (specification 49 §8 item 2). Outside a drain, nothing is published while no exchange runs:
  while the debugger holds the program or the program is faulted. A drain (below) publishes also
  while the debugger holds the program, and the hold stays. What was staged before an exchange's fault, and the
  traffic, wait for the drain.
- **A program's first exchange point:** at its first exchange since it started or since an online
  change, each family stages the state of every link it serves. At the first since it started or since
  an online change, the kernel removes the links that families staged before and that none staged again, with their
  traffic, whether the program has library code or not. So another program's links do not outlive
  it.
- **The drain:** at a stop and a restart, once every family's Stop has returned, the kernel publishes
  everything that the program's families still hold queued, in the order of `FAMILIES`, with the
  traffic, at the resource's logical time at the stop or the restart.
- **At an online change's swap** (NX-29), the kernel publishes the same way what the running program's families hold queued, with
  the traffic that those records cover, at the resource's logical time at the swap: an online change
  removes the running program, so its queues end with it (specification 52 RC-27). All traffic of a
  continued instance that the running program's staged records do not cover passes with the
  instance, sent or received, whether its handle is open or has closed, whenever it closed. It keeps
  its order and its own times through any further change until it is published with the records
  that stage it, at an exchange point or a drain, and the kernel reclaims the running program's
  queues only after that transfer. So bytes never appear before the event that opened
  their connection.

**NX-29. The lifecycle.** The kernel calls a family's lifecycle with its transition in `call`, by
its number in this list. A program's start calls none: its library area is zero, every family's
starting state, and the operations' first calls do what a start needs (NX-27).
1. **Stop:** the resource stops or restarts the program, also a faulted one, or an online change ends
    a family that the new program does not have (below). A run of the program ends once: a program
    that no exchange point has reached since it started gets no Stop, nor does one that has stopped
    already, when it is restarted, replaced or removed.
    - **At a stop,** the outputs take their safe state first (specification 11 §6.6), so that no wait
      for an operation delays it. The kernel then quiesces the operations (NX-27), decides the faults
      that it holds (NX-32) and calls the families' Stop in the order of `FAMILIES`.
    - **At a restart,** the kernel quiesces the operations and decides the faults that it holds before
      the restart changes anything, since they are the program's that ran. It stops the families only
      once the program has started again, since a restart that fails leaves the program as it was, and
      its operations then run on. The next exchange is the first since the start (NX-26).
    - **What it ends:** the family ends what its specification says for a stop (for Comm,
      specification 49 §4 item 7, §5 item 6, §6 item 5 and §8 item 2). While S7's engine is the
      runtime's (until step 6 of specification 52), the families stop after it learned of the stop and
      before it closes its connections, as today's runtime does (specification 51 §5 item 7).
    - **After the last Stop** of a stop or a restart, the kernel closes every handle that the families
      still own (NX-30), drains (NX-28) and zeroes the library area. A driver's handles follow the
      drivers' contract instead (specification 52 RC-31).
2. **Retire:** while an online change is prepared, once for each instance of the running program
    that no instance of the new program continues, with `instance` naming it (below). It stages what
    its specification says an instance that an online change removes ends with (specification 49 §8
    item 2), and the removal of its link (form 3). For a connection that the swap closes, it stages
    the connection's opening time and what its last record needs, and the kernel completes the
    closing time and the duration at the swap, with one instant for the event and its traffic
    (NX-28); step 3 of specification 52 writes that record's layout.
3. **Convert:** while an online change is prepared, for a family of the new program whose state has
    another version than the running program's (below).

A fault of the program calls no lifecycle: its scans end, and the operations keep their connections
until the resource stops or restarts, as today. Nor does the debugger's hold, during which the
connections stay open (specification 49 §4 item 7).

**An online change** carries the families through §12.3. Library code runs only while the change is
prepared, and only to prepare it; the swap runs none. So a fault of library code refuses the change,
and none can fail the swap.
- **Which instance continues which:** an instance of the new program continues the running program's
  instance of the same library, family, kind (NX-24) and path. Where several instances of a program
  have one path (NX-24), the first of the new program's continues the first of the running one's, in
  the order of `INSTANCES`, and so on. The others start from zero. The
  endpoint then decides at the exchange, as specification 49 §4 item 6 says and today's engine does:
  the first exchange after the change acts on the inputs that the change carried into a continued
  block, its `Enable` and its endpoint (a client's `Host` and `Port`, a server's `LocalHost` and
  `Port`, a UDP socket's `LocalHost` and `LocalPort`), and later exchanges on what the new program's
  calls give, so a changed endpoint closes the connection as in any cycle. Only what needs the
  program's next call of the block waits for it: binding its buffers again, taking the sends it asks
  for, delivering the bytes it received and writing its outputs. A send already accepted goes on.
  At its first ordinary exchange, an instance that continues none, such as a block whose kind the
  change changed, takes the call and request counters that the change carried into it as its
  starting point: no earlier call or request is its own. An instance that has not yet taken its
  starting point keeps that through every further online change that continues it, a conversion
  included, and its first ordinary exchange takes it once. A continued instance keeps apart the requests
  already taken and those still waiting. Step 3 of specification 52 writes both rules for Comm.
- **At step 4 of §12.3,** once the new module is placed and before its change entries, the kernel
  quiesces the running program's operations (NX-27), notes how far each of their queues is filled,
  and then:
  1. for each family of the new program that the running program has too, by library and name:
     with the same version, it copies the shared record and the record of each continued instance,
     and records of another size or alignment refuse the change, since the state's layout changed
     without a new version; with another version, the change needs a version that the new family
     converts from (NX-23), and it calls the new family's Convert, which writes the new shared
     record and the record of each continued instance from `previous`, may call only `continues`
     and stages nothing. A family that the running program does not have starts from zero;
  2. it calls each of those new families' exchange with `call` bit 2, which renumbers its state for
     the new program and stages the family's own handles that no continued instance needs any more
     (NX-26); a handle that the running family does not own as its own is misuse, which refuses the change
     (NX-30);
  3. it calls the running program's Retire for each instance that nothing continues: first those
     whose path the new program holds, such as one with another kind, in the order of the new
     program's instances, then those whose path it does not hold, in the order of their paths
     compared byte by byte, as today's runtime ends them;
  4. it calls the running program's Stop for each family that the new program does not have, in the
     order of `FAMILIES`.

  A program without a run to end, one that no exchange point has reached since it started or one that
  has stopped, such as a resource whose stop failed (item 1 above), gets neither Retire nor Stop.

  These calls change nothing outside the new program's area and the running program's queues:
  Retire and Stop read `state` only, and none of them receives a system family. A refusal here, for
  a record of the wrong layout, a missing conversion, a fault of one of these calls, also one that
  its deadline makes (NX-33), or an operation's fault that the quiescing held, names the family and
  the reason (specification 52 RC-24). The kernel then drops the new program (§12.3) and what these
  calls staged, without changing the running program or its connections. A held operation fault
  belongs to the running program apart from the refusal: it takes effect before the program runs
  again, with the fault policy and the clearing rules of specification 11, and only the operations
  that NX-32 still allows run again. In a program that has faulted already, such a fault is an event
  (NX-32) and refuses nothing, since the change is what recovers the resource (specification 11
  §6.6). A refusal without a held fault or a declared hang leaves the
  running program's fault and status as they were.
- **At the swap** (§12.3 step 5), the kernel, without calling library code:
  1. publishes what the running program's queues hold, Retire's and Stop's records included, with
     the traffic that those records cover (NX-28);
  2. closes every handle of a retired instance, of a family that the new program does not have,
     and that a renumbering call staged (NX-30);
  3. passes each handle of a continued instance to the instance that continues it, with the traffic
     that no record covers (NX-28), and the running family's own handles to the new family of the
     same library and name;
  4. retires the running program's code and library area with it (§12.3 step 5).

  The new program's operations then run at once, with reason bit 3, also while the debugger holds
  the program; when the running program had no run to end, they wait for the first exchange, as at a
  start. The new program's first exchange runs with `call` bit 1, and with bit 0 too when the running
  program had no run to end. The running program's
  operations never run again. So an instance that a change removes ends at the change, a further
  change starts from the new program's numbering, and a refusal leaves the running installation and
  its connections as they were, but for the fault and hang rules above.

**NX-30. Handles.** A system family that opens something for library code, such as a socket, gives
it a handle: a number that no other open handle of the runtime has. 0 is no handle, so that a zeroed
record (NX-23) holds none.
- **The registry:** the kernel keeps, for each handle, its system family, its owner and the policy
  that it was opened under (specification 52 RC-13). The owner is the program's installation with the
  family and the instance, or with no instance for a family's own handle, such as a listener that
  several servers share. The registry is the system family's
  memory, as its sockets are (specification 52 RC-17).
- **Ownership:** a call with a handle that the caller does not own is misuse (NX-25). The
  only exception is `stage` in form 4 during the renumbering call of an online change (NX-26): the
  kernel checks that the running program's family of the same library and name owns the handle as
  the family's own, with no instance, and staging it neither moves the handle nor allows any other
  use of it. The owner
  changes only at an online change's swap (NX-29).
- **Readiness:** when a handle becomes ready, its system family tells the scheduler, which calls its
  owner's operation with reason bit 0.
- **Closing:** the kernel closes what an owner still holds when it ends: after the families' Stop,
  and at an online change's swap (NX-29).
- **Each system family's step** specifies its handles' kinds, endpoints and readiness.

**NX-31. The diagnosis.** Entry kind 13, part 4, `request` and `answer` are kept for a family's
diagnosis of its links, which answers a tool's request outside the cycle (for Comm, `comm.diagnose`:
specification 49 §8 item 4; specification 52 RC-26). Step 3 of specification 52 writes its contract
here with `net`'s, before its code. Until then no image has an entry of kind 13, `request` is empty,
and a call of `answer` is misuse (NX-25).

**NX-32. Faults of library code.** An entry that ends with a fault returns its code and writes
`fault`: the code, the number of the instance that the fault concerns in `stmt` (`0xFFFF_FFFF` for
none), and up to three numbers of detail. A fault of the exchange in a cycle, the operation or a
lifecycle call outside an online change is the program's fault (specification 11 §6.6; specification 52 RC-21):
- **The exchange's** takes effect at once: the cycle ends before the tasks run, as a scan's fault
  ends it before any output is driven (§8.7). What the exchanges wrote before it stays, and is
  recorded, as a scan's stores stay.
- **The operation's** is held by the kernel. It takes effect at the next quiescing (NX-27): at the
  program's next exchange point, which then calls no exchange, publishes nothing and runs no task,
  or at an earlier stop, restart or online change, which an online change then refuses. At a stop,
  whose safe state has been applied, it is the root fault that the stopped program keeps
  (specification 34 STATE-08); at a restart it is applied by the fault policy, its safe state
  included, and the restart that goes on is its recovery. The kernel calls that family's operation no
  more for the program.
- **The lifecycle's:** at Stop outside an online change, the stop goes on and the kernel closes the
  family's handles; the fault is a failure of the stop (specification 34 STATE-08). A restart goes on
  too, as the recovery from it, and the fault is recorded as an event. At an online change, a fault of any of its
  library calls refuses the change: they all run while it is prepared, and the swap runs none
  (NX-29).
- **The first fault is the program's.** A fault that comes after the program faulted, such as a second
  operation's held fault or a fault in Stop, is recorded as an event and changes nothing else: the
  root fault stays (specification 34 STATE-08). Of several faults of operations that one quiescing
  holds, the first raised is the program's.
- **A misuse** (NX-25) is the runtime error `LibraryMisuse` with the three numbers of its detail, and
  the stable code `runtime_library_misuse`: `library code misused <function>: argument <n> is <value>`,
  or `library code called <function>, which its part may not call` for argument 0. The function is
  named as in `LibApi`; one of a system family by its two numbers, `<id>.<place>`. A `ModuleInternal`
  that compiled code of the project raises stays an invalid execution state (Appendix A).
- **The report:** the runtime's fault record keeps, as the fault's site, the family, the part and
  the instance in place of a statement and its POU (specification 34 MEM-05). Specification 11's
  fault entry names them as `"library"`, `"family"` and `"part"` (`exchange`, `operation` or
  `lifecycle`), and for a fault that concerns an instance `"block"`, its kind's type,
  and `"instance"`, its path. The image's family and instance tables name them, which a release
  image keeps too; as for a statement's fault, the fault of an image that a restart or an online
  change has replaced names no place.
- **The trace:** a cycle that a library fault ended records it with its site, 1 the exchange or 2 the
  operation, and the family and the instance by their numbers in the tables that the trace keeps
  (specification 48 Appendix C, format version 2); the watchdog's fault of an operation (NX-33) with
  code 0, a fault from outside the program, and the instance `0xFFFF_FFFF`. A replay raises it at that cycle's exchange point
  without running library code (specification 48 RU-60; specification 52 RC-50). A fault of the
  lifecycle is reported at its stop, restart or change, and the trace records no cycle for it.

**NX-33. Time and stacks.**
- **The scan thread:** the exchange runs inside the cycle, under its watchdog (specification 11
  §6.6), and the lifecycle and the exchange's renumbering call (NX-26) on the same thread outside
  the cycles. For each such call the thread publishes a deadline, the call's start plus the
  watchdog's timeout, and withdraws it when the call returns, as for a cycle; a debugger's hold does
  not suspend it. A call that does not return is that thread's hang, which specification 11's hosted
  hang supervision detects and handles, its `hang_action` included. Such a call that returns after
  its deadline, before the supervisor declares the thread hung, is a watchdog fault of its part
  (NX-32), after a fault of its own. One that returns after that declaration keeps the supervisor's
  fault, and the configured watchdog action applies (specification 11); a Stop that had begun is
  completed, without rollback: at a restart the action applies to the program that has started
  again, and the action `restart` is that restart. The log names this fault once, with the part. An
  online change that was being prepared is refused; when the resource had faulted before it, nothing
  else follows, since its outputs are as that fault's action left them. A late call while an online
  change is prepared refuses it (NX-29).
- **The communication worker:** it publishes a deadline for each call it makes, the call's start plus
  the watchdog's timeout; a debugger's hold does not suspend it, since the operations run through the
  hold. A call that runs when the watchdog is enabled has the timeout from then on, and one that runs
  when it is disabled has no deadline any more. The same supervisor checks it as it checks the
  cycle's, also while the resource waits faulted: a call still running one check
  interval after its deadline is hung. The resource is then Faulted with `WatchdogTimeout`, whose
  detail names the library, the family and the part that did not return, and `hang_action` applies.
  The declaration ends every wait for that call: a quiescing stops waiting (NX-27), an online change
  that waits for it is refused, a restart that waits for it is abandoned with the program installed
  and Faulted, and a stop goes on. When the abandoned restart was one of a running program, or an
  automatic one, the watchdog's action applies to the outputs, whatever fault the restart was to
  recover from; its action `restart` drives the safe outputs, since no restart follows
  (specification 11 §6.6). From then on the kernel never reads, copies, converts, zeroes or
  frees what the call can still reach, its family's state block and staging queue and the handles
  that the family owns, and it keeps the module, the context and the resources that the call can
  still use. The supervisor latches the condition apart from any cycle's deadline: no output image is
  committed (a scan that runs then ends where it checks its output-commit deadline, before its values
  reach a link, and at the latest before its first driver)
  and no automatic restart runs, and the scan thread applies the fault's output policy
  (specification 11 §6.6) at its first chance, without waiting for its next cycle, also when no
  quiescing waits and while the debugger
  holds the program. A later return of the call clears nothing. The worker serves every family, so
  no operation runs again in that runtime process: with `hang_action` `fault`, the requests that
  would run library code again (`start`, `restart`, an online change) are rejected with the stable
  error that names the call, as specification 11 rejects those that need a hung scan thread, and a
  `stop` calls the Stop of every other family and closes only their handles. A call that returns
  after its deadline before the supervisor declares it hung is the watchdog's fault of the
  operation: the program's fault, held as NX-32 says. With the watchdog disabled there is no supervisor, and a hang
  is not detected (specification 11).
- **A chip** runs the operations in its loop, whose hardware watchdog resets it when a
  pass does not return (specification 34 TIME-04).
- **Budgets:** each part declares the longest that one call may take, which the build checks as it
  checks a Rust POU's budget (specification 48 RU-46 and RU-47).
- **Stacks:** the build computes the stack bound of each family's exchange and lifecycle, and of its
  operation, as §8.5 computes a task's, and writes them in its record (NX-23). The
  kernel refuses an image whose exchange or lifecycle bound exceeds the stack of the thread that runs
  the cycle, or whose operation bound exceeds the communication worker's (on a chip,
  the main stack: specification 34 MEM-03), naming both numbers. A chip and a WebAssembly host run
  the operations through a debugger's hold (NX-27), and then on top of the held program: there the
  kernel also refuses a debug image whose program's bound and largest operation bound exceed the
  stack together. It checks the end of the stack after every call, as after a program's (§8.5).

**NX-34. The checks.** Step 5 of §10.2 also checks:
- **The tables:** `FAMILIES`, `KINDS` and `INSTANCES` are present together or absent together. With
  them, each family has exactly one entry of each of the kinds 10, 11 and 12 with its index, no other
  entry has one of these kinds, and no task names one. No entry has kind 13 (NX-31), and without the
  tables none has one of the kinds 10 to 12.
- **Each family:** its library's name and its own name are strings of the pool that are not empty,
  and no other family has the same two; its alignment is 1, 2, 4 or 8; its field kept for the diagnosis is 0; the
  oldest version that it
  converts from is below its own, or `0xFFFF_FFFF`; its largest record is 1 to `0x0FFF_FFFF` bytes, and its
  queue holds at least that record rounded up to 8, and 8 bytes more; the ranges of its kinds and its
  instances follow the previous family's, from the first record of their tables to the last,
  without a gap.
- **Each kind:** its family is the one whose range holds it; its type is a function block type of
  `TYPES` that no other kind has and that derives from no other kind's type, and has at least 1
  byte, so that no two instances lie at one place; its reserved bytes are 0.
- **Each instance:** its family is the one whose range holds it; its kind is below the family's
  number of kinds; its path is a string of the pool that is not empty; its type is its kind's type or
  one derived from it; its area is 4, 5 or 6, and its offset plus the size of its type lies inside
  that area; its reserved bytes are 0.
- **Each instance's place:** its variable is a program instance's own variable or a global. Its path
  is that variable's name and then at most 32 steps, `.` and a member's name or `[i,j]` and an
  element's indices in decimal, which lead through `TYPES` to the record's area, offset and type; the
  compiler's own members (`__BASE`, `__CLASS`) and a property's alias are no steps, and of two members
  with one name the step is the one whose bytes hold the instance. This check reads the types on the
  path and no other value of the program, so its work grows with the tables and not with the
  program's arrays (specification 34 LOAD-04).
- **Their order:** an instance comes after the one before it in its family in NX-24's order, and when
  one program instance, or the globals, hold both in one area, at or after its last byte. So no
  variable has one listed twice or inside another. That two variables share no bytes, and that no
  instance is left out, is the build's part: the kernel does not serve a block that is not listed,
  and nothing else depends on it.
- **The sizes:** the library area's bytes, computed as NX-23 says, fit in 32 bits.

Step 6 counts the library area in the memory figure (§10.4).

## 9. Determinism and numerics

**NX-12.** For the same image, inputs and logical times, every device computes the same bytes. The
rules that make this hold:

- Integers: two's complement, checked as §6.5, identical on every CPU.
- `REAL` and `LREAL`: IEEE 754 binary32 and binary64, round to nearest even, no fused
  multiply-add contraction (Rust emits none without explicit `mul_add`, which the generator never
  emits), no fast-math (Rust has none). Hardware floating point on the U5A9 (single) and on
  computers (SSE2, NEON, VFPv3) and the software floating point of compiler-builtins on the C6
  and for `LREAL` on the U5A9 are all IEEE-correct for `+ - * / SQRT` and conversions, so
  results agree.
- Transcendental functions (`SIN`, `COS`, `EXP`, `LN`, `LOG`, `**`, `ATAN`, …): the `libm` crate's
  pure-Rust implementations in the program library on every target, never the operating system's.
  A device's results are therefore the same bits as the computer's and the simulator's.
- `-C target-feature` is fixed per target (§4.5): on x86-64 SSE2 only and no x87; on the C6 no
  floating-point extension; on the U5A9 `+fp-armv8d16sp` for `REAL` only; on ARMv7 nothing added
  to the target's own features, whose code is VFPv3 with its 32 double-precision registers and no
  NEON instruction (§4.4): the VFP's arithmetic keeps subnormal numbers, as Linux starts a program
  with its flush-to-zero off, where NEON's would flush them to zero.
- Conversions between real and integer types and between times: the library's one implementation.
- The conformance corpus (§14.2) is run on every target and its outputs compared byte for byte.

## 10. Loading, installation and the program store

### 10.1 Container and slots

The program store, its two slots, the install steps, the commit point, the boot selection and
"never write the running program's slot" are specification 34 §5.1 unchanged. The container keeps
its version `TRSTA002` and holds the image as entry kind 3 (kind 1 is STBC, kind 2 the deployment
record), at the first multiple of 64 bytes after the 60-byte header, zeros between, so that an image
read where it lies keeps the alignment of its sections (§5.3). The program's kind is in the header
under its CRC, so the store and the tools know it without the record; a new magic would have made a
runtime that does not run images take the newest container for no container at all and boot an
older program in its place, where the kind makes it refuse the newest one with its reason.

The image's deployment record (specification 34 §5.1.1) comes from the image's own tables
(`DeploymentRecord::for_image`): the image's SHA-256 and length, the version 44.1, which no STBC
decoder reads and which names a compiled image; a retain-schema identity over the retained
variables' canonical names and types in the retain map's order; the image's process image and tasks;
`cooperative-resource-v1`, numeric contract 1, no timing evidence, and the platform wall clock
when the header says that the program reads it (§5.2, flags bit 1), else no capability; no
preparation limit and no import; and the crates of its crate table (§5.12) in their order, none for
an image without one. The build fills its configuration section from `runtime.toml` and `io.toml`
as for STBC and writes it as `build/deployment-record.<triple>.bin`. Admission refuses a container
whose kind and record disagree as a record of another program (`ProgramMismatch`); a device whose
descriptor does not name 44.1 refuses an image ("the device does not run compiled program images"),
and a device that runs images only refuses STBC with its version. `cargo xtask portability
pack-project` packs a program that starts with `TRSTI001` as an image.

### 10.2 Checks at install and at boot

Before an image runs, on every device, in this order, and the first failure names its reason:

1. The container (specification 34 §5.1) and the record (§5.1.1).
2. The image header: magic, CRC, length inside the slot, format version 6 (`image format version
   <n>, this runtime reads 6: rebuild the project`), target id equal to the
   device's, kernel interface version equal to the kernel's (`kernel interface <n> required, this
   runtime has <m>: rebuild the project`), program library hash known to this kernel: the hash of
   the program library of the kernel's own release for the device's CPU, so that a program is
   rebuilt with the bundle of the release that runs it (`the program was built with another
   program library (<image's hash>), this runtime has trust-plc-lib <version> (<its hash>):
   rebuild the project with this release's toolchain`).
3. The section table: each required section present, no overlap, all inside the image, 8-byte
   alignment, `SIGN` last.
4. The signature (§5.11) against the device's trusted keys.
5. Every offset in every table inside its section or area; every entry offset inside `CODE`; every
   type as §5.8 has it, an array's bounds among them, each lower bound at most its upper bound and at
   most `i64::MAX` below it, as an open array's sentinel is (`image TYPES record <n>: array bounds out
   of order or too wide`); every symbol's offset + size inside its area; every task's programs existing; every I/O binding inside
   its process image, its byte and width inside the input, output or marker area the area table
   sizes (`I/O binding <n> lies outside its process image`); every retain record inside `R`; every
   crate's name and version a string of the pool that is not empty, its source 1, 2 or 3, the last
   12 bytes of a git crate's checksum and the whole checksum of a path crate zero, and the crates in
   their order, each once (§5.12); every Rust POU's name a string of the pool that is not empty, its
   reserved word 0 and its budget above 0 (§5.13); every service's name a string of the pool that
   is not empty and differs from every other's without case, its reserved word 0, its path list
   inside the section, at least one path, each a string of the pool that names one elementary
   value that is no constant (§5.14). The
   process image is the device's to bound: the image's deployment record requests the bytes of its
   three process images as its `max_process_image_bytes`, which step 1 compares with the device's
   maximum. With library code, this step also checks §8.11's tables (NX-34). On every image, with
   library code or not, it checks:
    - the needs (§5.15): an absent `NEEDS` is an empty list, and one that is present but empty,
      longer than its records, or present without `FAMILIES`, is refused; each record's name is a
      string of the pool that names a system family of specification 34 Appendix H.3, its version is
      above 0, and the records are in their order, each once; the device implements each, at that
      version or a later one (`the program needs <name> version <n>, this runtime implements version
      <m>`, or `the program needs <name>, which this runtime does not implement`); and a deployment
      record that comes with the image lists exactly these names and versions in its section 11, one
      of version 1 to 4 none (specification 34 §5.1.1; `the deployment record lists other needs than
      the program image`);
    - the wall clock: when the header's flag bit 1 is set, the device supplies the wall clock
      (`wall_clock`; `the program reads the wall clock, which this runtime does not have`), and a
      deployment record that comes with the image requires it exactly when the flag is set (its
      Contracts' bit 0, specification 34 §5.1.1; `the deployment record and the program image disagree
      about the wall clock`), so that a path that admits an image without its record, such as an online
      change, refuses a program that reads the clock on a device without one.
6. The memory figure (§10.4), with the library area (§8.11), against the device's program memory, and the stack bound (§8.5)
   against the task stack, with library code each family's two bounds (NX-33) too: a computer's
   communication worker has a stack as large as the scan thread's, and a chip and a WebAssembly host
   run the operations on the stack of the cycle (NX-27), for a debug image also on that of a program
   that a debugger holds, so that there the program's bound and the largest operation bound fit
   together. The refusals are `insufficient stack: the
   program needs <n> bytes, the task stack has <m>`, `insufficient stack: the program's library
   code needs <n> bytes, the task stack has <m>` and `insufficient stack: the program and its
   library's operations, which run on while a debugger holds it, need <n> bytes together, the task
   stack has <m>`.
7. For an install while a program is held: the retained-value check of specification 34 §11.2
   (decision G13), which now compares the new image's retain map with the checkpoint's keys and
   types by name, without building the program.

The checks read the image where it lies and allocate nothing beyond a few records; on the C6 they
take the mapped slot. An image that passes is "admitted"; nothing of it is copied to RAM except
`INIT` into the areas at start and, on a device that runs its module from RAM, the module (§10.3).
The program store's check of an install runs steps 2 to 7 in this order, against the device's
descriptor (`DeviceDescriptor::native`) and its trusted keys. A path that reads an image before it
admits it refuses one that it cannot read with the reason of steps 2 and 3, the header's first: a
start, which compares the resource that the program declares with the computer's (specification 10
§4.7), and the deployment through the web interface, which reads the program's variables for the HMI
(specification 39 §16.4 item 6).

### 10.3 Mapping the code

The kernel runs `CODE` where the image lies when the platform's flash is executable memory without
a cache that the program shares (the U5A9's internal flash), and otherwise copies `CODE` and
`RODATA` into memory it executes: computers into an anonymous mapping made executable after the copy
(`mmap`/`VirtualAlloc`; the simulator the same), the C6 into its program code region. On an ARM
computer the kernel makes the copy the instructions the CPU fetches before any of it runs, because an
ARM CPU's instruction cache does not see what was written through its data cache: Apple's
`sys_icache_invalidate` on macOS; on 64-bit ARM Linux the architecture's clean of each data cache
line and invalidation of each instruction cache line by address; and on 32-bit ARM Linux, whose
CPU runs those instructions for the operating system only, Linux's system call `cacheflush` over
the copy. Without it a module mapped where another
ran can run the other's instructions. A failed `cacheflush` fails the module's load with Linux's
error, as a failed mapping does.
The releases' macOS tools are not notarized; a notarized build would map with `MAP_JIT` under the
`allow-jit` entitlement. The copy's placement keeps
`RODATA` at its fixed distance after `CODE` (§5.3). Position independence makes any placement
correct.

The C6 executes its external flash through a 32 KiB cache that the firmware shares, which cannot
hold a scan's code next to the firmware's: run in place through the image window, the reference
workload's control task took 0.243 ms on average and 1.05 ms at worst; copied into RAM, 0.063 ms and
0.178 ms over an hour at 1x (22 October 2026, ESP32-C6-DevKitC-1). The C6 therefore runs a module
from its program region: 112 KiB of RAM (`PROGRAM_CODE_BYTES`), the linker section `.trust_code`
between the firmware's static data and its main stack, where neither of esp-hal's no-execute ranges
reaches. The firmware gives the region to its heap as the heap's program region, which holds the
blocks of programs and nothing else: a block asked with the module alignment (64 bytes), a module
copied in, at the top of the region, and every block that the transfer asks as a program's, an
upload's image, part or container header, whatever its size, at the bottom, each on a 64-byte
boundary; every other block, however large,
such as a recording's (specification 48 RU-59), comes from the heap's data regions, which the
heap's used and free bytes count (specification 34 MEM-12). The installed program's
module is copied into a block there, followed by `fence.i`; a module the region has no room for runs
where it lies in the mapped slot, slower, and is not refused. An online change's image, which the
transfer uploads into a block at the bottom, runs its module where it lies, beside the running
program's (§12.3). The 112 KiB hold the reference workload's installed module (43,810 bytes) and its
changed release image (67,848 bytes) at once; a changed image the region has no room for, such as
the debug image (90,200 bytes) beside the running module, is held in the heap's data regions and its
module copied into the region beside the running one, so its change needs that much heap. The
region's placement keeps two images alternating between the bottom and above the image that runs.
The region was 192 KiB from 0.16 until 0.28, when the Wi-Fi radio's driver took 80 KiB of it for the
code and data it keeps in RAM (specification 34 PORT-06, D.2); before 0.16 it was 128 KiB beside a
data heap in which the largest block a running C6 had for an upload was about 74 KB (C6 bench, 24
October 2026), so the debug image could not be changed online and no change could follow a change. The region and the heap's data
regions share the RAM the interpreter's firmware gave to its RAM code: the firmware keeps its own
RAM code list (`ld/rwtext_hook.x`: the kernel's scan path and the loop around it, 42,668 bytes on
25 October 2026 instead of the interpreter's 105 KB; building a program and its cold and warm
restarts, `native::start`, run once per install or restart and stay in flash), its main heap takes
64 KiB more, and an install while the resource is stopped is written into the program store as it
arrives (specification 34 §5.1). The main stack keeps its 78 KiB window plus 4 KiB (specification
34 D.2): the stack region was 91,536 bytes on 25 October 2026.

### 10.4 The memory figure

The build computes what the program needs in RAM, replacing the device-side figure of specification
34 MEM-12 (C1-21): the areas' lengths (§5.5), the stack bound (§8.5), the kernel's per-program
bookkeeping, and the retain capture buffer. The bookkeeping is 64 bytes per task, a breakpoint bit
per statement, an 8-byte slot of the hierarchical image per binding at a hierarchical address (§5.6;
bindings at one address share a slot, which the figure counts for each) and 256 bytes for the
program's own record; the cycle's copies of the process images, the last scan's inputs, outputs and
markers with its hierarchical image and the outputs the drivers last took (specification 10 §4.7);
and, for a debug image, the debugger's line table (§13.1), 28 bytes per statement and, per file, a
label of 24 bytes and the label's text with 16 bytes beside it. The program's Live Values and the
services a device keeps for it take the device's reserve beside the memory for programs
(specification 34 D.2), not the figure. The retain capture buffer is twice the largest checkpoint
payload of the retain map (§11), the payload a capture fills and the one a save leaves it
(specification 34 MEM-09), computed by the kernel's own bound from the image's tables. The figure
carries with them the bytes of one call level of a recursion (§8.5), which its total does not count:
the depth the kernel gives an activation spends the task stack beyond the bound, not the memory for
programs. It is written to `MEMFIG` and `build.json` (`call_level`), shown by the tools before
deploy, and checked by the device against the program memory it measures at boot (specification 34
Appendix D.2 and D.5 define that measurement; it changes only by no longer subtracting a prepared
program). `status` and `capabilities` report it as today, in the parts they have: the areas, the
library area among them, as the persistent block, the stack bound as the activation stack, the
bookkeeping as the engine and no program bytes. A module the device copies into RAM (§10.3) takes
the device's program code region, not the memory it has for programs, so the figure does not hold
it. With library code, a program needs the library area beside the figure (§8.11, NX-23): each
family's state block, its staging queue and the kernel's records of it. `MEMFIG` keeps its fields:
the device adds the area, whose size `FAMILIES` gives, to the total before it compares, and
`build.json` gives it as `library_area`.

### 10.5 Hardware protection (milestone M5)

On the C6 the kernel programs the RISC-V PMP and on the U5A9 the MPU so that, while a module runs,
the CPU can write only the areas and the task's stack, read the image and the areas, and execute
only `CODE`. A violation is the fault `MemoryProtection` and ends the scan; the kernel keeps running.
On computers the task stack has guard pages. Until M5 the checks of §6.5 and §8.5 alone hold.

## 11. Retain

Specification 11 §6.7 and 34 §10 hold: the checkpoint format (STRN v3), its keys, the save
triggers (periodic, stop, due), the checkpoint log in flash with its two slots, RETAIN-01 to
RETAIN-05. A compiled program and the interpreter write the same payload for the same values, byte
for byte, and each restores the other's checkpoint. What changes is how the kernel reaches the
values:

- **Capture.** The capture visits the retain map in its order and writes each variable from its
  area through the type table (§5.8): a scalar as its tag and its bytes, a `STRING` as its
  UTF-8 bytes, a `WSTRING` converted to UTF-8, an enumeration by its type and value names, an array
  with its bounds, a structure with its type and member names, the bytes the codec writes for the
  same value held as a value, without building it, so that a capture into the reserved payload
  allocates nothing (specification 34 MEM-04). A variable whose type holds a function block
  instance, an interface, a reference or a pointer is left out, as the interpreter leaves out a
  value that holds an instance or a reference. The capture runs at the output sample of a scan in
  which a save is due, after the loop's observers; a capture that fails, a non-finite `REAL` for
  example, fails that scan before the outputs are driven. A stop captures and completes the
  checkpoint before the resource reports Stopped.
- **Restore.** The checkpoint is applied by name, without regard to case: each entry's bytes are
  worked out from its variable's present bytes and checked against its type before any area changes,
  with the
  migration rules of specification 11 §6.7: a number widened within its family (signed, unsigned,
  bit string), a `REAL` to an `LREAL`, a text cut to its capacity without splitting a character, an
  enumeration of the same type, value and value name rebuilt with the declared spelling, an array of
  the same bounds element by element, a structure member by member, where a member the saved value
  lacks takes its starting value from `INIT` and a member the type lacks is dropped; a subrange
  value outside its bounds is refused with its numbers. Each converted value is reported as
  `retain_migration_applied`, a key the image does not declare as `retain_orphan_dropped`; a key
  that names a variable declared without `RETAIN`, of a program or of an instance, leaves it alone
  and is not reported, as the interpreter does; the kernel finds such a variable by the key's path
  through the symbol and type tables. A retained variable the checkpoint does not name keeps the value it holds,
  which after a power-on is its starting value. One refused value refuses the whole checkpoint and
  changes nothing (RETAIN-02).
- **Install.** The check of an install (specification 34 §11.2, decision G13) restores the newest
  checkpoint into a fresh start of the new image in the same way, before anything is written, and
  refuses the install with the restore's reason.

A retained variable of a function block or class instance (specification 11 §6.7, IEC §6.5.6.1 and
§6.5.6.2) is laid with its instance and has its record in the retain map, which names its area, under
the key `@global-instance/<holder>/<member path>` or `@program-instance/<program>/<holder>/<member
path>`; the capture, the restore and the warm restart treat it as any other retained variable. An
instance declared `RETAIN` keeps its whole tree, its nested instances that are not qualified
included, but not the variables and nested instances its types declare `NON_RETAIN`
(`docs/IEC_DECISIONS.md`, 2026-10-23). A variable that is not kept takes its starting memory at a
warm restart, which holds the value an instance's initial value gives it, so a warm restart
initializes it as IEC §6.5.6.2 orders.

The checkpoint's identity is the record's (specification 34 §5.1): the image's SHA-256 and its
retain-schema identity (§10.1).

## 12. Online change

### 12.1 Behaviour

Specification 34 §11.3 holds in full: the request (`bytecode.reload` keeps its name until the
protocol's next version renames it `program.change`), the boundary, the one reply in flight, the
five-second withdrawal on a chip, the lines, the settings, the events, the generation, the
debugger; and above all: every variable the new program declares at the same place and by the
same name keeps its value, retained or not, instances and timers included; a changed declaration
keeps what fits; references name the same variable or become `NULL`; a change never fails because
of a value; the outputs never change at the boundary (decisions OC-1, OC-2). A running runtime keeps
the conversion rules it started with (specification 07 §2.10): a change to an image built with other
rules (§5.2, bit 2) is refused before the new program starts, naming both rules, and the running
program goes on.

### 12.2 The copy plan, worked out by the device

**NX-13.** The device works out what an online change carries from the two images it holds at the
change: the running program's, where it lies (§10.2), and the new one, where its upload lies
(specification 34 §11.3). Both name every variable with its type (§5.7, §5.8), so nothing else is
needed: `bytecode.reload` carries the new image as it carries an STBC program (`bytes` or
`transfer`), and no tool keeps a copy of what a device runs. A plan worked out on the device
cannot be worked out against another program than the one that runs, and the one implementation in
the kernel crate (`native::change`) serves every device. (0.1 to 0.14 had the build work the plan
out against the image the tools last deployed and send it with the image; 0.15 drops that.)

The rules are those of specification 11 §6.7.1, applied to the areas:

- **The process images** (`%I`, `%Q`, `%M`, areas 1 to 3) are carried by address: the bytes both
  programs have, at the same offsets (specification 34 §11.3). A located variable is not carried
  with them: it lies in its own area, and an I/O binding ties it to its address (§5.6), so it is
  carried by its name as the next item says, and one the running program does not name starts at
  its initial value and is reported as new. The scan then loads the variables bound to `%I` and
  `%M` from their images and writes those bound to `%Q` and `%M` into theirs (specification 11
  §6.4), and the change publishes each variable located at `%M` into the marker image before the
  first scan (specification 11 §6.7.1), so the variable, not the carried image, decides a marker.
- **The drivers' images** of the inputs and the outputs get no shorter: they keep the bytes that the
  running program's have past the end of the new program's. A driver of `io.toml` and a line of a chip
  that is configured for such a byte so goes on, and an output that the new program no longer has keeps
  its level there, as it does within the bytes that both programs have, until a safe state names it
  (specification 11 §6.6), a tool writes or forces its address (§13.3), or the program is started
  anew. (Until 23 December 2026, checklist G891, the
  images were as long as the new program's: a change that removed the last input or output of a project
  with GPIO, EtherCAT or a chip's lines faulted at its first scan, and a safe state switched such an
  output off without naming it.)
- **The variables** are carried by name, names compared without regard to case: each global of the
  new program (a symbol without a parent in the globals or retain area) from the running program's
  global of the same name, and each variable of a program instance (a symbol whose parent is a
  program root, §5.7) from the running program's variable of the same name, the program instances
  matched by their names. A variable that moved between the globals or instance area and the retain
  area (`RETAIN` added or removed) is carried from where it lay to where it lies.
- **By type**, recursively, the types read from each image's type table (§5.8):
  - an elementary value (a number, a bit string, a time or a date, a character, an enumeration or a
    subrange) of the same type is copied; of a changed type it is kept when the new type holds it:
    the value converted to the new type and back comes out unchanged, a subrange holds it within its
    bounds, an enumeration has a value of the same name;
  - a text is kept when the new capacity holds it; it is never cut;
  - a structure keeps its members by name; a structure whose members overlap (`STRUCT OVERLAP`) and
    a union are kept only when their layout is the same in both programs;
  - an array keeps the elements at the indices both arrays have, each by these rules;
  - a function block or class instance keeps its members by name and its base's through `__BASE`;
    its class id (`__CLASS`) is always the new program's, which may number its classes otherwise; a
    library block's own state (its other `__` members, such as a timer's start) is kept only into an
    instance of the same function block; an in-out member is not carried, since every call binds it
    again, and neither is a constant;
  - a reference, a pointer or an interface value names the same variable or instance in the new
    program when the new program has it with the type the reference names (an element of an array
    at the same index, a character of a text at the same index when the new text has it), and is
    `NULL` otherwise, as one to a call's own variable is (§7.3), since no call runs at the change. A
    pointer whose object is an array (§7.3), and whose target is the array's
    element type, names the element at the same indices in the new program's array and reaches the
    whole of the new array, from its first element to its last, so that an array that grew or lost
    elements gives it more or fewer of them on either side of its target; one whose object is more
    than its target otherwise is `NULL`, among them a `POINTER TO BYTE` that holds the address of an
    array of another element type or of a structure (specification 02 §4.4), which names no element
    or variable of the new program, as is a pointer to an integer or a bit string that holds the
    address of a value of another type.
- **Anything else** keeps the new program's starting value: a new variable, a value the new type
  does not hold.

The variables that do not go on with the running value as it was are recorded as the
`online_change_value` events of specification 11 §6.7.1 (a new variable, a converted value, a value
not kept, a reference made `NULL`), at most 32 and then their count, with the variable's path as the
interpreter names it (`Plant.motor.speed`, `Plant.table[3]`). A value whose type is the same in both
programs is copied as bytes, without building a value; only a changed elementary value is read and
written through the type tables.

### 12.3 Applying the change

A device writes no flash while a program runs (specification 34 §5.1: "an upload begun while the
resource runs is held in the heap"), so it holds an online change in memory (specification 34
§11.3). The new image therefore stays where its upload lies, in the device's memory, for as
long as the changed program runs, and a stop and a `restart`, or a reset, start the installed
program in its place. At the boundary the device:

1. admits the new image where its upload lies (§10.2, steps 2 to 6);
2. checks its memory (specification 34 UPDATE-06): the new program's memory figure, less its stack
   bound, which the two programs share, against the memory the running program leaves free, with the
   texts of specification 34 §11.3; on the C6 a module that is neither in the program region nor
   copied into it is refused with `insufficient memory: the program memory of <m> bytes has no room
   for the change's module of <n> bytes beside the running program's`, because the C6 executes no
   other memory;
3. builds the new program: its areas with `INIT`, its bindings checked against the running
   program's lines and its safe state, as specification 34 §11.3 checks a candidate; its calls'
   variables go on from the running program's next number (§7.3);
4. places the new module where the CPU runs it; carries its library code's state and lets the running program's library
    code prepare the end of what the new program does not continue (§8.11, NX-29),
    which can still refuse the change; then starts the new program and
    carries the running program's values into its areas (§12.2). An image without change entries (kinds 6 to 9: built
    under the IEC profile, or one whose types declare no `FB_init`, `FB_exit`, `FB_reinit` or
    after-init method) runs its cold-init entry (§6.7), then the carry. An image with them (the
    CODESYS profiles, specification 10 §4.8) follows the instances the change copies:
    - the kernel sorts each top-level variable that has a change entry in either image: copied when
      both programs declare it and its type's layout differs, compared through the two type tables as
      the carry compares types (§12.2); dropped or added when one program declares it; otherwise
      nothing is called for it;
    - it runs the running program's change-exit entries (kind 6) of the copied and the dropped
      variables, in the order of its entry table (the reverse of `FB_init`'s); then the new
      program's change-start entry (kind 9: the cold-init entry's reference initializers, without its
      `FB_init` calls) and its change-init entries (kind 7) of the copied and the added variables, in
      the order of its entry table; then the carry; then its change-reinit entries (kind 8) of the
      copied variables;
    - these calls run once the new module is placed and every check before them has passed. A
      fault in one of them is recorded as an event of the new program while the change goes on
      (specification 10 §4.8).

    Where addresses of the new program overlap (§7.7), the kernel settles its starting values, those of
    variables without an initial value and then those with one, before the first of these entries runs,
    and the carried values, in the order of `IOBIND`, once the carry is done and before a change-reinit
    entry reads one. So a carried value counts over a starting value, and of two carried values the one
    whose variable the new program declares last.

    The new program then publishes its variables located at `%M` into its marker image
    (specification 11 §6.7). A binding that cannot hold its value, such as a `TIME` that does not
    fit in unsigned whole milliseconds, refuses the change with the publication's error.

    A change that is refused after the running program's change-exit entries ran, by that error or by
    the fault of a cold-init entry, undoes what they wrote: the running program has the variables and
    the process images from before the change, and goes on. Such a refusal can follow only when the
    new program has a `TIME` at a `%M` address or an image without change entries. A device without
    the memory for the copy that undoes them refuses such a change before the first entry runs, with
    `the device has no memory left to undo the FB_exit calls if the online change is refused; download
    the program instead`.

    A computer maps the new module
    beside the running one. The C6 runs it where it lies in the image, which the transfer uploaded
    into the program region (§10.3), beside the running module, or copies it into a block there when
    the upload lay in the heap's data regions; a refusal drops the new program and the running
    program goes on as it was (UPDATE-01);

5. continues the running program's task schedule in the new program's tasks of the same names
   (decision OC-2), swaps the programs, hands the new one the lines and the checkpoint store
   (specification 34 §11.3), and retires the running program with its areas, once the kernel has published what that
   library code staged, closed the handles of what the new program does not continue and the
   shared handles that renumbering staged, and passed the remaining handles to their new owners
   (§8.11, NX-29); an image that an
   earlier change brought into the program region is freed with it.

The scan that follows runs the new program with the running program's values (specification 34
0.46, 0.49). The installation generation of specification 34 UPDATE-04 advances, so that Live
Values' instance identities and the debugger's handles of the running program are stale; the
references inside the program are repointed by §12.2 and keep generation 1 (§7.3).

On the ESP32-C6 the program region holds the changed program's image for as long as it runs, so a
change of a changed program needs room for both images at once; the region's 112 KiB hold the
reference workload's running module and its changed release image, and a changed image beyond the
region's room is held in the heap with its module copied into the region (§10.3).

## 13. Debugging and monitoring

### 13.1 Source positions

Specification 13 holds. Its resolver reads the statement table (§5.9) instead of `LINE_TABLE`; its
answers are the same for the same program, and the parity tests of specification 13 keep proving it.

### 13.2 Breakpoints, pause and stepping

Each statement begins with the generated hook:

```rust
cx.stmt = 1234;
if cx.breakpoints[1234 / 8] & (1 << (1234 % 8)) != 0 { stop!(cx, 1234); }
```

Two loads and a branch when no breakpoint is set. The kernel sets a statement's bit for a
breakpoint, for a step (the bits of every statement that may follow, cleared after the stop) and for
a pause (every bit); conditions, hit counts and logpoints are evaluated by the kernel in `api.stop`
as today. `api.stop` runs the hold of specification 34 STATE-07 and 11 §6.9 (serving the link,
applying writes at the safe point, the production-mode hold rules) and returns.

**Release images** (the owner, 23 October 2026, "make sure its professional and that we dont take
short cuts"). The project setting `[build] debug` in the project's `trust-lsp.toml` (specification
14), `true` when it is absent, chooses the image that `trust-runtime build`, `bench project` and
`trust-dev test` compile, so a project's
tests run the kind of image it deploys, as CODESYS's and TwinCAT's debug and release builds do; the
conformance suite's cases are debug images. With `debug = false` the generator emits no statement
hook: no statement records its number in `cx.stmt`, and none counts against the budget, which the
passes through loops still take (NX-10). The image is a release image and says so in bit 0 of its
header flags (§5.2), and the build's report says `"debug": false`. A release image is not
debuggable: a request that needs the hooks (a breakpoint, a step, a pause at a statement, the
statement position of a fault) is refused with `the program was built without debug hooks ([build]
debug = false)` from milestone M3, which brings the debugger of compiled programs; its scan, its
values, Live Values, online change and every other service are those of a debug image. The hooks are
about half of a scan's time and more than half of its code: the pasteurizer's control task takes 221
to 231 ns per activation with them and 150 ns without, and its code is 47,504 bytes with them and
21,184 without (x86-64, 23 October 2026, §14.3).

**The debugger of compiled programs** (milestone M3). It is specification 13's debugger, whose
decisions (when a pause, a step or a breakpoint stops, when a hold ends) are the shared ones the
interpreter's device loop takes (`RunControl`), and whose control requests (`breakpoints.set`,
`pause`, `resume`, `step_in`, `step_over`, `step_out`, `debug.state`, `debug.stops`, `debug.stack`,
`debug.scopes`, `debug.variables`) a chip and a computer answer alike through the shared dispatcher
(specification 11 §6.13):

- In a debug image every POU links a `Frame` (§8.2) into `cx.frame` on entry and gives the
  caller's back on return, a fault's return too; a release image links one only for a call whose own
  variables something refers to (§7.3), for the module itself, as no kernel reads it there. A function's or a
  method's frame variables lie in one `#[repr(C)]` structure on the task stack, at the offsets
  their symbols name (§5.7), which the frame's `locals` points at.
- `breakpoints.set` names a file by its label and lines; a breakpoint takes the statements of that
  file whose first line is the line, by the statement table (§5.9), as specification 13's resolver
  takes them from `LINE_TABLE`. The kernel sets the bit of every statement a breakpoint takes, every
  bit for a pause or a step, and `armed` while any is set.
- `api.stop` gives the stop to the debugger with the statement's span and its call depth, the
  length of the frame chain, which a step compares with the depth it started at (into: any
  statement; over: no deeper; out: shallower). A stop that holds the scan runs the hold of
  specification 34 STATE-07 inside `api.stop`: the link is served, the platform's idle work runs,
  the watchdog is fed, and a `resume`, a step or a stop request ends it. The queued Live Values
  writes and forces (§13.3) are applied when the hold ends, before the statement runs, as at a cycle
  start. Those at addresses give their value to the variables bound there at once, an input's too, and
  the next scan samples an input's where it was written. Those of variables, and a debugger's write
  below, are shared with the variables at their address (§7.7) before the held statement runs. A write at
  an address gives those variables the bits that it writes, and each keeps its others, as the program left
  them. Before a write at a flat or hierarchical address changes anything, the checks of the sample
  (§5.6) apply to the value that every binding it reaches would have.
  A refusal reports the same error for that request alone and the held scan goes on.
- **A debugger's write at a hold** (`debug.set`, specification 11 §6.13.4; specification 13,
  "setVariable and setExpression"; the owner, 26 October 2026: "did you run a program, simulate and
  force values etc? did you test all workflows?"). While the debugger holds the scan, a write goes
  into the held scan at once, so that the statements after the stop see it and the next read shows
  it, as CODESYS and TwinCAT write a value at a breakpoint. It names the variable a listing showed,
  by the listing's handle and the name it showed (a global, a retained variable, a member of an
  instance, a member of a structure or an element of an array of values, and a local of any frame on
  the held call stack, its frame variables among them), or a path (§13.3) whose first name is looked
  up among the variables of the frame the request names before the program's names. The value is a
  literal of the variable's declared type (specification 11, "Runtime control I/O and variable
  mutation contract") written with the conversions of a Live Values write; a value the type refuses,
  a constant and an instance are refused, and the memory keeps its bytes. The hold writes through
  the stop it lends to the reads, whose areas and frames the kernel holds in cells: a device's loop
  serves the request on the held scan's own thread and writes at once; on a computer the control
  thread hands the write to the scan thread, wakes it on the condition variable it waits on in the
  hold, and the scan thread writes it, copies the held memory and call stack again for the reads,
  and wakes the control thread, which answers once the write was applied or refused. A force at a
  hold is written at once as well and then held as a Live Values force (§13.3), by the variable's
  path; a local of a frame has no path and is never forced. Between scans nothing is written: the
  request answers the variable's path and the value checked against its type, which the client
  queues with `set` or forces with `var.force` for the next cycle start.
- While the scan is held, `debug.stack` lists the frames innermost first, each named by its POU
  symbol and placed at the statement it stands at (the held statement for the innermost, the call
  for each caller); a frame's `Locals` are the variables of the instance it runs on, by its type's
  members, then its frame variables. `Globals`, `Retain`, `I/O` and `Instances` are read through the
  symbol table, an instance by the index of its symbol, which is its identity (Live Values'
  `instance:<id>`); an element of an array of instances is reached through its array. Between scans
  the reads answer from the program's memory as the last scan left it, with no call stack.
- Watch expressions, `debug.evaluate`, breakpoint conditions, hit conditions and logpoints are those
  of specification 11 §6.13.2, version 1 (S3c, 24 October 2026): the tool compiles them from the
  project's declarations and the runtime evaluates them, its names resolved through the symbol
  table in the held frame, its instance, the globals and the program instances, and an enumeration
  literal's number taken from the type table. A condition and a logpoint are evaluated at the stop
  of their statement, in the frame that runs it, and a logpoint's message reaches the client with
  the stops of `debug.stops`. `eval` reads one exact name through the symbol table.

### 13.3 Variables, Live Values, HMI and services

Every read or write of a variable by name, from the debugger, Live Values, the HMI, OPC UA, Modbus,
ADS, OpenOT and the control protocol, is a symbol-table lookup (one binary search in flash) and a
typed access to the area at the symbol's offset, converted at the boundary as MEM-12 says; a
structure or instance is browsed by the parent links. Writes and forces are queued and applied at
the safe points of specification 13 through `api.debug_write`. `debug.evaluate`, logpoint
expressions and conditions keep specification 13's tool-compiled form, which reads values through
the symbol table. Frame variables of a function or method are read from the task stack while the
task is held inside that function (the symbol's frame offset plus the frame's base, which the hook
records in `Cx` on entry to a function when hooks are on).

From milestone M1, `status` reports `execution_backend: "native"` for a compiled program, and
`io.list` and `io.read` answer from the image's process-image bindings: each binding's address as
the address parser makes it, its variable's elementary type (an alias's or subrange's base type, an
enumeration's integer) and its declared name.

Live Values writes and forces reach a compiled program through the symbol table, by the targets of
specification 11's runtime control I/O and variable mutation contract: `global:<path>` by the
global's or the qualified variable's symbol, as `Image::find_variable` resolves a name, and
otherwise as a path through the type table (`Main.Pumps[2].Speed`, `GVL.Table[1, 3]`): its first
name a global, a program instance or a program's variable, each further name a member of a
structure, a union, a function block, a class or a program instance (a derived block's inherited
members included), each index list an element of an array within its declared bounds, the names
compared without case; a constant (IEC §6.5.6, `CONSTANT`), a member or an element of one, and an
instance, which holds no value of its own, are refused with a plain reason. `retain:<label>` reaches
a variable by the retain map's key (§5.10), an instance's variable and an array's element too; and
`instance:<id>:<member>` by the member's symbol under the instance whose symbol's index is `id`, a
compiled program's instance identity, resolved in the generation the request names. The
queued variable writes are applied at the cycle start, before the program runs, in arrival order,
and then every active variable force; after the drivers read the inputs, before the program samples
them, the queued image writes, then every active variable force again, then the forces of the input
and marker images, so that a forced input holds over the physical one; then, once the runtime's
links have written what they received into the program (the MQTT tags, the ADS, OPC UA, S7 and
EtherNet/IP clients, the blocks of the Comm library, and library code at its exchange point,
§8.11 NX-26), every active variable force and the forces
of the input and marker images once more, so that the program reads a forced value and not the
link's; and after the scan, before the outputs reach the drivers and the snapshot, every active
variable force again, which writes a forced variable bound to an output out to that output as well,
its area and the output image the scan published, so that it reaches the output whatever the program
wrote to it during the scan, every leaf of it but a `TIME` that whole unsigned 32-bit milliseconds
cannot hold, whose output keeps what the scan published, while the input image keeps what the inputs
and their forces gave the scan; then the forces of the marker and output images, which hold over it
and so that a forced marker reads its forced value between scans (specification 10 §4.7, step 6;
specification 11 §6.9.2). All of these take the set of forces that held when the cycle started, or
when a hold ended in it, whatever is asked for meanwhile. A
write between scans or while the program runs does not reach the output image before a scan
publishes it. A variable that the program binds to an input or a marker address (§5.6;
IEC 61131-3 §6.5.5.3: the declared name and the address name one location) takes that address's
value when the sample copies it in. A write of such a variable, by Live Values, a protocol or the
HMI (`CompiledVariables`), therefore also writes its value where the sample reads it: the input
image the drivers fill, the marker area, or its slot of the hierarchical image, at every bound leaf
of it, such as each backing byte of a `STRUCT OVERLAP` member, and of a `BOOL` member that takes one
bit of its byte (§5.8) at that bit alone, so that the other bits of the address keep what the
variables bound there gave them (`NativeProgram::hold_bound`). A
forced variable bound to an input holds over the physical input and
over a one-shot write of its address, and a force of the address, applied after it, holds over it; a
written marker keeps its value; and a written input keeps it until a driver's next input read
replaces it, as an I/O update replaces a written input. A `TIME` bound in whole milliseconds to an input
or a marker that its address cannot hold is refused, after the scan as well, before any binding of
the written variable is written out, and each such `TIME` of it takes back its address's value, with the
bits that other variables at the address hold (§7.7). A write at a hold
reaches its variable for the rest of the held scan, which sampled its inputs before it stopped
(§13.2). A write of a variable, by a tool, a service or a link of the runtime, and a force of one, is shared
with the variables at its address as a statement's write is (§7.7), at each point of the scan above
where it is applied. Between two of these points a statement of the program that writes one of them
counts in the forced variable, as one that writes the forced variable itself does. A write at an output or a marker address, a queued write or a force, is the value of its
variables at once: it also gives every variable bound to a byte or to the bit that it writes the bits
that it wrote, through the binding's codec, while the variable keeps its others, and at an output the
program's output area there, so that the program and the
runtime's links read it, and each scan's publication carries it on, an output's to the drivers, until
the program writes the variable itself, as CODESYS writes the variable of an output. The value a request
carries is an IEC 61131-3 literal of the declared type of its target, through aliases and
subranges, or at a process-image address of the variable bound there, when the program resolves the
target as the request arrives (specification 11, "Runtime control I/O and variable mutation
contract"); otherwise, and for a text of the untyped grammar that the declared type refuses, an
integer is an untyped literal (specification 11, "An admitted integer is an untyped literal"): it
takes the declared integer or bit-string type of its variable, or at an address the type of the
variable bound there, else the bit string of the address's width, whose bits the image holds, and a
literal outside that type overflows. Each write then converts the value as the symbol's type does
(`NativeProgram::write_symbol`) and leaves the variable as it was when it is refused. A target the
program does not hold or of another generation is refused with a `WriteRejected` event, as the
bytecode engine refuses it, and a refused force is withdrawn. A debugger's write (`setVariable`,
`setExpression`) is the write at a hold of §13.2, and between scans a Live Values write or force by
the variable's path.

A computer's services also reach the program at each task's boundaries: when a task starts, before
its first program runs, and when it has ended, after its last program and before any later task
runs or the outputs are written; the programs outside every task have the same two boundaries. At
both the kernel gives the scan's hooks the program's variables (the access points `TaskStart` and
`TaskEnd`, with the task's number among the resource's tasks, none for the programs outside every
task), and a hook writes there by symbol with the checks of a Live Values write. That is where
Control Studio commits a parameter set or a controller transfer to the task that runs the
controller and confirms or reverts it once the task has run (specification 35, A6.3 and A6.8). An
error a hook returns there ends the scan as a fault of the program does. Live Values do not apply
at a task's boundary.

**A tool's method call between scans** (specification 39 §21.2: an HMI command that calls a
method). Between scans a tool calls a method of a live function block or class instance through
the kernel, alike on every device (`NativeProgram::call_method`): it names the instance by its
path, resolved as a path is above (`Main.Pumps[2].Feed`), the interface `I` by its qualified name
(`Plant.IRunDevice`), the method `M`, the inputs by their names, and an allowance of statements and
loop passes; it receives `M`'s result, `NULL` for a method without one, and the statements and
loop passes the call used. A computer's runtime makes the call at the program's logical time
(`CompiledRuntime::call_method`), and refuses it while a fault is latched.

- The kernel refuses the call and leaves the program as it was: an allowance of 0; a path that
  names nothing; an instance whose type does not implement `I` (§5.8); a method `I` has no tool
  symbol of; a method whose tool symbol no entry names (`a host method call accepts only input
  parameters`, §5.4); an input `M` does not have, or one given twice; a value its input refuses,
  each value converted as a Live Values write converts it, and a `REAL` or `LREAL` NaN or infinity
  refused as an engineering write refuses it (specification 34 §4.3.1); and a call while a scan
  runs, whose memory and context are in use.
- Otherwise it writes the call block of `M`'s tool symbol (§5.7): `THIS`, the reference of kind
  instance to the instance, of its type's extent and generation 1 (§7.3); the mask of the given
  inputs; and each given input. It then calls the tool entry as a program body runs, with no task
  (`cx.task` is `u32::MAX`), the program's logical time, an activation's call depth (§8.5) and the
  allowance as the statement budget (NX-10): a debug image counts each statement and each pass of
  a loop, a release image the passes only. No statement stops at a breakpoint: the debugger holds
  scans, not the calls between them. A tool entry is an entry point of the module, so the stack
  bound counts its deepest chain as it counts every other entry's (§8.5).
- A call that uses its allowance up is refused and undone: the kernel copies every area but the
  stack before the call and copies the copy back, so that nothing of an unfinished call stays. The
  allowance bounds a tool's work, and a tool that gives too small a one does not fault the program.
  A device whose heap has no room for the copy refuses the call before the method runs (`the device
  has no memory left to keep the program's variables while the method runs`).
- A fault of `M` is the program's: the stores of the statements that ran stay, and the resource
  faults as at a faulted scan (§8.6; specification 11 §6.6): the fault is latched and reported,
  the fault policy's output action applies, and no scan and no call runs until a restart.

## 14. Verification and acceptance

### 14.1 The reference workload

`examples/vat_pasteurizer` is the reference: the batch control with `Control.PID`, the state
machine, twelve alarms, status texts, retain, the plant simulation and the operator, on tasks of
10, 20 and 500 ms. It is run on the C6, the U5A9 and a Linux computer, and three numbers are
reported for every milestone: the memory figure, the worst-case scan time of the control task over
one hour, and the shortest control-task interval with zero missed cycles over one hour.

### 14.2 The conformance corpus

The ST corpus of the repository (the stdlib oracle tests, the timer, counter and edge traces, the
runtime behaviour locks, the A4 fixture and trace, the source-free fixtures rewritten as source,
OSCAT with its tests, PLCopen motion, the IEC examples of specifications 01 to 09, the debugger
corpus of specification 13), built into images and run on every target. Pass: every expected value,
fault and event of the corpus; bit-identical outputs across targets (§9); the debugger parity
tests; SCHED-05's trace.

The repository's conformance suite (`conformance/`) runs on a computer's kernel with
`trust-runtime conformance`: each runtime case is built into an image for the computer and run
cycle by cycle with the restarts, times, inputs and watches of its manifest, and its trace must
equal its expected artifact, byte for byte; the artifacts are those the bytecode engine wrote.
A name in a manifest resolves as the test harness resolves it: a global by its name, a qualified
path by its full name, and a program variable by its name alone when one program declares it. On a
device the suite runs through the control request `cycle.step` (specification 11 §6.8.1):
`trust-runtime conformance --device <port> --target <target>` builds
each case for the device's target, installs it, and steps it cycle by cycle over the device's
control link, the first step's cold restart loading it; its trace must equal the same expected
artifact (owner, 23 October 2026).

`trust-dev test` runs a project's tests compiled for the computer (specification 22, the test
POUs), with the toolchain, which it finds and never installs, failing without one with the advice
to install it (§4.6, NX-15; specification 22): one
image, a debug or a release image as the project's `[build] debug` chooses (§13.2), holds every
test program (a `TEST_PROGRAM`, or a `PROGRAM` with `{attribute 'test'}`) as an instance of its
name that no task runs, and each test runs after a cold
restart, its program's body once (`NativeProgram::run_instance`); a test passes, fails with the
runtime's message of its failed assertion, or ends with its error. The assertions are compiled as
the runtime's functions decide them (specification 07, MP-014). A `TEST_FUNCTION_BLOCK` runs
through a test program the runner adds to the image, which holds one instance of it and calls its
body once. On a device the tests run through `cycle.step` (specification 11 §6.8.1):
`trust-dev test --device <port> --target <target>` builds the same image
for the device's target, installs it, and runs each test by one step that restarts the program cold
and runs the test program's body (`run`); the device finds the body by the instance's number in its
root symbol (§5.7).

Until the bytecode engine's deletion (§15), a project compiled and the same project in the
runtime ran in lockstep at the project's cycle interval, and every variable the image names a
value of was compared after every scan. Where the runtime departed from the standard, a compiled
program does what the standard says: inside a method reached through `SUPER`, a call through
`THIS` binds to the instance's class (IEC §6.6.8.5), where the runtime bound it to the base's
method; a call through a `NULL` interface is a null dereference (specification 10), where the
runtime ended the scan with a type mismatch; and a `STRING` character above U+00FF read as a
`CHAR` is an overflow (specification 02 §6), where the runtime ended the scan with a null
dereference.

### 14.3 Against RuSTy

From M2, CI compiles the pasteurizer's control program and the OSCAT corpus with RuSTy and with
truST on x86-64 and reports the scan time of each and the size of the generated code. Acceptance
for M4: truST is not slower than RuSTy on either, within 5%, and its RAM figure is smaller. truST is
measured with release images (§13.2), the build a production deployment runs, as RuSTy has no
debugger hooks either (the owner, 23 October 2026); truST keeps its overflow, finite-value and bounds
checks, which RuSTy does not make. On 23 October 2026 the pasteurizer's control task took 150 ns per
activation as a release image and 221 to 231 ns as a debug image, against RuSTy's 140 ns; with the
checks of 0.12 (§6.5, §6.6) it took 141, 151 and 140 ns in three runs, against RuSTy's 141, 140 and
140 ns, the median of 360,000 activations each, which the timer resolves to about 10 ns.

The acceptance was measured on 24 October 2026 (the one list's N12) and not met: the pasteurizer's
control task took 149 to 150 ns per activation as a release image against RuSTy's 140 ns, about 7 %
slower, in five alternating runs of 360,000 activations pinned to one CPU; its memory figure was
9,410 bytes against RuSTy's 5,628 bytes of data, bss and measured stack, truST's areas being the
smaller (2,469 against 2,772 bytes) and its stack bound carrying the flat 4 KiB for kernel functions
of §8.5; and 22 OSCAT examples that both compile took 1,151 ns in the sum of their medians against
RuSTy's 839, most of the difference the kernel's binding of the seven areas at each activation and,
in the mathematical ones, the portable `libm` of NX-12 against the C library. The owner accepted
these numbers on 24 October 2026 ("n12, its approved. we can optimize later"); the optimizations are
later work (§16).

### 14.4 Milestones

| Milestone | Weeks | Accepted when |
|---|---|---|
| M0 | 1–2 | this specification approved by the owner; the kernel interface and the image format frozen (interface version 1); the toolchain bundle published; the pasteurizer committed; one branch |
| M1 | 3–5 | the pasteurizer runs from an image on the C6 (mapped slot) and on Linux: batches complete against the simulation; memory figure ≤ 15 KB; worst-case control scan ≤ 0.5 ms on the C6; faults, watchdog and the budget work |
| M2 | 6–8 | the whole conformance corpus passes on Linux and the C6 with identical outputs; retain through the map; the RuSTy benchmark running |
| M3 | 9–11 | online change on the pasteurizer while it runs with outputs unchanged; breakpoints, stepping, Live Values, HMI, OPC UA and Modbus by the symbol table on both chips; the U5A9 at the numbers of §14.1; install checks complete |
| M4 | 12–14 | trust-runtime on Linux, Windows and macOS on the new kernel; the simulator; the extension's toolchain download; the old execution layer deleted (§15); the RuSTy acceptance; the release |
| M5 | after | hardware protection (§10.5); preemptive tasks, with the control requests served in a context the tasks preempt (§16; the owner, 23 October 2026); Wi-Fi on the C6 with the freed RAM |

A milestone is accepted by its numbers in the weekly report, nothing else. A change to this
specification between milestones needs a written reason and the owner's approval.

## 15. Migration and deletion

1. The new kernel and generator were built beside the old engine in the same crates behind the
   feature `native` until M4; CI ran both against the corpus in M2 and M3 and compared outputs.
2. The old execution layer was deleted in one change on 24 October 2026 (the one list's N11; the
   owner, "n11, delete it"): `trust-runtime-core/src/bytecode`, `src/vm` with its compact, kinded
   and register paths, the preparation tables, the STBC encoder in `trust-runtime/src/bytecode`,
   `LegacyTemporal32` and the legacy loaders (checklist C8), the services' engine runner, the
   bytecode fixtures, and the tests of those parts, the comparisons with the engine among them;
   with them the STM32F407 firmware, its adapter and the shared fixture, which ran the engine only
   and have no native target (§1). The `--execution-backend` options went with the engine;
   `runtime.execution_backend` still loads with `vm` or `native` and selects nothing (NX-15).
   Specification 12 is marked superseded by this document; specification 34's superseded sections
   carry a note pointing here.
3. Checkpoints written by the old runtime restore into the new kernel (§11); a `TRSTA002` container
   with STBC is refused at boot with "rebuild the project", never run, and so is a project folder
   that holds `program.stbc` and no `program.tpi` on a computer (NX-15), and a web deployment that
   carries it (specification 11).
4. The `examples/vat_pasteurizer` project and this specification are committed at M0; nothing of
   the old loading work after `4de1a57df` is continued.

## 16. Later work, outside this version

- The optimizations of §14.3 (the owner, 24 October 2026, "we can optimize later"): a kernel call
  that binds no area, the areas held so that an activation needs no re-binding; the memory figure
  with each called kernel function's measured stack need instead of the flat 4 KiB of §8.5; and the
  mathematical functions measured against NX-12's requirement of the same bits on every device.
- Preemptive task scheduling with priorities (IEC §6.8.2 allows preemptive and non-preemptive
  scheduling; v1 is non-preemptive as today), one stack per task, I/O consistency per task, and the
  control requests served in a context that the tasks preempt, so that a request no longer delays a
  due activation (specification 34 STATE-08; milestone M5, the owner, 23 October 2026).
- Several resources per image and several images per kernel (checklist S17, S18).
- Run-length coded `INIT`; a release image (§13.2) by default for releases.
- A `TRSTI` reader in the LSP so that a project opened without its sources can be browsed from the
  image's symbols and embedded sources.

## Appendix A — Fault codes

`trust-plc-abi` numbers the faults a module raises, and the kernel maps each to the runtime error of
specification 10 §10.2 named after it: 1 `DivisionByZero`, 2 `ModuloByZero`, 3 `Overflow`, 4
`IndexOutOfBounds` (index, lower, upper), 5 `SubrangeViolation` (value, lower, upper), 6
`NullReference`, 7 `ForStepZero`, 8 `TypeMismatch`, 9 `DateTimeRange`, 10
`StringCapacityExceeded`, 11 `ReferenceLifetime`, 12 `NonFiniteValue`, 13 `InfiniteLoop` (reported
as the work limit of TIME-08, `runtime_execution_timeout`), 14 `StackOverflow` (a call that reached the
end of its stack, §8.5; `the program used more stack than the device gives it`, stable code
`runtime_stack_overflow`), 15
`MemoryProtection`, 16 `ModuleInternal` (the last two reported as an invalid execution state until
the runtime has errors of their own), 17 `AssertionFailed` (a test's comparison or truth assertion:
the operands' bytes, and the assertion with the type table's indexes of the operands' types; the
kernel reads the operands through the type table and words the runtime's message; two texts compare
by their bytes, and a failed comparison of texts lays each in the stack area as a string lies, its
length in two bytes and its bytes, the second at an even offset, and gives their offsets for their
bytes), 18
`AssertionNear` (`ASSERT_NEAR`: the expected, the actual and the delta in binary64); both are
reported as the runtime's `AssertionFailed` with its message. 19 `CallDepth` (a recursive call that
finds no depth left, §6.4) is reported as the runtime error `CallDepthExceeded`:
`call depth exceeded`, stable code `vm_call_stack_overflow`. 20 `RustFault` (a Rust POU's own
fault, specification 48 RU-14: the number the POU chose and two numbers of detail) is reported as
the runtime error `RustFault`, `Rust fault <number> (<first>, <second>)`, stable code
`runtime_rust_fault`; it came with the kernel interface version 6. 16 `ModuleInternal` that ends a
call of library code by a misuse is reported as the runtime error `LibraryMisuse`, stable code
`runtime_library_misuse` (§8.11 NX-32).

## Appendix B — Revision history

| Version | Date | Change |
|---|---|---|
| 0.1 | 22 October 2026 | First complete version, written after the vat pasteurizer did not fit the ESP32-C6 (160 KB needed, 51 KB available) and the owner asked for the state of the art, no spike and an exact specification. Approved by the owner the same day ("implement the checklist"). |
| 0.2 | 22 October 2026 | Exact where milestone M1's implementation decided within the approved design: the generator reads trust-hir's recorded types and resolved symbols (§3); one module per CPU for every computer, its calling convention named (§4.4); the flags as they link (static PIE, `prolog-epilog` remarks, because `-stack-size-section` has no effect on stable rustc, §4.5, §8.5); table sections with a count, `CODE` at 64 bytes (§5.3); an entry per program body (§5.4); the type kinds listed (§5.8); strings rounded to even (§6.2); variables as cells behind shared references so that the generated crate needs no `unsafe` (§6.3); the context with the fault record in it and two kernel functions (§8.2); the fault codes listed (Appendix A). Measured: the reference workload's image for the C6 is 86 KB with 43 KB of code, and its memory figure 4,546 bytes (§10.4). No change of direction. |
| 0.3 | 22 October 2026 | Exact where running the reference workload on the C6 decided within the approved design: the container keeps `TRSTA002` and holds an image as entry kind 3 at a 64-byte boundary, and the image's record comes from its tables (§10.1); the install check runs the kernel's checks (§10.2); the C6 copies the module into a 128 KiB program code region of RAM instead of running it from the flash cache, measured 0.063 ms average and 0.178 ms worst for the control task over an hour against 0.243 ms and 1.05 ms in place, a module too large for the region running in place (§10.3); the figure's parts in `status` (§10.4); the compiled cycle and the sampling grid, whose drift lost activations on every runtime and is corrected in specification 10 §4.3 (§8.7); retain held in memory until M2 (§11); `status`, `io.read` and refused Live Values writes until M3 (§13.3). |
| 0.4 | 22 October 2026 | Exact where milestone M2's retain decided within the approved design: the capture writes the codec's bytes from the retain area through the type table, without building values, and leaves out a variable that holds an instance as the interpreter does; the restore applies specification 11 §6.7's migrations against the type table and gives a structure member the checkpoint lacks its starting value; a retained variable the checkpoint lacks keeps its value, as the interpreter's warm restart keeps it; the install check restores the newest checkpoint into the new image (§11); the process images are carried over a restart and the variables at `%M` published after it, as specification 11 §6.7 says (§6.7); the retain capture of the figure is twice the kernel's payload bound (§10.4). |
| 0.5 | 23 October 2026 | Exact where milestone M2's coverage decided within the approved design: the conformance suite runs on a computer's kernel and a project runs in lockstep with the runtime, variable by variable (§14.2); references, `REF`, `^` and a function block's `VAR_IN_OUT` as a stored reference (§7.3); and the object-oriented constructs (§6.2, §6.4, §6.5, §7.2, §7.3): an instance of a derived type holds its base first; only a hierarchy that implements an interface or has more than one type holds class ids, so a function block of neither pays no bytes; a call is bound statically unless a derived type overrides the method, and then, as through an interface, by a `match` on the class id over the laid-out types; such an instance is never a frame variable; a property is a call of its `GET` or `SET`; a method's outputs are copied to their variables after the call; a call through a `NULL` interface is a null dereference. The runtime's two departures from the standard that the comparison found are listed in §14.2. |
| 0.6 | 23 October 2026 | Exact where milestone M2's standard functions decided within the approved design: how the program library carries the runtime's rules over, function by function, for the numerical, bit, selection, comparison, string, counter and bistable functions and for dates and times (§6.8); a date and time range fault is reported as the runtime reports it, no longer as an overflow (Appendix A); the runtime's third departure from the standard, a `STRING` character above U+00FF read as a `CHAR` (§14.2). |
| 0.7 | 23 October 2026 | Exact where milestone M2's conversions and frames decided within the approved design: a frame starts at each call at its initial values and its types' defaults, computed by the build (§6.7); numbers, characters and BCD to and from text as the runtime converts them (§6.8); the interface gains the kernel function `read_real`, the runtime's own reader of reals, which no module can carry because it can panic, and becomes version 2 (§8.2); a computer's module links the toolchain's memory functions, modules are compiled without RELRO, and the image builder relaxes x86-64 loads from the global offset table of the functions the module defines (§4.5, §4.6); a test's failed assertion is a fault of its own, 17 or 18, worded by the kernel as the runtime words it, and `trust-dev test` runs a project's tests compiled (§14.2, Appendix A). |
| 0.8 | 23 October 2026 | Exact where milestone M2's corpus decided within the approved design: the stack bound is the deepest static call chain read from the module's call relocations, a cycle through calls bound by an instance's class turning once for each instance, with 4 KiB for the kernel functions and a quarter more (§8.5); a literal takes the type of where it goes with its sign (§6.6); a failed assertion of two texts lays them in the stack area, which the build sizes, for the kernel to word (§7.1, Appendix A); a function block instance given as an input of a method or a function is the caller's, and a result of a function block's type is a reference to the instance, so calls chain (§6.4); a `RETAIN` variable of a function block is laid with its instance and kept as the runtime keeps it (§11); `trust-dev test` runs a `TEST_FUNCTION_BLOCK` through a test program that calls it once (§14.2); a `CASE` on a text or a real is a chain of tests (§6.6); adjacent literals of a text are joined at build, so a text of literals is written from its bytes and no array of pieces holds a pointer a module would need a relocation for (§5.3). |
| 0.9 | 23 October 2026 | The owner approved the kernel interface version 2 of 0.7 (§8.2) and chose how the corpus runs on a device: the control request `cycle.step` on every runtime (specification 11 §6.8.1), through which `trust-runtime conformance --device --target` installs and steps each case, and `trust-dev test --device --target` runs a project's tests, each by a step that runs its test program's body (§14.2); a program root's symbol carries the instance's number, by which a device finds the body (§5.7). |
| 0.10 | 23 October 2026 | Release images and the request context of M5 (the owner, 23 October 2026, on three questions: "i agree with your advice on all points, just make sure its professional and that we dont take short cuts"). §13.2: the project setting `[build] debug` (specification 14), `true` when absent, chooses a debug image or a release image without statement hooks for `trust-runtime build --target`, `bench project --execution-backend native` and `trust-dev test --execution-backend native`; the conformance suite's cases are debug images; a release image says so in bit 0 of the header flags at offset 120 (§5.2), which were reserved, and in the build's report, and the debugger of M3 refuses what needs the hooks with `the program was built without debug hooks ([build] debug = false)`. NX-10 made exact: each statement and each pass through a loop takes one from the budget before it runs, one that finds it at zero ends the scan, and a release image counts the passes through loops only. §14.3: M4 compares release images with RuSTy. M5 and §16: the control requests are served in a context the tasks preempt. |
| 0.11 | 23 October 2026 | Recursion bounded by a call depth (the owner, 23 October 2026, "i agree with what you suggest"). §6.4 said that IEC 61131-3 has no recursion and that trust-hir refuses it; IEC 61131-3 leaves recursion to the implementer (§6.6.1.1), trust-hir refuses only a type that holds itself, and the bytecode engine runs recursion within its call levels, so a native image of a recursive program built with a stack bound that counted a cycle once. §6.4: a call that a body makes to a POU of its own cycle of the call graph takes one from `cx.depth` and gives it back when it returns, through the library's `recurse`; none left ends the scan with `CallDepth`, reported as the bytecode engine's call beyond its call levels (Appendix A); `recurse` and every body that makes such a call are never inlined, so the link keeps a call relocation for every call of a cycle, which a function's call of itself need not keep. §8.2: `Cx` gains `depth`, and the interface becomes version 3. §8.5: a cycle counts once in the stack bound, all its frames together, instead of once for each instance with a class id; `MEMFIG` carries the bytes of one call level, and the kernel gives each activation the depth its task stack holds beyond the bound; a computer's kernel claims no more task stack than its thread has. |
| 0.12 | 23 October 2026 | The checks of M4 made cheaper, none dropped (the owner, 23 October 2026, on why truST's pasteurizer control task took 150 ns per activation against RuSTy's 140 ns: the checks RuSTy does not make). §6.5: the check of a real result, which the library made and the table did not list, is listed, and a chain of real `+ - *` whose operands can neither fault nor write is checked at its last operation, which faults in the same cases and the same statement. §6.6: a release image holds a `FOR` loop's control variable in a local when nothing in the body but the loop can write it, and writes it at the start of each pass. The constant index inside the bounds, unchecked since 0.1, is now unchecked in the generated code too. |
| 0.13 | 23 October 2026 | The variables of instances retained as IEC 61131-3 §6.5.6.2 says (the runtime defects lane, D1). §5.10: the retain map holds one 16-byte record per retained variable, in the order of specification 11 §6.7, with its checkpoint key, its area, its offset in the area and its type; a retained variable of a function block or class instance lies with its instance, so a record names its area. §5.2 and §10.2: image format version 2. §6.7: a warm restart keeps every variable the retain map names and starts every other one, an instance or a reference in the retain area too. §11: the capture writes each variable from its area; the restore works out each entry's bytes from the variable's present bytes and checks them before any area changes, and finds a member declared without `RETAIN` by its key's path to leave it alone. §6.4 and Appendix A: a call beyond the call levels reads `call depth exceeded`, the bytecode engine's text too (specification 12 §7.4.1). |
| 0.14 | 24 October 2026 | The debugger of compiled programs (the one list's N3), within the approved design, which named POU symbols and frame variable symbols (§5.7) and a frame base the hook records in `Cx` (§13.3): §5.7 makes both exact for a debug image, with POU symbols named `@<POU>` so that no variable lookup finds one; §8.2: `Cx` gains `frame`, the chain of `Frame` records a debug image links on each POU entry, and the interface becomes version 4; §13.2: breakpoints by the statement table, the stop's call depth from the frame chain, the hold inside `api.stop`, and the reads of a held scan through the symbol table. |
| 0.15 | 24 October 2026 | Online change (the one list's N4), within specification 34 §11.3, which §12.1 keeps in full. §12.2: the device works the copy plan out from the two images it holds, whose symbol and type tables name every variable, instead of the build working it out against the image the tools last deployed and sending it with the image as a `TRSTA003` entry of kind 4: a plan worked out on the device cannot be worked out against another program than the one that runs, no tool keeps a copy of what a device runs, and `bytecode.reload` carries the image as it carries STBC. The rules are specification 11 §6.7.1's, made exact for the areas: process images by address, variables by name, members by name, `__CLASS` always the new program's, a library block's own state only into the same block, references repointed or `NULL`, the interpreter's events. §12.3: the new image stays where its upload lies, because an online change writes no flash and a device writes none while a program runs (specification 34 §5.1, Q10); 0.1 said it was installed into the other slot before the request, which specification 34 §11.2 (an install needs a Stopped resource) does not allow. The C6 copies the new module over the running one at the boundary and copies the running one back when the new program's cold-init entry faults; a module larger than the program code region cannot be changed online on the C6. §7.3: references keep generation 1, because the change repoints them; the installation generation is the services'. §10.3: the code region at a change. §13.3: an integer Live Values writes is an untyped literal, as specification 11 says for every runtime (the C6 bench found `set` of 2 into an `INT` refused). |
| 0.16 | 24 October 2026 | The C6's program region (the one list's N4). The bench of 0.15 found that a running C6's largest heap block for an upload was about 74 KB: the reference workload's release image (67,848 bytes) changed online, its debug image (90,200 bytes) could not upload, and no change could follow a change, which needs two images at once. §10.3: the 128 KiB program code region becomes a 192 KiB program region of the heap, for programs' blocks only (a module copy at the top, an upload at the bottom, 64-byte boundaries), with 64 KiB taken from the main heap; an online change's module runs where its image lies, beside the running module, so the C6 no longer copies a change's module over the running one or back. §12.3: steps 2 and 4 and the C6 note. |
| 0.18 | 24 October 2026 | A computer's services and clients on a compiled program (N5's computer part). §8.8 NX-14: the HMI, the ADS and OPC UA servers and the historian read the scan's published copy through the symbol table and publish what they publish of an interpreted program; the ADS and OPC UA clients bind each point to the global of its name, checked against its type or present value, and exchange it at the scan's boundaries; the OpenOT telemetry reads its producers by their full names after the scan, before the output commit deadline is checked; an MQTT tag binds a program instance's variable by name, past the program's process image when the program does not bind it, and an online change that resizes the image under such tags is refused. NX-15: no service refuses a compiled program any more; the computer runs what the last build wrote (an STBC build removes an earlier image, `fleet start` builds as `build` does); `[resource] max_statements_per_scan` (NX-10) is read from `runtime.toml`. §14.2: `trust-dev test` runs the tests compiled by default where the toolchain is installed. §8.9 NX-16: the simulator runs the compiled program as a computer's runtime in the adapter's process and debugs it through the control protocol. NX-09: a directly addressed global is compiled; NX-15: a construct not compiled yet builds `program.stbc` on a computer, with a note. |
| 0.19 | 24 October 2026 | The debug expressions of compiled programs (S3c). §13.2: watch expressions, `debug.evaluate`, breakpoint conditions, hit conditions and logpoints in the portable form of specification 11 §6.13.2, version 1, which the tool compiles from the project's declarations and the runtime evaluates through the symbol and type tables; an enumeration literal by its names, its number from the program; `breakpoints.set` carries each line's options and `debug.stops` the logpoint messages; `eval` reads one name. §8.9 NX-16: the form exists, so the simulator moves to the compiled program. |
| 0.17 | 24 October 2026 | Computers (the one list's N8). §8.8: NX-14, trust-runtime on Linux, Windows and macOS runs a compiled program with the chips' `CompiledCycle` and the computer's ports (the `io.toml` drivers, its clock, the bytecode engine's retain file, its debugger, holding on the scan thread), keeping its scan thread, scheduler, control plane, servers and program store; each scan publishes a copy of the areas with the image for the other threads. NX-15, the program a computer runs: `program.tpi` with `deployment-record.bin` in the project, written by `trust-runtime build` without `--target`, loaded by `run` and `play`, installed by `program.install`; until §15, `program.stbc` still runs, and a computer without the toolchain builds it and says so; the services that reach variables by name refuse a compiled program until they read the symbol table. |
| 0.20 | 24 October 2026 | The checks at install complete (the one list's N6), within the approved design. §10.2 step 2: the program library's hash is the first 16 bytes of the SHA-256 of `trust-plc-lib <version> <target triple>`, which the toolchain bundle names in a `LIBRARY` file (§4.6), so that an image built with another release's bundle is refused with its reason; §5.2: the sources' hash is the SHA-256 of each source's label and text in the order of the labels. Step 5: every I/O binding inside its process image, and the record requests the process images' bytes. §5.11 (the owner's "do what's most professional for a plc runtime", 22 October 2026): the build reserves `SIGN` unsigned and the tools that deploy sign it in place; the user's own key in truST's configuration folder signs unless the project names a key, because 0.1's key created on first use in the project would lie in a folder that is shared; a computer's trusted keys are in its `device.toml` in that folder; a device without a list checks no signature, because it proves nothing there and costs the ESP32-C6 0.85 s for a 90 KB image; `status` reports `signature`. |
| 0.21 | 24 October 2026 | The toolchain bundle made exact (the one list's N10), within the approved design. §4.6: the archive `trust-toolchain-<platform>.tar.gz` for each platform the release builds the tools for, its files (the pinned compiler with its libraries, the `core` and `compiler_builtins` of each module target, the program libraries) and its `manifest.json`; written by `trust-runtime toolchain bundle` on each platform and published with the release's `SHA256SUMS`; `TRUST_TOOLCHAIN` names a development toolchain, else the tools use the bundle in truST's data folder, `toolchains/<version>/`, which the extension and `trust-runtime` share, where 0.1 said the extension's private folder (one download serves both); `trust-runtime toolchain install` downloads it, checks it against `SHA256SUMS` and its manifest and moves it into place only then, `--from` installs a bundle file; `trust-runtime build` and the commands that build as it does install it on the first build that needs it, and the extension before a debug launch. |
| 0.23 | 25 October 2026 | What the deletion of the engine (N11) needed: every construct the engine ran is compiled (NX-05, NX-09), with the format additions below, which the owner approved on 25 October 2026 (§14.4: "if its professional and according to iec then i trust you"): each records an IEC 61131-3 construct whose representation IEC leaves to the implementer (the resource of §6.8.1, the direct and hierarchical addresses of §6.5.5 and Table 16, `STRUCT OVERLAP` of §6.4.4.6, the variable-length arrays of §6.5.3) or the truST function `CURRENT_DT` (specification 07). Compiled now: `EN`/`ENO`; outputs given by position; `RETURN expr`; `JMP` and labels, a body with labels running as a loop over its segments, each pass taking one from the statement budget (§6.6, NX-10); `VAR_STAT`; `UNION`; `STRUCT OVERLAP` with elementary members, each a view of the structure's bytes, a `BOOL` one bit (§6.2); `POINTER TO`, `ADR` in both its forms, `?=`; `WSTRING` and its functions; `IS_VALID`; edge-qualified inputs, whose hidden trigger is retained with a retained input; function blocks a task runs; located structures and arrays, a `TIME` on the wire a double word of milliseconds, `DATE`, `TOD` and `DT` refused by name with their long forms; hierarchical addresses, each in a slot of the kernel's hierarchical image, and an enumeration's input checked against its declared values (§5.6); incomplete locations completed by `VAR_CONFIG`, by path or, when unambiguous, by the variable's name (specification 03 §2), and `VAR_CONFIG` initial values; `VAR_ACCESS` names in bodies; `CURRENT_DT`; `ARRAY[*]` parameters and pointers with `LOWER_BOUND`/`UPPER_BOUND`, an input only read (specification 03 §6); a type with named values of an integer type, which the type table lists as its base (§5.8); a function's own function block instance with its initial values; a structure that refers to itself. Format additions: header word 124, the `RESOURCE` name, checked at `play` and `validate` (§5.2); an `IOBIND` record's kind byte, 1 for a hierarchical address whose text it names (§5.6); header flag bit 1, the program reads the wall clock, which its deployment record then requires (§5.2, §10.1); the kernel interface version 5 with `wall_clock` (§8.2); an `IOBIND` record's flags, its codec in bits 0 to 7 (0 raw, 1 `TIME` as milliseconds) and the leaf's offset in its variable from bit 8 (§5.6); in the type table a `BOOL` whose count is its bit plus one, a member of a `STRUCT OVERLAP` (§5.8), an open array with the sentinel bounds `(0, i64::MAX)`, and a reference to one of 16 + 16 × rank bytes, its bounds after the `RefValue` (`abi::OpenRef`, §7.3). Runtime: a loaded program starts at its starting values in the first generation (§6.7); the kernel reports each program body to the scan's hooks, so that every runtime records program calls (specification 11); the marker and output forces apply again after the scan (§13.3; specification 11 §6.9.2); attaching a debug control keeps its queue. A text whose later part reads a string is concatenated into a temporary, so that `S := CONCAT('0', S)` stores the expression's value (specification 07 §8). Removed with the engine: its `RuntimeError` variants, its stable codes and its fault details, which nothing produces any more (specification 10 §10.2). |
| 0.43 | 7 November 2026 | A DUT's `EXTENDS` copies compiled (specification 02 §3.5.1), which the type checker accepts, in the places the build refused with "an assignment between different types" (NX-09): a derived value as a function's, a method's or a function block's input of its base's type, an assignment to a variable of the base's type, into a `STRUCT OVERLAP`'s member included, and a call whose result extends the base's type (§6.6). The copy assigns the base's fields from the front of the derived value, its own fields no part of it. |
| 0.44 | 8 November 2026 | A declaration's initial value converts by the program's conversion rules (specification 07 §2.10), which the type checker accepts under the CODESYS profile: `bXMax : BYTE := ANY_TO_BYTE(255)` compiles, and `ANY_TO_BYTE(300)` keeps the low-order bits of the target's width, 44, where the IEC rules overflow (§6.7). The build refused every such conversion with "in a declaration ... is not compiled yet" (NX-09); a conversion outside an initial value (a bound, the program configuration) is still refused. |
| 0.45 | 10 November 2026 | An `FB_init` input of a type that is no scalar compiled (§6.7; contributor issue #419): a string, a structure or an array takes the instance declaration's argument, else its default, and the cold-init and warm-init entries pass it by reference to a value of its type, made as a call makes an omitted input's value. A bare instance of a block whose `FB_init` declares a `STRING` input, `fbLogger : FbLogger;`, builds, and the input takes its default; `fbLogger : FbLogger(sLoggerName := 'Light')` passes the text. CODESYS's help on methods lets a call leave an input out, and reinitializes a method's variables at each call. The build refused every such input, passed or not, with "of a type that is no scalar ... not compiled yet". An argument that names a variable stays refused (NX-09). The image format is unchanged. |
| 0.46 | 11 November 2026 | A comparison of two integers of different families, signed, unsigned or bit string (`INT` with `UINT`, `DINT` with `DWORD`), compiled (contributor issue #452): it compares their mathematical values, each operand in its own type as an `i128`, which holds every value of both (specification 05, "CODESYS-parity exceptions"; `docs/IEC_DEVIATIONS.md` DEV-038), and so does a reference compared for equality, as the value it names (DEV-031). trust-hir accepts such a comparison under the CODESYS profile, the IEC rules refuse it (E201), and the deleted engine compared so; the build refused it with "a comparison of INT with UINT is not compiled yet" (NX-09). The image format is unchanged. |
| 0.47 | 11 November 2026 | A CODESYS reference to a `STRING` or a `WSTRING` read as its text compiled (contributor issue #454; `docs/IEC_DEVIATIONS.md` DEV-031): as an input, the source of an assignment and an operand of `=` and `<>`, it gives the text of the string it names, checked as `^` checks it (§7.3), and a `WSTRING` one takes the wide functions. trust-hir accepts such a read under the CODESYS profile; the build refused it with "a value that is no text where a text is needed" (NX-09). The image format is unchanged. |
| 0.48 | 11 November 2026 | A value that holds a function block or class instance (an instance, or a structure or an array that holds one) copied whole (§6.2; contributor issue #451; `docs/IEC_DECISIONS.md`, "Copy of a function block instance"): an assignment from a variable of its type, and an output of its type bound with `=>`, give every variable of the target, the internal ones and a standard block's hidden state included, the value of the source's, through the interface's new `Plain::copy_cells` (§6.3), and the target stays an instance of its own. trust-hir accepts both under every profile, and CODESYS copies an instance's memory; the build refused them with "an output that holds a function block or class instance" and "an assignment of a value that holds a function block or class instance" (NX-09). A copy from another type stays refused. The image format and the kernel interface are unchanged. |
| 0.49 | 11 November 2026 | A string taken as its bytes compiled under the CODESYS profile (§7.3; contributor issue #453; `docs/IEC_DEVIATIONS.md` DEV-039), which trust-hir accepts there: `ADR(s)` where a `POINTER TO BYTE` is wanted names the string's first byte, and where a `POINTER TO ARRAY[l..u] OF BYTE` is wanted its bytes, the array's length of them or, for a longer array, the string's capacity; a pointer to a `CHAR` names it as a `BYTE`. An element of a one-dimensional array of scalars read or written through a reference, `p^[i]`, is checked against the array's bounds and against the bytes the reference names (`lib::element_reference`), so an element past a string's bytes is refused with `IndexOutOfBounds` where CODESYS reads the memory after it. The build refused each conversion with "a variable of another type" (NX-09). `ADR` of a string's character, `ADR(s[i])`, stays refused until index access to a string follows CODESYS under its profile (checklist G143). The image format is unchanged. |
| 0.50 | 12 November 2026 | Bytes written into a string through a pointer change its text under the CODESYS profile (§7.3; contributor issue #453; `docs/IEC_DEVIATIONS.md` DEV-039), whose text ends at its first 0 byte, as CODESYS reads a string. `ADR` of a string's bytes takes a reference of the new kind 5, which names the whole string and the index of its first byte, so that a write through a pointer to bytes sets the length the written bytes give the text (`Areas::bytes_written`): an assignment, an output, and an in-out of a function or a function block. A copy loop like the vendor `MemCopy` into an empty string read the empty text after it, and a 0 written into a text did not end it. Every other reference, and a pointer to a variable of its own, is unchanged. The image format and the kernel interface are unchanged. |
| 0.51 | 12 November 2026 | Under the CODESYS profile `s[i]` of a `STRING` is the `BYTE` at offset `i`, counted from 0, and `ADR(s[i])` names it (§7.3; contributor issue #453; `docs/IEC_DEVIATIONS.md` DEV-046), as trust-hir types it there: a read gives the byte whatever the text's length (`lib::text_byte`), and 0 at the capacity, where CODESYS holds the 0 after a full text; an assignment writes the byte and sets the length the bytes give the text (`lib::set_text_byte`); a place of it is the dereference of a reference to the string's bytes from byte `i` (`Areas::refer_text_bytes`, which now takes the string's view and that byte). The build refused `ADR(sJson[1])` with "an index of a value that is no array" (NX-09), and read `s[i]` as the character at position `i` from 1. A `WSTRING` keeps its `WCHAR` element. The image format and the kernel interface are unchanged. |
| 0.52 | 12 November 2026 | The selection functions of texts compiled (specification 07 §6; IEC 61131-3 Ed.3 Table 32, which types `MAX`, `MIN` and `LIMIT` as `ANY_ELEMENTARY` and `SEL` and `MUX` as `ANY`), which trust-hir accepts: `MAX`, `MIN` and `LIMIT` of `STRING`s or of `WSTRING`s compare them as two texts compare (`lib::compare`, specification 07 §7), keep the first of equal texts and raise to `MN` before they cap at `MX`, as for other values; `SEL` and `MUX` choose among texts. Every input is read once, in order, a selector first, and the chosen text is copied into a result of the inputs' greatest capacity. Under the CODESYS profile a reference to a string is the text it names (DEV-031). The build refused each with "a comparison of values that are not scalars" or "a value that is no scalar where a scalar is needed" (NX-09). The image format is unchanged. |
| 0.53 | 12 November 2026 | Under the CODESYS profile `ws[i]` of a `WSTRING` is the `WORD` at offset `i`, counted from 0, and `ADR(ws[i])` names it (§7.3; `docs/IEC_DEVIATIONS.md` DEV-046), as trust-hir now types it there: a read gives the code unit whatever the text's length (`lib::text_word`), and 0 at the capacity, where CODESYS holds the 0 after a full text; an assignment writes it and sets the length the units give the text (`lib::set_text_word`); a place of it is the dereference of a reference of the new kind 6 to the string's code units from unit `i` (`Areas::refer_text_units`), and a write through a pointer to a `WORD`, `ADR(ws[i])` given to a function among them, sets that length (`Areas::bytes_written`). A starting value computed from constants reads the unit as the program does (§6.7). The build read `ws[i]` as the `WCHAR` at position `i` from 1, which the IEC profile keeps. The image format and the kernel interface are unchanged. |
| 0.54 | 15 November 2026 | The kernel interface version 6 (§8.2): the fault code 20 `RustFault`, a Rust POU's own fault with the number the POU chose and two numbers of detail, reported as the runtime error `RustFault`, stable code `runtime_rust_fault` (Appendix A; specification 48 RU-14, approved by the owner with that specification on 15 November 2026). An image of version 5 is refused with `kernel interface 5 required, this runtime has 6: rebuild the project` (§10.2), as at every change of the version. |
| 0.55 | 15 November 2026 | The AArch64 module and the libraries it links are built with `-outline-atomics` (§4.4, §4.5): the compiler's outline atomics ask the C library's `getauxval` which instructions the CPU has, so the link of a module whose Rust POU used an `AtomicU32` failed on macOS; its atomic operations are now its own instructions. |
| 0.56 | 15 November 2026 | The kernel interface version 7 (§8.2): `Cx::interval_ns`, the interval of the task whose activation runs, the resource's cycle interval for the programs without a task and 0 outside a task, which a Rust POU reads as `cx.interval()` (specification 48 RU-16, approved by the owner with that specification on 15 November 2026). An image of version 6 is refused with `kernel interface 6 required, this runtime has 7: rebuild the project` (§10.2), as at every change of the version. |
| 0.57 | 18 November 2026 | The crate table (§5.12, image format version 5; specification 48 RU-79, checklist G211, decided under the owner's delegation of 17 November 2026, "do whats most professional and best for the user and us"): an image whose module holds the project's Rust crate lists the crates of its scan crate graph, each with its name, version, source and checksum, in a section before `SIGN`, so the signature covers the list. The deployment record takes the list from the image as it takes the image's other tables (§10.1), because every tool that writes a record writes it from the image alone, the program store of a computer and the simulator's stepping container among them, and a list kept only in the record would be missing from theirs. §10.2 step 2 names the format version the reader checks, 5. |
| 0.58 | 18 November 2026 | A Rust POU's call time on the device (specification 48 RU-49; checklist G213, under the owner's delegation): kernel interface 8 gives a debug image the kernel's monotonic `clock` and `Cx::rust_times`, a record per Rust POU of its budget, its longest call and its calls over budget, and the Rust POU table `RUSTPOUS` (§5.13) names each POU with its budget for the image's target, under image format version 6: release 0.43.0 reads version 5, with the crate table of 0.57, and would refuse the new section as unknown before any other reason. The refusal of another format version names the version this runtime reads (`image format version <n>, this runtime reads 6`), where it said 1. The generated code names a POU by its number only, so that layer 1 stays one text. A release image measures nothing. |
| 0.59 | 19 November 2026 | The service table `SERVICES` (§5.14, image format version 6, which 0.58 brought; specification 48 RU-63; checklist G198, R5b1b, decided under the owner's delegation of 18 November 2026: only the variables the project declares writable by a service): each service's `writes` from `trust.toml`, checked by the build and by every image check (§10.2, step 5), in the signed image so that a chip holds a service to them as a computer does. |
| 0.60 | 24 November 2026 | §12.2 says what the copy plan does with a located variable: the images' bytes are carried by address and the variable by its name, as specification 11 §6.7.1 decides for `%M`, so a variable renamed at the same address starts at its initial value and is reported as new. The earlier "follows its address, not its name" read as if it took its address's value (checklist G297, found by the replay of a changed build, specification 48 RU-60). No behaviour changes. |
| 0.61 | 4 December 2026 | §5.11: post-quantum signatures (checklist G450; the owner's decision of 4 December 2026: Ed25519ph and SLH-DSA together, both required, a signer's Ed25519 key alone still trusted while the signer moves). Algorithm 3 signs an image with Ed25519ph and with FIPS 205's HashSLH-DSA of SLH-DSA-SHA2-128s over SHA-512, deterministic, both with the image's context over the one SHA-512, in a `SIGN` of 7,988 bytes, and is signed only when both verify; algorithm 0 takes 100 bytes or 7,988. A trusted key is 64 hexadecimal digits, an Ed25519 key, which trusts algorithms 2 and 3, or 128, a signer's Ed25519 and SLH-DSA keys, which trust only algorithm 3 signed by both. A device that receives an image reads where `SIGN` starts from the section table in the upload's first part. |
| 0.62 | 4 December 2026 | §5.11: a chip verifies an online change's SLH-DSA signature between scans, in the steps that FIPS 205 gives its verification, once the upload is hashed, and holds the requests back until it is done; the check at the boundary takes that verdict, on the image's own SLH-DSA key over the same hash alone (checklist G450b). When that work holds the requests back and no step fits in the first pass after a scan, the loop takes one step anyway, so that the work ends however little time a program's scans leave, each scan late by one step at most. On the ESP32-C6 such an online change held a program of 10 ms back by 3 activations, where 0.61 held it back by 13. |
| 0.63 | 4 December 2026 | §5.11: the tools sign with algorithm 3 (checklist G450c, under the owner's decision of 4 December 2026 to sign programs post-quantum). A key file holds an Ed25519 key, alone or with an SLH-DSA-SHA2-128s key, each in PKCS#8 PEM as OpenSSL 3.5 writes it; the first signing creates the user's own key of both; a key that an earlier release created keeps signing with algorithm 2 until its owner adds an SLH-DSA key, since no tool rewrites a key file; signing makes `SIGN` as long as its algorithm needs, at the end of the image; a PEM boundary out of place makes a file no key file; a tool checks each image it signs against the key's own public keys; `trust-runtime build` reports the signer's 64 or 128 digits. |
| 0.64 | 4 December 2026 | §5.11: a chip whose list of trusted keys holds an entry it cannot read, such as a later firmware's key form, or whose newest settings record, or a sector of its settings, it cannot read, admits no image, naming why, and reports `signature: trusted`, as a computer whose `device.toml` cannot be read does; it skipped such an entry, and with every entry skipped checked no signature (checklist G450d, found by the G450a review); such a chip does none of the work on an online change's signature between scans. |
| 0.65 | 11 December 2026 | Linux ARMv7, `armv7-unknown-linux-gnueabihf` (owner, 10 December 2026, issue #1128; checklist G553): its module in §4.4, in the ARM (A32) instruction set with the Thumb-2 divisions of `compiler_builtins`, and with the target's own features (`+v7,+vfp3d16,+thumb2,-neon`: VFPv3, no NEON instruction, no integer divide instruction), which runs on an ARMv7-A CPU with the 32 double-precision registers of VFPv3-D32, as every one with NEON has, and on an ARMv8-A in its 32-bit state, since the code that rustc gives for the target, its `core` and `compiler_builtins` too, uses them although its features name 16; `trust-runtime` ends at its start, naming them, on a CPU that Linux lists as `vfpv3d16`, and starts where Linux names neither that nor `vfpd32`, as a 64-bit ARM kernel does for a 32-bit program; its target id 5 in §5.2; the platform `linux-armhf` and the ARMv7 module target in every toolchain bundle in §4.6; the linker script's discarding of the ARM unwind tables in §4.5; its call relocation `R_ARM_CALL` in §8.5; its 4-byte references and pointers in §7.2; its floating point in §9; and the system call `cacheflush` that makes a copied module the instructions its CPU fetches in §10.3. |
| 0.66 | 11 December 2026 | §4.6: the sizes of the toolchain bundle with the ARMv7 module target, measured on a linux-x64 bundle and added to each platform's bundle of 0.45.0: the bundle file about 185 to 240 MB and the installed bundle about 605 to 740 MB, where 0.45.0's were 168 to 223 MB and 545 to 677 MB (this section gave 195 to 225 MB and 680 MB); §4.4: the builtins that are Thumb-2 code, all that `compiler_builtins` takes from compiler-rt, written in C and assembly, not its 32-bit divisions alone. |
| 0.67 | 11 December 2026 | §10.3: a failed `cacheflush` fails the module's load with Linux's error, as a failed mapping does. |
| 0.68 | 12 December 2026 | §4.6: linux-armhf's bundle is built on a linux-x64 runner, not in an ARMv7 container, whose emulated 32-bit programs could not read ext4's folders: the runner's compiler builds its libraries, rustup's ARMv7 compiler, which the bundle carries, its procedural macro library in `cross`'s ARMv7 image, and the release's own ARMv7 `trust-runtime` writes it, the ARMv7 programs under QEMU's user emulation. The bundle's sizes with linux-armhf's, measured: the bundle file about 185 to 285 MB and the installed bundle about 605 to 835 MB (linux-armhf 282 MB and 831 MB). `trust-runtime toolchain bundle` refuses a folder whose compiler is one for another platform's computers. |
| 0.69 | 14 December 2026 | CODESYS's pointer and type forms (the owner's decisions of 11 December 2026): §7.3, a pointer names its object from where it points to the object's end, `p[i]` takes the element `i` places on through `lib::pointer_index`, and an index outside the object is `IndexOutOfBounds`; under the CODESYS profile `ADR` of an array bound to a `POINTER TO BYTE` reaches the array's bytes (DEV-039); §6.2, `__XINT`, `__UXINT` and `__XWORD` are stored in 8 bytes on every target and kept in 32 bits on a 32-bit target by the library's checks; §12.2, a pointer into an array reaches the new array's end after an online change. |
| 0.70 | 16 December 2026 | §4.4: the target `wasm32v1-none` builds a program image for a WebAssembly host: the target field `WASM`, 4-byte addresses, one position-independent module that imports its memory and function table, and entry `i` exported as `trust_entry_<i>` with `code_offset` `i`. A project with Rust POUs does not build for it (specification 48 RU-04). The image checks, signatures and stack analysis treat it as a CPU target's image. The status line names the current version (it named 0.42). |
| 0.71 | 16 December 2026 | §5.6.1, the copy of directly represented values by a WebAssembly guest, is removed with the module `trust_plc_abi::guest` that carried it: it served one simulator's exchange, and no truST runtime or tool used it. |
| 0.72 | 16 December 2026 | §12.2 made exact for the pointer forms of 0.69: a pointer reaches from an element to the new array's end only when its target is the array's element type; a `POINTER TO BYTE` that holds the address of an array of another element type is `NULL` after an online change. §6.2: the 32-bit checks of `__XINT`, `__UXINT` and `__XWORD` are not built yet; `SIZEOF` gives the address width. |
| 0.73 | 16 December 2026 | A pointer reaches the whole object it points into, from the object's first byte to its end (the owner, 16 December 2026: `p[-1]` is valid inside the same array, as CODESYS reads it; outside the object it is `IndexOutOfBounds`): §7.3, a pointer's position, the bytes from its object's first byte to its target, joins its offset and extent, and `p[i]` takes an index from minus the whole elements that the position holds to the extent's last whole element, with the details the index, the first index and the last; two pointers are equal when they point at the same place. The reference keeps its 16 bytes and gives the room to the position: its generation is 16 bits and its character index, now the position, 32. §8.2: the kernel interface version 9, since the layout of a reference is part of the interface. §12.2: a pointer into an array reaches the whole new array after an online change. |
| 0.74 | 16 December 2026 | Two bindings that CODESYS socket code relies on compiled (specification 49 §14): two pointers compared for equality (`hSocket = RTS_INVALID_HANDLE`, `p = q`), by the addresses they hold, under the CODESYS profile as under the IEC rules, since DEV-031 reads a reference as the value it names and a pointer only through `^` (specification 02 §4.2); and an integer stored as a bit string of its width, or the other way, in an assignment or as a call's argument (`sin_port := SysSockHtons(8080)` stores a `WORD` in a `UINT`), which keeps the bits as the explicit conversion does (specification 05 §3; DEV-037). The build refused them with "a value that is no scalar where a scalar is needed" and "the implicit conversion of WORD to UINT is not compiled yet" (NX-09). A store between an integer and a bit string of other widths, and the address of a member of a `STRUCT OVERLAP` (`ADR(addr.sin_addr.ulAddr)`), stay refused. The image format is unchanged. |
| 0.75 | 16 December 2026 | §6.2: the 32-bit checks of `__XINT`, `__UXINT` and `__XWORD` that 0.72 listed as not built are built (specification 02 §1, "Address-Width Integers"): the lowering gives the library's `lib::address_int`, `lib::address_uint`, `lib::address_bits` and the bit functions of the address width to the places where a value of the three is made, and they decide by the width of the target the generated code is compiled for, so the code stays the same for every target and the storage 8 bytes. Initial values and `VAR_CONFIG` values, which the build works out once for every target, are not checked yet. |
| 0.76 | 16 December 2026 | §8.10, NX-17 to NX-19: the runtime in a WebAssembly host, the crate `trust-platform-wasm`, which any host runs through the host interface of NX-19, version 1; a program's module checked before the host instantiates it in the instance's memory and table, the build's other exports left unbound and a module that needs a dynamic loader's relocations or constructors refused (owner, 16 December 2026: the WebAssembly runtime is generic, and a host adopts it). |
| 0.77 | 16 December 2026 | §4.4: the build checks the WebAssembly module it links by NX-18's rules with the runtime's own code, so that the build and a WebAssembly host's runtime cannot disagree on a module. |
| 0.78 | 16 December 2026 | §12.3: a device holds an online change in memory because it writes no flash while a program runs; a computer installs the change as its installed program (specification 34 §11.3, which no longer keeps every online change in memory). |
| 0.79 | 16 December 2026 | §8.10, NX-20: what changes the host interface's version and the host's refusal of an instance of another version; no maximum on the instance's memory and table, and the refusals of a program that does not fit; where a host that debugs runs an instance, a browser in a dedicated worker of a cross-origin isolated page. |
| 0.80 | 16 December 2026 | §8.10, NX-21: the host for JavaScript engines that truST ships, with its links within a thread and between threads, and a device on the computer under Node.js with its clients, storage and reboots; NX-17 says that truST holds no host product's code. NX-19: the host's storage keeps plain bytes (`read` and `write` in place of `program` and `erase`), and the instance keeps a flash's rules over them, so that no host holds them. |
| 0.81 | 16 December 2026 | §4.4: a project with Rust POUs builds for the WebAssembly target as for every other, checked by specification 48 §9.4 (specification 48 0.19, RU-04, RU-82). |
| 0.82 | 17 December 2026 | NX-19, §8.10: `unbind` releases a module's table slots for a later `bind`, which takes released slots, also those of a `bind` that failed, before it grows the table, so that loading programs and changing them online keep the table at the slots of the programs bound at once; the JavaScript host of NX-21 does so. NX-18: a stopped program stays bound, as specification 34 STATE-08 restarts it in place; its module is released when the program is dropped, at the load of another program or at the commit or refusal of an online change (the text said at a stop too). |
| 0.83 | 18 December 2026 | §8.11 (NX-22 to NX-34): library code, interface version 10 (specification 52 §10 step 2): the block families, kinds and instances in `FAMILIES`, `KINDS` and `INSTANCES` and the walk that finds them; the library area; `LibCx` and the kernel's functions; the exchange point, its recorded writes and buffer checks; the operation on the communication worker or the chip's loop; staging and publication; Stop; handles; faults and their report and trace; hangs, budgets and stacks; the checks. The next part of step 2 completes the online-change contract that interface version 10 needs (NX-29); step 3 specifies the kept diagnosis entry before its use (NX-31). §5.3, §5.4, §7.1, §8.2, §8.3, §10.2, §10.4 and §12.3 refer to it. |
| 0.84 | 18 December 2026 | §8.11 NX-29: how an online change carries library code. Library code runs only while the change is prepared: the copy of the same version's state or Convert, the new exchange's renumbering call (bit 2), Retire of the instances that nothing continues and Stop of the families that the new program lacks, which change nothing outside the new program and the running program's queues, so that any fault refuses the change. The swap runs no library code: the kernel publishes what was staged with the traffic it covers, closes the handles of what nothing continues and the shared handles that renumbering staged, and passes the others to their new owners. NX-25, NX-26, NX-27, NX-28, NX-32 and NX-33 follow. With it, interface version 10 is complete. |
| 0.85 | 22 December 2026 | §7.3: references to a call's own variables, which IEC 61131-3 §6.6.1.4.1 (a `VAR_IN_OUT` given a variable of `VAR` or `VAR_TEMP`) and `ADR`, `REF=` and a `REFERENCE TO` input take and which ended the scan with `ReferenceLifetime` before: they hold from the start of the call to its end, and a dereference after it is that fault. The reference's area is 8, its number is given once in 2^48, and the module finds the variable through the call records in `Cx::frame`, which a release image links for such a call too. `Cx::next_number` holds the next number, so the kernel interface is version 10, and that of library code, not built yet, becomes version 11. §6.4, §6.5, §7.1, §8.2, §8.11, §12.2, §12.3 and §13.2 follow. `p[i]` moves by the bytes that an element takes, as it always did; the text said `SIZEOF(T)`, which is less for a string (specification 29 §1). |
| 0.86 | 22 December 2026 | §6.2, §7.3: a member of a `STRUCT OVERLAP`, or an element of an array in one, has an address (`ADR`, `REF`, `REF=`, a `VAR_IN_OUT`), which the build refused before, so that `SysSockInetAddr(ip, ADR(addr.sin_addr.ulAddr))` builds: the backing is aligned to the largest power of two, 8 at most, that divides its bytes, and the member is the variable at its bytes (specification 02 §3.6). `SIZEOF`, the members' offsets in the backing and the layout on a wire stay. An array of texts, of unions or of packed structures no longer binds a `POINTER TO BYTE`, which reached the bytes of its storage, the texts' lengths and the padding among them, instead of the bytes that `SIZEOF` counts; `ADR` of a structure binds one, a pointer to an integer or a bit string binds one of the same size, and a pointer to a pointer gives the pointer behind it where that is wanted (specification 02 §4.4). A pointer to a `STRING` given as one to bytes names the string's bytes and no longer its length, and a pointer to bytes taken from a row of an array of arrays reaches the whole array. |
| 0.87 | 22 December 2026 | §13.3: the forces are applied once more after the runtime's links have written what they received into the program, before its tasks run, so that a force holds over a link as it holds over a physical input (specification 10 §4.7, step 2: the runtime's inputs, then the forces). Before, the links wrote after the forces: every tool showed the forced value of an MQTT tag, of an ADS, OPC UA, S7 or EtherNet/IP point or of an output of a block of the Comm library, while the program ran on the link's. |
| 0.88 | 22 December 2026 | §5.12: the crate table lists the crates of the selected libraries too, and an image has one whenever the project or a library it selects has a crate; the checksums come from the build's lock of specification 48 RU-92. |
| 0.89 | 22 December 2026 | §5.15 `NEEDS` (section 23): the system families that the module's library code calls, signed with it; §10.2 step 5 checks them on every image against the device's components and the deployment record's section 11, and the wall clock against the header's flag (specification 52 RC-42, step 2, decided under the owner's delegation of 18 December). |
| 0.90 | 22 December 2026 | §5.8, §10.2 step 5: the type table is checked whole, each record once and without allocating: its kind, its names and types, its members and elements inside its bytes, an open array only behind a reference, at most 64 aliases, and what a block extends before it in the table. The check had read only names, the start of a detail and array bounds, so that a tool could meet a record that it could not read. The build refuses an array of 2^32 or more elements without bytes. |
| 0.91 | 22 December 2026 | §8.11 NX-24, NX-34: an instance's record names the variable that holds it, and step 5 follows its path from there to its area, offset and type, instead of a walk of all the program's values, whose work a few bytes of an image could make endless. The build lists the instances in the same order as before, and refuses one deeper than 32 levels. §5.8: a type takes the bytes of its kind, and an open array is the type of no variable; an online change had checked the bytes for itself. |
| 0.92 | 22 December 2026 | §10.2: a path that reads an image before it admits it refuses one that it cannot read with the reason of steps 2 and 3, the header's first, so that a program of another release says to rebuild the project, and not that this runtime does not know a section; an install runs steps 2 to 7 in this order on every runtime, and so compares the retained values last. |
| 0.93 | 22 December 2026 | §8.11 NX-25, NX-32: the detail of a misuse names the function, the argument and its value, and the first one is reported, as the runtime error `LibraryMisuse` with the stable code `runtime_library_misuse`. Before, the text said only that the detail names the function and the argument, and the fault would have reached the user as an invalid execution state. NX-26: `buffer` checks the area before the generation, as today's runtime does since interface version 10, so that a buffer in a call's own variable is not reported as another program's; a number of the compiler's own members, such as `__CLASS`, is no member; a `Buffer` names its instance and member instead of a number that the kernel would have to look up, and each use checks the reference again; it takes an in-out `ARRAY[*] OF BYTE` only. A `TIME` that a member's address cannot hold is not written. NX-28, NX-34: a staged record holds at most 28 bits of bytes (`0x0FFF_FFFF`), which leaves its form room beside its length. |
| 0.94 | 23 December 2026 | §5.8: a subrange's detail names its base type by its kind, as the build always wrote it. The runtime read the number as an index into the type table, so that the I/O view, the simulated plants and the MQTT tags took a subrange's variable for one of another type of the program. §8.8: the variables that a computer's links bind by name through an online change (specification 11 §6.7.1). An MQTT tag's address was fixed at the start, so a change of the process image's size was refused; the change now resolves the mappings again. An MQTT tag's variable keeps its own value until a driver gives it one, and an OPC UA point is checked against its global's type, no longer against the value that the global holds at that moment. No image, record or interface changes. |
| 0.95 | 23 December 2026 | §8.5: a call through a function pointer counts in the call graph as a call of each function that it can reach by its types, read from the module's LLVM code (§4.5), so that the stack bound and the refusal of recursions cover it. Before, neither did: a Rust POU's recursion through a pointer was built and ended the runtime's process. |
| 0.96 | 22 December 2026 | §8.11 NX-33: the hang of an operation. A call that runs when the watchdog is enabled has its timeout from then on, and one that runs when it is disabled has no deadline any more; the supervisor checks the operations also while the resource waits faulted, so that a stop and a restart never wait for ever; the scan that runs when a hang is declared gives its values neither to a link nor to a driver; and the scan thread applies the output policy of a hang without waiting for its next cycle. |
| 0.97 | 22 December 2026 | §8.11 NX-26: a stepped scan (`cycle.step`) has no exchange point, so no library code runs in it. NX-29: at a stop the outputs take their safe state before the kernel waits for an operation, where the text quiesced first, so that a slow call cannot delay the safe outputs; at a restart the kernel decides the faults that it holds before the restart changes anything; a run ends once, so a program that never exchanged and one that has stopped get no Stop, and the library area is zeroed at its end, also at a stop; a removal, which always follows a stop, needs none of its own. NX-32: a held fault at a restart is applied by the fault policy and the restart is its recovery; a Stop's fault at a restart is an event. NX-33: what the watchdog's action does when a Stop of a restart returns after the supervisor declared it hung, and when a restart is abandoned beside a hung operation. |
| 0.98 | 22 December 2026 | §8.11 NX-29, as online changes carry library code now: of several instances with one path the first continues the first; Retire comes first for every instance whose path the new program holds and that nothing continues, not only for one of another kind; a program that no exchange point has reached, and one that has stopped, has no run to end, so an online change calls neither Retire nor Stop for it, and the new program's operations wait for the first exchange; and an operation's fault in a program that has faulted already is an event and does not refuse the change that recovers the resource. |
| 0.99 | 22 December 2026 | §8.11 NX-25: the build finds the numbers of the members that library code names and writes them into generated layer 3 (specification 48 RU-93), so `LibApi` has no function `member` that searched for a name in every scan, and the functions' places move up by one. Interface version 11, which brings library code, is not released yet. |
| 0.100 | 22 December 2026 | §4.4: a WebAssembly module's data is one segment, and the build reads a changing `static` from the linker's map, which names each piece of it. The linker joins the data of a position-independent module whatever `--no-merge-data-segments` says, so the build took the segment of two constant tables for a `static` that changes and refused the project |
| 0.101 | 22 December 2026 | §8.5: the stack bound of `MEMFIG` counts the entries of the program's own code; those of library code have the bounds of their own that `FAMILIES` gives (NX-33), so that a program's figure does not grow by code that the kernel admits on its own. |
| 0.102 | 23 December 2026 | §10.2 step 5: the words of the refusals of a program that reads the wall clock on a runtime without one, and of a deployment record that disagrees with its image about the needs or the wall clock (specification 52 RC-42, step 2). |
| 0.103 | 23 December 2026 | §10.2 step 6: the stack bounds of library code are checked against the task stack, in words of their own. With it a kernel of interface version 11 (§8.2) admits and runs library code (specification 52 RC-10, step 2). |
| 0.104 | 23 December 2026 | §8.5, §10.2 step 6, Appendix A: the kernel checks the end of the stack after every call of an entry point, and a call that reached it ends with the fault `StackOverflow` (code 14). The text had promised that fault for a pointer inside a margin, which no kernel checked. The bound of a held program and that of the operations that run on its stack are admitted together, and a computer gives a program a task stack no larger than its thread's. |
| 0.105 | 23 December 2026 | §5.7, §8.11 NX-24, NX-34: the `VAR_STAT` variables of a function block's and a class's methods are members of the instance, which a path and every walk of the program reach, so that a communication block and an alarm there run as any other. §4.5: a project with Rust code is compiled without tables for its `match`es, which held addresses (specification 48 RU-13). |
| 0.106 | 23 December 2026 | §12.2: the drivers' images of the inputs and outputs get no shorter by an online change. §13.3: one set of forces holds for a whole cycle, the one that held when it started, and a write at an output or a marker address is the value of its variables at once. |
| 0.107 | 23 December 2026 | §8.11 NX-25, NX-26, NX-28, NX-33: a number that the member's type does not take, outside a subrange or not declared by an enumeration, is misuse and is not written; no form of a link or an event has a layout before step 3 of specification 52, and the SDK offers no call that stages one; the watchdog's action `restart` drives the safe outputs at a call that does not return, since no restart follows. |
| 0.108 | 23 December 2026 | §5.6: the variables at one hierarchical address share its slot. §8.5: a program that starts or restarts without its scan thread, and one in a test, a bench or a conformance case, has a stack whose end is checked. §13.2: a write or a force at an address while a program is held reaches the variables bound there before the held statement runs. §13.3: a device without memory for the copy that undoes a tool's method call refuses the call. §8.11 NX-33: the log names the fault of a late Stop once. §5.11: the ESP32-C6's firmware hashes with SHA-2's compact rounds. |
| 0.109 | 23 December 2026 | §4.6 NX-08: the extension installs the toolchain that it carries in the background as soon as a window with a truST project opens (`trust-runtime toolchain install --carried --json`), and a debug launch waits for an installation that is under way. `--json` reports the unpacking too, and every install first removes what a stopped one left. |
| 0.110 | 24 December 2026 | §7.7 (new, NX-35): the variables whose addresses overlap hold one value in the bits that they share, so that a write of one is read in the others by the next statement; until now each kept its own until the end of the scan. §8.2: the kernel's sixth function `share` and interface version 12. §5.6: bit 7 of an I/O binding's flags says that the declaration gives an initial value. §6.6: a `FOR` loop's control variable at such an address is held in no local. §12.3, §13.2, §13.3: the same at an online change, at a hold, and for a tool's write or force. §13.2, §13.3: a write at an address gives a variable there the bits that it writes alone; until now it also put the image's other bits back into the variable, which the program or a tool had written by name since. §5.6, §5.7: a variable that a function block, a class, a structure or a union declares at an address has a record in every instance, until now only in one that a program or a block there declares by itself, with the variable's own symbol; and a variable of a call at an address is a global. |
| 0.42 | 6 November 2026 | A recursive call that finds no depth left is reported as the runtime error `CallDepthExceeded`, `call depth exceeded`, with its stable code `vm_call_stack_overflow` (§6.4, Appendix A). Before, the kernel reported it through the bytecode engine's fault type, which the deletion of the engine (0.22) had left with this one fault and a text for the others, `invalid bytecode '<detail>'`, that nothing produced any more. The error's text and stable code are unchanged (checklist G61). |
| 0.41 | 6 November 2026 | Round 2 of the CODESYS vendor conversions of specification 07 §2.10 (`docs/IEC_DEVIATIONS.md` DEV-045), which the type checker accepts under the CODESYS rules, compiled (§6.8): an integer (its low-order 32 bits) and a real to a `TIME` as a count of milliseconds, a `DWORD` to a time of day, and a text to an integer or a bit string by the vendor's parse. The build refused the first three, and parsed a text by the IEC rules. And a `TIME` or an `LTIME` as text, the vendor's text measured on a PFC200 (`T#1s500ms`), which the build refused (NX-09). |
| 0.40 | 6 November 2026 | The CODESYS vendor conversions of specification 07 §2.4 and §2.7 (`docs/IEC_DEVIATIONS.md` DEV-036), which the type checker accepted under the CODESYS rules since 31 October 2026, compiled (§6.8): a duration to an integer, a time of day to a `DWORD`, a `BOOL` and an enumerated value as text. The build refused the first three, and spelled an enumerated value as its number. `TO_STRING` of a duration stays refused (NX-09) until the vendor's text is measured. |
| 0.39 | 6 November 2026 | The AArch64 module's reservation of `x18` (§4.4) made whole: the libraries a module links are built with `+reserve-x18` too (§4.5). Link-time optimization kept their functions' own target features, so `write_parts` (`CONCAT`), `find` (`FIND`), the number texts and `libm` kept values in `x18`; on macOS, which may overwrite the register when it switches threads, OSCAT's `DT_TO_STRF` once gave '2026-0 4-15 13:14' and a test program died of SIGSEGV. A test reads every instruction of an AArch64 module for the register. |
| 0.38 | 28 October 2026 | A computer's kernel makes the module it copied the instructions an ARM CPU fetches before the code runs: `sys_icache_invalidate` on macOS, the architecture's cache maintenance by address on Linux (§10.3). The mapping did not, so on an ARM computer a module could run instructions that the instruction cache still held for its addresses. It was found while a test program that failed once at random on macOS was investigated; that failure did not recur in 40 runs on macOS with either loader, so its cause is not confirmed (28 October 2026). §10.3 no longer says that macOS maps with `MAP_JIT`: the releases are not notarized. |
| 0.37 | 27 October 2026 | The VS Code extension carries its platform's toolchain bundle in `bin/` and installs it on the first build that needs it, with no download; `trust-runtime` installs a bundle beside its own program before it would download one, and the release packs each platform's bundle into that platform's extension (§4.6; the owner, 27 October 2026: "this complete toolchain must be shipped in our vs code extension. the user shall not have to install rust by himself"). |
| 0.36 | 26 October 2026 | A debugger's writes and forces on a compiled program, which a debug session lost when every session became a session with a runtime of its own (the owner, 26 October 2026: "did you run a program, simulate and force values etc? did you test all workflows?"). §13.2: while the debugger holds the scan, `debug.set` writes into the held scan at once, through the stop the hold lends to the reads, a variable a listing showed or a path, a local of a frame on the held call stack included; a computer hands the write to its scan thread and answers once it was applied; a force at a hold is written at once and held as a Live Values force; between scans nothing is written and the client queues the write. §13.3: a `global:` target is a path through the type table, a constant and an instance are refused, and a value is a literal of its target's declared type, also at an address a variable is bound to. The image format and the kernel interface are unchanged. |
| 0.35 | 26 October 2026 | What the control course's tests found on the native runtime (the owner, 26 October 2026: "all bugs must be fixed before you push"). §5.6: the kernel refuses, before the sample, an input whose bound `REAL` or `LREAL` bits are no finite number, as specification 11's admission policy has the typed `%I` snapshot do, where it sampled them unchecked; and a write past the input or output area is refused as one past the marker area is, where it grew the image so that the sample could no longer copy it and the program stopped seeing its inputs. The image format and the kernel interface are unchanged. |
| 0.34 | 26 October 2026 | What the scan of every example project with `trust-runtime check` found missing (the native gaps lane NG2; the owner, 26 October 2026: "all bugs must be fixed before you push"). §6.2, §6.4, §7.3: the result of a call whose type is a reference, a pointer or an interface, of a function, a method, `SUPER.m()` or a method called through an interface, is a reference wherever one goes: assigned, given as an input, returned, compared, dereferenced and taken by `?=` (IEC §6.4.4.10.3, Table 12; §6.6.6.7, Table 52), as the plant library's `GetAlarm := SUPER.GetAlarm(Index)` needs, and a method's result of a function block's type assigned to an interface names its instance (IEC §6.6.6.5.1); given to another method's result of the block's type (`Relay := THIS.Empty()`), which the build holds as a reference, such a result is copied and not dereferenced, so that a `NULL` result stores `NULL` where it ended the scan with `NullReference` before (IEC §6.4.4.10.3: only `^` dereferences; trust-hir refuses such a result for a `REF_TO` variable, E203). §7.3: a reference to an instance of a derived type given to a reference of a base type spans the base type, as `REF` takes it, so that its dereference as the base no longer ends the scan with `TypeMismatch`. The initial values of arrays of instances and of inherited variables are compiled as 0.31 says. The image format and the kernel interface are unchanged. |
| 0.33 | 26 October 2026 | A tool's call of a method of a live instance between scans, which the control and HMI line's method commands need of a compiled program (specification 39 §21.2; the owner, 26 October 2026: "it must work with our new runtimes"). §5.4: the entry of kind 4, reserved since 0.1, is a tool entry: one for each method of each interface a laid-out function block or class implements whose parameters are inputs only, which reads its call block, gives each input not given its initial value, calls the method through the interface's dispatcher and writes the result into the block; its index is its tool symbol's. §5.7: a tool symbol `@TOOL.<interface>.<method>` for each such method, release and debug images alike, whose children name the block's parts in the stack area (`THIS`, `__GIVEN`, the inputs, the result); a method with an output, an in-out, a function block instance or an `ARRAY[*]` has its symbol without children and no entry. §7.1: the stack area also holds the largest call block. §13.3: the kernel's call between scans, its refusals, an allowance used up undone, a fault of the method the resource's. The image format and the kernel interface are unchanged. |
| 0.32 | 26 October 2026 | What the control and HMI line's services need of a compiled program on a computer, now that both lines are one (the owner, 26 October 2026: "it must work with our new runtimes"). §13.3: a computer's services reach the program at each task's start and end, the programs outside every task included (the access points `TaskStart` and `TaskEnd`), where Control Studio commits and confirms a parameter set or a controller transfer (specification 35, A6.3, A6.8); a path with indices (`Main.Pumps[2, 1].Running`) resolves through the symbol and type tables, and a walk finds every function block and class instance where it is declared. §5.8: a function block's or class's members are followed by its base and every interface it implements, by name; §5.2: image format version 3. |
| 0.31 | 26 October 2026 | What the language features that the bytecode engine gained after the lines split need natively (the native gaps lane). §6.7: the initial values of arrays of function block and class instances, element by element in row-major order with repetitions, and of a named array type (IEC Table 11 features 5a and 5b; specification 02 §3.4), an initial value given to an inherited variable, and structures that hold an instance (feature 7a) are compiled; a frame variable that holds an instance starts as the starting memory lays it out; §6.6: a value that holds an instance is not copied as a whole. §5.2, §6.8, §12.1: the CODESYS conversion rules of specification 07 §2.10 that a project's `vendor_profile` selects are compiled into the program, bit 2 of the header flags records them, and an online change to an image of other rules is refused; a program of those rules whose declarations call a conversion outside a body is refused at build (§6.7). §5.10, §11: the variables of instances are kept as IEC §6.5.6.2 and the decision of 23 October 2026 say, a `RETAIN` instance with its whole tree, under the keys `@global-instance/…` and `@program-instance/…` of specification 11 §6.7. The image format version is unchanged. |
| 0.30 | 25 October 2026 | Signatures that a chip checks as the parts arrive (§5.11; the portability checklist's S5, which the owner's "do whats professional ... you decide" of 25 October 2026 leaves to this specification). `SIGN`'s algorithm 2 is Ed25519ph of RFC 8032 with the context `truST program image`, over the SHA-512 of the image less `SIGN`, so that a device hashes an upload part by part and the check at an install or online change costs only the signature's arithmetic, where the pure Ed25519 of 0.20 hashed a 90 KB image in 0.85 s in one block on the ESP32-C6. Algorithm 1 is refused. A chip reads its trusted keys from its device settings at boot. The chips build the signature code for speed, with the base point's tables. |
| 0.29 | 25 October 2026 | The memory figure counts what a load keeps (§10.4; the portability checklist's L3). The bookkeeping now also holds the cycle's copies of the process images (the last scan's inputs, outputs and markers, and the outputs the drivers last took) and, for a debug image, the debugger's line table: 28 bytes per statement and the file labels; the Live Values and services take the device's reserve. The C6 bench found a debug image of the reference workload whose figure was 10,300 bytes keep 19,772 bytes beside the checkpoint store's buffer: its line table, built entry by entry, had room for 256 entries for its 168 statements, and with Wi-Fi the chip admitted a program its heap could not load. The line table is now built with exactly its entries. |
| 0.28 | 25 October 2026 | The ESP32-C6's program region shrinks from 192 KiB to 112 KiB (specification 34 PORT-06, D.2; the portability checklist's L3; the owner, 25 October 2026, "do whats professional"): the Wi-Fi radio's driver keeps about 81 KB of code and data in RAM, which the link places there whether or not the chip uses Wi-Fi, and the program region gave 80 KiB, so that the main stack keeps its 82 KiB and the heap its 180,160 bytes. 112 KiB still hold the reference workload's running module and its changed release image at once; a changed image beyond the region's room is held in the heap and its module copied into the region (§10.3, §12.3). |
| 0.27 | 25 October 2026 | `STRUCT OVERLAP` with members that are structures or arrays (the one list's N17; IEC 61131-3 §6.4.4.7.1 and its example `Com_data`; the owner, 25 October 2026: "we mist follow the iec standard"). §6.2: such a member lies in the overlap's backing as the bytes of its region type, an overlap of a structure's members at their relative addresses (or offsets) and an array of those, which the type table lists, so that the debugger and Live Values read the bytes the program writes; the generated code reaches its members and elements through `ov::Region` views and checks a variable index; a whole member is copied member by member between its type and its region type. A string member is refused (§6.4.4.7.1). The image format is unchanged. |
| 0.26 | 25 October 2026 | Directly represented variables in bodies (the one list's N16; IEC 61131-3 §6.5.5.1 permits them in the bodies of functions, function blocks, programs and methods; the owner, 25 October 2026: "we mist follow the iec standard"). §5.6: each address a body names is a global of the address's own name, `%IX0.1`, with one `IOBIND` record as a global declared `AT` it has, so the scan samples, publishes and keeps it as it does a located variable; a generated name maps `%` to `__`, which no IEC identifier starts with. The build refused them before. The image format is unchanged. |
| 0.25 | 25 October 2026 | A wall clock on the ESP32-C6 (the one list's N15; the owner, 25 October 2026: "add a time source"). §8.2: the C6's kernel reads its calendar clock, which the computer at the other end of its control connection sets with `clock.set` (specification 11, the runtime clock contract; specification 34 TARGET-06, D.2), and its descriptor offers the wall clock, so a program that calls `CURRENT_DT` installs there. The interface and the image format are unchanged. |
| 0.24 | 25 October 2026 | Several instances of one program type and the program connections (the one list's N14; the owner, 25 October 2026: "add it, we mist follow the iec standard, thats the whole point with truST"). §5.4: each instance has its own program-body entry, also when several share a type, and the entry makes the instance's connections to globals and constants around the body (specification 18 §2.4, IEC 61131-3 Table 62 8b, 9b); an input or output connected to a direct address is an `IOBIND` record of the instance's variable, as a `VAR_CONFIG` location is (8a, 9a). The image format is unchanged. |
| 0.22 | 24 October 2026 | The bytecode engine deleted and the RuSTy comparison accepted (the one list's N11 and N12; the owner, 24 October 2026: "n11, delete it" and "n12, its approved. we can optimize later"; the three decisions reported with them, the user's signing key in truST's configuration folder, no signature check without a trust list and the shared toolchain folder, drew no objection). §15: the old execution layer, the services' engine runner, the comparisons with the engine and the STM32F407 firmware with its adapter and the shared fixture are deleted; a project, a container or a web deployment that brings STBC is refused with "rebuild the project". NX-06, §3, §4.6, §7.4, §8.7, NX-14, NX-15, NX-16 and §13.2 no longer describe the time before the deletion: a build without the toolchain installs it and otherwise fails with the reason, `trust-runtime build`, `bench project` and `trust-dev test` take no backend option, and `runtime.execution_backend` selects nothing. §14.2: the lockstep comparison with the engine ended with the engine (below). §14.3: the measured numbers, not met, and their acceptance; §16: the optimizations. |
