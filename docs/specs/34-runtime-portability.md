# truST Runtime Portability Specification

- **Version:** 0.92 — MEM-15, fixed memory areas (owner, 17 December 2026: "Approved and fix it before release"; staged: stage 1 before the chips pull request); after 0.91 — a fault of library code has the block family, the part and the instance as its site (MEM-05); after 0.90 — a computer that the tools name by an IPv6 address listens on every IPv6 address, and a `restart` of a stopped computer takes the project's control mode, debug surface, log level and event store's capacity (TARGET-11, §11.2, STATE-08); after 0.89 — a computer starts without a program that it refuses, such as one built with an earlier release before an update, as a chip does, and the install puts each release in place as root's (STATE-08, TARGET-11); after 0.88 — the install over SSH refuses a computer that has a `trust-runtime` it did not install (TARGET-11); after 0.87 — a program installed on a computer brings the project's configuration, and the computer keeps its own endpoint, token and services (§11.2); after 0.86 — the tools install truST on a Linux computer over SSH, found by the one search, and update and remove it (TARGET-11); after 0.85 — an online change that commits on a computer becomes the installed program (§11.3); after 0.84 — the runtime runs as a WebAssembly module in any host that supplies the host interface of specification 44 §8.10 (Appendix D.6); after 0.83 — a computer runs on a 32-bit ARMv7 CPU too, Linux on `armhf` (COMPAT-02; specification 44 §4.4); after 0.82 — a chip that cannot read its newest settings record, a sector of its settings or a trusted key admits no program, keeps the record's control token and does not take the older record (TARGET-02; specification 44 §5.11); after 0.81 — a trusted key of `[signing] trusted_keys` is 64 hexadecimal digits or 128, a signer's Ed25519 and SLH-DSA keys (TARGET-02; specification 44 §5.11); after 0.80 — a computer writes its retain file on a writer thread, so no scan waits for the storage (§10; specification 11 §6.7); after 0.79 — `SIZEOF` counts a structure's padding to natural alignment, as the block keeps it (MEM-12; specification 29 §1); after 0.78 — the deployment record's version 4 carries the flight recorder's cycles to a chip (§5.1.1, section 10); after 0.77 — a periodic task is due at its start, registration time being its first nominal deadline (SCHED-05); after 0.76 — the deployment record's version 3 lists the Rust crates of the program image (§5.1.1, section 9); after 0.75 — a `pair.service` writes the pairing record between scans as a claim does (Appendix D.2); after 0.74 — the C6's RAM code holds the scan path and no more (Appendix D.2); after 0.73 — a compiled program image imports nothing, so the bytecode engine's built-in import contracts are gone (§5.2.1, LOAD-06); after 0.72 — identify as a shared component, in every state of the resource (SERVICE-07) (0.71: a chip takes its checkpoint buffer at boot and lends it to each program, and a dropped network driver gives its socket back once its connection has ended).
- **Date:** 25 October 2026
- **Repository:** `johannesPettersson80/trust-platform`
- **Reviewed baseline:** `main` at `be8d81a4a7ab16ca7554b8be0f4723161ec1a47b`
- **Baseline commit date:** 3 September 2026
- **Source recheck:** `main` at `9a15065725c17da2c912055f1509368d3fd01d6c`, 9 October 2026; the reviewed runtime/core sources, workspace manifests/lockfile, specifications, and native CI workflow are unchanged from the original baseline.
- **Scope:** One truST runtime for Linux, Windows, macOS, the STM32U5A9, the ESP32-C6 and a WebAssembly host, with separately scoped dependency/toolchain modernization and target qualification.

**Revision basis:** Retains the A3/A4 construction and shared-engine contracts, B-R1's uniform PLC function set and B-R2's sector-0 placement with a reported 16 KiB upper-region growth target. Selects H's construction-only raw mutation, checked installed-state writes and isolated candidate schema changes in §4.3.1. Adds the uniform eight-byte temporal storage contract and STBC 3.0 compatibility boundary in §4.3.1. Adds the TIME-08 work-unit cost model and the TIME-09 construction allowance, replacing H's per-structure charge rules, and HOST-04's in-place call guarantee. Hosted review corrections and temporal implementation are authored but remain unverified until their consolidated acceptance batch; this specification is not validation evidence. Current source, evidence and authorization remain in the portability checklist; the main-branch baselines above are historical. [D01–D07]

**Requirement status:** This is the canonical implementation plan. “Shall” defines required behavior for the stated future profile, not behavior already implemented. Existing identifiers are retained. Specifications 11/12 distinguish the legacy STBC 1.1/2.0 contracts from the STBC 3.0 migration. Scope authorization and validation follow AGENTS.md; a milestone description is not authorization or evidence that it passed.

## Owner requirements

These are the owner's own words. Every section of this specification carries them out. A section
that conflicts with them is wrong: raise it with the owner, never build it.

- One runtime everywhere: "i would want a universal small runtime that can run on stm32 also, is
  this possible? i dont want many different ports of truST" (5 October 2026).
- No reduced functions: "i never want reduced functions, it will make it impossible with different
  features for different platforms" and "we shall not make anything that reduce functionality of
  the runtime." (10 October 2026).
- The boards in the hardware canvas: "both the esp and stm shall be able to be selectable in the
  hardware canvas" (15 October 2026).
- Debugging from VS Code: "you shall be able to debug from vs code etc." (16 October 2026).
- The same as trust-runtime: "it shall work exactly the same as for the trust runtime on linux, mac
  and windows. thats the whole idea" (16 October 2026).
- Any link: "we shall not only have usb to these boards, we shall be able to connect via wifi, eth
  or whaever" (16 October 2026).
- No limits: "i dont want limit" (16 October 2026).
- Hardware is the owner's decision: "if the runtime does not fit the stm32 i will give you another
  one" (16 October 2026).
- The chip, not the board: "we shall develop for the chip, not for the pheripels. if we detect a
  stm32 on ethernet we shall be able to use it." (16 October 2026).

## 1. Decision and scope

**A1 source status:** The A1 branch implements nominal-deadline readiness, explicit std/no_std collection features, shared libm primitives and target value-slot guards. Its checklist records review and validation separately; none of this establishes compiler-free loading, firmware fit or qualified hardware execution. The checklist records A2/A3 source work and evidence; shared-engine execution and hardware qualification remain later scopes.

truST shall retain one shared Rust implementation of its PLC execution semantics and its STBC bytecode instruction set. Different processors shall receive different compiled firmware binaries, not independently maintained VMs.

The implementation shall extend the existing `trust-runtime-core` extraction. It shall not create a competing core or rename the existing Linux/product runtime simply to accommodate the first MCU.

**This is a runtime-wide improvement, not an embedded-only fork.** Linux, Windows, and macOS products shall consume the same extracted core as MCU firmware. Hosted migration and qualification are required deliverables, not optional follow-up work.

The intended separation is:

> Shared Rust execution engine + validated prepared modules + bounded instance storage + explicit scheduling/numeric contracts + platform and board adapters.

A HAL is necessary, but is not the whole migration. The reviewed code still connects VM execution to the host `Runtime`, compiler-oriented type information, dynamically allocated values, and hosted scheduling facilities. Those dependencies must be separated before an MCU adapter can execute a complete application. [R02–R08]

### 1.1 Intended outcomes

| ID | Requirement |
|---|---|
| ARCH-01 | The same admitted STBC application shall satisfy its declared PLC semantic, scheduling, numeric, import, and logical I/O contract on every claimed target. Exact-trace claims apply only to operations and observations qualified for equality under Section 12; platform math is not assumed bit-identical, and tolerance-qualified numerics do not imply identical threshold decisions. |
| ARCH-02 | MCU firmware shall not depend on compiler/HIR/IDE crates or on operating-system services. It uses the same runtime service code as the hosted product (ARCH-11): the parts of today's `trust-runtime` crate that those services need become shared code that builds without an operating system. |
| ARCH-03 | `trust-runtime-core` shall retain its `forbid(unsafe_code)` boundary. Hardware-specific unsafe operations, where required, shall remain outside it and follow the repository's review policy. |
| ARCH-04 | Platform adapters shall provide mechanisms; the common engine shall own IEC behavior, scheduling decisions, memory rules, and fault decisions. |
| ARCH-05 | Supported bounded controller profiles, hosted and MCU, shall execute without general-purpose allocation, reallocation, or deallocation in their control-cycle paths, including fault paths. |
| ARCH-06 | Unsupported instructions, imports, types, capabilities, or resource demands shall cause an explicit admission failure, never silent fallback or changed semantics. |
| ARCH-07 | The controller shall operate independently of the development computer after a valid application has been installed and started. |
| ARCH-08 | Hosted products shall retain their existing supported features and interfaces while adopting the shared core; MCU limits shall not become universal desktop limits. |
| ARCH-09 | Hosted adoption shall be verified through native execution tests on Linux, Windows, and macOS, compiler-free loading tests, and baseline-relative resource and performance evidence. |
| ARCH-10 | The planned platform-support outcome requires one STM32 chip and one ESP32 chip to qualify with the same runtime: the STM32U5A9 (first on the owner's Riverdi RVT50HQSNWC00-B, a 5-inch STM32 Embedded Display) and the ESP32-C6 (on the ESP32-C6-DevKitC-1). Firmware is developed for the chip and every interface of the chip that the runtime services use, for example the U5's USB OTG and the C6's Wi-Fi and USB; a board's configuration only names which of them are wired, its pins and its Ethernet PHY, so any board with the chip runs the same firmware with its own configuration. An STM32 release may be delivered first, but shall not close the ESP32 deliverable. A different MCU family shall not silently substitute for ESP32. |
| ARCH-11 | Every target runs the same runtime, not only the same engine. The runtime services of trust-runtime behave on a board as on Linux, macOS and Windows: the control connection and its protocol, status, start, stop and restart, the resource states and fault handling, Live Values with read, write, force and release, debugging with breakpoints, pause, continue, stepping, call stack and variables (specification 13), loading a program including online change, access rights, discovery, the communication services, including Bluetooth devices where the chip has Bluetooth, and the web pages and HMI. They are shared code, not a separate implementation per target. VS Code and the other tools reach a board exactly as they reach any trust-runtime; nothing in them is specific to boards. |
| ARCH-12 | A runtime is reached over whatever link its hardware has: a local socket or TCP on a computer, TCP over Ethernet or Wi-Fi and Bluetooth on a board that has them, and USB on a board on a cable. The control protocol is the same on every link; the platform adapter supplies the link. A runtime on the network, a board included, is found by the same discovery as any trust-runtime and can be used at once. |
| ARCH-13 | No target has limits of its own: functionality is never reduced to fit a board. When a board lacks the memory or the hardware for a service, for example a network port, this is reported, and the owner decides on the board. |
| ARCH-15 | Several runtimes on every host (owner, 17 October 2026: "every host shall be able to have several runtimes"). A computer runs several trust-runtime instances, each with its own project, as today. A chip's firmware runs several runtimes in the same way: each has its own installed project, resource state, control connection, retain and diagnostics, and Stop, Start and faults of one do not change another; they share the chip's processor, memory and I/O, and each I/O point belongs to one runtime only. How many fit is measured per chip and reported (ARCH-13); the tools show each runtime of a host as its own runtime. |
| ARCH-14 | Chips and components (owner, 16 October 2026). The truST runtime is a set of components: the engine (`trust-runtime-core`) and the runtime service components above it (ARCH-11), the same code on every target. Linux, macOS and Windows run every component. Each supported chip gets one firmware, released ready-made, that holds every component the chip can hold, as measured; its chip file lists those components (TARGET-03). The tools read the list, offer what the device has, and refuse a project that needs a component the device lacks, naming the chips that have it (ARCH-13). Development boards are examples, for the bench and the documentation; they are neither components nor files of truST. Step 2 of specification 52 replaces the components of Appendix H.3 with those of its RC-41. |

The research supports this separation of responsibilities, not a universal claim that interpretation is smaller or faster than native compilation. The first implementation shall retain STBC and the existing Rust executor. Native compilation, replacing STBC with WebAssembly, or a generalized multi-backend framework shall require a separate, measurement-led decision; none is a prerequisite for this migration. Existing validated internal execution optimizations may remain within the shared semantic implementation. [D02, E05–E09]

### 1.2 Scope boundaries

This proposal starts a runtime-wide execution improvement workstream and a new embedded implementation phase. The existing closed core/host extraction checklist explicitly excluded STM32 bring-up, ESP32 support, and an embedded product promise. Its closure therefore does not mean that MCU support is already implemented. Those old exclusions remain accurate descriptions of that earlier work. [R13]

The STM32 target is the **STM32U5A9** (owner, 17 October 2026): a Cortex-M33 with TrustZone and a single-precision FPU at up to 160 MHz, 4 MB flash in two banks, 2.5 MB SRAM, an Ethernet-less 216-ball package with USB OTG high speed and an on-chip PHY. It is first used on the owner's **Riverdi RVT50HQSNWC00-B**; the display of that module is not part of this track. The STM32F407 track of 16 October 2026 was paused on 17 October 2026 and deleted with the bytecode engine on 24 October 2026 (owner; specification 44 §15): its chip file, adapter and firmware remain in git history, and Appendix D.4 keeps its record. The STM32F407 record that follows stands as the paused track's: a Cortex-M4 with single-precision FPU at up to 168 MHz, 1 MiB flash, 192 KiB SRAM including 64 KiB of core-coupled memory, an Ethernet controller and USB OTG. Its RAM limits and the RAM questions raised against them (O5) are the paused track's; the STM32U5A9 carries the same firmware with megabytes of flash and SRAM to spare (Appendix D.5). It was first used on the owner's **STM32F407G-DISC1**, whose board has USB to the chip but no Ethernet PHY; Ethernet needs a board, or an add-on, with a PHY (ARCH-10). The NUCLEO-F401RE was the first reference board, and its scope B evidence remains; it is no longer the release target. Its firmware was retired 17 October 2026 (owner). Its STM32F401RE provides a Cortex-M4 with single-precision FPU, a maximum CPU frequency of 84 MHz, 512 KiB flash, and 96 KiB SRAM. These are device capacities, not bytes available exclusively to truST. The board makes compactness an early constraint; complete-runtime fit and timing remain unmeasured. Record the physical board/MCU revision, memory reservations, pins, clock source, toolchain, and HAL before board implementation. [E24–E27]

One **ESP32 target is required**. The revised provisional reference is **ESP32-C6-DevKitC-1**, using `riscv32imac-unknown-none-elf` and `esp-hal`, with its Wi-Fi as a network link of the runtime (ARCH-12). No ESP32 board possession or purchase is asserted. C6 supplies the A extension needed by the existing atomic-reference-counted values during bring-up; it does not make those values bounded. M0 confirms board availability and freezes the build. M1 checks its isolated core graph, M2E executes the common fixture on actual hardware, and M5 qualifies the profile. C3/IMC becomes a later optional no-CAS profile after storage/atomic retirement, rather than contradicting the early-storage sequencing. RISC-V/Xtensa and bare-metal/ESP-IDF choices remain distinct. [E56, E57]

An STM32H7 board remains an optional later target. It is not a prerequisite to start on the available F401. When the runtime does not fit the F401, or the F401 lacks hardware that a service needs, for example a network port, that is reported and the owner selects the STM32 board (ARCH-13); a larger board shall not be reported as a passed F401 gate. Native ST compilation, an assembly rewrite and FPGA execution are outside this implementation. Every runtime service of trust-runtime, including online change and the communication protocols, is in scope on the boards (ARCH-11). Existing supported hosted online-change workflows remain subject to the compatibility requirements.

This specification defines an operational control runtime. It does not establish a certified functional-safety runtime or replace independent machine safety measures.

## 2. Repository findings

This is a source and architecture review of the pinned baseline, not a measured firmware assessment. Builds, tests, linker sizes, or hardware timing were not executed during this review. Existing checklist results are repository-reported evidence, not newly reproduced results.

| Reviewed area | What exists | Consequence for this design |
|---|---|---|
| `crates/trust-runtime-core/src/lib.rs` | Conditional `no_std`, `extern crate alloc`, `forbid(unsafe_code)`, and portable value, task, VM-helper, bytecode, and fault modules. | Extend this crate rather than adding another core. `no_std` does not establish allocation-free execution. [R02] |
| Core and workspace manifests | The core defaults to `std`; `hir` also enables `std`. Core dependencies inherit workspace defaults. | Audit the resolved dependency graph for the actual MCU target, not just the crate-level attribute. [R01, R03] |
| `crates/trust-runtime/Cargo.toml` | Compiler/IDE, UI, web, network, physics, and other host dependencies; several protocol/database defaults. | Do not make the small MCU firmware a feature-reduced build of this host crate. [R04] |
| `runtime/core.rs` and `runtime/vm/mod.rs` | The VM dispatcher operates on the host `Runtime`. That state includes `TypeRegistry`, services, debug data, hosted deadlines, and VM caches. | A portable execution-state boundary still has to be extracted. Moving helpers is not equivalent to having a standalone engine. [R06, R07] |
| `trust-runtime-core/src/vm/stack.rs` | The operand stack stores `Vec<Value>` and pushes values during execution. | A count limit is not a reservation strategy; storage must be reserved or provided before RUN. [R08] |
| `trust-runtime-core/src/value/types.rs` | Arrays use vectors; structures contain named `IndexMap` fields; the model uses allocated ownership types. | Audit compound values, copying, temporary values, and reference ownership, not only the top-level VM stack. [R09] |
| `io/driver.rs` | `IoDriver` already exchanges whole input/output images and reports health. | Preserve this PLC-oriented boundary; do not replace it with per-instruction GPIO calls. [R10] |
| `scheduler/clock.rs` | `Clock` includes `now`, `sleep_until`, and `wake`, with hosted implementations. | Separate time observation from platform waiting and scheduling mechanisms. [R11] |
| `runtime/cycle.rs` | Inputs precede execution; ready tasks and background work precede output writes; retain work is on this path too. | Preserve the established cycle semantics and explicitly classify any change to persistence/fault ordering. [R12] |
| Bytecode container and validation ownership | Core owns records, BytecodeReader/helpers, errors and stable codes. Host `bytecode/` still owns BytecodeModule, full decoding/validation, byte serialization, and metadata materialization; `encoder/` separately lowers runtime/compiler data into bytecode. | Scope A relocates the complete byte-oriented loader/validator boundary into core and preserves host adapters. No existing core decode API is assumed. [R14, R36] |
| Behavior-lock tests | Existing source fixtures, cycle boundary checks, typed value checks, scheduler and restart references. | Reuse them, and add a genuinely compiler-free loader test plus frozen pre-migration artifacts. [R13, R15] |
| `runtime/online_change.rs` | Documents replacement at a scheduler-cycle boundary, warm restart at the entry point, and retain handling. | Scope executable immutability to an installed generation; preserve this hosted update contract rather than introducing no-restart migration or MCU live update. [R19] |
| `runtime/bytecode.rs` | Applying bytecode validates task names and FB references against already-registered programs and storage. | A complete loader must construct that state from artifacts, not require a host-prebuilt runtime. [R20] |
| `runtime/vm/local_init.rs` and `local_init/expr.rs` | Local initialization uses HIR types/runtime definitions and calls a harness initializer helper. | Extract executable initialization together with loading; serializing constant defaults alone is insufficient. [R21] |
| `memory.rs`, core values, and locked `smol_str` | Variable storage has named maps and `RwLock` caches; values and `smol_str` 0.2.2 use `Arc`. | Resolve storage ownership and transitive atomic requirements before fixing the MCU-facing API. [R09, R22, R24] |
| `stdlib/numeric.rs` | Several `REAL` standard functions use `unary_real`, which computes through `f64`; math calls use hosted floating-point methods. | Select a portable math implementation and measure double-precision work without silently changing results to single-precision evaluation. [R23] |

The reviewed `runtime_core_behavior_lock.rs` constructs its fixture runtime through `CompileSession` before applying bytecode. It is useful regression evidence, but it does not prove that a standalone MCU runtime can initialize itself from STBC without a compiler. That requires an additional test. [R15]

## 3. Architecture and ownership

### 3.1 Dependency structure

```text
Development computer
  ST sources + libraries + project configuration
                    |
          existing compilation/build path
                    |
       program.stbc + deployment metadata
                    |
   control connection: the same protocol on every link
   (local socket, TCP over Ethernet or Wi-Fi, USB)
                    |
      +-------------+--------------------+
      |                                  |
Hosted product runtime              MCU firmware
trust-runtime                       board entry point
Linux / Windows / macOS                   |
      |                                  |
OS-specific adapters                STM32 / ESP32 adapter
(OS, files, network)                (pins, timer, flash,
      |                              Wi-Fi/Ethernet, USB)
      +-----------+----------------------+
                  |
        shared runtime services (ARCH-11)
        - control connection and protocol
        - states, start/stop/restart, faults
        - Live Values: read, write, force, release
        - debugging: breakpoints, pause, step, variables
        - program loading and online change
        - access rights, discovery, communication, web/HMI
                  |
        trust-runtime-core
        - validated executable model
        - bytecode execution
        - task/cycle policy
        - PLC state and process image rules
        - portable standard-library semantics
        - limits and fault decisions
        - small platform interface definitions
```

The arrows above indicate dependency/composition, not a requirement that the core knows the concrete adapters. All hosted products and MCU firmware shall supply adapters to the same core APIs.

### 3.2 Proposed repository organization

```text
crates/
  trust-runtime-core/              EXISTING; extend
    src/
      bytecode/                   portable reading/validation and records
      vm/                         shared executor and instruction semantics
      memory/                     bounded execution storage contracts
      program_model/              executable metadata without HIR dependency
      cycle/                      common cycle orchestration
      scheduler/                  readiness and ordering policy
      stdlib/                     portable primitives needed by execution
      ports/                      small platform contracts
      ...                         existing value, error, retain, watchdog modules

  trust-runtime/                  EXISTING; hosted product and compatibility APIs
    src/host/platform/            proposed Linux/Windows/macOS adapters
    ...                           existing services, configuration and tooling

  trust-platform-stm32u5/          NEW; STM32U5 platform adapter (the U5A9); chip
                                  differences are data (D.5)

  trust-platform-esp32/            NEW; selected ESP32 adapter, initially C6

  trust-runtime-services/          NEW; the shared runtime components (ARCH-11,
                                  ARCH-14), no_std + alloc: control connection
                                  and access rights, start/stop, Live Values,
                                  debugging, deployment, drivers, network
                                  services; used by trust-runtime and firmware

  trust-chips/                     NEW; reads and checks the chip files and embeds
                                  them as the catalog of supported chips
                                  (Appendix H); host only, no firmware dependency

chips/                             NEW; one file per supported chip (TARGET-03)
                                  with its memory layout, interfaces and the
                                  components its firmware holds

firmware/
  trust-stm32u5a9/                 NEW; the STM32U5A9 chip firmware (ARCH-10)

  trust-esp32c6/                   NEW; the ESP32-C6 chip firmware (ARCH-10)
```

The STM32F4 adapter, the shared M2E fixture `trust-board-fixture` and the STM32F407 firmware of
this tree were deleted with the bytecode engine on 24 October 2026 (D.4; specification 44 §15).

Names inside the core are proposed ownership areas, not instructions to rename every existing module at once. Existing public host APIs shall remain available through wrappers or re-exports during migration.

Do not introduce a crate for every trait. Define the portable interfaces in `trust-runtime-core::ports`. Add shared embedded-service or driver crates only when there is a concrete consumer and a clear dependency boundary.

### 3.3 Responsibilities

| Responsibility | Owner |
|---|---|
| Opcode meaning, integer conversion, reference checks, timer behavior | Common core |
| Ready-task ordering, missed-period policy, cycle progression | Common core |
| Application state, frame bounds, process-image binding semantics | Common core |
| Source parsing, HIR, compile-time optimization, rich diagnostics and symbol lookup | Development/host tooling |
| Prepared execution plans and validated VM execution optimizations | Shared preparation/execution code; immutable per installed generation, with the same semantic contract |
| Candidate preparation, installed-generation publication, and handle retirement | Core lifetime/state-transition contracts; host orchestration and reclamation outside bounded execution |
| Control connection, start and stop, Live Values, debugging, deployment, drivers, transport workers, web/HMI servers, databases, discovery | Shared runtime components above the engine (ARCH-11, ARCH-14), the same code on every target |
| Monotonic hardware time, wait/wake, interrupt configuration | Platform adapter/runner |
| Pin choices, external ADC/DAC wiring, polarity, memory reservations | Board support/configuration |
| RETAIN interpretation and restart semantics | Common core |
| Durable storage access and power-loss recovery mechanics | Storage adapter/service |
| Fault decision | Common policy |
| Actual fault-output actuation and reset/watchdog mechanism | Platform/board |

Application-level libraries—alarm managers, motor/valve blocks, plant sequences, and equipment models—shall remain PLC/application libraries, not mandatory runtime components. Only portable primitives genuinely required by VM execution or admitted library imports belong in the runtime dependency set. Optional implementations shall be linked only when needed. Specification 52 carries this out. Its steps 3 to 8 move the Comm sockets, S7, EtherNet/IP and the drivers, except the board I/O, `simulated` and `loopback`, from the shared runtime components of the table above into the program image (RC-06, RC-32). Until each step lands, the table holds.

The architecture layer supplies processor-level mechanisms, the MCU HAL handles peripherals, and the BSP describes the actual board. “Cortex-M4” alone does not describe an STM32 timer, and “STM32F401” alone does not describe a controller's external I/O wiring. H7-specific memory/cache mechanisms shall not become assumptions of the shared engine or F401 adapter.

Use an existing MCU HAL and compatible `embedded-hal` drivers where suitable. `embedded-hal` is a peripheral interface foundation, not a complete PLC platform API; its standard traits do not replace process-image, restart, admission, or fault-policy contracts. [E02]

### 3.4 Artifact, prepared module, and execution state

Three distinct ownership concepts shall be explicit. They may be implemented within existing crates; this is not a requirement for three new libraries.

```text
Portable deployment artifact
  program.stbc + configuration/admission metadata + identities
                         |
              validate, admit, prepare
                         |
Immutable prepared module / execution plan
  instructions, constants, resolved IDs, type/member/import tables
                         |
           bind to prepared instance storage
                         |
Mutable execution state
  PLC globals, FB/class instances, frames, locals, temporaries,
  task state, process images, bounded diagnostics
```

An installed execution generation binds a validated prepared module, its configuration/contracts, and the compatible instance state. Immutability applies to the module within that generation; it does not prohibit a supported hosted generation replacement at a defined boundary. Section 11.3 governs replacement and retirement.

**MODEL-01.** Deployment bytes, prepared executable metadata, and mutable state shall have separate ownership and lifetime contracts. STBC compatibility shall not depend on the internal executor representation, CPU pointer width, or native Rust struct layout. An internal lowering or specialization shall preserve the selected observable semantic/numeric contract and the common conformance corpus.

**MODEL-02.** All execution plans, local-initialization plans, import bindings, and execution-required caches reachable under a bounded profile shall be ready before RUN, including rarely called and indirect targets. First-use compilation/lowering, allocation-producing cache fill or replacement, and lazy metadata construction shall not occur in a bounded control path. Optional plans shall not force every MCU to retain their memory cost.

**MODEL-03.** The resource contract shall not require MCU RAM to retain two complete instruction representations. Where an implementation retains multiple forms, their purpose, region placement, and peaks shall be explicit and fit admission. Unneeded preparation data shall be releasable before RUN. Executable method code should be shared across FB instances rather than copied per instance merely to avoid indirection.

**MODEL-04.** The storage interface shall permit owned host backing storage and borrowed read-only storage with an enforced lifetime. Memory-mapped flash is an option only where the board's access, alignment, availability, and erase/write interference satisfy the profile; it is not a mandatory zero-copy design. Checked decoding and validated access shall not be bypassed to obtain a smaller footprint, and the core unsafe-code boundary shall remain intact.

The reviewed VM owns bytecode and decoded lookup tables and exposes internal execution-plan state. The design above separates these concerns without asserting their measured cost. Other portable runtimes demonstrate separation of deployment and internal instruction representations; those designs are rationale, not truST benchmark results. [R07, D02, E09, E17]

## 4. Execution profiles and build boundaries

### 4.1 Profiles

| Profile | Purpose | Memory policy | Support status |
|---|---|---|---|
| Hosted compatibility | Migrate existing Linux/Windows/macOS products without silently changing behavior | Existing behavior recorded; unresolved allocation or blocking paths explicitly tracked | Transitional only; not evidence of bounded-profile compliance |
| Hosted bounded | Shared-core controller on Linux, Windows, or macOS | Host-provided, application-sized storage prepared before RUN; no general-purpose allocator activity in control cycles, including fault paths | Qualified separately per supported OS/architecture; not automatically a hard-real-time claim |
| Hosted development/simulation | Debugging, simulation, testing, and development tooling around the same engine | Tooling may allocate outside the core control path; simulation can enforce the selected controller profile's resource limits | Existing supported workflows preserved and regression-tested |
| MCU bring-up | Establish compiler-free execution on one board | Explicit bounded heap/arena may be used during preparation; scan allocations must be measured | Engineering milestone only |
| MCU bounded | First supported MCU runtime profile | Pre-admitted storage; no general-purpose allocator activity in control cycles, including fault paths | Released only after all acceptance gates |
| Static-only | Later smaller-memory variant of the same engine | No general-purpose heap at loading or execution | Optional later milestone, not required to prove the first board |

An `alloc`-using build can still have heap-free scans. Conversely, using a `no_std` crate does not remove heap use. The strict static-only profile shall not be advertised until initialization and loading also satisfy that policy. Preparation and timed execution remain separate phases. [E01, E10]

The table describes resource/service profiles, not separate VMs and not alternative scheduling algorithms. A deployment shall additionally identify its scheduling/I/O profile, numeric contract, and timing-evidence classification. “Hosted bounded” or “MCU bounded” establishes neither preemption nor an analytical deadline guarantee by itself.

A feature supported today shall not disappear from the hosted product simply because it has not yet qualified for the bounded controller profile. Such a gap shall be tracked explicitly and resolved, or handled through a separately approved compatibility decision, before claiming full hosted migration.

### 4.2 Dependency requirements

**BUILD-01.** MCU builds shall select `trust-runtime-core` without its hosted defaults or `hir` feature. The portable loader, executable model, standard-library subset, and executor shall not need `trust-hir` to initialize or execute an admitted application.

**BUILD-02.** The dependency audit shall include inherited defaults and target feature unification. Disabling a package's defaults does not automatically disable defaults of its dependencies. MCU builds shall use their own Cargo invocation rather than a combined hosted workspace build as the portability proof. [E03]

**BUILD-03.** Scope A retains Rust 1.95.0, edition 2021, resolver 2, and existing dependency versions except required direct portable edges. Disable default features on the shared `indexmap`, `rustc-hash`, `smol_str`, and `thiserror` declarations; audit every consumer and forward required std features explicitly. This includes source changes: no_std IndexMap has no default hasher, and `rustc_hash::FxHashMap/FxHashSet` are std-only aliases. Introduce a core ordered-map alias/default builder with explicit `FxBuildHasher` for no_std, and use `Default`/`with_capacity_and_hasher` rather than std-only constructors. Migrate value/retain/constant materialization and applicable tests. Preserve insertion/replacement/serialization order; hashing is not the iteration contract. [R35]

For existing std-exposed value/retain map APIs, retain the current std default-builder type through the alias's std definition, so changing internal spelling does not silently break public concrete return/parameter types. The no_std definition supplies `FxBuildHasher`; both invoke the same value/retain implementation. Internal validator sets/maps use explicit portable containers. Preserve stable acceptance/errors, and bound preparation work and counts rather than treating a fast unkeyed hasher as protection against adversarial input. No new hashbrown dependency is required solely for the existing ordered maps.

Relocation initially added core's direct `crc32fast` edge with explicit std opt-ins. B-R1 makes that edge optional under core's std feature; no_std builds use the shared compact IEEE CRC-32 implementation with the same wire result. Add the direct libm edge selected by NUM-05 at its existing lockfile version. Account for alloc imports/formatting in bounded preparation. These portability changes are part of A/M1; Rust/MSRV/edition/Node and broad package upgrades are exclusively M0U. Isolated F401/C6 checks, not a host no-default check, establish the graph. [R03, R25, R36, R37, E45]

**BUILD-04.** Bare-metal checks shall be followed by a fully linked firmware build. The firmware shall provide startup, memory layout, interrupt vectors, panic behavior, and allocator support when applicable. A library `cargo check` is not a complete firmware test.

**BUILD-05.** Assembly shall remain limited to established architecture support or a reviewed, measured optimization. There shall be no processor-specific fork of the bytecode semantics.

**BUILD-06.** Hosted applications may continue using `std`, operating-system threads, filesystems, and networking outside the portable execution boundary. The MCU portability requirement shall not force the entire desktop product to become `no_std`. [E01]

**BUILD-07.** The hosted runtime-only build shall load and execute admitted artifacts without compiler/HIR/IDE dependencies or unselected product services. The full product may retain compilation as an optional authoring service. Core-only and runtime-only feature graphs shall be checked in isolated builds; a full development build shall not conceal accidental dependencies.

**BUILD-08.** Linux, Windows, and macOS shall have native test jobs for the declared supported architectures. Cross-compilation is supplementary evidence, not a substitute for executing the relevant tests on each OS.

**BUILD-09.** M1 shall check separate `thumbv7em-none-eabihf` and `riscv32imac-unknown-none-elf` core graphs for compiler/HIR/host-service leakage, dependency defaults, and synchronization assumptions. Add no new atomic read-modify-write dependency to shared execution. Existing `Arc`/`SmolStr` storage may remain temporarily on these atomic-capable bring-up targets, with allocation/refcount/drop costs recorded; MEM-06/10/11 retires it from bounded value/compound paths before M3 qualification. Optional C3/IMC checks become mandatory only if that additional profile is selected, after this ownership work. Neither Rust 1.99 nor `smol_str` 0.3.6 removes the IMC issue. Do not fabricate target cfgs or introduce an interim replacement-Arc layer solely to claim C3 support. [R09, R24, E30, E31, E46, E56]

For the F401 Cortex-M4F bring-up, `thumbv7em-none-eabihf` is the selected target family. CPU/FPU flags and BSP startup shall match the part's single-precision FPU. The ABI does not provide hardware double-precision arithmetic on this part. Appendix D records the initial HAL/runner direction and decisions to freeze. [E04, E25, E28]

### 4.3 Hosted product requirements

**HOST-01.** Linux, Windows, and macOS shall use the shared loader, execution state, opcode semantics, cycle policy, and fault identities. Host `Runtime` compatibility APIs shall compose or wrap that engine, rather than retain an independent legacy dispatcher as the permanent desktop implementation.

**HOST-02.** Hosted limits shall be selected for the application and deployment, not copied from STM32 defaults. Hosts may allocate backing storage during preparation and offer larger programs, strings, arrays, instance counts, and task configurations while retaining checked execution and admission. The hosted product selects them for each deployment from the deployment record next to `program.stbc` (§5.1.1): it admits the record against the computer's descriptor and prepares the program with the record's limits, and a project without a record keeps the hosted defaults. (Superseded by specification 44: a computer admits a program image itself, §10.2 and §8.8 of specification 44, and an image needs no preparation limits; the record's limits were the bytecode engine's.) Instance identities are 32-bit: the allocator hands out 0 through `u32::MAX - 1` and never `u32::MAX`, and creating an instance beyond that fails with `Overflow` and never wraps an identity or panics, in hosted and portable construction alike. A live instance's identity is never issued again. When a top-level execution entry (§4.3.1) begins, the identities issued since the previous entry began are issued again if none of their instances is still live, as is the case for function-block and class instances declared in a function or method. If any of them is still live, persistent instances included, none of those identities is issued again until a restart or replacement constructs new storage.

**HOST-03.** Existing supported debugger, HMI, protocol, persistence, configuration, CLI, and embedding workflows shall remain available on their supported platforms. Preserve existing APIs except for the explicitly selected H raw-mutation migration in §4.3.1: unrestricted mutable storage and executable type-registry access shall be available only during non-executable construction; installed-state integrations shall use checked writes or candidate replacement. Document replacement APIs and migrate all repository callers; do not silently claim source compatibility for the old live mutable-reference signatures. Hosted online change shall follow the generation, restart, and retirement contract in Section 11.3. The M0 feature matrix shall distinguish implemented support, unavailable platform-specific features, and experimental support; it shall not infer identical service/driver support on every OS.

**HOST-04.** Validated execution optimizations shall remain available where supported and shall use the same semantic and numeric conformance corpus. Their plans shall be prepared from admitted artifacts without requiring an ST compiler session. Bounded hosted profiles shall satisfy MODEL-02 for first use, rare branches, and cache replacement; MCU limits shall not force hosted builds onto a slower path without measured evidence and an approved tradeoff. Register execution scratch shall be reserved during controller construction for each eligible prepared POU and counted against the construction allocation limits. Scratch cleanup shall preserve success, fault and failed-selection semantics. Default values keep their type, depth and lifetime checks whichever constructor path produces them. Calls to a distinct eligible POU shall retain register execution; recursive re-entry into an occupied POU may use the shared stack fallback without resetting the instruction budget. Explicit tier-1 reset clears selected blocks and counters while retaining immutable plans and reserved storage; profile-only reset preserves the selected blocks. Immutable preparation diagnostics retain lowering and specialized-compilation counts and their specific failure reasons after RUN profiling resets. CLI and embedding reports distinguish those preparation results from RUN hits and zero RUN compilation counters. A debugger attached or detached while the resource runs takes effect at the next activation start: an activation already running finishes on the executor it started on. A Tier-1 block's hotness counts every entry over the block's lifetime; evicting a selected block from the bounded cache does not reset that count, so the evicted block is selected again at its next entry. The register profile counts interpreted block entries separately from Tier-1 block executions. Tier-1 has no deoptimization path (a guard miss continues inside the block with generic arithmetic), so it reports no deoptimization counters. Register lowering covers the opcodes the source encoder emits for supported statements: the `HALT` of the FOR zero-step guard (specification 12 §7.3) lowers to a register trap that raises `ForStepZero` exactly as the shared stack path does, so a POU with a FOR loop keeps register execution; Tier-1 may leave that trap's block to the register interpreter.

H implementation choices that are not product behavior stay out of this
specification. The following guarantees bind them:

- Calls. Compositions without register execution may run native stack-to-stack
  calls inside the shared dispatcher's iterative frame loop. Register-enabled
  compositions keep the mixed stack/register activation handler. Either way,
  opcode semantics, call binding, initialization, copy-back, fault cleanup,
  call-depth limits and the shared budget stay identical.
- Work done in place. A register call to a POU whose prepared plan makes no user
  call (a leaf) may complete inside the calling instruction instead of yielding to
  the activation handler; calls that can nest further, calls while debugging and
  callees whose scratch is in use keep the handler. A frame default without an
  executable body that is either a literal holding no reference or nested storage,
  or the zero value of a non-string scalar, may be written straight into the new
  frame. Both keep the general path's results, faults and charges, in the same
  order. A leaf call reserves no handler storage, so that storage is neither
  charged nor a point of refusal; prepared plans and handler records are charged
  at their actual sizes.
- Value transfer. An invocation-owned argument, a completed function output or a
  prepared local payload may move into its destination instead of being copied.
  Moving never changes observable binding: named and positional binding,
  explicit NULL presence, specification 10 §7.5's rejection of overlapping
  writable connections, output aliases and first-fault order are unchanged.
  Values read from storage, borrowed arguments and default constants are copied.
- Output publication. All outputs of one call publish atomically; a later
  failure restores every earlier destination of that call. A failed candidate
  leaves the installed generation untouched.
- Lifecycle markers. Initialized-declaration and once markers keep their
  `(declaration, optional instance identity)` keys and ascending iteration
  order. `None` differs from `Some(InstanceId(0))`, and every `u32` instance
  identity, including `u32::MAX`, is representable. Storage is reserved before
  publication, so a refused insertion leaves markers unchanged. Frame-slot
  initialization publishes no persistent marker.
- Prepared indexes and caches. Frame phase plans, declaration-owner ranges,
  root-owner and sparse POU indexes may be prepared once and reused. Their size
  follows admitted records, never the largest wire identity, and their
  preparation counts against the preparation limits. A cache hit verifies the
  complete identity. Reusing them never waives constant, visibility, staging,
  type or lifetime checks or changes refusal order.
- Typed construction keeps exact `(type, operation)` cycle detection and the
  structural nesting bound, and borrows admitted TYPE_TABLE metadata rather than
  copying it per visit.
- Activations. The execution-frame registry is the single authority for
  reserved identity, activation membership, optional POU/instance owner and
  suspended local payload. Identities increase within one top-level execution
  entry: one task program or function-block invocation, or one engineering
  operation. A retired identity is not issued again within its entry, so identity
  order is ancestry order among live activations, and exhausting one entry's
  identities fails with `Overflow` instead of wrapping. After construction, which
  keeps one increasing sequence, each entry begins with nothing reserved and
  starts again at identity 0. The lifetime checks confine every reference to an
  activation, and every instance it owns, to its entry, so a reissued identity
  cannot name an earlier entry's state, and every checked operation refuses a
  reference into a retired activation. Retirement
  removes liveness, owner and payload together and never abandons owned-instance
  cleanup on a work or deadline failure. Debugger stack views list owned, active,
  suspended ancestors in activation order, followed by the current frame. Their
  frame identities hold for the pause that reported them, as DAP frame
  references do; a later entry may report the same numbers for other activations.
- Edge-qualified inputs bind by admitted POU identity; compatibility callers
  that do not supply it keep name-based resolution.

Their work is bookkeeping under TIME-08 and is not charged, so none of them
changes a program's charged work.

**Optimized-tier decision.** The existing register-IR/tier-1 execution remains an optional internal execution plan of the shared engine, moved during M2B. Its lowering and caches are prepared before bounded RUN; profiling and OS timing remain host adapters. The initial MCU profile omits the register representation and its storage, while hosted products retain the enabled optimized path and its semantic helpers. Scope A may leave the old hosted tier in place temporarily; that is not completed HOST-01 migration. No permanent independent hosted dispatcher is exempted. Compare against the actual enabled hosted tier, using the relevant ARCH-VM-19/20/27/28/31 benchmark workloads and fallback criteria as historical regression references, not newly passing evidence. [R32]

H shall report lowering and specialized-compilation attempts/results as candidate
preparation observations, separately from RUN plan hits, opcode counters and
precomputed fallback reasons. Register profiling resets clear instrumentation only,
without changing tier selection. The existing explicit tier-1 cache reset clears
active selections, LRU state, hit counts and counters, so inactive blocks must meet
the configured hot threshold again. Both resets retain immutable prepared code and
reserved observation records; neither permits first-use rebuilding. Lowering-cache
reset also retains prepared plans: published counters shall distinguish prepared
entries from the old lazily populated cache rather than claiming that legacy cache
occupancy semantics were preserved. Existing hosted cache-capacity/threshold controls may
select an explicitly prepared optimization policy; they shall not authorize lazy
lowering or threshold-triggered compilation in bounded RUN. Preserve the PLC
behavior assertions and publish the changed timing/meaning of these diagnostics;
a preparation count shall not be presented as a first-use execution measurement.
Preserve original bytecode instruction costs across stack/register/specialized
execution, including fixed-budget failure boundaries. Constant-time dispatch and
optimization-selection bookkeeping is included in that instruction accounting;
selection shall use prepared fixed indices rather than scan/shift work that grows
with the program or configured cache. TIME-08 defines the charged work. Do not add
a parallel instruction/work budget merely to hide an optimization's unbounded
administrative cost.

**HOST-05.** Production control execution shall use prepared state and bounded interfaces on hosted targets as well as MCUs. Network, HMI, logging, compilation, and storage services shall not impose unbounded waits on the control thread. Moving an existing blocking path shall preserve behavior or have a separately approved semantic change and regression tests.

**HOST-06.** The simulator shall execute through the same core APIs, with injected logical time and input traces. It shall support the selected controller's capability and resource profile and explicitly report unsupported application requirements. Accelerated simulation shall not bypass required arithmetic, reference, bounds, or instruction-budget checks.

**HOST-07.** The implementation shall support a small set of documented hosted compositions: runtime-only; full controller with selected services; and development/simulation. They shall not become separate VM products. Dependencies and services omitted from runtime-only shall remain absent from its build graph, rather than merely disabled at startup.

These compositions require M2B feature/ownership changes: current `Runtime` embeds web/HMI/control/debug and other host state, and protocol feature switches alone do not produce a compiler-free runtime-only product. Scope A's headless core consumer is a narrower deliverable, not proof that HOST-07 is already implemented. [R06, R34]

**HOST-08.** Hosted migration shall have regression and performance gates of its own and shall not be declared complete solely because an STM32 demonstration succeeds. A target whose tests have not run shall remain unqualified for the new profile.

### 4.3.1 Construction and installed-state mutation

**HOST-09.** H/M2B shall enforce the following lifecycle in the shared core and
hosted embedding surface. This is a truST product API decision, not an IEC
deviation. It preserves the full PLC function set on every platform.

| Phase or operation | Required behavior |
|---|---|
| Non-executable authoring/construction | Raw storage and authoring-registry edits may be exposed here. The object cannot execute. Installation transfers ownership only after LOAD-07/09 admission and construction checks; no mutable authoring borrow may remain against the installed state. |
| Installed controller, including RUN, debugger pause and STOP | Declared storage layout/schema, executable types and code remain admitted and immutable for that installation. Existing supported value and instance operations remain permitted under admitted capacities and lifetime rules. No public API or adapter-trait call may return unrestricted mutable storage or installed TYPE_TABLE access. STOP or a debugger pause alone does not turn installed state into an authoring object. Ordinary PLC value updates remain permitted through checked operations. |
| Live value writes and forces | Use the single engine owner and existing cycle/debugger write boundaries. Preserve authorization, one-time write versus persistent-force behavior, and existing input/output image timing under CYCLE-05/06. Ordinary supported writes shall not require STOP, restart or re-admission. Synchronous owner-local calls may commit at an existing permitted boundary; remote requests use bounded staging/queues where the profile requires them. |
| Code, declarations, types or storage layout changes | Build and validate an isolated candidate outside bounded RUN. Replace only through §11.3's hosted boundary and warm-restart/retain policy, or §11.2's stopped MCU installation. A failed candidate leaves the installed state executable and unchanged. No implicit first-use preparation or recompilation may repair a live mutation. |
| Resource-only task, image extent or direct-I/O binding reconfiguration | Admit a candidate with unchanged executable code, constants, reference identities, types, declarations, construction/default recipes and access policy. Stage scheduler metadata, reset task readiness to the current logical time and sample each SINGLE input as its initial event baseline when replacing task/resource metadata (binding-only edits preserve readiness), and resize flat images with intersection preservation and zero-filled growth. Commit only after binding and safe-output validation. Keep the same PLC storage and installation generation (§11.3), so every reference stays valid, the same instance IDs, non-retained and retained values, hierarchical images, fault, logical time, cycle counters, register observations, stable debugger thread identities and pending debugger requests. Do not rerun initializers, replace the PLC graph, or clone the full store. Failure preserves the installed resource and images. This is the existing hosted resource-update behavior, distinct from code/schema replacement. |
| Debug expression parsing | Use separate authoring/scratch types and immutable installed metadata for lookup. Parsing an expression shall not extend or alter the installed executable type table. Any resulting write goes through the same checked live-write path. Compiler-dependent expression authoring remains in the selected development service, not the runtime-only graph. A runtime evaluates the compiled form of specification 11 §6.13.2 and parses no expression text, so this row's parsing happens only in the tool. |

Retained checkpoint capture is also a checked owner operation. The hosted
`Runtime::retain_snapshot` and `RetainSnapshot::from_runtime` APIs therefore take
an exclusive owner borrow and return a fallible result. Callers shall propagate
allocation/work/deadline failures; an empty checkpoint is never an error fallback.
This explicitly replaces their former infallible shared-reference signatures.

Hosted read-only `VAR_ACCESS` rejection preserves the shared `RuntimeInvalidAlias`
stable identity and adds the contextual message `VAR_ACCESS '<name>' is read-only`.
The hosted adapter may add this context only after the shared checked write rejects
an immutable admitted read-only alias. Unknown aliases and other faults retain their
original identity; rejected writes do not mutate PLC state or latch a scan fault.
This is product diagnostic compatibility, not an IEC deviation.

Checked writes shall validate the destination's admitted type, range, mutability,
applicable caller access policy, reference lifetime and current binding before
committing. Preserve existing visibility/authorization rules, including supported
privileged debugger access; ST lexical visibility shall not automatically replace
the engineering caller's access policy. Preserve
existing conversion and force rules; adding this boundary does not authorize new
coercions or public writes to previously inaccessible members. A rejected request
shall leave its destination, process images, installed identity and task readiness
unchanged by that request. An independent scan may still advance normally.
Validate before commit, including the existing engineering-write deadline rule;
do not report a fallible post-commit check as a rejected write. Rejection of an
invalid management request is not itself a PLC execution fault. Faults originating
in PLC execution continue to follow the existing cycle/safe-state policy. Enabled watchdog policy may select its existing action without erasing the structured deterministic resource-limit cause; physical deadline expiry remains distinguishable.

Checked engineering `write_global`, `write_instance`, `write_reference` and
`write_access` operations use the finite floating-point admission policy in
specification 11: reject REAL/LREAL NaN and infinity recursively through arrays
and structures before commit, with `runtime_non_finite_value`. The policy belongs
to these management boundaries; it does not alter internal IEC arithmetic,
`IS_VALID`, signed zero or subnormal behavior. Construction and management
coercion share the applicable declared-domain rules without removing deliberate
differences in source conversion or initialization semantics. Management preflight also validates
values reconstructed through physical aliases: an integer bit write that would
introduce an aliased REAL/LREAL NaN or infinity rejects before mutation. Internal
PLC bit operations retain their specified IEEE behavior. Strict physical copies
compare floating encodings, preserving NaN payloads and signed zero, rather than
using numerical equality to certify backing consistency.


Required shared-global synchronization is part of the resource transaction.
Admit existing source/destination names, checked assignment compatibility, initial
values and write permissions before starting the resource. Compatible declared
domains need not be identical; each later transfer remains checked against the
destination range. A later operational synchronization failure must enter the same owning
fault policy as a cycle failure, including configured safe outputs. The resource
handle and runtime owner must agree on the resulting fault state.

Cycle-service ports retain structured rejection causes. Destination/type/access/
lifetime rejection of an engineering request remains point-local under the
existing protocol policy; exhaustion of the enclosing cycle's work, copy,
allocation or physical-deadline allowance propagates through cycle fault handling.
Do not discard those operational errors as a Boolean result. Resource-limit
diagnostics retain `runtime_execution_timeout` compatibility while identifying
the bounded cause and used/requested/limit quantities; physical deadline expiry
is distinguishable from deterministic resource exhaustion.

Queue acceptance is distinct from application of a write. A staged request shall
be checked against the active destination and binding again at its commit
boundary; a request targeting a replaced or retired destination shall be rejected
unless an existing supported checked rebinding operation applies. A request that
names a destination by name is bound to that name at its boundary. A request that
names an instance by its identity keeps the installation generation (§11.3) in
which that identity was resolved, and its boundary rejects it with
`ReferenceLifetime` when another generation is installed, so a restart or
replacement in between cannot redirect it to the instance that now has that
identity. Queue exhaustion
shall return an explicit failure without applying the request; the hosted control
surface bounds its pending writes and forces at 1,024 entries each and refuses
further requests with `request queue full` (specification 11, runtime control I/O
and variable mutation contract). Preserve existing
protocol acknowledgements while distinguishing accepted from applied wherever the
protocol exposes completion. References to debug scratch storage shall not escape
into PLC state; installed references returned through scratch parsing retain their
existing checked lifetime rules. Scratch-only type IDs shall not become installed
identities; checked writes resolve their values against admitted destination types.

The portable core owners (`OwnedRuntimeState`, `RuntimeState`) are the embedding
API for drivers, firmware and hosts, and they change state only between cycles,
through an exclusive borrow. Their raw input image is the I/O driver boundary: a
driver writes sampled input bytes there before the next cycle, as the scan's own
input sampling does, and no other storage is reachable as raw bytes. Variables
change only through checked writes. Setting the logical time (HOST-06 simulation),
latching a host-detected fault, clearing a fault and resetting task timing after a
restart are host responsibilities exposed for that use. The installed hosted
controller keeps task-timing resets inside restart and replacement. Debugger
evaluation contexts hold PLC storage privately, and the installed controller does
not implement the execution-adapter traits, so neither offers a path around
checked mutation.

Expose non-executable construction and admitted execution through distinct Rust
types or facades with private installed state. Prefer ordinary ownership and
checked methods over a new framework. Construction-only compatibility methods
may retain familiar names; their old availability on a live `Runtime` is the
explicit source-compatibility change. Document migration examples for globals,
members, aliases and process-image writes, and for schema replacement. The hosted
migration guide is `docs/guides/RUNTIME_EMBEDDING_MIGRATION.md`. Do not
retain a mutable bypass through internal adapter traits, shadow storage, unsafe
self-references, leaked allocations, or panic-based getter restrictions. Existing
host adapter traits may serve implementation/construction needs but shall not
expose raw mutation of the public installed controller. [E49, E68]

H acceptance shall include compile-fail assertions denying raw mutable installed
access in each hosted composition and native regressions for checked live writes
without reinitialization; rejected constant/type/range/access/lifetime/stale
binding writes without side effects; debugger scratch isolation; existing
mesh/service/debug write and force timing; and unsuccessful candidate replacement
preserving the old state. Exercise both supplied legacy 1.1 instruction bodies
with explicit construction context and source-free 2.0 loading. No production
caller may retain a second mutable storage authority. Preparation and bounded
write paths shall satisfy their profile capacities and MODEL-02/MEM-04.

Hosted instruction observers shall project the current invocation and live
suspended callers from read-only shared-engine state, preserving their actual
activation identities and local-slot ordering. Named debugger rows and expression
evaluation belong to detached development snapshots; they shall not insert
presentation frames into PLC storage. Compiler scratch slots remain resolvable
by their physical offsets but are omitted from user-facing variable lists.
Conditions and watches specified by spec 13 shall receive that detached evaluation
context. This corrects the previous hosted VM observer's absent evaluation
context; it is not permission to mutate installed state during a pause. An
internal observer/projection failure shall propagate through normal dispatcher
cleanup and cycle fault handling rather than disappear as a successful
observation. Installation and isolated restart construction shall not publish
candidate observations into the active debugger. Native acceptance shall cover
the actual nested call stack, ancestor retirement, context-dependent watches and
conditions, detached edits and fault cleanup, alongside old hook delegation.

A successful source/schema reload invalidates compiled watch expressions and
their scratch registries together. The adapter clears its compiled-expression
cache at the same successful boundary; subsequent normal evaluation rebuilds
against current metadata. Retired frame locations, observation snapshots, step/stop
state and queued mutations are invalidated at this successful schema boundary;
DAP variable handles cannot be rebound to a different installation. UI watch
definitions remain available. Failed reload
preserves the installed watch set and cache. Detached observation projects one
owned snapshot and transfers or shares that completed immutable projection;
statement refresh must not immediately clone the complete projection again.

Hosted adapters shall borrow the shared engine's authoritative process images;
construction-time image buffers shall not become a second live authority.
Inspection snapshots may clone their selected values outside RUN, while cycle
callbacks use the enclosing cycle work/deadline allowance. Normal driver failure
stops in driver order; the established safe-state policy still attempts every
driver and reports the first failure. An expired execution deadline shall not
prevent that separate safe-output owner operation, and the owning PLC fault
shall remain latched. Failed queued/forced management writes shall report a
`write_rejected` runtime event with destination, error and cycle time rather than
claim application or fault the PLC solely for an invalid request; physical
deadline expiry still faults execution. Retain saving remains before output
sampling. Telemetry and its final hosted output-deadline check remain after the
old flat-Q publication rollback boundary; a late telemetry failure is not proof
that physical outputs were undone.
The common cycle shall distinguish provisional output preparation from physical
driver submission. A preparation/deadline failure before submission, or a driver
error during submission, restores the touched flat-Q windows as before. Once all
drivers return success, those windows are committed; a subsequent deadline or
observation failure still faults the resource but shall not restore that already
submitted logical image. This preserves the hosted publication boundary without
claiming rollback of physical effects, including effects of earlier drivers when
a later driver fails.

This contract is selected for H before changing ownership. It does not pull the
additional M3/M4H reader-retirement, generation-wrap or capacity mechanisms in
UPDATE-03 through UPDATE-08 into H. H must use valid current bindings and preserve
existing stale-reference checks without inventing a speculative reader service.

Hosted bytecode export shall copy the installation's immutable deployment
artifact, not rebuild startup declarations from mutable PLC values or execute
initializers again. Retained/current values remain separate checkpoint data.
The existing plain export omits optional source-debug sections, the sections
that map instructions to source positions (DEBUG_MAP, DEBUG_STRING_TABLE and
LINE_TABLE, specification 12 §6.13); source-aware export preserves the admitted
instruction-to-source map and may relabel source paths. Supplied source text shall agree with an available, original installation
source snapshot before attaching its debug map. A source-free installation shall
not certify unrelated supplied text from a `file_N` label alone; unverifiable
source association is rejected. A source-aware export also rejects an installation
without existing nonempty instruction/source mappings rather than silently returning
a plain artifact. Execution tables and construction
records shall be unchanged by these presentation-only exports.
Rust's construction/borrowing guidance supports the separation; vendor write and
online-change documentation illustrates why mutation and rebinding need defined
boundaries. Neither source defines truST's cycle order or changes its warm-restart
contract. [E49, E68–E70]

#### Uniform temporal storage ABI

The owner authorized the H review correction to preserve the established
64-bit temporal value domain and every platform's full function set. New
applications use STBC 3.0: eight-byte temporal storage, consistent `SIZEOF`,
array strides, relative extents and construction demand. This is an explicit
incompatible artifact ABI change under specification 12 §4.1, not a reinterpretation
of 2.0. Readers preserve legacy 1.1/2.0 widths and reject unknown majors before
state publication. The 3.0 checksum covers the header, so a relabelled version or
changed flag fails instead of selecting other widths (specification 12 §4.1). No temporal function or MCU capability is removed. Existing
explicit I/O/protocol codecs remain checked conversions with their existing widths.
Acceptance includes old-artifact identity/size preservation, rejection by old
readers, negative and greater-than-32-bit temporal round trips, nested relative
array extents, and atomic refusal at legacy physical boundaries. Retain/update
must compare the selected ABI before carrying physical layout forward.

### 4.4 Scheduling/I/O profile and timing claims

The existing nonpreemptive, single-owner resource scan shall be named **`cooperative-resource-v1`** in the deployment contract. This is a proposed profile identifier, not an assertion that the baseline already emits it. It preserves latched inputs, the established ready-task ordering, admitted background work, and one normal output-publication phase after required ready work. PLC-task preemption and per-task physical output commits are not introduced by the MCU port.

**SCHED-01.** The engine shall implement the selected versioned scheduling/I/O profile identically on admitted targets. Migration under `cooperative-resource-v1` shall preserve priority, equal-priority/due ordering, sampled event edges, shared-state access, and process-image behavior. Periodic scheduling shall preserve nominal deadlines under SCHED-05 and specifications 10 §4.3 / 11 §6.2: late samples shall not shift later deadlines, and missed activations remain dropped, counted, and never replayed. The current sampled-time baseline is a defect to correct, not the profile's compatibility oracle. OS/interrupt preemption of the engine thread shall not be confused with PLC-task preemption inside the engine.

**SCHED-02.** Timing admission shall account for release/wakeup jitter, input acquisition and freshness requirements, admitted execution costs, blocking by already-running work, earlier ready work, admitted background work, synchronous imports, bookkeeping, and output completion. Average utilization and instruction counts alone shall not establish schedulability.

**SCHED-03.** Each task or output group with a timing requirement shall distinguish computation completion from required output publication/transfer/feedback completion. Admission shall consider the whole ready batch and the required output evidence, not just the duration of the task that computed an output.

**SCHED-04.** A configuration known to violate a required deadline under the selected profile shall be rejected for that timing claim. A configuration lacking adequate evidence may run only in an explicitly non-guaranteed compatibility/development mode when product policy allows it; this shall not waive memory/type validation, fault handling, or supervision. An application requiring stronger timing evidence shall not be silently downgraded.

Timing evidence shall be classified separately from the resource profile:

| Classification | Permitted claim |
|---|---|
| Unqualified | Functional or bring-up execution only; no supported deadline claim. |
| Measured-qualified | Specified workloads met their deadlines under a recorded platform/load envelope. Observed maxima are not proven upper bounds. |
| Analytically supported | A documented scheduling argument uses justified bounds and stated environmental assumptions. Measured costs with an arbitrary margin alone do not qualify as proof. |

These are proposed descriptor labels. The last classification is not a functional-safety certification or a universal OS guarantee. Section 8.4 defines the admission record and Section 14 defines evidence gates. Qualification applies only to the bound application/configuration and platform envelope.

A future preemptive or independently committed multi-rate profile would need separate state-ownership, I/O-writer, consistency, synchronization, and compatibility rules. It shall not be introduced incidentally through a HAL or RTOS selection. Other PLC runtimes make different scheduling and bus-cycle choices; they do not define truST's compatibility contract. [D02, E08, E11, E12]

## 5. Program, bytecode, and admission contract

### 5.1 Application artifacts

Continue using `program.stbc`. The deployment shall also supply a compact, versioned configuration/admission record generated from the existing project configuration on the development computer.

This record is a new proposed deployment contract, not an assertion that the current repository already emits it. It may be a sidecar or a compatible STBC extension following the existing versioning rules. Do not change opcode meanings to implement it.

The record shall identify the bytecode and configuration hashes; required instruction/semantic features; required native imports; type and library contract versions; scheduling/I/O and numeric contracts; task configuration; computation and output-response requirements; process-image sizes and bindings; requested storage limits; retain-schema identity; and required timing-evidence classification. Target-specific qualification records shall be bound to this identity and the actual deployment envelope, without inserting board pin numbers or native addresses into STBC.

Hardware pin mappings belong to board configuration, not the STBC instruction set. The same STBC bytes can be used on different devices only when both devices support the required features and the application's logical I/O contract. A board-specific firmware image or different peripheral mapping does not invalidate that bytecode portability.

**The installed application container.** A device with an `application` region keeps the installed program and its record in that region as one container, so a chip reads one bounded artifact at boot. Version 2 has the magic `TRSTA002` and carries an install sequence, which orders the two slots of the program store (below). Version 1, with the magic `TRSTA001`, is the same container without the sequence. The program store does not read it and no tool writes it: a `TRSTA001` container is not committed (below), and `cargo xtask portability pack-project` writes version 2.

| Offset | Bytes | Field |
|---|---|---|
| 0 | 8 | Magic `TRSTA002`: its first four bytes are written before the read-back, its last four bytes last, at the commit point |
| 8 | 4 | CRC-32 of bytes 12 to the end of the entry table |
| 12 | 4 | The total length L of the container in bytes |
| 16 | 8 | The install sequence: 1 for the first commit, then one more than the newest committed sequence at each commit; the device writes it, and the transfer's value is replaced |
| 24 | 4 | The entry count, 2 |
| 28 | 16 each | The entries: for each, its kind (4: 1 `program.stbc`, 2 the deployment record), the payload's offset (4) from the start of the container, its length (4) and its payload's CRC-32 (4) |
| 60 | L − 60 | The payloads: `program.stbc`, then the record |

Version 1 has the same fields without the sequence: its entry count is at offset 16, its entries start at 20 and its payloads at 52. Integers are little-endian and CRC-32 is CRC-32/ISO-HDLC as in STBC. A reader (`trust-runtime-services::installation`, shared and without an operating system) exposes no payload before it has checked, in this order, the magic; the header CRC; the total length against the region; the entry count; that each kind appears once; that each entry's range lies inside the total length, outside the header and overlaps no other entry; and each payload's CRC. A region whose first eight bytes are neither magic, an erased region of `0xFF` in particular, holds no installed program.

A writer writes the container in one order: the payloads, then the header fields and the entry table, and the magic last. A write that stops at any byte then reads as no installed program (DEPLOY-03), because the magic is absent until the container is whole. On the bench, `cargo xtask portability pack-project <program.stbc> <deployment-record.bin> <app.bin>` writes a version-2 container with install sequence 1 (the program store, below), through the writer of every other container, after checking that the record reads and describes exactly the program it packs.

**The program store.** A chip's program store holds two containers, one in each of two application slots of equal size, which the chip file names. An install writes the complete container to the slot that does not hold the program the runtime holds, running or stopped, whose image the runtime reads in place (MEM-14); when the runtime holds no program, to the slot that does not hold the newest committed container, or to slot A when neither slot holds one. A container installed after the program that runs, and not run yet, is therefore replaced by the next install, or by the next upload written into the store from its `transfer.begin` on (below), and the running program's slot is never written. The writes run in steps of at most one erase unit, or at most one step budget of programmed or read-back bytes, so that a loop pass serves the link between them (STATE-08). The order is: erase the units the container needs, starting with the unit that holds the magic; program the payloads, then the header fields after the magic, then the first four bytes of the magic; read back every byte that was programmed; and program the last four bytes of the magic. That last program is the commit point: a container is committed only when its magic reads `TRSTA002` in full, and it then holds the sequence the device gave it. An install that stops at any step, or whose read-back fails, leaves the newest committed container as it was, so the previous program stays selected (DEPLOY-03). At boot the store reads the header of each slot, and only the header. A slot is committed when its magic reads `TRSTA002`, its header CRC-32 is good and its total length lies between the header and the end of the slot; any other slot holds no committed container. A slot whose first eight bytes read `TRSTA001` holds a version-1 container, which is not committed: it takes no part in the order, and the next install overwrites it as it overwrites an erased slot. When neither slot holds a committed container the boot is refused with `no installed program: <reason>`, whose reason is `slot A holds a TRSTA001 container, which is not committed (only TRSTA002 is read)` for the first slot that holds a version-1 container (`slot B` when only slot B does), and `no TRSTA002 container in either slot` when neither slot holds a container at all. An erase stopped part-way through a slot's first unit can leave the magic over a damaged header, whose sequence cannot then be read, so such a slot is not committed; a damaged payload or a refused admission under a good header is a damaged committed container. The committed container with the highest sequence is selected, and its payloads are checked and its admission is granted (§5.1.1). If either check fails, the boot is refused with `no installed program: <reason>`, and the other slot is not selected in its place. Two committed containers with the same sequence also refuse the boot, and the reason names the sequence. A device that is refused serves its control link in the Stopped state with that reason (STATE-08) and takes an install (§11.2). The boot checks the selected container where it lies in its slot and prepares the program from it there: the program's image is the slot's bytes (MEM-14), and the device copies no part of the container to the heap but the decoded record. A device that cannot read its flash in place reads the container into memory instead, and refuses one longer than that memory, before anything is read, with `the installed container needs <n> bytes, more than the heap's <m> bytes`. A `restart` that loads a newer container (STATE-08) drops the program it held before it reads the newer one in the same way. A rollback needs an explicit activation with its own check (DEPLOY-06); none is defined here.

**An upload written into the store** (the owner, 23 October 2026: stream uploads into the inactive slot, the header last, the SHA-256 worked out as the parts arrive). A chip whose resource is Stopped writes an upload into its program store as its parts arrive, rather than holding it in its heap, so that it installs a program as large as a slot: the ESP32-C6's slot holds 2,060 KiB, its heap 112 KiB. The upload goes into the slot that an install would write when the upload begins (above), and the install of the upload commits it there. `transfer.begin` erases the slot's first erase unit, which holds the magic, so the container that the slot held is no longer committed before any of its bytes is replaced: no boot, `restart` or stepped scan selects it from then on. Each part is then written at its offset in the steps of an install: the erase of each erase unit that the part reaches into and no earlier part reached into, the program of its bytes in steps of at most the step budget, and their read-back. The first 60 bytes of the upload, the container's header, are not written: the session keeps them with its part buffer, and nothing else of the upload is held in memory. The slot therefore holds no committed container until the install's commit point. `program.install` checks the container where it lies in the slot (MEM-14), with the header that the session kept (§11.2), and its commit programs the header after the magic with the sequence the device gives it, then the first four bytes of the magic, reads both back, and programs the last four bytes of the magic, the commit point. A reset, a loss of power, an abort, a refused install and an upload whose SHA-256 does not match leave the slot without a committed container and the other slot as it was (DEPLOY-03). An upload begun while the resource runs is held in the heap, because no flash is written or erased while a program runs (Appendix D.2): it serves an online change (§11.3), and an install after a stop when the heap holds it. A `restart` that starts the resource ends an upload written into the store (PORT-05).

**A first flash.** The container that the bench packer writes holds install sequence 1, the sequence that the first commit into an empty store gives, and is otherwise the container `program.install` commits for the same program and record: for them the two are the same bytes. Written into slot A by a flasher (`application_a` of the chip file), it is therefore a committed container, and the first `program.install` after it writes slot B with sequence 2. A flasher does not write in the order of a commit, with the magic last, so a flash that stops part-way can leave a good header over missing payload bytes; the boot then refuses the container as damaged (above), and it is flashed again. A first flash is a bring-up path (DEPLOY-02), not the interruption-safe install of §11.2.

### 5.1.1 The deployment record

**Specification 52.** Its step 2 adds a requirements section in version 5 of this record, beside the Contracts section and its capability bits, which stay (RC-42).

The record of §5.1 is one binary file, `deployment-record.bin`, next to `program.stbc`: a sidecar,
so STBC is unchanged. It is the same record on every target. It describes one STBC 2.0 or 3.0
program. Integers are little-endian, CRC-32 is CRC-32/ISO-HDLC as in STBC, and SHA-256 is that of
FIPS 180-4. `trust-runtime build` writes it (specification 11 §6.8.1d), and so does every tool that
writes a program into a project: the setup wizard and the web deployment write the record of the
new program, and `trust-runtime deploy` copies it with the program.

| Offset | Bytes | Field |
|---|---|---|
| 0 | 4 | Magic `TRDR` |
| 4 | 2 | Record version, 1 to 4 |
| 6 | 2 | Section count |
| 8 | 4 | Record length L in bytes, header and CRC included, at most 65,536 |
| 12 | L − 16 | The sections, in ascending order of their identifiers |
| L − 4 | 4 | CRC-32 of bytes 0 to L − 5 |

A section is a 2-byte identifier, 2 reserved bytes (0), a 4-byte payload length and the payload.
Version 1 has these seven sections, each once; version 2 has them and section 8; version 3 has them,
section 8 and section 9; version 4 has them, sections 8 and 9, and section 10:

| Section | Payload |
|---|---|
| 1 Application | The program's SHA-256 (32 bytes) and length (4); its STBC major and minor version (2 + 2) and header flags (4); the configuration identity (32); the retain-schema identity (32) |
| 2 Contracts | The scheduling/I/O profile (2): 1 is `cooperative-resource-v1` (§4.4). The numeric contract (2): 1 is the contract of §12.1. The required timing evidence (1): 0 unqualified, 1 measured-qualified, 2 analytically supported (§4.4). Reserved (1), 0. The required capabilities (2): bit 0 is the platform wall clock that CURRENT_DT reads (§5.2) |
| 3 Limits | The requested preparation limits, 8 bytes each, in this order: artifact bytes, preparation bytes, preparation work, validation scratch bytes, validation work, construction values, construction bytes, process-image bytes, work, construction work, call depth |
| 4 Process image | The input, output and marker image sizes in bytes and the number of I/O bindings (4 each) |
| 5 Tasks | The task count (2) and 2 reserved bytes, then for each task in declaration order: its interval in nanoseconds (8, signed), its priority (4) and its flags (4), of which bit 0 marks an event task (`SINGLE`) and the others are 0 |
| 6 Imports | The import count (2) and 2 reserved bytes, then each built-in import of the program once, ordered by kind and then by name: the kind (1), 1 for a function and 2 for a function block; the name's length (1); a contract version (2); the canonical uppercase name. A compiled program image imports nothing (§5.2.1), so its count is 0 |
| 7 Configuration | The settings a device without an operating system needs from `runtime.toml` and `io.toml` (below): the resource name, the cycle interval, control, the log level, retain, the watchdog, the fault policy, the event-store capacity, the task overrides, the I/O drivers and the safe state |
| 8 Driver parameters (version 2) | The driver count (2), which is section 7's, then for each I/O driver in section 7's order: the length (4) and the UTF-8 text of the driver's `params` table as JSON (below) |
| 9 Crates (version 3) | The crate count (2) and 2 reserved bytes, then each crate of the program image's crate table (specification 44 §5.12) in its order: the source (1: 1 a registry, 2 a path, 3 a git repository), the lengths of the name and of the version (1 + 1), a reserved byte (0), the checksum (32) as the crate table holds it, then the name and the version in UTF-8 (below) |
| 10 Cycle traces (version 4) | The flight recorder's cycles (8, unsigned): `[runtime.trace] flight_recorder`, 0 for none (below) |

Section 7 carries what a device without an operating system needs from the project's `runtime.toml`
and `io.toml`: a computer reads those two files themselves at each start, and a chip never parses
them. Its payload is, in this order, every integer little-endian and every text a 1-byte length and
its UTF-8 bytes, at most 255 bytes:

| Field | Bytes |
|---|---|
| Resource name | a text; empty in a record whose build did not fill this section |
| Cycle interval | 8, unsigned, nanoseconds |
| Control: the flags, then mode | 1 (bit 0 `debug_enabled`, bit 1 `start_paused`, the other bits 0), then 1 (1 `production`, 2 `debug`) |
| Log level | 1 (1 `error`, 2 `warn`, 3 `info`, 4 `debug`, 5 `trace`: the names the runtime's configuration parser accepts, where `warning` is `warn`) |
| Event-store capacity | 4, unsigned; 0 is the device's default, otherwise the newest events the store keeps (specification 11, `runtime.events.capacity`). The decoder accepts every four-byte value; admission refuses one above the device's maximum (step 7 below) |
| Retain: mode, then save interval | 1 (0 `none`, 1 `file`), then 8, nanoseconds |
| Watchdog: enabled, timeout, action, hang action | 1 (0 or 1), then 8, nanoseconds, then 1 (1 `halt`, 2 `safe_halt`, 3 `restart`), then 1 (1 `fault`, 2 `abort`) |
| Fault policy | 1 (1 `halt`, 2 `safe_halt`, 3 `restart`) |
| Task overrides: presence | 1 (0 none, 1 present) |
| The task overrides, when present: count | 2 |
| Each task override: name, interval, priority, single input, program count, then its programs | a text, never empty; 8, nanoseconds; 1; a text, empty for none; 2; then each program name, a text never empty |
| I/O drivers: count | 2 |
| Each driver: name, enabled | a text, never empty; 1 (0 or 1) |
| The `gpio` driver's inputs: count | 2 |
| Each GPIO input: address, line, invert, debounce | 7; a text, never empty; 1 (0 or 1); 4, milliseconds |
| The `gpio` driver's outputs: count | 2 |
| Each GPIO output: address, line, invert, initial | 7; a text, never empty; 1 (0 or 1); 1 (0 or 1) |
| Safe state: count | 2 |
| Each entry: address, value type, then value | 7; 1 (1 `BOOL`, 2 `SINT`, 3 `INT`, 4 `DINT`, 5 `LINT`, 6 `USINT`, 7 `UINT`, 8 `UDINT`, 9 `ULINT`, 10 `BYTE`, 11 `WORD`, 12 `DWORD`, 13 `LWORD`, 14 `REAL`, 15 `LREAL`); 8, little-endian, zero-extended above the type's width |

An address is 7 bytes: the area (1: 1 `%I`, 2 `%Q`, 3 `%M`), the size (1: 1 X, 2 B, 3 W, 4 D, 5 L),
the byte offset (4) and the bit (1, 0 unless the size is X). A line is a text exactly as `io.toml`
writes it: a number's decimal digits, such as `17`, or a pin name, such as `PD12`. A driver whose
name is not `gpio` carries no lines. `trust-runtime build` fills this section from the project's
`runtime.toml` and `io.toml` with the runtime's own parsers and checks, so every value has the
meaning and the defaults it has on a computer, and refuses a value the section cannot hold with the
reason and without writing a record.

Section 8 carries each driver's parameters, so that a chip runs every `io.toml` driver it carries
out with the keys, the defaults and the checks of a computer (TARGET-01), which the GPIO lines of
section 7 cannot express for the other drivers. A driver's text is its `params` table as the
runtime's parser read it, written as JSON: a TOML table is a JSON object whose keys are in the byte
order of their UTF-8, so the same file gives the same bytes; a string, an integer, a boolean and an
array are the same JSON value; a float is a JSON number in its shortest form that reads back as the
same value; and a TOML date or time is the JSON string of its RFC 3339 text. A float that is not a
number or is infinite has no JSON form, and the build refuses it with the driver's name and key. A
driver without parameters has `{}`. Version 2 added this section (decision of 25 October 2026: a
section added after those of version 1, as the rule below has a later version do). A chip
runs a driver it carries out from its text, and refuses one it does not carry out by name with the
reason, and a driver other than `gpio` of a version-1 record with `rebuild the project: its record
holds no driver parameters`.

Section 9 lists the Rust code the program holds (specification 48 RU-79): the crates of the program
image's crate table, each with its name, its version, where it comes from and its checksum, the
SHA-256 that `Cargo.lock` pins for a registry crate and the commit of a git crate (specification 44
§5.12). The record takes them from the image, as it takes the image's other tables, so every tool
that writes a record from an image writes the same list, and a program without a Rust crate has
none (count 0). A name and a version are each 1 to 255 bytes. Version 3 added this section
(decision of 18 November 2026: a section added after those of version 2, as the rule below has a
later version do); a runtime that reads only versions 1 and 2 refuses a record of version 3 as an
unknown version, as it refuses an image of that release by its format version (specification 44
§10.2).

Section 10 carries the cycle trace setting of `runtime.toml` that a chip needs, since a chip never
parses that file: the cycles `n` of which the flight recorder keeps the last `n` to `2n`
(specification 11 §6.8.1, "Cycle traces"; specification 48 RU-59, "The flight recorder").
`trust-runtime build` fills it with the runtime's own parser, so it has the meaning and the default
it has on a computer: 0, as when the project sets none, keeps no flight recorder. The decoder accepts
every eight-byte value; whether the device can give the flight recorder's memory is decided when the
runtime arms it, as on a computer (specification 11 §6.8.1). A computer reads `runtime.toml` itself,
as for section 7. A record of version 1 to 3 carries no flight recorder. `trust-runtime build` and
every tool that writes a record write version 4 (decision of 25 November 2026, checklist G197: a
section added after those of version 3, as the rule below has a later version do); a runtime that
reads only versions 1 to 3 refuses it as an unknown version.

The identities:

- **Program identity.** The SHA-256 and the length of the exact bytes of `program.stbc`.
- **Configuration identity.** The SHA-256 over the project's `runtime.toml` and then its
  `io.toml`, each as its file name, a zero byte, and then either a byte 1, its length (8) and its
  bytes, or a byte 0 when the project has no such file.
- **Retain-schema identity.** The SHA-256 over the declarations a checkpoint keeps, in the order
  it keeps them: every retained global, then the retained variables of each program instance.
  Each counts with its checkpoint name (the global's name, or `@program/<instance>/<name>`), its
  retention policy and its type. TYPE_TABLE follows, with every name spelled out. The shared core
  computes it (`deployment::retain_schema_identity`), and the checkpoint log keeps its first 16
  bytes (§10.1).

The build requests the hosted default of every limit. A program that the runtime cannot prepare
under them gets no record; the build removes an older record and says why. A runtime prepares an
admitted program with exactly the requested limits, so the program meets the same limits on every
target (ARCH-01).

**Reading a record.** A runtime reads every record version it knows. A version-1 record has
exactly sections 1 to 7, a version-2 record exactly sections 1 to 8, a version-3 record exactly
sections 1 to 9, and a version-4 record exactly sections 1 to 10, in that order, each payload exactly as long as its content. Section 8 refuses a driver count other than section 7's and
a text that is not UTF-8; the driver that reads a text refuses one that is not a JSON object of its
keys, as a computer refuses its `params`. Section 9 refuses a source other than 1, 2 or 3, an empty
or non-UTF-8 name or version, a checksum with a byte that its source leaves zero (all 32 of a path
crate, the last 12 of a git crate) other than 0, and crates out of their order or repeated. A runtime
refuses with `RuntimeError::DeploymentRecordInvalid` and the stable code
`runtime_deployment_record_invalid`, stating the reason, a record that is shorter than its
lengths; that has another magic, an unknown version, a length other than the file's or above
65,536 bytes, or a wrong CRC; that has an unknown, repeated, out-of-order or missing section, a
section count other than its sections, or a payload of another length; that has a reserved field
other than 0, an unknown import kind or task flag, an empty or non-UTF-8 name, or imports out of
order or repeated; or that the device's memory cannot hold. Section 7 refuses in the same way: a
code outside its list, a flag other than 0 or 1, a bit above 7 or a bit with a size other than X, an
empty name where one is required, a text over 255 bytes or not UTF-8, a line under a driver that is
not `gpio`, a count its payload does not hold, a payload of another length, and a safe-state value
with a byte above its type's width that is not 0. A later version adds sections with new
identifiers after those of version 1 and leaves the sections of version 1 as they are.

**Admission (DEPLOY-04, LOAD-07, LOAD-09).** Before any state exists, a runtime checks the record
against its device descriptor in this order. The first check that fails refuses the deployment,
with `RuntimeError::DeploymentRefused`, the stable code `runtime_deployment_refused` and the
numbers involved; nothing is constructed:

1. The program has the length and the SHA-256 of the record.
2. The device runs its STBC version.
3. The device implements the scheduling/I/O profile and the numeric contract.
4. The required timing evidence is not stronger than the device's (LOAD-08).
5. The device supplies every required capability.
6. The record lists no import. A compiled program image imports nothing (§5.2.1), so a record
   that lists one is refused as a record of another program, as in step 1.
7. No requested limit is above the device's maximum for it, for example "the record requests
   max_call_depth 2048, the device allows at most 1024"; nor is the record's section-7 event-store
   capacity, when it is not 0, above the device's maximum, refused as "the record requests an
   event store of 500 events, the device keeps at most 200" (0 is the device's default).
8. On a device with an application slot, the program and its record fit in it, for example "the
   program and its record need 20480 bytes of the application slot, the device has 16384".

A chip admits its installed container with `installation::admit_sequenced`, in the boot selection of §5.1, before any state exists.

**Memory admission (MEM-12).** Preparation computes the program's memory figure. Before anything of
the program is constructed, a device with a maximum refuses a program whose figure, with the capture
of its retained values when the record keeps them, is more than the memory the device has for
programs, with `RuntimeError::DeploymentRefused`, the stable code `runtime_deployment_refused` and
both numbers, for example "the program needs 30192 bytes of memory, the device has 28672 for
programs"; a figure equal to that memory is admitted. A chip checks it in the dry run of an install
(§11.2), before any byte is written, and again when it loads a program; an online change compares the
candidate's figure with the heap that remains for it beside the running program (§11.3). A computer
has no maximum and admits every figure.

Preparation then validates the program under the requested limits (LOAD-03). Version 1 does not
compare the configuration identity: a computer reads `runtime.toml` and `io.toml` at each start,
so an edited configuration takes effect at the next start, as it does today, and a chip receives
its configuration inside the record, in section 7. Whether retained values fit a changed schema is
decided at the warm start, by name (specification 11 §6.7).

**Device descriptor (COMPAT-02).** Admission reads from the device's descriptor the program formats
it runs, its scheduling/I/O profiles, numeric contracts, timing-evidence class and capabilities,
its maximum for each preparation limit, the event store's default capacity and maximum, the
size of its application slot, and the memory it has for programs. A computer runs, on an x86-64,
AArch64 or 32-bit ARMv7 CPU, compiled program images, version 44.1 (specification 44 §4.4,
§8.8; the STBC versions
went with the bytecode engine, specification 44 §15), `cooperative-resource-v1` and numeric
contract 1, has unqualified timing evidence and the wall clock, keeps the newest 1,000 events by
default and admits at most 1,000,000, and has no maximum for the preparation limits, no application
slot and no maximum of memory for programs (HOST-02). A chip's
descriptor comes from its chip file (TARGET-03); Appendix H gains the keys for its maxima with the
chip's firmware, and its `[events]` table gives the chip's event-store default and maximum. A chip
with a program store (§5.1) offers one slot: the size of one of its two program slots,
`application_a` or `application_b`, and not of the `application` region, because an install writes
one slot and a program that fits the region but not a slot could never be installed. A chip
measures the memory it has for programs at boot, before it loads a program, with its own sizes: the
heap's free bytes then, with the bytes of the installed program when the load frees them, less what
the chip keeps for the machine beside any program (Appendix D gives each chip's parts). A program
whose record enables debugging keeps a buffer of debugger stops beside its figure, as many stops and
logpoint messages as its event store keeps events (specification 11 §6.13.3): its install and its
load compare the figure with the memory for programs less that buffer's bytes, which the chip works
out with its own sizes. The I/O drivers' blocks come out of the heap when the load claims them: a
chip then checks that what remains still holds the working memory, the checkpoint buffer of a
program that keeps retained values unless the chip took it at boot (below), the debugger's buffer
and what the drivers may still take while they run (an `mqtt` driver's received payloads and its
copies of the images, Appendix D), and
refuses the program with `insufficient memory: the I/O drivers took <n> bytes, and <m> remain where
the program's working memory, checkpoint buffer, debugger and the drivers' buffers need <k>`
otherwise, its drivers released. A driver takes its fixed buffers when it is claimed, so that they
are counted then. A chip takes the
checkpoint buffer, one block of its checkpoint store's largest payload, at boot, before its loop
and any program, as it takes the loop's own buffers first, and lends it to each program that keeps
retained values; the program's end gives it back, and its memory for programs no longer keeps the
buffer aside, as its bytes are no longer free. A program's start then never asks a heap that the
programs before it fragmented for a block that large: the bench found no block of 16,300 bytes
after a debug and a production program had run in turn on the C6 with Wi-Fi, and again when a
program with an `mqtt` driver was installed a second time (`s7m/run2`, 25 October 2026). A chip
whose boot heap had no block that large takes one for each program as it starts, and a heap that
has the bytes but no block that large refuses that start with `insufficient memory: no block of
<n> bytes for the checkpoint buffer` (a reset of the chip gives the heap back whole). The control
connection serves the descriptor with the `capabilities` operation (specification 11), the same
operation on every runtime; the memory for programs is its `program_memory_bytes`, `null` on a
computer, and a chip reports its heap as it stands as `heap`.

### 5.2 Compiler-free preparation

> **Superseded** by specification 44 (native execution), 24 October 2026: a device admits a program
> image and runs its compiled code (specification 44 §10.2); nothing prepares STBC any more. This
> section records the bytecode engine's preparation, which was deleted (specification 44 §15).

**LOAD-01.** Every target, including Linux, Windows, macOS, and the MCU, shall be able to initialize a fresh engine from bytecode and its deployment metadata without parsing ST, constructing a compiler session, or running HIR analysis. Hosted authoring tools may compile before deployment, but the standalone loading/execution path shall not require them.

**LOAD-02.** All executable metadata needed for initialization shall be present in the deployment artifacts or the firmware's versioned built-in library. Missing information shall fail admission. The build pipeline may need an additive metadata extension; it shall not hide the gap by compiling source on the MCU.

**LOAD-03.** The loader shall verify the container version, integrity, section ranges and overlap, checked size arithmetic, instruction boundaries, jump/call destinations, table references, types, imports, and target capabilities before allowing RUN.

**LOAD-04.** Resource counts shall be checked or conservatively recomputed against the actual target representation. A compiler-provided memory estimate is not trusted authority. Validation work and decoder allocations shall themselves be bounded so a small file cannot request unbounded expansion.

**LOAD-05.** Runtime checks that remain necessary for dynamic indexes, null/reference lifetime errors, call depth, execution budgets, and arithmetic faults shall remain active. Admission is not permission to remove runtime memory protections.

**LOAD-06.** A compiled program image requires no import: the standard functions and function blocks it calls are compiled into it from the program library (specification 44 §6.9), and its deployment record lists none (§5.2.1). No arbitrary pointer or symbol name shall become a device address or callable function.

Debug/source sections may be omitted when genuinely optional. Required symbol, type, interface, or import information shall not be stripped merely because it resembles debug metadata. The line table of specification 12 §6.13 is optional: a target without it still debugs from statement starts, and a target never needs the ST text to resolve breakpoints or steps (owner, 18 October 2026).

STBC integrity checks and CRCs shall not be described as authentication. Deployment uses the access rights of the control connection on every target, as trust-runtime does (specification 11, runtime control authorization); signatures are required where the product's threat model requires them.

The initial source-free execution profile rejects raw `REF_TABLE` storage domains
`Retain` and `Io` during preparation, before any initializer or POU executes.
These domains have no shared executable storage implementation in Scope A4.
This restriction does not reject `RETAIN` declaration flags on ordinary global
or instance storage, or `IO_MAP` addresses bound to that storage. Process images
and hierarchical direct addresses retain their separate codec and cycle-boundary
synchronization. Future raw-domain support requires an explicit consumer contract;
a structurally valid wire record alone is not execution-profile admission.

The A4 cooperative source-free composition admits exactly one resource. The
2.0 storage/root tables do not encode cross-resource ownership; accepting a
second resource would incorrectly turn its unscheduled program roots into
background work. Resource index zero is the only admitted instance selection.
Hosted 1.x resource handling is unchanged.

Ordinary byte-input preparation may transfer the decoded container's owned
payloads into immutable execution metadata after complete validation. The
private consuming source shall be constructible only through successful validation;
it must not forge a borrowed validation token or publish a partially populated
VM. Borrowed decoded inputs and hosted artifact-retaining entry points keep their
original sections and serialized order. Both ownership routes use the same
materializer and retain fault order, profile admission and conservative logical
preparation charges; eliminated temporary copies do not constitute hardware
memory or timing evidence. Typed transfer occurs only after the corresponding
borrowed conversion/inspection work completes.

Preparation has separate artifact, validation-scratch, logical preparation and
runtime construction limits. The byte entry point enforces the artifact bound against the supplied byte length
before decoding; it shall not serialize the decoded object again. The decoded-object
entry point uses bounded serialization to check representability and encoded size.
Both entry points retain the complete validator and execution-profile admission. Byte-input decoding
charges concrete section and nested-table reservations and payload copies before
allocation, including zero-length string records; its demand seeds the same
cumulative preparation budget. A caller-owned decoded object is excluded from
that initial demand. Preparation accounting
charges serialization scratch only on the decoded-object route, and concrete table records using target
`size_of`, owned payload lengths and nested vector elements. Map entries charge
their key/value payload plus four pointer-sized link/control words; actual bucket
capacity and allocator node occupancy are excluded. Temporary instance-owner
sets are bounded by the number of reference instructions in each actual POU
body. Expanded constants are additionally charged before vector/map reservations
and scalar/string copies. The statement index that a LINE_TABLE builds for debugging (specification 12
§6.13; SERVICE-06) is charged before it is reserved, at 104 bytes per statement and 76 bytes per POU that owns
one, as upper bounds for the 64-bit layout. Work charges serialized bytes, actual metadata/body
visits, lookup comparisons and expanded constant visits. These cumulative logical charges are deliberately
conservative admission metrics, not allocator peak, RSS, elapsed time or WCET;
allocator overhead, error diagnostics and native stack still require measured
profile headroom in Scope B. Validation retains its independent scratch/work
limits. CURRENT_DT requires an explicitly supplied wall-clock service before instance construction; a
logical-only composition rejects it.

### 5.2.1 Built-in imports

A compiled program image imports nothing (LOAD-06). The standard functions and function blocks of
specification 07 that it calls are compiled into it from the program library (specification 44
§6.9), so their behaviour and their failures are the library's, and a device keeps no table of
import contracts to check them against. The record's import section (§5.1.1, section 6) therefore
holds no import, and admission refuses a record that lists one (§5.1.1, step 6). A call of the
program's own function, function block or method resolves to that POU in the image.

### 5.3 Validated construction and admission evidence

**LOAD-07.** A prepared module eligible for execution shall be constructible only after successful artifact validation, capability/resource admission, and preparation. Raw decoded objects shall not be executable. Constructors, deserialization, test helpers, and embedding APIs shall not expose an accidental production bypass of this transition.

**LOAD-08.** Timing admission shall follow Sections 4.4 and 8.4. The loader or installation manager shall verify that the selected timing evidence matches the application, configuration, engine/adapter build, and platform envelope. The device need not reproduce an entire off-device analysis, but it shall independently enforce its capability/resource limits, reject mismatched evidence, and refuse a stronger claim than the evidence supports. A memory-fit result shall not be reported as timing admission.

**LOAD-09.** Candidate validation and preparation shall be transactional with respect to the installed generation: failure shall not corrupt or publish a partially prepared replacement. Work, allocations, reference expansion, and failure reporting shall remain bounded by the preparation profile, including construction under TIME-09. Excess demand shall fail before switching.

The public source-free state surface does not implement the internal mutable
storage/dispatcher adapter traits. Its private execution state is reached only
through admitted construction, typed engineering access, cycle and restart methods;
a trait-qualified call must not expose an untyped storage mutation bypass. The
shared host adapter traits remain available for implementation and construction
compatibility compositions, subject to HOST-09: they shall not expose unrestricted
mutation of a public installed controller.

A validated constructor is an implementation invariant, not a substitute for fuzzing or an assertion that the validator is correct. Artifact and deployment-metadata mutation tests are mandatory under Section 14.

### 5.4 Compiler-free construction and executable initialization

> **Superseded** by specification 44: the build works a program's starting memory out and the image
> carries it (specification 44 §7.4); this section records the bytecode engine's construction, which
> was deleted (specification 44 §15).

**LOAD-10.** Scope A shall implement the fixture's artifact-to-runtime construction map below. Use complete existing type/vtable/task/I/O/reference/constant data and encode missing construction/initialization under specification 12 §11. STBC 2.0 is the selected compatibility decision, not the only theoretically possible format design. It gives a hard rejection boundary for old readers; this plan does not use an optional 1.x section for mandatory initialization. During the defined window, hosted authoring compositions retain 1.1 import with explicit construction context; source-free consumers accept 2.0 and reject 1.1. Do not infer missing state or invoke HIR inside the source-free engine. [R20, R21, R29, R36]

**Complete loader relocation.** Move the entire current decoder and semantic validator, including optional supported sections and malformed-input rules, into `trust-runtime-core`; do not create a reduced MCU validator. Move the byte-only `BytecodeModule` container and metadata materialization with them, reusing the core reader/helpers. Resolve its inherent-method ownership coherently: portable `encode` serialization may reside in a separate optional core module/feature, while host `encoder/` lowering, compiler/HIR integration, disassembly presentation, file I/O, and Runtime application remain host tooling/adapters. Preserve public hosted bytecode entry points through re-exports or thin compatibility wrappers. Firmware need not link encoding/presentation work it does not call. [R36]

**A2 review expansion (9 October 2026).** The owner explicitly expands A2 to include the external review's correctness and architecture recommendations. Convert bytecode include fragments to normal modules; decode each POU instruction stream once and share it across semantic passes through one validation context; use structured section rejection reasons with unchanged stable error codes/display text; expose a borrowed validated-container marker whose private constructor is reached only by successful validation. The marker does not certify target capability/resource admission or executable preparation. Public hosted fields/constructors remain compatible through borrowed views and owned conversions.

LOAD-04 correction is now in this expanded scope: validation must not retain an operand-stack vector per linear instruction. Retain merge states only at basic-block entries, and enforce explicit preparation scratch/work limits before expanding analysis state. A caller may tighten the default hosted limits; an MCU profile must choose measured limits before admitting bytecode. Memory evidence must distinguish accounted analysis storage from allocator overhead and the decoded artifact itself. No validation of the earlier relocation establishes these new claims.

**A2 compatibility and serialization decision.** Core owns the allocator-backed `BytecodeModule`, its full 1.x decoder/validator, metadata materialization and byte serialization. Serialization stays available without an additional feature; compiler/HIR lowering remains hosted and unused serialization need not be linked into firmware. A borrowed `BytecodeModuleView` shares those read-only operations with the thin hosted container adapter, preserving existing public fields, struct literals and `from_runtime*` constructors without cloning section data. Neither a decoded container nor its view represents executable admission. Semantic analysis uses budgeted portable vectors and borrowed names; framing validation retains a bounded known-section set. Existing input traversal and first-error ordering are preserved except the explicitly added malformed-layout, raw-discriminant and analysis-limit rejections. A2 used crc32fast 1.5.0 with explicit std opt-ins; B-R1 retains its hosted acceleration and replaces its embedded use with the shared compact implementation described in Appendix D.1. A2 retains the STBC 1.x format, with the reviewed admission hardening above; version changes and prepared execution remain A3/A4.

Replace the singleton version assumption with explicit reader-supported pairs and an encoder output version; do not blindly change `SUPPORTED_MAJOR_VERSION` to 2 in every test. Preserve legacy fixtures explicitly and add 2.0 cases, rejection matrix, and resource-limit mutations. Audit all version-pair/layout branches, including current comparisons based only on `minor`, CRC defaults, and VM materialization. Six direct version-assumption test surfaces are `bytecode_container`, `bytecode_metadata`, `bytecode_decode_resource_bounds`, `bytecode_sections`, `bytecode_helpers`, and `process_image`; encoder/roundtrip/validation/optional-section and VM tests also remain in scope. Retain the tracked OSCAT 1.1 artifact and generate a separately named reproducible 2.0 fixture rather than replacing compatibility evidence. [R36]

| Required runtime data | Artifact/preparation obligation | Required acceptance case |
|---|---|---|
| Program/POU identities, global layout, and instance roots | Construct from validated POU/type/reference metadata and explicit layout/root information. | A fresh engine registers and starts the saved application without preinstalled host objects. |
| Scalar/compound defaults and declared capacities | Reuse TYPE_TABLE/CONST_POOL and typed reference metadata; encode missing declared defaults/construction roots explicitly. Do not call HIR-gated `default_value_for_type`. | Nonzero defaults, nested arrays/structures, and defaulted parameters survive cold initialization. |
| Executable local/aggregate initializers | Compile to ordinary validated STBC body ranges, indexed by POU/initialization phase/declaration identity and executed through the same dispatcher and work budget. Do not move the Expr/HIR tree walker into core. | Repeated calls with changing inputs/globals re-run each automatic local's initializer at every call boundary, so no local keeps a value from the previous call (specification 03 limits source initializers to literals and constant expressions, E202); emitted artifacts need no source or initializer catalog. |
| Static locals and persistent FB/class state | Encode ownership, allocation capacity, first-use rules, and applicable restart behavior. | First use, repeated calls, and cold/warm restart match the baseline. |
| Inheritance, method/interface dispatch, and parameter binding | Prepare validated type/member/method tables, defaults, OUT/IN_OUT behavior, and receiver checks. | Two instances retain distinct state while using shared method code and checked interface dispatch. |
| Tasks, event references, process images, and bindings | Construct tasks and bindings only after validating referenced program/instance storage. | Periodic/event tasks and `%I`/`%Q`/`%M` bindings initialize without `CompileSession`. |
| RETAIN and restart initialization | Bind schema, initial state, checkpoint compatibility, and restart actions to the artifact identity. | Cold/warm initialization and rejected incompatible checkpoints preserve the specified contract. |
| Native/standard-library imports | None: a compiled image's standard library is compiled into it (LOAD-06, §5.2.1). | A record that lists an import is refused before RUN. |

**LOAD-11.** Prepare immutable bytecode initialization plans and storage before RUN; execute dynamic initializers at their required call/first-use/restart boundary. Scope/frame visibility, declaration order, parameter preservation, static once-state, instance construction, bounds, faults, and value copies follow specification 12 §7.11. Use the same executor and nested work budget as the POU body. Replace module-address cache identity with the admitted module/generation identity; remove the Expr initializer execution path from migrated runtime execution once the corresponding coverage is complete. HIR may remain in the compiler, but neither a serialized AST interpreter nor a first-use lowering cache belongs in the portable engine. [R29]

Source-free native output copy-back is one transaction: all output conversions and
writes either complete or leave all caller destinations unchanged, including on
budget exhaustion or a physical deadline during commit. This covers split-date/time
native outputs as well as user POU and function-block outputs. It does not roll back
the callee's preceding execution or unrelated PLC state mutations. The legacy hosted
composition keeps its existing compatibility policy until its migration.


M2A shall include the construction rows exercised by its representative fixture, including a local initializer exercised by repeated calls with changing inputs, and initialized compound/FB state. The entire map shall be covered by M2B/M3 before broad parity or bounded-profile claims. Removing the `trust-hir` dependency while leaving a hidden harness initializer path does not close this work.

A2 additionally records the LOAD_NULL owner-inference correction in specification 12. Its native
regression must execute a NULL assignment and per-instance field reads through two FB instances.
The large-program admission regression covers indexed metadata lookup and compact decoded
instructions; previous run-4 evidence does not validate these later changes.


## 6. Memory and value model

### 6.1 Preparation versus execution

> **Superseded** by specification 44: a program's memory is its image's areas, admitted with its
> memory figure (specification 44 §7, §10.4); this section records the bytecode engine's
> preparation phase, which was deleted (specification 44 §15).

The engine shall have a preparation phase that determines its full resource demand and reserves or accepts the required storage. RUN shall only become available after preparation succeeds.

**MEM-01.** The resource model shall separately account for portable program storage, each prepared instruction/metadata representation, constants, mutable PLC globals and FB/class instances, compound backing regions, process images, operand/frame/local/temporary storage, task-ready storage, I/O staging, diagnostics, service queues, and retain staging. CPU stacks and interrupt allowances shall be recorded separately from VM stacks.

Record target `size_of`/alignment for `Value`, references, frames, and relevant compound headers, then enforce their admitted size ceilings with target-compiled assertions. A host size result does not establish a 32-bit layout. These are resource bounds, not a permanent Rust ABI or a request to pack structs unsafely. [R30]

**MEM-02.** Define per-profile maxima for encoded artifact bytes, decoded instructions/references/types/locals, operand values, frames, native-call arguments, initialization nesting, and `max_call_depth`. Apply decode/allocation limits before consuming attacker-controlled counts. Do not reserve the current host-scale 16,384 operands, 1,024 call levels, or 64 MiB container allowance on F401. Size each per-call reservation to the program's static call depth, capped at `max_call_depth`; `max_call_depth` remains the admission ceiling and the runtime depth check is unchanged (MEM-09). Report preparation, RUN, checkpoint, and generation/reader peaks per usable region. Tie admitted depth to native call-stack use when execution remains recursive, including interrupt and fault headroom. [R30]

**MEM-03.** Operand/frame/local storage shall have capacity established before bounded RUN. A push/call uses existing storage or faults before crossing its admitted limit. Existing FB/method calls can recursively re-enter the Rust executor, so a frame-count check alone does not bound the CPU stack. Scope B records F401 MSP high-water through stack painting or equivalent instrumentation under nested calls, interrupts, and fault unwinding/abort paths; record PSP separately if used. Measure representative per-level growth and corroborate worst-path headroom with code/stack analysis. Keep a conservative finite call limit; an explicit iterative frame loop is an option if measured recursion prevents admission, not an automatic rewrite prerequisite. [R30]

**Call levels on a chip (MEM-03; owner, 21 October 2026, "Stack decides").** Nested initialization of
function-block instances recurses on the native stack, one recursion per call level, while the
calls of a scan do not, so a chip's main stack, not its heap, decides how many call levels it
admits. Each chip has a main-stack window that its firmware paints and measures, and two figures
its bench measures with the window over the whole stack: the bytes its deepest path takes before
its first call level (the base) and the bytes each call level adds. Its call depth is (window −
2,048 bytes of headroom − base) / level, and never more than trust-runtime's 1,024; Appendix D.2
gives the ESP32-C6's 7 levels, and D.5 the STM32U5A9's, which uses the C6's figures until its own
bench. A program's static call depth is the deepest number of frames that are active at once on
any of its call or construction paths, the program's own included: a program whose chain of
nested function blocks is n deep needs n + 1 levels. A chip refuses a program whose static depth
is more than its call depth, at its install, its load and its online change, before anything of
it is constructed, with `insufficient stack: <subject> of <n> bytes needs <d> call levels, more
than the <c> that the device's main stack holds` (the subject is `a program` or `a change`). A
program whose call graph is recursive has no static depth: it is admitted, and the depth check
refuses its deep call when the call is made, as on a computer, a construction that goes deeper
being refused with `insufficient stack: <subject> of <n> bytes calls deeper than the <c> call
levels that the device's main stack holds`. The preparation limits of a chip are its own for the
rest (owner, 20 October 2026, "Let memory decide"): the preparation bytes and the validation
scratch are the bring-up limits for a 72 KiB heap (512 KiB and 48 KiB) scaled to its heap, because
preparing a program takes them from the heap before its memory figure is known; the constructed
values, the construction bytes and the process image are trust-runtime's, and the memory figure
decides what fits (MEM-12). The descriptor's maxima stay trust-runtime's (§5.1.1), so that a record
built on a computer is admitted; the chip prepares with its own limits.

**MEM-04.** The allocation audit shall include cloning/dropping strings and arrays, nested values, local initializers, Arc/Box ownership, destruction of the last owner, formatting errors, task sorting, imports/library calls, tracing, and checkpoints. Tests shall exercise first invocation, rare branches, maximum admitted sizes, fault/limit paths, and relevant generation retirement. A warmed-up success loop or reserved operand stack alone is insufficient.

Float/text footprint reduction shall retain both conversion directions and the
same function set on hosts, F401 and C6. The shared implementation may use
lossless compact decimal algorithms (lexical-parse-float and Ryu), provided native
differential evidence preserves specification 07 §2.7–2.8, stable errors and
existing diagnostic spelling. No lossy mode, profile rejection or overflow-check
change is permitted. The complete linked image, not table-size estimates,
determines acceptance; conversion execution cost remains part of timing evidence.

**MEM-05.** Core fault records shall be fixed-size codes with bounded context on hosted and MCU targets. Rich names and messages shall be rendered outside the core control path. Existing stable fault identities shall be preserved; compatibility wrappers may retain hosted messages without making fault capture allocate or block. A VM fault raised during a scan shall be a structured, fixed-size value built without allocation, whose rendering is today's text and whose stable code is unchanged; a `FaultRecord` shall hold that fault with the first failing instruction's site, the task and the logical time. In a native program (specification 44) the site is the statement that the kernel's fault record names (specification 44 §8.6) and the POU that holds it, from the image's statement table; a fault that the program did not raise, and a fault of an image without a statement table, has none. A fault of library code has the block family, the part and the instance as its site (specification 44 §8.11, NX-32), from the image's family and instance tables, which a release image keeps too. The record stays at most 56 bytes on every target, so its logical time is the scan's whole seconds since the resource's logical start in a 32-bit field, unambiguous for 136 years of uptime, beside the millisecond within that second in a 16-bit field (0 through 999), the millisecond precision the host's fault log reports today. The engine latches the record by value, without cloning the error and without allocating, records the innermost failing instruction's site while the scan unwinds, and names the task that ran, which is `u16::MAX` when no task ran. A host reads the latched record as often as it asks, `fault()` still returns the error, and a restart or a fault-clearing recovery clears the record with the fault. The event store and the hosted fault holder keep that record as the fault, and `faults` and `events.tail` render its text when they reply, so a device records a fault without allocating.

**MEM-06.** Compound data shall have known capacity and execution-cost bounds. Compound data is stored packed, every variable at its declared size in the program's flat blocks (MEM-12), and bounded execution shall not rely on recursive heap-allocating Value clones. Array/string operations, nested initialization, and reference traversal shall be bounded even when implemented by one opcode. Replacing value copies with aliases is prohibited unless the existing language contract permits that aliasing; reference lifetimes and copy semantics shall be preserved.

H applies the artifact type-nesting bound to recursive value-copy accounting,
independently of the profile's POU call-depth bound. A value at the admitted
structural depth remains copyable when the profile admits fewer call frames;
exceeding the structural bound reports `TypeMismatch`. Copy work follows
TIME-08, and backing allocation is charged before copying. This corrects the former use of the call-frame limit
for aggregate traversal; it does not increase admitted call depth.

### 6.2 Recommended storage approach

Retain the current value behavior as the reference contract. Introduce an execution-storage boundary that can access fixed scalar slots and bounded compound regions using validated handles/offsets.

Strings shall have explicit capacities and lengths; arrays shall retain their declared bounds; structures shall use precomputed member access information; FB/class instances shall occupy pre-created storage. Copies and temporary operations shall have admitted capacity and bounded cost.

The shared VM shall use the same checked access and arithmetic semantics regardless of whether the host owns backing storage in allocated containers or firmware supplies fixed buffers. Do not introduce separate opcode implementations named “desktop” and “embedded.”

A complete packed representation is not the first extraction step. First separate ownership, then replace allocation-producing paths under behavior tests. This keeps memory redesign and module relocation independently reviewable.

**MEM-10.** Use exclusive ownership of mutable execution state and an explicit borrow of immutable prepared metadata as the initial portable boundary. Prepare dense program/type/member/slot identities so bounded execution does not depend on lazy name-map insertion or OS `RwLock` caches. Host code may own or pin generations with `Arc` outside this boundary where its threading model requires it. Do not replace every host `Arc` with `Rc`, weaken host thread-safety, or duplicate instruction semantics to make one target compile. Audit transitive string/container ownership as well as direct core imports. [R22, R24]

**Prepared cell layouts.** At preparation the shared engine computes, for every TYPE_TABLE entry, one
layout of the cells that will hold its values: the cell count (a scalar is one cell), a structure's
member ordinal to cell offset mapping with its nested compounds inline, an array's element stride and
dimensions, its text leaves with their byte capacity, its reference and instance leaves, the length
of a `STRUCT OVERLAP`'s byte backing, and whether the type can hold a reference or an instance so a
later lifetime check skips scalar-only layouts. A `STRING[n]` leaf reserves `n` bytes and a
`WSTRING[n]` leaf `2n` bytes of UTF-16 code units; a `STRING` or `WSTRING` declared without a length
reserves 80 and 160 bytes (D-C1-1, D-C1-2), which supersedes the earlier `4 × n` unit. Globals, each
persistent root (one range per root, so two instances of one type get two ranges; a derived
function block's template holds its own cells and a link to its parent's template, and a derived
root's range covers its whole inheritance chain: its own cells, then its parent's cells and so on up,
the parent instance that construction creates for it lying inside that range and reserving no cells of
its own; C1-9c), each POU's locals and each initializer result map to a cell range of the persistent or the activation region,
and a `REF_FIELD` member name resolves to a member ordinal at preparation. The prepared layout tables
and the work of computing them are charged once at preparation, under the admitted profile's limits.
A region's cells are only recorded at preparation, not charged: construction charges them when it
reserves the region, so no storage is counted twice and the refusal points of large programs do not
move. A program whose layout tables and other preparation demand exceed those limits is refused at
preparation, never at run time. Every state is built on the flat store, which reads the layouts at
run time (checklist C1-19d) and is the only store since the value store was deleted (C1-19e); stored
values, outputs and faults are those the value store gave.

**The flat store.** The bounded value store is MEM-12's flat blocks: a variable's bytes at its
declared size and alignment, read and written as the type of its layout says, little-endian on every
target, with no tag in the block. A region owns one block, which it reserves once from the prepared
layouts, zeroed, through the same checked reservation that refuses an allocation failure as the
other construction reservations do, and which never grows: every accessor answers `None` outside the
block and allocates nothing. A text leaf holds its length and its characters inline; a reference
leaf is MEM-12's 16 bytes, whose first byte says whether it holds a reference, and until C1-11 the
region's reference table holds the `ValueRef` of each non-null reference leaf under the leaf's byte
offset (O9); an instance leaf is 8 bytes, the instance's identity and a byte that says whether it
names one. A function static and a native-state slot keep one presence byte after their value, zero
until their static action or their native import first gives them a value, so until then they read
as the null value, as they do in the value store, and a path into them names nothing. A leaf decodes to a 16-byte `Cell`, `Copy` and without `Drop`, the unit TIME-08's copy
charges count a value's elements in; the block never holds one. The persistent block holds the
globals, each at the offset preparation gives it, and then one range per persistent root, each that
holds bytes at a multiple of 8; a root's range holds its instance's own variables, each at the offset
preparation gives it in the instance's template, and its parent's template after them (O6, O8). The
bytes a store takes are its block and its reference table, which holds one entry per reference leaf,
so construction charges them before reserving. Construction charges, in the same charge and before
it reserves, the memory it holds while it builds the store: the `globals` range table, one 12-byte
entry for each STORAGE_LAYOUT declaration; the `roots` range table, one 12-byte entry for each
CONSTRUCTION_ROOTS record; the instance table, one 28-byte entry (the identity, the template POU, the
byte range and the parent) for each CONSTRUCTION_ROOTS record that has a template POU, which is every
persistent instance of the application; and the lists it fills while it walks the layouts, one
4-byte entry for each reference leaf and one 24-byte entry for each declared variable that
construction fills with its default, which is every global and every member of a persistent
instance except a function static and a native-state slot (their static action and their native
import give them their values, and until then their bytes are zero). They are reserved memory, so
they count with the block, and an entry has the same size on every target. The instance table is
reserved once from that count and never grows, so an instance beyond it is refused; it holds no text,
because the type name of a persistent instance is the name of its template POU. One counter issues
the identity of every instance, persistent or per-call, and it holds the entry floor of HOST-02: when
a top-level execution entry begins on the store, the identities issued since the previous entry began
are issued again if none of their instances is still live, exactly as on the value store, and an
instance that construction created is never issued again. The engine reads and writes the globals,
the persistent instances and the retained variables only through the store-access seam: a scan with
its program-root read, its input apply, its output journals and its built-in blocks, an engineering
read or write, a cycle-port lookup, a named program entry, a retained apply or capture, a restart and
the scalar readers of a state all go through it. Until the value store was deleted (checklist
C1-19e), every program of the bounded-C corpus ran on both stores and read, wrote, faulted and was
charged alike, scan after scan; what the value store left (every declared variable, the process
images, the latched fault, the debugger's copy of the storage, each scan's result and the work and
bytes charged at each of its phases, each engineering operation's result and charge, the call stack a
debugger reads and the retained payload) is kept as the recorded facts the flat store is tested
against, and where this section says that a result, a charge or a refusal is the value store's, it is
the one the value store gave. A program root is construction-only (specification 12 §6.4) and holds
no bytes: a read of it names its program's instance, and a write to it is refused. The value half
the store keeps holds the activation registry, the slots a frame keeps as values (compiler scratch,
`ARRAY[*]` parameters and initializer results that are not staged in place) and the instances an
entry or construction creates outside any call, such as the temporary instance of a function-block
entry; every instance a call creates lies on the activation stack. A text written into a leaf is cut
exactly where assignment normalization cuts it. A subscript of a text in the block counts
characters, as for a `Value` (DEV-017): the first is index 1 and the last is the count of the text's
characters, whether the leaf holds UTF-8 bytes or UTF-16 code units. A `WSTRING` has no borrowed
UTF-8 text, so its characters are counted and read from its code units in place without building a
`String`, and a character outside the Basic Multilingual Plane, which a `WCHAR` cannot hold, reads
as none, as it does for a `Value`.

**The default store.** Every runtime keeps a program's variables in the flat store (checklist
C1-19d). The storage a computer's tools read whole, the debugger's copy of the storage, its tests and
the services that read variables by name, is the value store's form of the flat store: every global
and every instance read from the blocks into one storage when it is first read after a change, and
kept until the next change. On a computer, construction reads every value of the blocks back once
and refuses a store it cannot read, so that the storage can always be shown (decision O3 (a)); a
chip shows no such storage and does not read its values back.

**Value conversion.** An engineering write converts a `Value` of a prepared type into its layout's
bytes — checking the whole value before it writes a byte and allocating nothing, keeping every
scalar's exact bits, every enumeration's value as its base type, and every structure member, array
element and nested compound at its layout offset — and refuses, leaving the bytes as they were, a
value whose kind, members, bounds, element count or slice length does not match the type, a non-null
reference where no reference table is given, and a structure with a physical layout whose members
disagree about their shared bits (C1-15), while a read
materializes the same `Value` again and a member-and-index path resolves to its byte offset through
the same layout (C1-10). `Value::Null` writes zero bytes, and zero bytes read as the type's zero
value, except an instance leaf that names no instance and an unbound native counter slot, which read
as `Value::Null`.

**Overloaded timers.** STBC declares the `PT` and `ET` of an overloaded `TP`, `TON` or `TOF` as
`TIME`, yet a call may give them `LTIME`, and `PT` determines the family of `ET` (specification 08
§5). Preparation therefore gives these two variables of each such template the native duration slot
(checklist C1-19d), as the generic counters have their slot on the wire (specification 12 §11.5.4):
16 bytes at alignment 8, the duration's nanoseconds and a byte for the family it was written with,
which holds a `TIME` or an `LTIME` value and reads as `TIME` 0, the default its template declares,
until a call writes it. The explicit `*_TIME` and `*_LTIME` blocks keep their declared types, and a
program's STBC is unchanged.

**MEM-11.** Document scalar slots, compound regions, frame/local/temporary reuse, initialization scratch, and copy/drop ownership. Select one bounded representation for hosts and MCUs with application-sized capacities. Scope A/B may retain `SmolStr`/`IndexMap`/`Arc` values under a bounded bring-up heap on F401/C6, recording every remaining scan allocation and refcount/destruction cost; this cannot qualify ARCH-05. Implement measured narrow storage improvements before first hardware evidence where needed. Complete atomic-reference-count retirement and bounded compound copying in M3; only then require optional C3/IMC support. Avoid a throwaway value model solely to pass M1. Retain failed fit evidence and the mandatory fixture. [R24, R30, R31] The selected representation is MEM-12's flat blocks at declared sizes (owner, 19 October 2026).

**MEM-12. Flat blocks at declared sizes** (owner, 19 October 2026: variables at their declared size in one flat block, as CODESYS and TwinCAT keep them; checklist C1). On every runtime the engine keeps a program's variables in flat blocks of bytes that preparation lays out from the TYPE_TABLE, and nowhere else.

- Each variable takes its declared size at its natural alignment (its size, at most 8 bytes):
  - `BOOL`, `SINT`, `USINT`, `BYTE` and `CHAR` 1 byte; `INT`, `UINT`, `WORD` and `WCHAR` 2; `DINT`, `UDINT`, `DWORD` and `REAL` 4; `LINT`, `ULINT`, `LWORD` and `LREAL` 8; each temporal type 8, STBC 3.0's eight-byte temporal storage;
  - an enumeration its base type, `INT` (2 bytes) when it declares none;
  - `STRING[n]` a length of 2 bytes (4 when `n` exceeds 65,535) and `n` bytes of UTF-8, and `WSTRING[n]` the same length and `n` UTF-16 code units, so `2n` bytes (specification 02 §6; `STRING` without a length is `STRING[80]`);
  - a structure its members in declaration order, each at its alignment, aligned to its largest member and padded to a multiple of it; an array its elements one after the other; a `STRUCT OVERLAP` its members over the same bytes, as specification 02 defines them;
  - a `STRUCT OVERLAP`, and every structure type nested in one, lies as its backing in every place it is held: the bits of its members as specification 02 §3.6 places them, the gaps between them included, so a copy of the structure carries its gap bits as specification 12 requires of independently copied aggregates. A member that has no overlapping bit representation (a text, a reference, a union, or an array of them; specification 12 §4) follows the backing at its own layout and alignment, in declaration order through every nesting level, since no other member shares its bits. Such a structure is aligned to its most aligned member beside the backing, or to 1;
  - a union each of its variants, as a structure its members, since every variant is kept as a member of its own (specification 02 §3.7); `SIZEOF` keeps the largest variant;
  - a function block or class instance its variables in declaration order, each at its alignment, in a range of the same block: the persistent block holds one range for each persistent instance, its own variables first and its base's after them, and whatever holds the instance (a global, a program's variable or a member of another instance) holds an 8-byte leaf naming it;
  - a reference (`REF_TO`, an interface reference) 16 bytes on every target: the block and byte offset of its target, the target's installation generation (MEM-07) and the character index of a character reference. Its target type is the declaration's.
  - a function static and a native-state slot their value and one presence byte after it: they hold no value until their static action or their native import gives them one.
- `SIZEOF` keeps specification 29's sizes, which a structure's layout in the block matches when its members are elementary values, enumerations, subranges, or arrays and structures of those, its padding to natural alignment included. The block can take more than `SIZEOF` counts for a text, whose length is in the block but not in `SIZEOF`; a reference, which takes 16 bytes in the block and the address width in `SIZEOF`; a union, whose every variant the block keeps; a packed structure, which keeps the natural layout in the block (specification 02 §3.5.2); and a structure that holds one of them.
- The blocks are the persistent block (globals, programs and their instances, reserved at construction for the generation), the activation stack (function and method variables, `VAR_TEMP` and per-call instances, last in first out, sized from the deepest static call chain, since IEC 61131-3 has no recursion) and the operand stack (temporaries). The engine reads and writes each value in place at its offset as its layout's type says: no heap allocation holds a variable's value, and a scan allocates nothing (ARCH-05).
- Construction builds each default in place as well: the default of a frame variable's array, structure or text in a result staged on the activation stack (checklist C1-13), and the default of a global's or a persistent instance variable's array, structure or text, which holds no reference and no instance, in the variable's own bytes (C1-22). No value of a variable is built on the heap to initialize it, however large the variable: on a 32-bit chip such a value of an array of 5,000 DINTs (20,000 bytes) would take 160,000 bytes at once.
- Engineering access converts at the boundary: Live Values, the debugger, the HMI, retain capture and restore, the control protocol and online change write a value by converting a `Value` into the destination's bytes, checked whole before any byte changes, and read one by materializing a `Value` outside the scan.
- Each program has a memory figure (checklist C1-21): the bytes of heap the program holds while it runs, which preparation computes from the program and the sizes of the device that prepares it, part by part: the prepared program with its layout tables (MEM-14); the persistent block with its tables; the activation stack for the deepest call chain, with what each call level takes; the operand stack with its temporaries, its buffers and the register files; the engine's own state (its records, the process images, the tasks, the bookkeeping of the instances, the input snapshot and the output journal); and the capture of the retained values, which counts when the runtime keeps them. Construction reserves exactly what the figure counts, and no scan grows it (MEM-09), so the figure is what the constructed program holds; a native test compares it with the allocator, part by part, for every program of the corpus. The device computes the figure when it prepares the program, and the deployment record does not carry it (owner, 20 October 2026). Admission refuses a program whose figure is more than the memory the device has for programs, naming both numbers (§5.1.1, DEPLOY-05). `status` reports the figure of the program that runs as `metrics.program_memory`, and `trust-runtime build` the figure on the computer that builds (specification 11).

> **Superseded** by specification 44: a chip runs a compiled image where it lies or from its program
> region (specification 44 §10.3), and MEM-14's prepared module and its tables are gone with the
> bytecode engine (specification 44 §15). MEM-14 stands as the record of that engine.

**MEM-14. The program held compactly** (owner, 19 October 2026; checklist C1). A prepared program keeps no heavyweight copy of its container in RAM. Measured on the A4 program (6,412 bytes of bytecode, 64-bit host, `where_a_loaded_programs_heap_goes`), the prepared module took 24,671 bytes, of which its instructions were 424: native call symbols 7,208, type and region layouts 2,680, prepared indexes 2,329, references 1,920, names 1,848, initializers 1,764, the storage layout 1,216, the debugger's statement index 1,204, name maps 964, POU entries and parameters 936 and types 624. On every runtime:

- Names are offsets into one buffer that holds the container's string table, not owned copies, and a lookup by name searches a sorted table of offsets; no table keeps a hash map of owned keys. A name longer than the 23 bytes a short string holds inline also keeps one shared string, so that a member a scan names by it shares that string instead of copying the name to the heap (MEM-09; checklist C1-19c4).
- A native call symbol is a compact plan: its target's and its arguments' names as string offsets, its resolved function and conversion as small indexes.
- Each prepared table is one array of fixed-size entries, whose lists are ranges into shared arrays, not one vector per entry. A table holds exactly its entries: it keeps no room for entries it does not hold, which the memory figure would count (checklist P1, batch m1: on 22 October 2026 v1p's tables kept 2,224 bytes of such room on a 64-bit host).
- The program image is read in place, and what a scan reads stays in RAM (the owner, 22 October 2026: "do what's most professional for a plc runtime", and on putting in flash only what no scan reads: "Do as you suggest. Our goal is a professional runtime that can run on any hardware"; as NodeMCU's Lua Flash Store and MicroPython's frozen bytecode keep a program in flash). A chip reads the image of the program it boots or restarts where it lies in its slot's flash: the ESP32-C6 maps the slot's pages into its address space through its MMU, each slot into a window of its own, so that an install reads a container written into one slot (§5.1) while the program the runtime holds is read from the other, and the STM32U5 reads its flash directly; that image takes no heap, and the memory figure counts none for it. No scan reads the storage layout or the initializer index whole, so the chip reads their records where they lie in the image. It keeps on the heap one compact record for each declaration, with what a scan reads of it: its type, its owning POU, its name, its slot, its default constant, its owner, its role and its qualifiers. It keeps one for each initializer, with what a call reads of it to give a frame variable its default directly or to find a static already initialized. It also keeps each record that preparation changed, such as the duration members of an overloaded timer (§6.2). Only building an array, a structure, a text or an instance reads whole records in the image. The tables a scan reads stay decoded on the heap: the reference table, the constant pool, the type table, the string table, the POU index and the native call symbols. A program prepared from bytes that it does not keep holds its tables decoded, each record as the part a scan reads and its other fields, in no more bytes than before: a computer's program, and the candidate of a chip's online change, which arrives in a request and is never written to flash while the program runs, since a flash erase would stall the scans. Either way a scan reaches the part it reads by reference.
- MEM-12's memory figure includes the prepared program. The target is that a prepared program takes at most as much heap as its container has bytes; the test prints each fixture program's figures, part by part, so every change is measured against this target.

**MEM-13. Lean control replies** (owner, 19 October 2026; checklist C7). The shared services write a reply's text straight into the link's frame buffer, or into the parts of a held reply (PORT-05), as they produce it. No reply on a chip builds a JSON value tree or a contiguous text on the heap, and the bytes are those trust-runtime writes. A computer's own handlers may keep building their replies, since a computer's heap is not bounded.

**MEM-15. Fixed memory areas** (owner, 17 December 2026, 22:10 UTC: "Approved and fix it before release"; staged by
the owner at 22:45 UTC, decisions F and G below). Until a stage is built, the sentences elsewhere that it replaces
state what runs; each stage's pull requests change them (stage 1's are listed under *Stages*).

*Why.* MEM-01 requires separate accounting of a device's storage, and MEM-03 that execution storage and stack capacity
be established before RUN. A chip accounts for some of this storage today, its stack among it (specification 44
§8.5), but its program's storage and its services' storage are not isolated from each other, and the accounting is
incomplete. Most of a program's data and most service buffers share the chip's general data heap: on the ESP32-C6
three first-fit regions of 98,368, 65,536 and 16,256 bytes, beside the region that holds the programs' code and the
Wi-Fi driver's own arena (Appendix D.2). The C6 measures its free data memory at boot and again at a load (§5.1.1,
Appendix D.2). A count of free bytes cannot say whether a fragmented first-fit heap still has one block of the size
that a program asks for, so a program that is admitted can leave the services too little, and the services can leave
it too little. Some failed reservations are refused, but an allocation failure that reaches the terminal panic path
resets the chip. The bench recorded:

- 17 December 2026, case 11 of run-20261217-162411 (firmware 3a03934e2 with uncommitted changes): three installed
  programs failed to start. Their figures, 23,809 to 25,857 bytes, fitted the 30,980 bytes available, and
  allocations of 16,880 to 18,928 bytes failed with 36,712 to 36,960 bytes free in all. The resource was left
  Faulted without a loaded program; the next smaller program ran.
- 17 December 2026, earlier runs: an allocation panic during a start (`no heap for 17904 B, 36756 free`,
  run-20261217-122020), then repeated refusals of `status` and a failed install (run-20261217-124843); recovery
  needed a power cycle. A store of 100 link events was estimated to hold about 17,600 bytes of records and text
  that no figure counted.
- 22 October 2026, with a main heap 24 KiB smaller: the loop, built after an admitted program, found no block for
  its 19,296-byte event store, and the chip reset at every boot (Appendix D.2).

Measuring more finely (the largest free piece, a reserve for each service) moves the failure elsewhere, because the
next service or the next program changes the heap that was measured.

*Practice.* Siemens documents a CPU's load, work and retentive memory, shows how much of each a program uses, and
checks the memory a download needs; its CPUs have a bounded diagnostic buffer that overwrites its oldest entries and
a fixed number of connection resources. CODESYS describes a target's memory areas, reports an application that
exceeds its data or retain memory as a compile error, and offers a configurable limit for an application's dynamic
memory. IEC 61131-3:2013 §5.1 items d) and e) ask the implementer to document its implementation dependencies and
limits and the errors detected when a program is prepared for execution and while it runs; the standard prescribes
no areas or sizes. truST specifies its areas, their owners and their isolation here.

The requirements:

1. **Areas fixed at boot.** A device divides the memory that its programs and services use into areas before it
   reads any program: the program area, the retain area, the diagnostics area, the communication area, the I/O area
   and the firmware's own memory. Each area has one owner and the size that the device's profile gives (Appendix D),
   and each is one contiguous span in one memory region. While the device runs, no area takes a byte from another. A
   chip that runs several runtimes (ARCH-15) gives each runtime its own areas, and its profile accounts for the areas
   of the runtimes that it runs at once. Installed images, the complete images that online changes keep, the
   programs' executable code with the data that its platform needs (specification 44 §10.3 and §12.3, the fallback
   placement there included), the CPU stacks with their interrupt allowance (specification 44 §8.5), and memory that
   hardware needs (DMA, the radio's arena) have fixed backing of their own in the profile, accounted separately and
   valid until their last permitted reader releases it; none of it is charged to a generation's run.
2. **The program area** holds the runs of the program's generations (§11.3). A generation's run holds every byte
   that the generation keeps while it runs whose amount depends on the program: the seven data areas of specification
   44 §7.1; its tables (entries, bindings, tasks); the process images and their copies; the debugger's tables; the
   Live Values bindings; the capture buffers of its retained values when persistence is enabled (item 5); and the
   storage of its socket blocks (specification 49). The engine's and the cycle's own records, whose size is the same
   for every program, belong to the firmware's own memory, and the deployment configuration with its safe outputs to
   the I/O area (item 7). Nothing else takes bytes from the program area. At most two runs are occupied: the running
   generation's, and either an online change's candidate or a retired generation that waits for its last permitted
   reader (§11.3, UPDATE-05, UPDATE-06). Each run is one contiguous span, the running one at one end of the area and
   the other at the other end, so that the area has no holes and its free bytes are all that an admission checks. A
   new candidate is deferred or refused while the other end is occupied. A restart in place keeps its run and
   advances the logical generation.
3. **Exact admission.** A generation's figure is the exact length of its run, computed by one checked Rust layout
   from the validated image, the target's layout facts and every effective setting that changes the generation's
   storage, the retain mode among them, and the safe outputs, for which the output image keeps room past the
   program's outputs (specification 11 §6.6); an online change uses the installed settings. The native task stack is
   computed and checked separately (specification 44 §8.5). The device computes the figure itself before construction
   and does not trust a figure that an image carries. Construction places the generation in its run and in no other
   storage, and a native test compares the figure with the run that construction used, for every program of the
   corpus. An install (§11.2), a load and a `restart` refuse a program whose figure is more than the program area; an
   online change refuses a candidate whose figure is more than the program area less the running run. Each refusal
   names both numbers. An install checks the image and its figure before the retained-value check and before it
   commits: for a transfer staged in the inactive slot, payload bytes may already be written, but a refusal writes no
   commit header and leaves the running program and the selection of §5.1 unchanged; a refused in-memory transfer
   starts no store write. A program that passes admission always gets its run.
4. **Before download.** The program area's size is part of the device's profile, and `capabilities` reports it as
   `program_memory_bytes`. `trust-runtime build`, the language server and VS Code compute a program's figure for the
   target with the same Rust layout, and show it against the target's program area before anything is sent, as an
   engineering tool checks a program against a CPU's work memory.
5. **Retain area.** The retain limit is the largest encoded checkpoint payload that the profile admits, its keys and
   type encoding included. When persistence is enabled, each generation keeps two capture buffers in its own run (item
   2), each sized for that generation's largest encoded checkpoint payload, and admission refuses a program whose
   payload is more than the limit, naming both numbers. The retain area holds the checkpoint store's payload buffer,
   sized for the limit, and the bounded working storage that restoring and checking a checkpoint need. An online
   change hands over the checkpoint writer and its log state, and the candidate captures into its own buffers.
6. **Services with fixed capacities.** Each service works within its area and refuses with its stable error what is
   beyond it; it never takes memory from another area.
    - The event store keeps at most its admitted number of events (specification 11, the runtime event store): the
      newest complete events that fit both that number and a fixed number of bytes for their details, the oldest
      dropped first, as a PLC's diagnostic buffer overwrites its oldest entries (owner, 17 December 2026, 17:15 UTC:
      "do it as other vendors do it"). Its slots are reserved for the profile's maximum, and the diagnostics area has
      room for the largest single event that the profile admits and for the storage that replacing the oldest entry
      needs. When the largest valid event does not fit a profile, the limit is reported to the owner (ARCH-13) before
      the profile is published.
    - The debugger keeps its stops in a fixed number of slots and its logpoint messages in a fixed number of bytes,
      the newest kept and the oldest overwritten; a message stays up to 1,024 bytes (specification 11 §6.13.2;
      decision G).
    - The control link writes a reply into the communication area's buffers in parts (PORT-05, MEM-13), and a chip's
      reply capacity is the capacity of those buffers. A reply beyond it is refused as PORT-05 refuses one; the
      request's execution, its audit and the reply held before keep PORT-05's rules.
    - The communication area holds the control connection's and the network's own sockets, discovery (mDNS) and the
      transfer session's working storage.
    - The trace recorder records into the diagnostics area. A recording whose reservation exceeds the capacity left is
      refused before it starts, naming both numbers, and a recording whose records exhaust its reservation ends
      `memory_full` (specification 11, cycle traces; specification 48).
7. **I/O area.** An install and a load compute the I/O area's largest simultaneous demand from the effective I/O
   configuration and the program's image sizes before they claim the drivers; an online change repeats it for the
   drivers it keeps and the candidate's image sizes. A refusal names the bytes required and available and leaves the
   current drivers intact. Device, pin and network availability are checked as before.
8. **No reset for memory.** Exhausting a service's declared capacity is a refusal. With the areas sized as Appendix D
   gives, no allocation of a program or a service fails while the device runs. An unexpected allocation failure in the
   firmware's own memory is a defect: the device takes the allocation-free emergency path, requests its safe outputs,
   records the reset cause `memory` in `last_reset` (in the text that the owner approved at 22:10 UTC) and restarts;
   its next boot follows the rules for a terminal panic and an unfinished load. Stage 3 specifies the cause's
   persistent code, its wire name and the versioned host contract of the WebAssembly runtime, the existing codes
   unchanged; until then such a failure follows the present terminal-panic rules.
9. **Reporting.** `capabilities` reports the size of each area, and `status` each area's use, the most it has held
   since boot and the components within it (the process images, the tables, the captures), as a PLC's memory view
   shows its load, work and retentive memory. `metrics.program_memory` stays the running generation's figure.
10. **Sizes and proof.** Each area's size is its worst-case simultaneous demand, worked out from its admitted limits
    with its temporary storage and retirement included, and validated by measurement under combined stress, with
    the margin that Appendix D states; the program area takes the largest contiguous span that remains. The bench
    records the observed peaks and that no allocation failed in the tested journeys. Native tests prove that the
    areas do not overlap, that filling one area leaves every other area's contents and usable capacity unchanged, and
    each area's refusal. When a profile cannot hold an existing guarantee, the hardware limit is reported to the
    owner (ARCH-13) before the profile is published.
11. **Every runtime.** A computer applies the same rules with its own profile: its program area is bounded by its
    memory, and the same admission and reporting apply (in the text that the owner approved at 22:10 UTC; owner, 16
    October 2026: a board works exactly like trust-runtime). The WebAssembly runtime applies them in the same way.
    Stage 5 specifies their profiles and how a tool obtains a computer's; until then they keep their present capacity
    contracts, and from stage 1 every runtime computes and reports its generation's exact figure.

*The owner's decisions* (17 December 2026):

- **A. A fixed, published program memory per chip.** A chip's program memory is a number in its profile, like a
  PLC's work memory, instead of a figure measured at every boot. The bench sets it.
- **B. Online change needs room for both generations.** A running program larger than half the program area cannot
  be replaced online by a program of the same or a greater size; a smaller candidate may still fit. A download
  without reinitialization on a PLC needs such a reserve too.
- **C. A fixed retain size per chip**, like a PLC's retentive memory. A program that retains more is refused.
- **D. Socket buffers belong to the program**, counted in its figure, rather than a pool reserved at boot for every
  program. Memory then goes only to programs that use sockets.
- **E. Fixed before the release** (22:10 UTC). The largest-free-piece check of the chips branch and the separate,
  interim reserve for the events' details do not ship in place of MEM-15. Decision F sets what waits for which stage.
- **F. Staged** (22:45 UTC, after the review of this section against the code found the whole of MEM-15 to be about
  fifty pull requests): stage 1 comes first, a fixed program memory separate from the services that holds the
  program's data with an exact check before install, together with the fixed budget of the events' details. The
  chips pull request waits for stage 1. Release 0.46.0, which changes no chip's memory, does not wait. The later
  stages follow in their own pull requests, each specified here before it is built.
- **G. A fixed log buffer** (22:45 UTC). A chip keeps its debugger's logpoint messages in a fixed number of bytes (on
  the C6, for example, 8 KiB), the newest kept and the oldest overwritten, as the event store keeps its events'
  details. The earlier promise, as many messages of up to 1,024 bytes as the event store keeps events, is 204,800
  bytes on the C6, more than its 180,160 bytes of general data heap.

*Stages.*

- **Stage 1**, before the chips pull request: items 1 to 3 for the program area on the ESP32-C6 and the STM32U5A9;
  the figure computed by the same layout on the building computer for the target, which `trust-runtime build`
  reports and the image carries; and item 6's budget for the events' details. A computer and the WebAssembly runtime
  construct each generation the same way, in a run of exactly its figure, without a fixed program area until stage
  5. The services keep the general data heap, with their present bounds, until their stages. Stage 1 replaces:
  MEM-12's figure and its admission against the memory the device has for programs; §5.1.1's memory for programs,
  its load check and the reserves it subtracts; Appendix D.2's program memory at boot with its reload measure, and
  D.5's; the parts of specification 44 that describe the figure (`MEMFIG`) and the memory checks at install (§10.2)
  and at an online change (§12.3); and specification 11's description of `program_memory_bytes` and
  `metrics.program_memory` and its event store's promise of the newest configured number of events. Each stage 1
  pull request changes the sentences that its behaviour replaces.
- **Stage 2**: item 5. **Stage 3**: item 6's other services and item 8. **Stage 4**: item 7. **Stage 5**: item 4's
  language server and VS Code, and items 9 and 11. **Stage 6**: item 10's final sizes and proof.
- The storage of the socket blocks (item 2) comes with the chips pull request, which specifies there how a connection
  survives an online change while its storage stays in the program area (specification 49 §§4 to 6 and 8).

*Stage 1 design.*

- **The program area.** The ESP32-C6 takes its program area at boot from the reclaimed region, the 65,536 bytes of
  HP SRAM at 0x4086E610 that the boot loader releases (Appendix D.2), before the rest of that region is handed to the
  allocator. The STM32U5A9 places its program area wholly in one of its two heap regions, heap A (1,048,576 bytes) or
  heap B (772,096 bytes, which its firmware does not initialize today), and its allocator receives only the other
  spans; stage 1's bench measures both placements against what the board admits today. The size is a constant of the
  profile (decision A), set by stage 1's bench: the largest span, a multiple of 8 bytes, that leaves in the remaining
  eligible spans, the unused part of the selected region among them, the services' measured simultaneous demand
  with a margin of at least 4,096 bytes and of 10 % of the part of that demand that varies after boot, every
  contiguous block that they need (the radio's arena, the checkpoint buffer, temporary storage) checked in the region
  that can hold it. A size below what the chip admits today is reported to the owner before it is published.
- **Runs and blocks.** The area gives a run as one span at its low or its high end. Within a run, construction takes
  blocks one after another, each a multiple of 8 bytes on an 8-byte boundary, so that a run's length is the sum of
  its blocks' lengths in any order. Every type kept directly in a run has an alignment of at most 8 bytes, which each
  target's build asserts; a record with a stricter alignment is kept in an equivalent representation that meets it.
  The area's base and length, and both ends of every run, are multiples of 8. A block beyond the run's length fails
  construction with a refusal, never a reset. The storage component that holds the area gives the engine and the
  services explicit handles to a run: a handle keeps its run alive, cannot allocate outside it and never moves or
  invalidates a block. A run is free again when its generation and every block taken from it have been dropped, and
  its final release follows UPDATE-05.
- **The figure.** One Rust function lists a generation's blocks from the validated image (its areas, its tables and
  their counts, its binding paths), the target's layout facts (the size and alignment of each record that a
  generation keeps, which every target's build asserts when it compiles) and the effective settings. The build
  appends to `MEMFIG` a versioned extension that carries, for the target, the run's length without the capture
  buffers, the capture buffers' length and the component totals; the nine existing fields keep their meanings for
  existing readers. A device computes its own figure for admission and reporting, also for an image without the
  extension.
- **Construction.** The engine and the shared services keep a generation's storage only in blocks of its run: tables
  of fixed length, filled once. Construction reserves all the generation's storage that scans use, the ready list
  (sized for every task that is not a background task), both Rust timing tables and the process-image copies among
  it, so that no scan allocates (MEM-09); a counting allocator verifies the first scan, later scans and the fault
  paths, the services' operations counted apart. Names stay in the image, by offset, where the image's lifetime
  allows it; an offset is resolved against its own image, and a reader that outlives the generation pins that image
  or keeps its own accounted copy of the text.
- **Temporary storage.** The temporary storage of a check, a construction, a warm restart or a migration is freed
  before the generation is published. Until stages 2 and 3 bound it, it comes from the general data heap as today;
  the install order of item 3 refuses a program whose figure does not fit before the retained-value check allocates.
- **Online change.** The candidate is built at the free end of the area, with its own capture buffers. Preparation
  leaves the running generation unchanged, and all the work that may refuse finishes before the first change-exit
  entry of the running program. The irrevocable commit begins with that entry, or with the transition that takes its
  place when there is none, and includes the lifecycle calls, the carry and the publication; lifecycle faults follow
  specification 44 §12.3. A candidate that fails before the commit releases its run and leaves the running generation
  unchanged.
- **Tests.** Hand-computed layouts of small images (padding, empty areas, overflow, the alignment bound); every
  program of the native corpus constructed in a run of exactly its figure, its blocks recorded and checked for
  length, alignment and disjointness; the device's figure equal to the build's extension for every corpus program and
  target width; the two ends admitting exactly the bytes that remain; a failed candidate leaving the running run's
  bytes unchanged; for the same validated inputs, the C6's decision whether a generation fits the program area and
  the placement of its blocks independent of the general heap's history, tested beside a fragmented and beside an
  empty service heap, a failure of temporary storage recorded apart until stages 2 and 3.
- **Bench, and what remains.** Case 11 repeated, with the earlier start and management probes; the largest admissible
  program; repeated online changes between generations of unequal size; the stress journeys with their peaks
  recorded. The bench shows that a generation's storage and the events' details keep their bounds whatever the
  general heap's history. The service refusals and allocation failures that remain are recorded apart: stage 2 bounds
  the retain working storage, stage 3 the communication and diagnostics capacities and the emergency path, stage 4
  the I/O, and stage 6 proves the combined profile.

### 6.2.1 B-R3 live storage and footprint refinement

B-R3 preserves the complete IEC/truST function set and all stable faults, value-copy,
reference, rollback and ordering contracts. It changes storage and code generation,
not bytecode semantics. This is a measured bring-up slice of MEM-03/06/10/11, not
completion of M3's allocation-free compound-value contract.

- Frame/instance identities retain every bit of their existing u32 domain. Within
  a top-level entry they increase and removed identities stay invalid; §4.3.1 and
  HOST-02 state when a later entry issues them again. Capacity follows live
  entries, not the largest identity ever issued. ID exhaustion remains a checked
  fault. Sorted live entries use binary search; reserve appends in identity order.
  Arbitrary public removals remain supported even where ordinary frame retirement
  is LIFO.
- Ordinary activation depth and initializer staging storage are distinct. A POU
  activation remains live while its declaration initializer reserves a result slot
  at the same logical depth. Do not equate storage entries with max_call_depth.
  A conservative storage reservation covers ordinary and initializer stacks each
  bounded by the admitted depth (checked twice-depth capacity); tests exercise an
  initializer at the deepest admitted call. This does not increase admitted call depth.
- Instance retirement processes an owner batch with a single storage retain pass;
  promoted instances survive retirement of their former owner. Side metadata and
  cached offsets must be invalidated consistently. Terminal cleanup must still finish
  when execution fuel is spent.
- Sorted collections retain key order, first/last-match and alias deduplication behavior.
  Journals keep the complete (MemoryLocation, usize slot) key and restore in the existing
  sorted order. Snapshot only affected destinations; never clone whole storage.
  Bulk input snapshots resolve references in their original order, then sort and
  deduplicate destination identities before copying values. Input writes retain
  their original order. An append must not shift the whole collection, and arbitrary
  input order must not turn the admitted input-binding transaction into quadratic
  snapshot construction. This bookkeeping is not charged (TIME-08).
- Once the physical deadline expires in an execution operation, retain that result
  through unwinding and terminal cleanup. Do not sample the clock again to rediscover
  an already observed expiry. Reset the latch only at the next operation's existing
  budget-reset boundary; retain fuel charging and complete terminal cleanup.
- Portable name lookup may use the existing insertion-ordered variable map's hashed
  name-to-slot index instead of maintaining duplicate string-tuple caches. Recursive
  lookup retains parent traversal and shadowing; unknown names stay misses without
  inserting entries. Hosted cache/public-map compatibility remains behind the shared
  storage API. This uses existing indexed identities and adds no linear name-table scan.
- Fallible vector growth and moved-entry work are accounted explicitly. Do not reserve
  host-scale construction maxima in the MCU heap. Preallocate bounded frame metadata;
  instance/value storage retains bring-up allocation under existing construction charges
  and measured allocator capacity. No new claim of a global live-instance bound or
  allocation-free RUN follows from replacing trees. Record live peaks and residual growth.

Numeric reductions retain full signed/unsigned input domains, finite checks, rounding,
error precedence and exact results. Calendar era/remainder calculations may use i64
with a wide final expression where cancellation requires it. Signed/unsigned TIME scaling
must handle i64::MIN and ULINT_MAX without narrowing unsigned factors. Wide text parsing
and its TypeMismatch/Overflow distinction stay. Error constructors preserve exact hosted
rendering and stable codes. A validator inline attribute is an explicitly measured layout
experiment, not credited savings. No blanket panic removal or reduced validation is allowed.

All selected source changes may share one measurement wave. Keep the default stable
1.95.0 configuration, safe ICF and overflow checks. Report the 16 KiB upper-region
growth target, but do not make it a hardware-bring-up fit gate. The hard flash check is
that loadable content stays within the executable region and preserves sector-0 bounds
and reserved erase regions. Whole-section sector-0 repacking must preserve vector/data
alignment. Symbol deltas guide interpretation but do not guarantee independently additive
savings. Candidate trace simplification must preserve the complete bounded UART record
transaction and byte protocol. Only final maps/ELF and physical measurements establish fit.

### 6.2.2 B-R4 native-stack correction

The F401 physical run exceeded its reserved native stack although its logical call
count was admitted. B-R4 corrects that shared execution path without changing IEC
functionality, the admitted call depth, the 72 KiB heap / 16 KiB MSP partition, the
reported 16 KiB upper-flash growth target, or the 2 KiB measured stack-headroom
criterion. This is
an implementation/resource correction; IEC execution and binding semantics are unchanged.

- Compiler-produced function, function-block, method and interface calls on the stack
  backend shall execute through the existing dispatcher loop and explicit VM frames.
  Do not hold another Rust dispatcher invocation for each such PLC activation.
  Typed continuations retain the caller's pending return and output/edge state.
- Shared prepare/complete call helpers remain the single semantic owner. Hosted
  register tiers may use their synchronous adapter and existing optimization hooks;
  they shall not grow a second implementation of argument binding or copyback.
- Preserve argument evaluation order, supplied-versus-omitted parameters (including
  supplied NULL), defaults, receiver/interface resolution, return typing, output and
  IN_OUT alias ordering, atomic failed copyback, edge-input restoration, references
  to suspended locals, statement/call hooks and existing failure identities.
- Each deferred callee has isolated operand state. It cannot consume suspended caller
  operands; successful completion and all failure paths discard only the callee's
  temporary operands, then restore/retire frames in the established order.
- Continuation capacity follows admitted live depth, never issued identity values.
  Reserve fallibly and account new allocation and work before publishing pending state.
  All nested work shares the enclosing fuel/deadline allowance. Error unwinding must
  retire every active identity and restore temporary bindings even after fuel expiry.
- Initializer execution remains on the shared dispatcher and retains staging/lifetime
  protection. Any remaining synchronous construction/initializer nesting is explicit
  in the evidence; measured preparation/instantiation stack headroom is mandatory.
  Passing the fixture is not a whole-profile worst-case native-stack proof or M3 closure.
- The F401 bring-up composition shall place its long-lived `PreparedModule` owner
  in the existing measured heap before instantiation, rather than retain its large
  control object on the limited MSP throughout a fixture. This is one fixed firmware
  ownership allocation, included in PREP-phase actual heap observations; core PREP
  logical charges remain separately identified. State borrows the owner and is dropped
  before it. Standard allocation failure follows the existing terminal safe-output
  OOM boundary; this is not M3 recoverable/admission or allocation-free qualification.
  The 72 KiB heap, 16 KiB MSP and measured stack-headroom criterion remain unchanged.
  The 16 KiB upper-flash growth target is reported but is not a hardware-bring-up fit gate.
- Preserve independent firmware phase boundaries so unrelated fixture state is not
  inlined into a persistent outer runner frame. This is measured code generation,
  not credited savings or a new execution implementation.
- The hardware harness must stop with a failed record when a reported stack sample
  misses the existing headroom threshold, before advancing to the next phase/depth.
  It must not repaint away a failed high-water result or downgrade it into a pass.
  The unchanged depth-four fixture and final watchdog/safe-output requirements remain.

Complete source/test authoring and independent review precede one authorized consolidated
software/link/inspection/hardware batch. Preserve previous failed captures. Hardware is
conditional on passing software and ELF gates; no automatic retry follows a failure.

### 6.3 References and interfaces

**MEM-07.** Executable code and validated metadata shall remain immutable within an installed execution generation. A supported hosted update may replace the generation only under Section 11.3, without invalidating borrowed storage while readers still use it. PLC references shall use validated identities/handles, not serialized native addresses. Bounds, ownership, type, generation, and lifetime checks shall remain independent of CPU pointer size; a stale handle shall not silently resolve to state in a replacement generation.

**MEM-08.** Statically allocated FB/class instances, methods, interfaces, and checked interface dispatch shall remain supported for the admitted profile. Prepare member/method/interface tables and storage requirements before RUN. Dynamic receiver selection shall retain the necessary runtime type/generation checks; shared executable method bodies shall not require duplication for each instance.

Recursive calls and indirect call targets require a conservative bound or an explicit profile restriction. Call and instruction budgets must cover the whole nested execution, not restart on every nested call. Unsupported dynamic allocation or unbounded constructs shall produce a clear admission diagnostic.

**MEM-09.** Hosted backing storage may be allocated during preparation. Capacity growth, first-use allocation/lowering, and allocation-producing destruction or cache replacement shall not occur in bounded control paths. Instrument the control thread and its synchronous callbacks, including rare/failure paths; attribute unrelated service allocations separately. Shared allocator contention and other process-wide interference shall still be exercised in stress tests. Retired-generation reclamation shall satisfy Section 11.3.

**The allocation count** (owner, 20 October 2026: metrics on every runtime; checklist C1-19f).
Every runtime counts the allocator operations of the thread that runs its scans, each allocation,
reallocation and free once: a chip with the measured heap it allocates from, a computer with the
counting allocator that the trust-runtime program installs. The engine reads the count when a scan
begins and when it ends, a scan that is refused included, and around every call it makes into a
service during the scan: the cycle hooks at each phase they observe, the publication of the
outputs, the program observers and, while a debugger is attached, the statement hook. The
operations made inside those calls are the services'; the rest of the scan's are the engine's. The runtime adds the operations
of its own cycle work around the scan to the services' and reports both totals since the program
started in `status` (specification 11 §6.8.1): `engine` proves ARCH-05 on the device, and `services`
is this requirement's separate attribution. A runtime that does not count reports `null`, never
zero. Reading the count allocates nothing. Every runtime keeps the count in 32 bits that wrap:
the operations between two readings are their wrapping difference, exact while fewer than 2^32
operations lie between them, which no scan and no cycle makes, and the totals in `status` add those
differences in 64 bits. A chip keeps the count in one 32-bit word that each allocator operation
adds to atomically, so a reading is one load and takes no critical section (checklist P1-6; the
owner, 22 October 2026, "do what's most professional for a plc runtime": the 64-bit count of
two words and a mark that a reading checked took 7.4% of a short cycle's busy time on the C6).

**Execution scratch reserved at construction.** Construction reserves the storage that a scan's
stack execution and process-image staging use, and charges all of it against the construction
allocation allowance before reserving any of it (TIME-09), as HOST-04 does for register scratch:

- the operand stack, as deep as the deepest POU body plus, for every further reserved call
  level, the most operands that a body keeps below a call of a user function, function block or
  method while the callee runs. The validator records both numbers. With no such call there is
  one call level;
- the frame and pending-call stacks of those call levels;
- a local-slot vector and a parameter-presence vector as large as the largest POU's locals for
  every call level (checklist C1-19c);
- the execution buffers of initializer bodies, one for each nested initializer evaluation, each
  as deep as the deepest initializer body, which the validator records, with one frame;
- the initializer, construction-frame and type-operation stacks;
- the output copy-back journal, with room for the most parameters of any POU or the most
  arguments of any call site, whose outputs a native call's group writes, and for the bytes of
  the roots it saves as their bytes (checklist C1-19c4): the most bytes of the roots that the
  outputs and in-outs of one call lie in, as the call's prepared plan names them (a call passes
  its inputs as references too), the walk bounding each root by the variable its static reference
  starts at, by the member of an instance it names, and, for a reference the program holds or a
  call returns, by the largest type that holds no reference and no instance;
- the staged input values, their destination snapshot and the output windows of every
  process-image binding, and the key of each published hierarchical image entry, which the entry
  takes when its binding first publishes;
- a copy of the output image, which a publication to output hooks takes before it applies its
  patches and copies back when the hooks refuse the publication, so that every window the patches
  and the hooks' writes touched has its bytes again (checklist C1-19f). The publication is charged
  as the journal of saved windows that the copy replaces was: an entry for each output patch and
  for each window a hook writes after the output sample, and the bytes of each window (TIME-08);
- the text a character write edits, as large as the largest text the module declares;
- the operand stack's temporary area, for the most bytes of texts and copies ("Places",
  "Texts") the deepest body holds at once plus, for every further call level, those a body keeps
  below a call, and the text-call buffers, for the longest text a text function writes and the
  most bytes of the texts one call reads (checklist C1-19c2). Preparation finds them by walking
  every POU and initializer body as the validator walks it, each operand bounded by its type: a
  text at its capacity in UTF-8 (a `WSTRING`'s code units at up to three bytes), a place and a
  function's result that the caller takes as a copy by its bytes (checklist C1-19c4), a text
  function's result by its arguments (`CONCAT` their sum, `LEFT`, `RIGHT`, `MID`,
  `DELETE` and a cut the first, `INSERT` and `REPLACE` the first two, a conversion to a text the
  longest text its source type gives, an `LREAL` 343 bytes);
- the retain capture of services that persist through one, its staged payload and the buffer the
  first accepted payload leaves, for the largest payload of the resource: each retained variable
  whose value holds no reference and no instance, under its key, at the largest encoding of its
  type (each text at its capacity, each enumeration with its longest variant name).

A scan takes this storage and gives it back empty, so no scan grows it, the first one and a rarely
taken branch included (MEM-04, MEM-09). RUN charges and refusals do not change: an activation is
charged the frame and pending-call growth that storage growing on demand would need, and staging,
snapshots and journals are charged as before (TIME-08).

Initializer evaluation, construction and the lifetime check reuse the same reserved bookkeeping:
an evaluated initializer's result slot, its seed's pending, visited and backup lists and its
owned-instance snapshot are taken per call depth and returned on every path, each list with room
for the most instances one call creates, an owner of instances (a frame, an evaluated
initializer) takes a reserved list for them, a construction frame is moved rather than cloned, the
lifetime check's visited set is reserved for the persistent instances and the most per-call
instances the activation stack holds and cleared per check, and each type's `SIZEOF` walks a
fixed-depth stack; every result, charge and refusal is unchanged (TIME-08).

Construction sizes these call levels to the program's static call depth, not to `max_call_depth`.
The validator walks every call target from every entry and, conservatively, of every POU in the
module, so a target reached only by method or interface dispatch still counts: a `CALL` to a
function or function block, a method call and an interface call over every POU that can implement
the method, and a nested instance declaration as the initialization it runs. The engine reserves
the lesser of that depth and `max_call_depth`. A call graph with a cycle, a recursion, which IEC 61131-3 leaves
to the implementer (§6.6.1.1) and the engine executes, has no static depth and reserves for `max_call_depth`, exactly as
before. `max_call_depth` remains the admission ceiling and the runtime depth check is unchanged
(MEM-02).

**Call plans.** Preparation resolves every `CALL_NATIVE` site once, before RUN: the formal index of
each actual (named and positional resolution), the explicit-presence pattern, the output
descriptors and the callee — a function's prepared POU, a function block's POU, a method through
the prepared owner and method table, and a built-in function block's kind and parameters. A scan
reads the plan and resolves no argument names and builds no uppercase type-name key, and an
interface attempt compares prepared POUs while still charging the type-name bytes TIME-08
prescribes; every result, charge and refusal of a call is unchanged (TIME-08).

**Frame payloads.** Construction reserves one frame payload per call depth — that depth's local
slots and parameter-presence bits, sized for the largest POU — and an activation takes the payload
of its depth, binds its arguments into it and reads its edge inputs and their restores from
reserved lists, returning the payload when its frame is popped on every path (return, trap, fault
and abort); a scan allocates no locals, presence, edge-input or restore vector, and every result,
charge and refusal is unchanged (MEM-02, MEM-03, MEM-09; TIME-08). A program that can call deeper
than `max_call_depth`, through a call graph with a cycle or a static depth above the ceiling, has
one payload more: the call that the depth check refuses binds its arguments into it, charged as
before, and gives it back when it is refused (checklist C1-19f).

**Call scratch.** Construction also reserves, per call depth, the call scratch that binds a call —
its evaluated argument list, parameter flags, output bindings, preflighted targets and preflighted
outputs, sized for the largest call site — and a call takes its depth's scratch and returns it on
every path (completion, trap, refusal and abort), so a scan allocates no argument, flag,
output-binding, target or prepared-output vector, and every charge is unchanged (MEM-09;
TIME-08). A standard function's arguments and a split function's outputs are bound into the call
depth's reserved values, and a named argument is matched without building an uppercase name, with
every result, count, charge and refusal unchanged (MEM-09; TIME-08).

**Reference buffers.** The engine keeps the path and index buffers of the references a scan builds:
a reference whose path grows (a member, an element, a further subscript), a copy of a static path
and a loaded reference variable take kept buffers, and a load, a store or a discard through a
reference gives them back, as do a write that replaces a stored reference, a comparison of
references and a refused assignment attempt. A call's outputs and in-outs copy their
references' paths into kept buffers and give them back once the outputs are copied back, and the
check of an output's write reads the output's own path (checklist C1-19c4). Construction reserves a
path buffer for every reference a scan can hold at once (checklist C1-19c3): those the walk
("Execution scratch") finds among a body's operands at once, on every call level, the references
the reference leaves of the frame and of the instances it holds and the copies the outputs and
in-outs of a call keep, the reference leaves of the persistent block, and one for a path that moves
into another buffer. Each path buffer has room for the longest path of the module (a segment for each member
and array level, a static reference's own path followed by any path into its target), and each
has an index buffer for every index segment such a path takes, with room for the most subscripts.
So a dynamic index or member and a reference variable that takes a new reference allocate
nothing, the first scan included (ARCH-05, MEM-09). A buffer's room changes no charge: each
segment and each subscript costs what it cost (TIME-08).

**Places.** On the flat store, a load of a text, or of an array or a structure whose leaves are
numbers, bits, characters, texts, times, dates and enumerations, leaves the value where it lies: the
operand stands for its bytes, and a store into a destination of the same type in the block copies
them, checked and charged as a write of the value is (TIME-08), its texts' capacity checks included
(checklist C1-12). A structure with a physical layout, an overlapping or a located one, that holds
no reference is such a value, copied as its cells, and so is a structure nested in one whose members
all lie in its backing (C1-15b). A frame's variable on the activation stack is such a place as a
global is, and a store copies the bytes between the persistent block and a frame's bytes either way
(checklist C1-19c4). So is an array or a structure that holds `REF_TO` references beside such
leaves while each of its reference leaves holds a flat reference ("Flat references") or none,
whose bytes name the same targets wherever they lie: a store copies them, checked and charged as a
write of its value, and the destination's reference table keeps no reference for those leaves
(C1-19c4). A value that holds an instance, or a reference its leaf's table keeps, is stored as a
value (C1-11). A
function's result that is such a value stays in the finished frame's bytes, and the caller takes a
copy of them onto its operand stack's temporary area, charged and checked as reading and returning
the value is; a store writes the copy as it writes a copy of a place (C1-19c4). A function's input
that names such a value of the parameter's type is copied into the callee's frame once the frame is
placed and initialized, checked and charged when the call binds it as reading the value and
normalizing it are (C1-19c4). Both tiers do so for a call: the register tier's callee takes such
inputs into its frame's bytes and leaves such a result there, and its caller, the register tier or
the stack tier, takes the copy (checklist C1-20); only a callee whose frame keeps its variables as
values takes the value.
Before a call that leaves such an operand on the operand stack, below the arguments the call takes,
the engine copies the operand's bytes into the stack's temporary area ("Texts"), and a store writes
the copy where it would have copied the bytes, checked and charged alike, its texts' capacity checks
read from the copy (checklist C1-19b): `a[F(x)] := b`, where `F` writes `b`, stores the `b` its load
read. Before any other instruction that may write a block or call, other than a call of a built-in
text function ("Texts"), or that pops such an operand or a copy as a value, the engine reads it into
a value, so a store always stores the value its load read, whatever the program wrote in between. An
assignment of such a value allocates nothing (ARCH-05).

**Enumerations.** On the flat store a load of an enumeration, a variable or a member of an
overlapping structure, and a load of an enumeration constant push it as its type and the number of
its variant, the enumeration cell of MEM-12 (checklist C1-19a). A store writes the number into the
destination's leaf, after the checks a store of the value makes (its type name and its variant) and
with the same charges, a member of an overlapping structure as the value store's physical writer
writes it; `=` and `<>` compare two enumerations by type and number, as their values compare. Any
other instruction that pops one is given its value first. A load, store or comparison of an
enumeration allocates nothing (ARCH-05).

**Texts.** On the flat store a call of a built-in text function (`CONCAT`, `DELETE`, `FIND`,
`INSERT`, `LEFT`, `LEN`, `MID`, `REPLACE`, `RIGHT`, the cut that assigns a text to a shorter one,
and a conversion from or to a text) whose arguments are inputs reads each argument where it lies: a
text in a block, a text an earlier call made, or a value, a `WSTRING` in a block from its code units
(checklist C1-12). Its text result goes into the temporary area of the operand stack, which keeps
its room and, whenever a temporary is used, ends where the room of the topmost temporary still alive
ends, so a call that takes texts as values gives their room back even while an older one lives below
them (C1-19c2), and a `WSTRING` constant is loaded there. A conversion reads a number from a text
where it lies, and `=` and `<>` compare two texts where they lie, as their values compare: equal
when both are `STRING`s or both `WSTRING`s with the same characters (checklist C1-19b). A store
writes the text into its destination's leaf, cut to the leaf's capacity and charged as the store of
its value is, and an instruction that needs the value reads it into one. A character written into a
text (`s[i] := c`) replaces the character in the leaf, the text then cut to the leaf's capacity. A
function a program registers under such a name, a call with an output and a call by name that does
not bind one argument to each formal bind values as any call does. Every result, charge and refusal
is the value store's (TIME-08), so such a call allocates nothing, the first one included (ARCH-05,
MEM-09).

**Activation stack.** On the flat store every call's frame lies on the activation stack, on top of
its caller's (MEM-12; checklist C1-11). Preparation gives each POU a frame layout, every typed
variable of the frame at its declared size and alignment and the frame rounded up to 8 bytes, and
construction reserves the stack once, charged with the persistent block: for each call level it
reserves (§6.2), the largest frame together with the instances its variables hold and, when a frame
variable's initializer is evaluated in place (below), the largest staged result of one, rounded up to
8 bytes, with a record for it; no chain of calls exceeds that. A frame takes the bytes above its
caller's when its activation begins, zeroed; the
inputs its call bound and a return value its caller supplied move into them, the defaults and
initializers of its other variables are written there, every read and write of its variables reaches
them through the store, its return value is read from them, and after it returns its outputs are
copied back from them, before any other frame takes the bytes. A compiler scratch slot, which has no
declared type, stays a value of the frame. So does an `ARRAY[*]` parameter, which has no bytes of its
own: each call gives it the shape of its actual argument (specification 12 §6.3; IEC 61131-3
§6.5.3), so the frame holds that argument as its value (checklist C1-19d). A function block or class instance that a call creates
for a variable of its frame lies on the stack too, above the frame (checklist C1-11c): each level of
its inheritance chain in a range of that level's own variables, zeroed and then given their declared
constants, and the instances those variables hold above it. It leaves the stack when the frame that
owns it ends, and construction reserves a record for each instance the stack can hold. An instance
created while no call runs, such as the one an engineering entry runs, stays a value. A reference
that a frame's variable or an instance on the stack holds lies in its leaf (checklist C1-19c4): a
flat one in the leaf's 16 bytes, any other in the activation stack's reference table, which takes
an entry for each reference leaf of a frame or an instance, each element of an array included
(checklist C1-19d), when it takes its bytes and drops them
when it leaves the stack, the paths of the references they held going back to the engine's buffers;
construction reserves the table for the reference leaves of the largest frame and the instances its
variables hold, on every call level. The
hosted register tier runs on the flat store too (checklist C1-18): its frames lie on the activation
stack as the stack tier's do, its interpreted and compiled blocks read and write their typed locals
there, and a call it runs hands its result and its outputs to the caller from the finished frame's
bytes. Every result, charge and refusal is the value store's (TIME-08). Its scans allocate nothing,
as the stack tier's do (ARCH-05; checklist C1-20): a register holds what an operand of the stack
holds, a value, a place, a text or a copy in a temporary area, or an enumeration, and the
instructions that the stack tier runs on those forms take them alike: a load, a store, a move, `=`
and `<>`, a call, its arguments and a built-in text function's text result, a load and a store
through a reference, and the fused comparisons of a static reference with another or with a
constant. Each POU's registers reserve at construction the temporary area its body needs, as the
walk of the operand stack bounds it ("Texts"), a text that a text function reads through a
reference argument counted at the referenced variable's length. A reference a register holds gives
its path back to the engine's buffers when it is used up or dropped, and is copied into them when a
later read needs it too.

**Initializers.** On the flat store the initializer of a frame variable whose value is an array, a
structure or a text that a store copies as bytes, and whose value the value store builds in a staged
result (a body, or a default without a literal), is evaluated in place (checklist C1-13), and so is
the default of an array or a structure that holds references, whose default holds none, its staged
result's reference leaves taking entries in the activation stack's reference table (checklist
C1-19c4). Its staged
result lies on the activation stack above the frame it initializes, zeroed. A default is constructed
into those bytes, a leaf at a time; the seed of an explicit initializer is copied there from the
variable; a body's `DEFAULT_TYPED`, `COERCE_INIT_VALUE` or `APPLY_INIT_VALUE` whose value the next
instruction stores whole as the result is constructed there, and that store copies it as a place;
the commit copies the result's bytes into the variable. The arrays and structures a body collects
with `ARRAY_NEW` and `STRUCT_NEW` are built in containers the engine keeps, up to 16 of each, which a
construction gives back when it consumes them. Every step is checked and charged as the value store
checks and charges it, in the same order: a construction in place charges what building its value
charges, its check of the value one unit for each byte of each text and its lifetime check one unit
for each node it visits (TIME-08). An initializer whose staged result finds no room on the stack,
every other initializer and the members of an instance a call creates are evaluated as values. So a
call that initializes such variables allocates nothing once the engine is warm (ARCH-05).

**Retained transfer.** On the flat store a warm restart, and a replacement that declares the same
retained storage (§11.3), copies each retained variable from the running store's cells into the next
generation's, leaf by leaf, without building its value (checklist C1-14): an instance leaf takes the
identity its instance has in the next generation, whose members are copied the same way, a flat
reference takes the next generation, and every other leaf keeps its bytes, since the two stores lay
the program out alike. Each copy is checked and charged as the value store checks and charges the
copy of the value, in the same order (TIME-08). A value that holds a reference with a path, and the
migration of a replacement that changes the retained storage, are carried as values.

**Overlapping structures.** On the flat store a `STRUCT OVERLAP`, and every structure nested in
one, lies as its backing with its members that have no shared bits beside it (MEM-12; checklist
C1-15). A member, an element or a nested structure of the backing is no byte range of its own: a
read decodes it from the backing, as the value store decodes the same bits, and a write is staged
on the structure's value as the value store stages it (each overlapping member checked against the
written bits before any byte changes, specification 02 §3.6), then the structure is stored again.
Such a write and such a read are charged as the value store charges them: the write by the physical
layout's write cost (TIME-08), a copy by the members and elements of the value it decodes to. A
member beside the backing is read and written where it lies, as a variable of its type. A warm
restart carries the backing as its bytes and the members beside it as retained values, and binds
each structure to the next generation's layout as the value transfer does.

**Flat references.** On the flat store a reference to a whole variable, member or element that can
be written and lies in the persistent block is flat as soon as the program takes it: the block and
byte offset of its target, its type and its installation generation, the 16 bytes its leaf holds
(MEM-12; checklist C1-11d). A `REF`, and a member or an element of a reference, makes it flat once
its path names such a target; a load, a store, a copy and a comparison of it then hold no path, so
none allocates (ARCH-05), and two references to one target compare equal whichever form they were
taken in. A reference to a variable of a frame, to a character of a text or to a declaration that
cannot be written, and one taken while an initializer runs, keeps its root and path, which the
lifetime, mutability and staging checks read, and the region's reference table keeps it. A flat
reference keeps the element count of the path it was taken through, and a copy of it is charged by
that count as a copy of the path is (TIME-08), so its charges stayed the value store's when that
store was deleted (C1-19e). Where a reference leaves the engine, a retained reference carried into a
new generation or a value shown to a tool, it is named by the variable that holds its target and the
path to it, as the value store names it.

**Process images.** On the flat store a scan's input synchronization and output publication build
no value of a variable and no image key (checklist C1-16). A `STRING` bound to a byte window of
`%I` or `%M` is written from the image into its text where it lies, after the checks and charges of
the value it would otherwise read, in the same order (specification 11 §6.4: reading stops at the
first NUL byte, and invalid UTF-8 before it is a type error). A hierarchical image value is found by
its address and stored in its entry without building the key, which is built once, when the
address is first stored. The transaction's snapshot of the input destinations keeps each
destination that lies in the block and holds no reference or instance as its bytes, and writes them
back when the synchronization is refused; construction reserves those bytes for the distinct
variables the inputs write and charges them as the store's own bytes (MEM-09). Every result,
charge and refusal of a scan is the value store's (TIME-08).

**Output copy-back.** On the flat store the journal of a call's output copy-back saves the root of
each output that lies in the block and holds no reference or instance as its bytes, as the input
snapshot does, and writes them back when the copy-back is refused (checklist C1-19c4); construction
reserves those bytes ("Execution scratch"). Every result, charge and refusal is the value store's
(TIME-08).

**The debugger.** On the flat store the debugger reads a statement's call stack and variables where
they lie (checklist C1-17). At a statement start, where the debugger stops, evaluates a condition or
writes a logpoint (specification 12 §6.13), it reads each local of the active frame and of every
suspended frame from the frame's bytes on the activation stack when the frame keeps it there, and
from the frame's value otherwise, each flat reference it holds, a nested one too, named by the
variable and the path that hold its target (C1-19c4). The copy of the storage that a stop, a
condition or a logpoint needs (specification 11 §6.13.1) is the value store's copy for the same
program: every global in declaration order and every instance, persistent or created by a call,
materialized from its bytes, each flat reference named by the variable and the path that hold its
target, with the store's identities and generation. It is made only when the debugger needs it,
never at every statement.

### 6.4 Physical memory

The BSP shall identify memory regions available to the engine, CPU stack, DMA, communication, and boot/update storage. Capacity shall be checked per usable region, not only as a sum of all SRAM on the chip. Cache maintenance, DMA ownership, alignment, and interrupt-stack reservations are platform obligations.

Portable core code shall not assume a particular atomic width, multicore capability, or interrupt-masking mechanism. The selected dependency graph must be checked for these assumptions before claiming a new architecture is supported.

## 7. Platform interfaces

Interfaces shall be small, fallible where failure is possible, and free of MCU register types. The control path shall not require an async executor, a filesystem, an RTOS, `Send + Sync` on every object, or dynamically allocated trait objects.

| Interface | Required contract | Not its responsibility |
|---|---|---|
| Monotonic clock | Supply a nondecreasing timestamp in the engine's established time representation; declare resolution and wrap behavior | Sleeping, TON logic, or scheduling priorities |
| Runner wait/wake | Wake at the next relevant deadline or service event | Choosing which PLC task is logically ready |
| Cyclic I/O | Acquire a complete logical input image and publish an output image with bounded, reported health | Running user logic or changing images midway through a scan |
| Fault-output actuation | Attempt the configured fault outputs and report unconfirmed/failed actuation | Claiming that a successful API call proves the physical machine is safe |
| Hardware watchdog | Configure the selected supervision mechanism and service it under supervisor policy | Feeding itself on every opcode or from an unconditional timer ISR |
| Program storage | Bounded read/stage/activate operations with interruption recovery | Compiling ST or interpreting configuration semantics |
| Retain storage | Persist and recover a versioned, coherent checkpoint | Deciding which variables are RETAIN or changing restart semantics |
| Diagnostics sink | Record fixed-size events to a bounded sink, with overflow accounting | JSON formatting, web serving, or blocking log output |
| Management transport | Move bounded request/response frames | Mutating live engine state concurrently |

### 7.1 Clock domains, callbacks, and waiting

Keep the existing signed IEC TIME/LTIME and `Duration`/nanosecond semantics. Introducing stronger interface types shall not change timer precision, rounding, or arithmetic. A nonnegative elapsed budget is a different concept from an IEC value that can legitimately be negative.

**PORT-01.** Public execution interfaces shall distinguish logical instants, physical monotonic execution instants, and elapsed spans using separate wrapper types or an equivalently enforceable contract. A logical simulation timestamp shall not be implicitly usable as an execution/watchdog deadline. Declare resolution, counter-extension/wrap behavior, reset epoch, checked deadline arithmetic, and discontinuity handling; timestamps from unrelated epochs shall not be compared as if they share a clock.

Logical time drives deterministic scheduling/timer behavior under a supplied trace. Physical monotonic time measures whether execution and I/O finish within the deployment's actual budget. Real deployment may derive logical time from its monotonic source, but accelerated simulation shall inject logical time without accelerating physical watchdog supervision. Wall-clock/calendar services remain separate optional capabilities. Clock discontinuities shall trigger the selected resynchronization/fault policy, not silently produce negative elapsed control time or an unbounded catch-up loop.

**PORT-02.** Every synchronous callback reachable from a bounded path shall declare maximum work (including size-dependent work), allocation policy, blocking/cancellation behavior, and failure result. Its cost shall be included in admission. A routine without a supportable bound shall use staged service work or be rejected for that profile. Neither a bytecode instruction budget, an async annotation, nor a passed deadline can interrupt arbitrary native code that does not return. [E13, E16]

**PORT-03.** The runner wait mechanism shall support timer expiry, management/service wakeups, and cancellation with a missed-wakeup prevention protocol. A runner shall capture a wake token, check pending work/STOP state, and then atomically arm or conditionally enter the wait only if the token is still current and the deadline remains in the future. A concurrent wake shall make the wait return or avoid sleeping; token wrap/reuse shall not lose pending work. STOP shall not wait for a long idle timer deadline, but waking an idle runner does not preempt an executing PLC batch or a hung callback. Maximum STOP response and independent hang recovery shall be declared separately.

The current hosted `StdClock` uses `thread::sleep` and inherits a no-op `wake`; changing this is a STOP-latency fix, not merely extraction. Implement it with a native idle-STOP/wakeup-race regression and a CHANGELOG entry in the scope that changes the runner. Retain independent supervision for non-returning callbacks. [R33]

**SCHED-05.** Scope A shall correct periodic readiness in the shared core at the start of A1, as a separately reviewed source change sharing A1's one final batch. Correct the core/case/host assertions before that batch and freeze the corrected scheduler contract for A2 onward. A4 shall integrate the same rule into its compiler-free fixture and saved host/MCU oracle. Registration makes registration time the first nominal deadline: `last_run` starts one interval before it, with signed saturation, so that a periodic task is due at its start (owner decision, 19 November 2026, following the schedules of IEC 61131-3 Ed.3 §6.8.2, Table 63; until then registration initialized `last_run` to registration time and the first activation came one interval later). For positive `interval`, `SINGLE` FALSE and `n = saturating_sub(now, last_run) / interval >= 1`, emit one activation due at the first pending nominal deadline, count `n - 1` missed intervals, and advance `last_run` by `n` whole intervals using saturating multiplication/addition. Thus `last_run` is the latest nominal deadline accounted for, not the sample time; late sampling shall not move later deadlines. Preserve event gating, priority/due/index ordering, backward-time behavior, saturating counts and the no-replay rule. This is a hosted behavior fix carried with the portability implementation, with native core/host regressions and a CHANGELOG entry, not an adapter-specific policy. (IEC 61131-3 Ed.3 §6.8.2(b); specifications 10 §4.3 and 11 §6.2.)

The reviewed pre-A1 `task/readiness.rs` assigns `last_run = now`. With exact 10 ms resource samples, a 25 ms task therefore has a 30 ms period; the corrected activations are 30, 50, 80 and 100 ms, with nominal deadlines 25, 50, 75 and 100 ms, and since 19 November 2026, with the task due at its registration, 0, 30, 50, 80 and 100 ms, for the deadlines 0, 25, 50, 75 and 100 ms. Fixed hardware-timer sampling makes non-multiple task intervals an ordinary F401/C6 case, so the same rule must be carried into both boards. This change does not redesign the resource beat or promise a one-beat bound on OS scheduling or loaded task completion. It has no dependency on portable collections, decoder relocation, STBC 2.0 or executor extraction. A1 implements the correction; its native tests join A1's one consolidated batch, with no fifth scope or separate bug-fix run.

The underlying mechanism may be an OS event, interrupt, RTOS primitive, or suitable executor integration. The core shall not require one framework. A CPU-bound scan shall not rely on cooperative async scheduling to supply preemption it does not implement. [E16]

### 7.2 Process image, not individual GPIO calls

The VM shall read PLC inputs from the latched process image and write intended outputs into the engine's output image. It shall not call a GPIO driver for every `LOAD` or `STORE` opcode.

Board adapters may use GPIO, ADC/DAC, SPI/I2C devices, DMA, or remote-I/O workers below this boundary. Each input channel/group shall have an explicit stale/invalid policy. Drivers shall not silently substitute zero on read failure.

A healthy sample is a coherent logical snapshot. Multiple buses need not sample at the same physical nanosecond; timestamps/quality and the accepted coherence model must be documented. DMA/interrupt producers shall use staging buffers so they cannot modify the image while PLC logic is executing.

**PORT-04.** Each output adapter shall identify what a successful completion report establishes: driver acceptance, completed bus transfer, or device feedback. Timestamps shall use the physical execution clock. Driver acceptance shall not be labeled physical actuator completion. Staged normal outputs shall have explicit age and cancellation/invalidation rules on STOP, FAULT, or generation replacement, so obsolete queued writes cannot silently override the required fault/new-generation output policy. Partial failures and unconfirmed actuation shall remain reportable in bounded diagnostics.

### 7.3 API direction

The following is a proposed interface sketch, not an existing repository API or a complete implementation. Wrapper construction/conversion shall enforce PORT-01; payloads are private to prevent accidental cross-domain conversion. The existing `Duration` supplies the representation, not permission to interchange the three concepts.

```rust
use trust_runtime_core::value::Duration;

#[derive(Clone, Copy, Debug)]
pub struct LogicalInstant(Duration);

#[derive(Clone, Copy, Debug)]
pub struct ExecutionInstant(Duration);

// Construction must reject a negative elapsed budget without changing IEC TIME.
#[derive(Clone, Copy, Debug)]
pub struct TimeSpan(Duration);

#[derive(Clone, Copy, Debug)]
pub struct PortError {
    pub code: u16,
    pub device: u16,
}

#[derive(Clone, Copy, Debug)]
pub enum InputQuality {
    Valid,
    Stale,
    Invalid,
}

#[derive(Clone, Copy, Debug)]
pub enum OutputEvidence {
    DriverAccepted,
    BusTransferCompleted,
    DeviceFeedbackObserved,
}

#[derive(Clone, Copy, Debug)]
pub struct OutputReceipt {
    pub observed_at: ExecutionInstant,
    pub evidence: OutputEvidence,
}

pub trait ExecutionClock {
    fn now(&self) -> ExecutionInstant;
}

pub trait LogicalClock {
    fn now(&self) -> LogicalInstant;
}

pub trait CyclicIo {
    // A deadline is a bound to enforce, not automatic cancellation.
    fn sample_inputs(
        &mut self,
        image: &mut [u8],
        quality: &mut [InputQuality],
        deadline: ExecutionInstant,
    ) -> Result<(), PortError>;

    fn commit_outputs(
        &mut self,
        image: &[u8],
        deadline: ExecutionInstant,
    ) -> Result<OutputReceipt, PortError>;

    fn apply_fault_outputs(
        &mut self,
        image: &[u8],
        deadline: ExecutionInstant,
    ) -> Result<OutputReceipt, PortError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WakeToken(u64);

#[derive(Clone, Copy, Debug)]
pub enum WakeReason {
    Deadline,
    Event,
    Cancelled,
}

// Used by the runner; never by the TON/TOF/TP implementations.
pub trait RunnerWait {
    fn wake_token(&self) -> WakeToken;

    // Implement the check-and-wait contract of PORT-03.
    fn wait_until(
        &mut self,
        deadline: ExecutionInstant,
        observed: WakeToken,
    ) -> Result<WakeReason, PortError>;
}

// The signaling handle shares the wait primitive, not mutable PLC state.
pub trait WakeSignal {
    fn wake(&self);
}
```

The concrete API shall also expose the admitted callback bounds and input/output quality required by the selected driver. The receipt above describes one adapter's available observation; a multi-driver aggregate shall preserve partial failures and shall not promote weaker evidence into a stronger completion claim. The token width in the sketch is not a requirement for native 64-bit atomics on the MCU.

The concrete implementation may adapt the existing `IoDriver` API rather than replacing it immediately. API naming shall not justify breaking existing host integrations.

Use static composition where convenient. Borrowed trait objects are also acceptable where they keep the design simple; using a trait object does not by itself require heap allocation. Avoid propagating platform generics through every value and instruction handler.

### 7.4 The control link on a byte stream

**PORT-05.** A runtime whose control link is a byte stream, such as a chip's USB serial port, carries the control protocol of specification 11 §6.8.1 as trust-runtime's control socket carries it, so every client works over it unchanged (ARCH-12). The framing, the frame bound, the reply handling and the counters below are shared code (ARCH-11); a chip's adapter only moves bytes between its hardware and that code.

- **Line framing.** A request is the bytes before a line feed (`\n`), with one carriage return (`\r`) directly before the line feed removed, as trust-runtime reads its socket. A reply is one JSON object followed by `\n`. An empty line is a request of zero bytes and gets trust-runtime's answer to an empty line, `invalid request: EOF while parsing a value at line 1 column 0` with id 0.
- **Frame size.** A link declares the longest frame it moves, in bytes and without the line end, the same in both directions. Every chip's USB link moves frames of up to 8,192 bytes. trust-runtime's own sockets have no such bound.
- **Oversized request.** A request longer than the frame is dropped together with every byte up to its line feed. It is answered once, in its place among the replies, with `invalid request: request longer than <frame> bytes`, id 0 and no audit record; the requests after it are served as usual. A request too large for one frame travels in parts, as set out in the bullets below.
- **Oversized reply.** No runtime cuts a reply. A request or reply longer than a link's frame shall travel in parts on every runtime, each part within the frame, with the transfer of program loading (§11.2 step 5, DEPLOY-02). A reply that fits the frame is byte for byte the reply trust-runtime writes; a longer reply is held whole, as set out below.
- **Transfer ids.** A transfer id is 16 hexadecimal digits: the boot number in the high 32 bits and a sequence within the boot in the low 32 bits. An id never repeats within a boot or across boots. A computer's boot number is the start of its process in seconds. A chip's is a boot counter that it keeps in its flash (the C6: two 4 KiB sectors in the gap before the firmware's `ota_0` partition, Appendix D.2), which rises by one at every boot, whatever its cause, power-on included, and is written once per boot, before the boot's first transfer, so that an id of a transfer that a reset or a loss of power ended never names a transfer of a later boot. A write that power ends at any byte leaves the previous count readable, and the next boot counts above every whole record, so a count is never handed out twice, though one may be skipped. The chip's reset record carries the same count (specification 11, `last_reset`). A chip whose flash was erased has no boot before the erase. A runtime holds one open upload at a time: a `transfer.begin` while another is open is refused with `transfer busy: <id>`. A chip's session takes an upload of one program slot at most, and holds a reply longer than the frame as a computer's session does (Reply head and get).
- **Transfer begin.** `transfer.begin {bytes, sha256}` opens an upload of `bytes` bytes whose SHA-256 is the 64-digit `sha256`. An optional `for` names what the upload is: `program`, the default, or `firmware`, a chip's firmware image, which a chip writes into its firmware slot that does not run (TARGET-04; specification 11, the firmware update contract). A size above the largest artifact the device's descriptor allows is refused before anything is allocated, with `transfer too large: <bytes>, the device takes at most <max>`. Begin reserves the upload's buffer and a part buffer of 4,096 bytes; if the device cannot reserve them, begin is refused with `no room for a transfer of <bytes> bytes`, never aborted. A chip whose resource is Stopped and that reads its program store in place (MEM-14) writes the upload into that store instead (§5.1, "An upload written into the store"): begin then reserves only the part buffer and the 60 bytes of a container's header, and erases the first erase unit of the slot that the upload goes into before it replies. An erase that fails refuses begin with `the program store's flash erase failed`, and no upload stays open. The reply is `{transfer, part_bytes: 4096, next_offset: 0}`.
- **Transfer part.** `transfer.part {transfer, offset, data, crc32}` carries the raw bytes of one part as standard base64 (RFC 4648, padded, with canonical trailing bits) in `data`, and the CRC-32 of those bytes as 8 hexadecimal digits in `crc32`. `offset` shall equal the next offset. Every part is 4,096 bytes except the last, and a full part's 5,464 base64 characters fit the frame. A part at another offset is refused and nothing is stored. A repeat of a received part with the same bytes is acknowledged again; a repeat with other bytes is refused, and the received bytes stay. A part whose CRC-32 does not match its bytes is refused. Data that is not canonical base64, or that decodes to more than a part, is refused. These refusals leave the next offset unchanged. The reply is `{next_offset}`. A part of an upload written into a chip's store is checked as above in the pass that reads it, and its bytes are then written into the store in steps (§5.1), so its reply is the one reply in flight until the last step is done (One reply in flight, below). A step that fails refuses the part with the store's failure, `the program store's flash <erase or program> failed` or `the programmed bytes do not read back as written`, and leaves the next offset where it was, so that the client sends the part again. A repeat of a received part is compared with the bytes that the store and the session hold for it.
- **Transfer completion.** When the last byte arrives, the SHA-256 of the whole upload is compared with the one `transfer.begin` gave. If they differ, the upload is dropped with `transfer sha256 does not match begin's`, and the client begins again. The SHA-256 of an upload written into a chip's store is worked out part by part over the bytes the parts carried, each part once its bytes are written, and compared when the last part is written. A complete upload stays open until an operation that uses it, or `transfer.abort`, ends it.
- **Transfer status and abort.** `transfer.status {transfer}` replies `{state, next_offset, bytes}`, where `state` is `receiving` or `complete`. `transfer.abort {transfer}` frees the buffer and the id of an open upload or of a held reply. The abort of an upload written into a chip's store frees its part buffer and its header, and the bytes already written stay in a slot that holds no committed container. A `restart` that starts the resource ends an upload written into the store, so that no part of it is written while the program runs (Appendix D.2). A new host session keeps an open upload at its next offset. A reset ends every transfer, and a later use of its id is refused with `unknown transfer`.
- **Reply head and get.** A reply longer than the frame is held whole by the runtime's transfer session, in a reply buffer of the capacity the runtime gives it. The request is answered with `{reply_transfer, bytes, sha256, part_bytes: 4096}` as its result, with the request's id and audit record id. The client reads the reply with `transfer.get {transfer, offset, len}` (`len` at most 4,096, and `offset` anywhere up to the reply's length, so that a range across two parts of the reply is answered like any other), which replies `{offset, data, crc32}`, and checks the SHA-256 of the whole reply. A chip holds a reply longer than the frame as a computer does: the next three bullets hold on every runtime that keeps a session, a chip's included.
- **Reply capacity and parts.** A session's reply capacity is the most bytes it holds in one reply. A computer's is 64 MiB, the engine's container limit. A chip's is the capacity of its heap, which is the only memory a chip has for a reply: 180,160 bytes on the ESP32-C6, its three heap regions of 98,368 bytes, 64 KiB and 16,256 bytes (Appendix D.2). A reply is written in parts of 4,096 bytes. Each part is taken from the heap when the writing reaches it and is never reserved ahead, so no part of a reply's text is one heap block longer than 4,096 bytes, and a reply longer than the frame is held in its parts and never joined into one block, because a chip's heap is first-fit and its free space lies in many small blocks (Appendix D.2). A reply that fits the frame is still one line, byte for byte the reply trust-runtime writes; its line, joined from its parts when it has more than one, is the only block of its text longer than a part, and is no longer than the frame.
- **Reply refusals.** A reply above the capacity is refused with `reply longer than <capacity> bytes`. A reply for which the heap has no room is refused with `no room for a reply longer than <n> bytes`, where `<n>` is the number of bytes written when the heap had no room. A reply's result text is no exception: a frequent read, such as `status`, first asks the heap for the blocks its text holds at its peak, the block of the power of two at or above the text's length bound, which the text grows into, beside a block of that bound (`status`: 4,096 and 2,560 bytes; the I/O reads: 512 and 512), and a heap that has no room for them refuses the reply the same way, before any of it is written. A reply is never cut, and a lack of room is never an abort. Both refusals carry the request's id and audit record id. In both, the request was served and is audited as served, and the work after the reply, such as the stop after `shutdown`, still takes place. A runtime that keeps no session cannot hold a reply, and it refuses a reply longer than the frame with `reply longer than <frame> bytes` in the same way.
- **Held reply freed.** A newer held reply replaces the older one. The parts of a held reply are freed when a `transfer.get` has read the reply's last byte, when `transfer.abort` names the reply, when a newer held reply replaces it, and at a reset. Its id is then `unknown transfer`, and a client that wants the reply again sends the request again. The heap is not held for a client that has its reply. A `transfer.get` that reads a range before the end of the reply, once or again, leaves the reply held. The older reply keeps its parts until the newer one is held, so a chip whose heap lacks room for both refuses the newer reply with `no room for a reply longer than <n> bytes` while the older one is held, and `transfer.abort` of the older reply makes the room.
- **Transfer audit.** Each transfer operation is audited like any request, and its reply carries the audit id.
- **One reply in flight.** The link sends one reply at a time. While a reply is being sent the link gives the control loop no further request, so the loop ends its pass and waits until the link wakes it, and while the link still holds reply bytes it has not handed to its hardware the loop waits no longer than a millisecond, so a reply in flight is driven to its end within a millisecond per packet without depending on the link's interrupts; a busy link never delays a due cycle (STATE-08). Bytes that arrive while the receive buffer is full stay with the hardware, which stops accepting more (USB flow control); no byte is lost. The reply to a chip's `program.install` is the one reply in flight from the moment its checks have passed until the last step of its commit is done (§11.2), and so are the replies to `transfer.begin` and `transfer.part` of an upload written into the store until the last step of their erase or their part is done (§5.1): the loop reads no further request from the link in that time, and a request that arrives meanwhile waits in the link as above.
- **A host that stops reading.** A reply that has made no progress for at least 1 second, as the loop sees when it polls the link, is dropped and counted, and the link takes requests again. Bytes of it that the hardware already holds cannot be withdrawn, so the next reply starts with an extra line feed: the stale fragment then ends as a line that is not a JSON reply, and the next reply is whole.
- **A new host session**, such as a USB bus reset, drops the reply being sent and any partly received request, so a new session never receives an old reply. A reply dropped part-way is repaired as above.
- **Counters.** The link counts the requests it handed to the loop, the oversized requests, the replies sent, the replies dropped by the stall rule and by a new session, the replies it refused, the times its receive buffer was full and the host sessions. The operation that reports them is decided with the runtime descriptor (COMPAT-02).

The bullets below are the rules of the client, the host side of this link. The shared control client (`trust-runtime-client`) follows them for a `serial://` endpoint, so `trust-runtime ctl`, `ads` and `discover` and the tools built on it reach a chip as they reach a trust-runtime (specification 11 §6.8.1).

- **The client: opening the port.** A client opens a chip's serial port at 115,200 baud with 8 data bits, no parity, one stop bit and no flow control; a USB serial port ignores these values. Opening a port can reset a chip: the ESP32-C6's USB-Serial/JTAG controller resets the chip on the sequence of DTR and RTS levels that its boot loader's flash tool uses (Appendix D.2). Right after the open the client sets DTR on and then RTS off, as the bench does, and it changes no modem line after that and sends no break. Then it discards the bytes that the operating system holds for the port from before the open, which belong to an earlier session. A setting that fails is reported, never ignored.
- **The client: the frame.** A request is one line: the JSON object, then a line feed. The client never writes a request longer than the link's frame, which is 8,192 bytes on a chip's USB link: it refuses the request before it writes any byte, with the text that the chip itself gives for it, `invalid request: request longer than 8192 bytes`. A request that carries more data goes in parts (`transfer.part`). A reply line longer than the frame is malformed; the client reads no more than the frame and its line end for a reply line.
- **The client: one request in flight.** The client sends the next request only after it has read the reply to the previous one. Of the lines it reads, it takes the first that is a JSON object as the reply and skips every other, so that text on the port does not end a request: an empty line (the line-feed repair after a dropped reply), the boot loader's lines after a reset and the stale fragment of a reply that was dropped part-way. A line that holds `{"id":` after other text is read from that point, because the boot loader's last line can lack its line end. A client that has skipped 65,536 bytes this way without finding a reply reports that the port does not speak the control protocol. The reply's `id` must be the request's, or absent, as on a socket. A reply ends with its line feed, on every link: a line that the end of the connection cuts before its line feed is no reply, and the client reports the answer as malformed (specification 11 §6.8.1).
- **The client: the wait.** The command line (specification 11 §6.8.1) waits at most 5 seconds in each read for a reply, and at most 120 seconds for the reply to `program.install`, which the chip sends after it has committed the container (§5.1). A wait that runs out is reported as a failure of the link that names the wait, never as a reply. After it the client may send `transfer.part` again, because the repeat of a received part is acknowledged; it sends no other request again, because a wait that ran out does not say whether the chip served the request.
- **The client: a reply longer than the frame.** A reply whose result is an object with a `reply_transfer` member is a reply head. The client reads the held reply with `transfer.get {transfer, offset, len}` from offset 0 on, `len` 4,096 (the last part is the rest), and checks each part: its `offset` is the one asked for, its `data` is canonical base64 of exactly the `len` bytes asked for (the reply ends at the head's `bytes`), and its `crc32` is the CRC-32 of its bytes. It then checks that the parts add up to the head's `bytes` and that their SHA-256 is the head's `sha256`. When all of it holds, the whole reply is the answer, handed on as if it had come in one line, and its `id` must be the request's. A head is followed once: a reply that a head names is never itself a head. When anything fails (a refused `transfer.get`, a part that is short, long or at another offset, a CRC-32 or SHA-256 that differs, a head whose `bytes` are above the caller's limit for a reply line), the client sends `transfer.abort {transfer}` to free the reply buffer, ignores that abort's own failure, and reports the first failure. It never hands on a part of a reply, or a reply whose SHA-256 differs.
- **The client: a link that goes away.** A read or write on the port that fails for any reason but the wait running out, and a read that returns no bytes, mean that the port went away: the chip reset (a watchdog, a panic or the reset button), lost power or was unplugged, and its USB device is enumerated again, often under another port name. The client ends the request with `serial port <name> went away (<the operating system's reason>): the chip reset, lost power or was unplugged; its port returns when the chip has started again, so run the command again`. It neither opens the port again nor sends the request again.

### 7.5 The control link on a network

**PORT-06.** A chip with a network serves its control connection over TCP (ARCH-12) with the protocol, the frame, the reply handling and the counters of PORT-05, from the code every chip with a network shares (ARCH-11): the IPv4 interface, DHCP and the control connection over TCP are the same on the ESP32-C6's Wi-Fi and on an STM32's Ethernet, and a chip's adapter only supplies the frames, the link's state, its MAC address and its clock (checklist L3; the owner, 25 October 2026, "do whats professional").

- **Joining the network.** A chip whose device settings name a network interface (TARGET-02; `[network.wifi]` on the ESP32-C6) starts it at boot, before its program starts, and makes the first attempt to join then; the program never waits for the network. A chip that loses its network, or fails to join it, tries again after 1, 2, 4, 8 and 16 seconds and then every 30 seconds, and 90 seconds after an attempt that its access point did not answer (on Wi-Fi, an authentication that expired): some access points keep the association of a station that reset without leaving them, a power cut or a watchdog reset, ignore its attempts to join while they keep it, and drop it only when their check of the station goes unanswered. An awake radio answers such a check, and an attempt can start the access point's wait for the next check again, so the radio sleeps between attempts and waits longer than such a wait after an unanswered attempt. Measured on the Raspberry Pi's access point (25 October 2026): it dropped a silent chip about 45 seconds after its last frame; it kept a chip whose awake radio answered its checks, attempting every 30 seconds, for good; with the radio asleep, the chip joined at its second attempt, 95 seconds after a reset without leaving. An attempt that takes longer than 20 seconds is given up. On Wi-Fi the chip is a station: WPA2-Personal, with a passphrase or a 64-digit pre-shared key, or an open network (the ESP32-C6's radio driver has no WPA3 station); the chip derives a passphrase's pre-shared key itself (IEEE 802.11-2020 J.4.1) once at boot, before its program starts, and gives its radio the key, since the ESP32-C6's radio driver derived it at the first join, above the program's priority, and stalled the scans for about 0.85 seconds at every boot (measured 25 October 2026); the radio rules of `network.wifi.country`, or, without one, the rules allowed in every country; no power saving while joined, which would delay every frame, and the radio asleep between attempts while the chip has no network. Before a reset it makes itself (TARGET-02's `device.reset`, TARGET-04's update) the chip leaves its Wi-Fi network (a deauthentication), so that the access point drops its association at once: some access points ignore a station's next attempt to join while they still hold its association, until their own timeout. A chip without network settings starts no radio and takes none of the memory below.
- **The address.** From DHCP, giving the device name (or `trust-` and the last six hexadecimal digits of the MAC address) as its host name, or the fixed address, gateway and name servers of the settings. DHCP asks again whenever the link comes up; a fixed address holds from the link's first coming up, also while the link is down. The chip answers ping (ICMP echo, RFC 792) on its address, as networked PLCs do, so that `ping` finds it at commissioning.
- **The control connection.** It is served on the TCP port `[control] port` of the device settings (9901 by default) while the settings set a control token, which every request must then carry, on every link, as on a computer (specification 11 §6.9.6); without a token the chip serves no control connection on its network, and its USB link stays as it is. Because the connection requires the token, `config.set` cannot clear it (specification 11, the runtime configuration contract). One client holds the connection at a time: while one does, a second gets `server busy: the device serves one control connection at a time, and another client holds it` as the reply to its first request, with that request's `id` and the `error_code` `server_busy`, and its connection is closed. A connection is probed every 10 seconds while idle and dropped after 30 seconds without a packet from its client, so that a client that vanished frees it; a client that closes its side gets the replies to the requests it sent, and the chip then closes the connection. The chip reads its USB link and its network connection in turn, so that neither holds the other back, and each reply goes to the link its request came from.
- **The loop.** The platform's idle work runs the network once in each pass of the resource loop (STATE-07): at most 4 received frames through the stack, so that a flood of frames cannot hold back a due scan, the address lease, the control connection's bytes and what the sockets queued. The loop's control link runs it again before it reads a request and after it sends a reply, so that a request is served in the pass that received it. The loop's wait ends when a frame arrives or the link changes, and when the network's next timer is due (a retransmission, the lease, an attempt to join), at the earliest a millisecond after the wait starts. While the link is down only the next attempt to join is due: nothing can leave, so the stack's timers wait for the link.
- **Discovery.** A chip that serves its control connection on a network announces itself as every truST runtime does (specification 11, runtime discovery; checklist S6): the mDNS service `_trust._plc._tcp.local.` (RFC 6762, RFC 6763) with the instance `truST-<device name>`, the host `<device name>.local.` and its address, an SRV record that names the control port, and the TXT properties `id` (the runtime ID), `name` (the device name), `version`, `platform` (`esp32c6`), `auth` (`token`) and `control` (`tcp://<address>:<port>`). It announces itself twice, a second apart, whenever it takes an address, answers the queries of its local link for the service, the instance and the host (a unicast reply where every question asks for one, otherwise to the group, at most once a second), and withdraws its records before a reset it makes itself. A runtime that finds it reaches it at once at `control` with its token.
- **What is reported.** `capabilities` reports the network: its interface, its link, its address, the control connection's port, the reason an interface did not start or a join failed, the memory of the network's driver, and the time server (specification 11, the runtime device capabilities contract).
- **The client.** `trust-runtime ctl --endpoint tcp://<address>:<port>` reaches a chip on the network through the shared control client, with the frame, the long replies and the waits of PORT-05 (specification 11 §6.8.1). It asks for the chip's version (TARGET-05) and sends its request over one connection. A client whose first request on a connection is answered `server_busy` connects again after 50, 100, 200, 400 and 800 ms and sends the request again, and reports the busy chip when it stays busy: a chip frees its connection a moment after its client closes it, and later while it stops a program and saves its retained values, so a tool run right after another would otherwise find it busy.
- **Memory.** A chip's network takes memory a program could otherwise use; the ESP32-C6's figures are in Appendix D.2, and the memory a program may use is measured at boot with the network's taken (MEM-12).

## 8. Scan-cycle and scheduling contract

### 8.1 Common cycle phases

The common cycle controller shall define and enforce the phase order. Adapters shall not each invent their own PLC scan algorithm.

```text
apply authorized commands at the permitted boundary
        |
observe logical resource time / determine boundary
        |
read all configured inputs into staging; assess validity
        |
latch input image and synchronize bindings
        |
collect ready tasks; preserve priority and tie-breaking rules
        |
execute ready programs and admitted background work
        |
complete bounded bookkeeping; verify execution/commit budgets
        |
publish output/marker bindings and perform output commit phase
        |
record cycle outcome and supervisor progress
        |
run bounded non-control work / wait for next deadline
```

**CYCLE-01.** Within each cooperative resource batch, all participating input reads shall precede submission of that batch's normal outputs. The input snapshot shall remain stable during execution. Previously queued hardware transfers shall follow the adapter's admitted I/O contract and shall not be confused with a new logical output publication.

**CYCLE-02.** The batch's normal output image shall be submitted only after all required ready work completes successfully and output-publication policy permits it. A failed execution shall not publish partially computed normal outputs. A fast task finishing its computation does not authorize an early independent output commit in cooperative-resource-v1; batch delay and actual adapter completion shall satisfy SCHED-03.

**CYCLE-03.** Priority ordering, equal-priority/due-time ordering, event-edge treatment and background execution shall preserve the existing regression contract under cooperative-resource-v1. Periodic work shall use SCHED-05's nominal-deadline baseline: a late sample does not move later deadlines, and a jump over `n` intervals emits one activation, counts `n - 1` missed activations and never replays them. Ready work is collected at the defined boundary; new releases during a nonpreemptive batch follow these next-readiness/missed-period rules. They shall not be silently preempted, replayed, or given a per-task commit by a platform adapter.

**CYCLE-04.** The selected MCU profile shall not require a different implementation of TON/TOF/TP, arithmetic, or reference semantics. Different timer/peripheral mechanisms are allowed below the clock interface.

**CYCLE-05.** `%I`, `%Q`, and `%M` binding behavior shall be preserved. Any intentional change in when memory bindings, forces, or debugger writes are applied shall be separately specified and tested.

**CYCLE-06.** No execution thread, interrupt handler, communications worker, or debugger shall concurrently mutate engine-owned PLC state. External producers shall use bounded queues or staging images applied at defined boundaries.

The existing code already pins lower numeric priority first and dropping missed periodic intervals rather than replaying all missed executions. These remain regression requirements. **Separate semantic decision, 9 October 2026:** SCHED-05 replaces the sampled-time periodic baseline with nominal-deadline advancement, following IEC 61131-3 Ed.3 §6.8.2(b) and the amended specifications 10/11. Preserve the previous behavior only as a documented defect baseline; it shall not be frozen into `cooperative-resource-v1` or its host/F401/C6 oracle. No other ordering, event, output-publication or missed-activation policy changes with this correction. [R13]

### 8.2 Fault and transaction boundaries

“Output commit” means the engine's logical publication phase. It does not imply physically simultaneous writes across independent drivers or buses.

If the second of several output drivers fails, the first may already have acted. The supervisor shall report partial/unconfirmed actuation, attempt the configured fault response for all applicable drivers, and not claim that outputs were atomically rolled back.

Likewise, aborting a scan does not automatically restore all mutated PLC variables or FB state. The first MCU profile shall enter a faulted state and require the defined restart procedure rather than resuming a partly executed scan. Hosted fault/recovery behavior shall remain subject to its existing compatibility contract and any separately approved policy changes. Full application-state rollback is not part of this design.

### 8.3 Time and work limits

**TIME-01.** Each admitted task/resource batch shall have bounded work, computation/output requirements, and an elapsed-time supervision policy. Instruction budgets cover VM work but are not execution-time bounds or a scheduling proof. Admission shall apply SCHED-01 through SCHED-04 to the full workload and selected evidence classification. [R16]

**TIME-02.** Budgets shall cover the whole nested execution and variable-cost operations, including string work, array copies, local/instance initialization, reference traversal, and native imports. A single opcode shall not perform unaccounted unbounded work. The cost model shall state maximum admitted sizes, enforcement/check frequency, and the basis of any time bound; empirical costs shall not be relabeled proven bounds.

**TIME-03.** Supervision shall cover task computation, the cooperative output batch, and the required adapter completion level. Declare the maximum interval between checks and the maximum STOP/fault response, including callback blocking. If an import/driver fails to return, VM checks cannot supply cancellation; the platform shall provide the admitted independent supervision/recovery mechanism or reject that requirement. Detecting and faulting an overrun is a protection result, not successful completion of the missed control deadline.

The reviewed stack dispatcher checks its elapsed deadline at entry and each 32 original instructions. This is a baseline implementation detail, not a time bound or a bound on a native import. Preserve or explicitly revise the stride, include initializer work, and separately inventory the optimized tier's checks. The current runner's same-thread software watchdog cannot recover a hang in that thread. [R33]

**TIME-04.** The MCU controller shall provide the required hardware-watchdog recovery path for hangs. Hosted deployments shall declare available supervision and enforce the application's required capabilities; a software monitor shall not be represented as an independent hardware watchdog. Hardware-watchdog servicing shall depend on supervisor progress and permitted controller state, not unconditional ISR activity. Healthy STOP/idle operation needs its own liveness policy so stopping the PLC does not accidentally cause a reset loop.

**TIME-05.** Measured maximum execution time shall be labeled as observed timing. It shall not be presented as a mathematical worst-case execution-time guarantee.

**TIME-06.** A bounded core alone shall not qualify Linux, Windows, macOS, or an MCU configuration as hard real time. Qualification shall distinguish release/wakeup lateness, task/batch execution, logical output publication, driver acceptance, bus transfer, and any feedback deadline. OS scheduling, memory residency, CPU/cache/memory interference, interrupt load, and I/O remain part of the target envelope. Only report completion levels actually observed. [E19–E21]

**TIME-07.** Logical-time conformance tests shall use explicit injected logical instants rather than wall-clock sleep precision. Physical-time tests shall use the separate execution clock and the deployment's timing classification, including late wakeups, overruns, timer wrap/discontinuity, and service-event wake races. Correct faulting shall be distinguishable from semantic failure and from meeting the original deadline.

**TIME-08. Work-unit cost model.** The work allowance measures what the PLC
program does, not how the engine does it. It implements TIME-02 as follows:

Text sizes for work are counted in UTF-8 bytes (B, the stored length of the whole text);
a byte count is an upper bound of the character count. The allocation of a copy is counted
by the copy allocation rule below the table.

| Work | Charge |
|---|---|
| Executed original bytecode instruction | 1 unit, identical in the stack, register and tier-1 executors and the compact loop (PERF-05) |
| Copying an array | one rule for arrays and structures: 1 unit for each array and each structure in the copied value, plus 1 for each of its elements or fields, at every nesting level; each leaf then pays its own row's charge below; allocation as in the copy allocation rule |
| Copying a reference value | 1 unit plus 1 per path segment and 1 per subscript; creating a reference from a static address charges only its segments and subscripts (its instruction is the base unit); allocation as in the copy allocation rule |
| Extending a reference by a dynamic index or field | 1 unit and one cell (16 bytes) of allocation per added segment and per added subscript (a new index segment with its subscript adds 2 units and 32 bytes), whatever the capacity of the path's storage |
| Copying a WSTRING or an enumeration value | 1 unit; allocation as in the copy allocation rule |
| Copying a STRING value | nothing: its bytes are charged where it is stored (normalization), and its allocation by the copy allocation rule |
| Copying a null reference or an instance identity | nothing, and no allocation: both are fixed-size |
| Binding a VAR_IN_OUT argument | nothing beyond the call's instructions: IEC passes it by reference, and the engine's private snapshot and copy-back are call-transaction bookkeeping |
| Copying a structure | the same rule as copying an array: 1 unit for each array and each structure in the copied value, plus 1 for each of its fields or elements, at every nesting level; each leaf then pays its own row's charge below; allocation as in the copy allocation rule, which counts each copied leaf field. A copy-on-write detach of shared storage charges nothing, because a field write copies no structure in the program |
| Each entry of a retained-value map (a snapshot entry keyed by its name, or a copied instance variable) | the copy of its value, the bytes of its name where it has one, and four cells (64 bytes) of entry allocation |
| Normalizing a STRING/WSTRING as it is stored | 2 units per byte of the value, truncated or not; every STRING/WSTRING is bounded, 80 without a declared length; a cut allocates its kept prefix by the copy allocation rule (its UTF-8 bytes for a STRING, two bytes per UTF-16 code unit for a WSTRING), and a rebuilt structure charges nothing beyond the text rows, its copy having been charged at the load |
| Checking that a bounded text value is canonical (construction and retain checks, a structure's canonical pass) | 1 unit per byte |
| Reading one character, `s[i]` | in a program, 2 units per byte of the whole text after the parent value's copy; through a host cycle access, 1 unit per byte |
| Creating a reference to a dynamic character index | 1 unit per byte of the text |
| Writing one character | 3 units per byte of the whole text plus 12, and 16 allocation bytes per byte plus 64, before the commit |
| Coercing a supplied initializer value | 1 unit per constructed node, plus 1 per byte of a STRING/WSTRING and 4 for a CHAR/WCHAR; a bounded text value then pays its canonical check |
| Copying a type name for an interface attempt | 1 unit per byte of the name |
| Standard-library or conversion call with STRING/WSTRING arguments | each argument is copied by its own row first; then 1 unit per UTF-8 byte of those arguments before the body runs; a text result is then charged as a new value, 1 unit and its allocation by the copy allocation rule (its UTF-8 bytes for a STRING, two bytes per UTF-16 code unit for a WSTRING) |
| Write through a `STRUCT OVERLAP` physical layout | the layout write cost below, before any backing byte changes |
| Lifetime check of a value that can hold references or instances | 1 unit per node visited |
| Constructing a value during construction or initialization | 1 unit per constructed node |
| `SIZEOF` of a value | 1 unit per value node visited, plus 1 per byte of text and 1 per array dimension; an array visits its first element only |
| `SIZEOF` of a type | 1 unit plus its nesting depth per type node visited, an alias and its target each being a node, plus 1 per array dimension |
| Other native and standard-library calls | their argument binding as above; a body without text charges nothing beyond the call |
| Any other value operation on a scalar, including copying one | nothing beyond its instruction, and no allocation |

**Copy allocation.** A copy's allocation depends only on the value copied, never on how the
engine shares or stores it, so a copy is charged the same whether its storage is shared or not.
A cell is 16 bytes (MEM-10). The rule is:

- a scalar value, an enumeration value, a null reference or an instance identity allocates
  nothing;
- a STRING allocates 1 byte per UTF-8 byte of its text; a WSTRING allocates 2 bytes per UTF-16
  code unit of its text, which is its stored form;
- a reference allocates one cell per path segment and one cell per subscript;
- a structure or an array allocates one cell for each copied leaf field or element, counted
  through nested structures and arrays, where a leaf is a field or element that is neither a
  structure nor an array. A leaf also allocates its own copy as above, so a STRING leaf allocates
  one cell and its bytes.

**Worked example.** The structure STRUCT{a: INT; b: STRUCT{c: DINT; d: BOOL}; e: ARRAY[1..3] OF
INT} copies three structures and arrays (the outer structure, b and e) and eight fields and
elements (a, b, e, c, d and the three elements of e): 3 + 8 = 11 units of work. Its leaves are a,
c, d and the three elements of e, six leaves, so it allocates 6 x 16 = 96 bytes. The array
ARRAY[1..2] OF ARRAY[1..3] OF INT costs 3 + 8 = 11 units by the same rule. A copy of an INT costs
nothing and allocates nothing.

**`STRUCT OVERLAP` write cost.** Let w be a path's work (segments, plus the bytes of
its field names, plus its subscripts), P the bytes spanned by the selected bit
range, L the bit length of the larger of the layout's leaf and child counts (at
least 1), and M the larger of the layout's maximum path work and w of the written
path. A write charges 8·L·M + P units; plus, for each selected leaf, 192 + 4·w of
that leaf's own path (and 4 per enumeration member); for each affected leaf, every
leaf whose bits intersect the write including aliases, 192 + its w (and 2 per
enumeration member); for each selected child, its bit count plus 2·its w; for each
affected child, its overlapping bit count plus its w. A write of the whole structure, or of children,
also charges the selected bit span, and the whole structure once more with its
field count. Its allocation is P bytes plus one cell (16 bytes) per affected leaf entry
(and, per affected enumeration leaf, one more cell for the enumeration value, plus the bytes of
its longest member and type names). A write that selects no leaf or child, or a whole-structure
assignment from a value sharing the same layout, charges no layout cost. These
are upper bounds of the writer's work, so a write never runs uncharged.

Engine bookkeeping is part of the instruction's unit and is never charged
separately: index, name and member lookups; owner, root and reference-candidate
resolution; path-segment resolution; writability, staging and visibility checks;
lifecycle markers; copy-on-write detach of shared structure storage; call-transaction snapshots (VAR_IN_OUT copy-in and rollback
journal values); assignment normalization passes other than the text rows above;
canonical field matching; activation-registry records; type-structure comparisons;
retained-value migration indexes, journals and event vectors, and retained identity and root
maps; process-image sampling and publication (a sampled bounded STRING/WSTRING value still
pays its normalization); and scheduler ordering. Each is bounded by admitted metadata, by
the admitted type of the value it handles, or by a value already charged when it
was produced, so its cost per instruction stays bounded. A call-transaction
snapshot lives only until its call commits or rolls back, so its memory is
bounded by call depth and the admitted parameter types; it is added neither to
the work allowance nor to the cumulative allocation charge. Scope C
(MEM-06/MEM-11) bounds compound snapshots further with typed storage. A lifetime
check of a scalar, or of an array whose elements are primitive scalars, visits
nothing that can hold a reference and is skipped.

The charged total therefore depends only on the instructions executed and the
sizes of the values they copy or traverse. Changing a cache, index, journal or
other internal structure shall not change a program's charged work or the point
at which it is refused, and the stack, register and tier-1 executors charge the
same total for the same execution.

**TIME-09. Construction allowance.** Program construction, cold and warm restart
construction, and candidate construction are preparation steps under LOAD-09.
Each runs as one execution entry under `PreparationLimits::max_construction_work`
(hosted default 64 Mi units, equal to the default preparation work bound). Every
top-level program or task function-block invocation in a scan, and every
engineering write, is one entry under `max_work` (hosted default 1,000,000 units),
as specification 10 states for a top-level VM invocation. A profile whose
`max_work` or `max_construction_work` is zero is refused at preparation as
unsupported. Nested calls and
call-time initializers share their invocation's allowance; process-image sampling
and publication around the invocations share the scan's own allowance. An MCU
profile states both values explicitly.
Construction work is therefore bounded by the preparation profile rather than by
the per-scan allowance; raising `max_work` remains no substitute for removing
whole-state work during RUN.

### 8.4 Blocking-aware admission and output response

A scheduling/resource admission record shall bind the following to the artifact/configuration identity: resource periods and release phases; priorities and tie rules; event-arrival/burst assumptions consistent with the sampled-edge contract; background work; input freshness/coherence requirements; per-task and per-batch costs; import/driver bounds; computation deadlines; output-group producer/writer rules; required completion evidence; and the engine/adapter/OS/board/load envelope. Shared output writers shall retain the existing ordered-write semantics; timing analysis shall not assume an earlier writer's value survives later ready work.

The report shall distinguish at least these observations:

| Quantity | Meaning |
|---|---|
| Release lateness | Time from scheduled release to the runner's opportunity to service it. |
| Task execution duration | Time spent executing the task, with nested calls and synchronous work accounted for. |
| Computation response | Time from required release to completed computation, including waiting/blocking. |
| Batch publication response | Time from the applicable release to submission of the completed resource output image. |
| Transfer/feedback response | Time to the declared bus-transfer or device-feedback observation, when available and required. |

Waiting caused by the currently running task/batch and later work in the same output batch shall be included. IRQ/OS interference and admitted I/O delays shall not be excluded merely because they are outside VM instructions. A completion deadline expressed at device feedback cannot be qualified by measuring only driver acceptance.

**Illustrative rejection case, not a truST measurement:** a 1 ms-period fast task taking 0.1 ms and a 100 ms-period slow task taking 6 ms use 16% average computation capacity (`0.1/1 + 6/100`). Nevertheless, the slow task can block a new fast release for several milliseconds. When both are in one batch, executing fast first can still delay its output submission until approximately 6.1 ms plus other overhead. This configuration cannot support a 1 ms fast-output response requirement under this cooperative profile merely because utilization is low.

Acceptance shall record the analysis method or measured envelope, assumptions, raw evidence, and margin policy. A violated or unsupported required bound shall reject that claim under SCHED-04. Timing-affecting changes to code, preparation strategy, task configuration, imports, toolchain, clock/cache settings, platform, or load envelope shall invalidate the applicable evidence until reassessed. This evidence binding does not require an on-device scheduling solver, but the installer shall not reuse evidence for a mismatched deployment.

An analytical argument is optional unless required by the deployment. Where only workload measurements are available, mark the result measured-qualified and retain supervision; do not manufacture analytical assurance from a long test or an arbitrary percentage margin.

## 9. Faults, state transitions, and output supervision

Use a state machine mapped to the repository's existing runtime/resource states. The following names are conceptual; do not break existing public state names just to adopt them.

```text
BOOT -> INITIALIZING -> STOPPED/NO_PROGRAM
                             |
                        valid prepare
                             v
                         READY/STOPPED
                             |
                      authorized START
                             v
                            RUN
                       /           \
                  STOP request     fault
                     |               |
                  STOPPED          FAULTED
                                     |
                          acknowledged restart/recovery
```

**STATE-01.** The BSP shall establish configured startup output behavior before entering ordinary runtime execution. Start shall be rejected until the program is admitted, storage prepared, mandatory I/O ready, and the required supervision available.

**STATE-02.** STOP and FAULT shall have explicit output policies. The MCU release shall not silently treat an empty fault-output configuration as a verified safe condition. Unmapped or uncontrolled outputs must be explicitly identified before START. On every runtime the outputs a safe state drove are what the reads between scans show, marked as the safe state, and the event `safe_state_applied` records them (specification 11, "Safe state in the reads").

**STATE-03.** VM traps, critical input failures, missed deadlines, invalid mandatory state, and output failures shall follow explicit profile policy. The default MCU control policy shall fault on failures that invalidate control, rather than silently continue with invented data.

**STATE-04.** A fault shall latch a bounded diagnostic record, suppress further normal output commits, request the configured fault outputs, and report whether actuation was confirmed by the adapter's available evidence. All applicable drivers shall be attempted even if an earlier one fails, preserving the intent of the existing I/O fault path. [R17]

**STATE-05.** Panic/reset behavior shall be defined by the firmware and board. Merely configuring `panic = "abort"` is not an output-safety mechanism. Reset pin states, watchdog behavior, and external output enables must be considered together.

**STATE-06.** Recovery shall not automatically resume an interrupted instruction stream. The configured cold/warm initialization and retain policy shall run before control resumes. Automatic restart, where offered, shall be a deliberate product setting.

**STATE-07.** Writing, forcing, breakpoints, pause and stepping behave on every target as in trust-runtime (specification 11, debug and resource pause interaction; specification 13, run control), with the same access rights. A pause suspends the current cycle: the outputs keep their last committed values, and the pause does not count against the cycle watchdog. A hardware debug probe (JTAG/SWD) halts the whole processor; it is not a PLC breakpoint, and it must not be assumed to preserve watchdog or output supervision.

These behaviours need no ST source text and no compiler on the target. Breakpoints and stepping resolve from the module's `LINE_TABLE` (specification 12 §6.13; specification 13, "Source Mapping"), so trust-runtime and a chip return the same answers for the same artifact. A debugger hold lasts until a continue or a stop on every target (specification 11 §6.9). `eval`, `debug.stack`, `debug.variables`, watches, breakpoint conditions, logpoints and `debug.evaluate` answer as trust-runtime answers them, from the published debug state and through the compiled expression form (specification 11 §6.13.1 and §6.13.2), which keeps the ST parser, the HIR and expression authoring off the target (owner, 18 October 2026).

**STATE-08.** Stop and Start on every runtime (owner, 16 October 2026: "on a chip, Stop and Start are the existing `shutdown` and `restart`"; owner, 18 October 2026, decision Q11: a computer behaves like a chip when it is stopped, as CODESYS and TwinCAT keep their runtime up while the application is stopped). `shutdown` stops the program as trust-runtime stops it (outputs to their stop policy, STATE-02, and the durable retain save), and the runtime stays reachable in the Stopped state: a chip serves the control connection, and trust-runtime on a computer keeps its control server, its web UI and its other services. `restart` with `cold` or `warm` then starts the installed program as a new trust-runtime process would: its logical time and uptime start at zero, and its events, metrics and task statistics start empty. The process of trust-runtime on a computer ends only when its service is stopped (SIGINT or SIGTERM, specification 11 §6.8), by the explicit exit, `shutdown` with `{"exit": true}`, or by the hang action `abort` (specification 11 §6.6). The explicit exit is the Admin operation `shutdown`: it stops the program as `shutdown` does, writes the reply `{"status":"stopping"}` first, and then ends the process, with status 0 when the resource ends Stopped and status 1 when it ends Faulted or Stopped with the fault of the program it stopped (specification 11 §6.6). `exit` must be a Boolean, and `false` is plain `shutdown`; any other value is refused with `invalid params: exit must be a boolean` and stops nothing. A chip's firmware never ends, so the program takes the place of the process, and a chip answers the explicit exit as `shutdown`: it stops the program, replies `stopping` and stays reachable in the Stopped state. A `warm` start after a stop gives the RETAIN variables the values they had when the program stopped (IEC 61131-3 Ed.3 §6.5.6.1: "the values the variables had when the resource or configuration was stopped"): a chip restores them from the newest checkpoint that its stop saved when its project keeps retained values (`[runtime.retain] mode = "file"`), and a chip whose project keeps none holds them in its memory across a restart in place and gives a program that it loads anew their declared initial values; trust-runtime on a computer restores them from its retain store (specification 11 §6.7), because it builds the program anew. Power-on and reset start the installed program as a warm restart when its project keeps retained values (`[runtime.retain] mode = "file"`), so the retained values are restored (IEC 61131-3 Ed.3 §6.5.6.1, "the values the variables had when the resource or configuration was stopped"), as a PLC starts after a power loss and as a computer's service starts trust-runtime with `--restart warm`; with `mode = "none"` the start is cold. Its logical time starts when the program starts, not at the chip's reset. Every other request answers as trust-runtime answers it in the same state; a `restart` of a program that runs, is paused or is faulted restarts it in place as trust-runtime does, and its records stay; a `warm` restart in place loads no checkpoint, so the RETAIN variables keep the values they hold, the values they had when the restart stopped the program (specification 11 §6.7). Every restart that commits installs the next generation of the program's state (UPDATE-04, installation generations), the `restart` request of a running, paused, faulted or stopped program and the automatic restart of the fault policy alike, and the loop gives its Live Values the generation of the program's state when the restart commits and when it takes a program that was started cold or warm, before the next cycle, so that a request that names an instance by a bare identity (§4.3.1) and arrives after the restart is resolved in the generation installed and is applied at the next boundary, while the writes and forces queued before the restart are cleared (specification 11 §6.9.2). A stop drops the restart and the pause that were queued before it, and a `restart` after it starts the program. A `shutdown` of a resource that is already Stopped stops nothing more and replies `stopping`. A `shutdown` of a Faulted resource stops it as it stops a running one, on a chip as on a computer (the owner, 23 October 2026, as CODESYS's Reset and an S7 STOP take a faulted application to Stop): the outputs take the safe state again, the newest retained values are saved, and the resource is Stopped, or stays Faulted with that error when the safe state is unconfirmed or the save fails. The root fault stays in `last_error`, and `status` reports it, until the next start. A program that faults at every start can therefore be stopped, replaced by `program.install` and started again; before, nothing but a reflash replaced it (bench, 23 October 2026: a chip that booted a program faulting at once took no install). On a computer, a `restart` that finds the resource Stopped loads the installed program again, as a new process loads it: the bundle that the project folder names, which is the bundle `current` names when the folder is a store's `current` link and otherwise the folder's own files (§11.2). The resource's own configuration is read with it: the I/O configuration and the safe state, the identify output (`[runtime.identify]`, which is checked against the program as at a launch, specification 11, "Identify", "Load"), the retain, watchdog and fault settings, the cycle interval, the control mode and the debug surface (`[runtime.control] mode` and `debug_enabled`), the log level, the event store's capacity, the connection configuration of the ADS and OPC UA clients and `simulation.toml` (§11.2). The program that stopped, with its I/O drivers, is dropped before the new one is built, so that a driver that holds a device alone, such as a serial port or a GPIO line, is released first. The services that belong to the process keep the configuration they started with until the process starts again: the control endpoint and its credential, the web, discovery and mesh listeners, the OPC UA and ADS servers (an ADS server keeps publishing the symbols of the program loaded at launch), the historian, the debugger's source registry and the HMI descriptor. The screens of the web UI keep the exchange that the program's `Hmi.Display` calls serve: the program loaded anew serves it as the program before it did, so a screen open across the stop gets the new program's values from its first call of the block (specification 39 §18 phase 5; 4 December 2026, checklist G447: the program loaded anew served no screen, so the HMI kept the stopped program's last values, marked stale, or showed none, until the process started again). A program that cannot start, because its bundle cannot be read or one of its drivers cannot be built, leaves the resource Faulted with the reason, as a chip's program that cannot start does; the next `restart` loads it again. A program that an online change (§11.3) gave the resource is the installed program once the runtime installed it, as a computer with a program store does, so a stop and a `restart` start it again; a change held in memory, a chip's or one whose store refused it, is not, and a stop and a `restart` replace it with the installed one. One control loop serves the link between cycles and while Stopped; it is shared code (ARCH-11), and only its wait and wake come from the platform adapter. A request that arrives while the program's next boundary is due waits for that boundary, so a due cycle waits at most for the request already being answered, and a boundary that is due again as soon as it is taken (a scan longer than its interval) lets one request through per boundary, so the link is never starved.

Requests take effect where trust-runtime's scan thread takes them. The loop answers each request at once; a `pause`, `resume`, `restart` or `shutdown` then waits for the program's next boundary, as trust-runtime's scan thread takes it at its next pass: while the program runs, when its next cycle is due, at the next boundary of the cycle grid (specification 10 §4.3); while it is paused, one cycle interval after the last boundary; while it is faulted, at the end of each 10 ms poll of the faulted wait. At a boundary the stop is taken first, then the queued pauses and resumes in order, then a queued online change (§11.3), then a pending restart, and then the cycle; at a poll of the faulted wait a queued online change is taken first, then a pending restart, and then the stop. Pauses and resumes wait in a queue of trust-runtime's size, and one beyond it is refused with `resource_busy`. Only these differences remain: the device serves requests between cycles, never during one, so a due cycle can wait for the one request being answered (on the ESP32-C6 a request takes at least about 0.9 ms, its service code running from the flash through the cache, a `status` about 4.7 ms, of which its cycle percentiles take 0.5 to 0.8 ms, and an `events.tail` of 50 events about 7.4 ms, 23 October 2026, so a client that polls delays the activations of a 1 ms task, until milestone M5 serves requests in a context that the tasks preempt, specification 44 §16); trust-runtime starts each cycle later than it is due by its operating system's wake-up latency; and a `restart` of a stopped program takes effect at once on the device, where trust-runtime's scan thread takes it at the end of its next poll of the stopped wait, within 10 ms, the poll of the faulted wait. The loop feeds the platform's hardware watchdog once in every pass and waits no longer than the watchdog's feed interval, in every state, so a stopped, paused or faulted chip is never reset by it (TIME-04).

**A chip loads a newer container in place** (owner, 16 October 2026: a chip works exactly like trust-runtime; a reset would drop the USB link, which a computer's reload never does). A `restart` that finds a chip's resource Stopped compares the install sequence of the newest committed container of its program store (§5.1) with the sequence of the container that its program came from, or that its boot refused. When the store holds a newer one, the chip loads it in place, in this order. (1) It drops the program that stopped: the cycle and its engine state, the prepared module and the execution services, the Live Values with their queued writes and forces, the I/O lines, which go back to the chip's pins, and the handle on the checkpoint flash, which is free for the new program. Nothing of the new container has been read yet, so the chip's memory holds one program at a time. (2) It reads the newest committed container within the room that the memory has for it, checks its payloads and admits it (§5.1, §5.1.1), as its boot does. (3) It prepares the program with the limits that the device allows, claims the lines of the new record by pin name and drives each output to its initial value before it becomes an output (STATE-01), sets the hardware watchdog from the new record's cycle watchdog (TIME-04), opens the checkpoint log when the record keeps retained values, and constructs the program. (4) It starts the program in the mode that the request gave: `cold` gives every variable its declared initial value, and `warm` gives the RETAIN variables the values of the newest checkpoint by the rules of specification 11 §6.7, the restore that a boot's warm start makes. The program's logical time and uptime start at zero, and its events, metrics and task statistics start empty, as for a computer's reload; the event store takes the capacity of the new record (§5.1.1) in the room it already holds, and reserves anew, the old room freed first, only for a capacity that does not fit that room, so a program that is loaded never leaves the loop looking for a block for its store. Nothing else is reset or dropped: the control link, the transfer session and its ids, the program store, the audit sequence, the reset record and the debugger's breakpoints stay, and the load writes no flash. The chip feeds its hardware watchdog between these steps (TIME-04), and it serves no request while it loads, as a computer's scan thread serves none while it reloads; a request that arrives meanwhile waits in the link and is answered after the load. A `restart` with no newer container restarts the program that the chip holds in place, as before. An online change (§11.3) gives the resource a program that no container holds: the loop then counts the program as coming from no container, so after a stop a `restart` loads the newest committed container, and a `restart` that finds the resource running, paused or faulted restarts the changed program in place. A program that cannot start, because its container cannot be read or fails its checks, its record is refused, its lines cannot be claimed, or it cannot be prepared or constructed, leaves the resource Faulted with `no installed program: <reason>`, the old program being gone, as on a computer; the next `restart` loads the newest container again. A faulted resource takes no install (§11.2); a chip whose newest container cannot start takes an install again after a reset, when its boot refuses that container and serves the link Stopped. A chip's boot takes steps (2) to (4) through the same loop (checklist P1-11, found by the C6 bench of 22 October 2026): the firmware builds the loop first, Stopped, with its receive buffer, its event store at the chip's default capacity, its program store and its loader, so that the loop's blocks are taken from the heap before any program's, and then the loop loads the newest committed container in the warm start of a power-on (above). A program that cannot start at the boot leaves the resource Stopped with the reason, as a boot that refuses its container does, and the loop counts that container as the one its boot refused, so `restart` stays refused with `no installed program: <reason>` until a newer container is installed.

A chip whose application region holds no program, or holds one that the chip refuses (DEPLOY-04; for example a program that calls `CURRENT_DT` on a chip without a wall clock, §5.2), runs the same loop without a program: it serves the control connection, `status` reports `stopped` without a fault, and every request answers as in the Stopped state, except that `restart` is refused with the stable code `resource_not_running` and the message `no installed program: <reason>`, which names why the chip has none. A program installed to it (§11.2) starts by `restart`, which loads it in place as above: the `restart` is refused with the reason only while the store holds no container newer than the one that the boot refused, or none at all.

trust-runtime on a computer whose project folder holds no program image starts the same way (specification 11 §6.8; decision Q11, owner, 18 October 2026: a computer behaves like a chip when it is stopped, as CODESYS and TwinCAT keep their runtime up without an application), so that a computer that truST was installed on over SSH runs its runtime before the first deployment (TARGET-11). A project without `program.tpi`, or with only the bytecode engine's `program.stbc`, starts the process with its control server, its web UI and its other services and no program: `status` reports `stopped` without a fault, `program.active` answers `null`, and every request answers as in the Stopped state, except that `restart` is refused with `resource_not_running` and `no installed program: <reason>`, whose reason is the launcher's (specification 11 §6.8). A project whose `program.tpi` the computer refuses, by its deployment record or by the image's admission (DEPLOY-04; specification 44 §10.2), such as a program built with an earlier release's program library that an update of truST left in its folder (TARGET-11), starts the same way, as a chip's boot that refuses its program does (§5.1), with the refusal as the reason; the process neither ends nor runs the refused program (17 December 2026, checklist G768: the computer's runtime ended at its start, so its service started it again without end). Its `program.tpi`, its deployment record and its retain file stay as they are while it waits, and the refused program they hold is not an installed program: `program.active` answers `null` for it and `restart` is refused, until an install writes other program files, so that the program built again and installed starts with the retained values by a `warm` restart. A program installed to it (§11.2) starts by `restart`, which loads it as a `restart` from Stopped loads the installed program (above).

## 10. Retain and persistence

The core shall continue to decide which state is retained and how cold/warm restart behaves. The storage adapter shall decide how bytes are reliably stored on the chosen medium.

**RETAIN-01.** Checkpoints shall be coherent snapshots with a format version, application/schema identity, checkpoint sequence/generation, integrity check, and completion indication. Record the applicable execution-generation identity where needed for compatibility, and do not confuse checkpoint sequence numbers with execution-generation lifetime tokens. Native pointers or raw Rust struct layout shall not be the durable format.

**RETAIN-02.** A restart shall load only a complete, valid, compatible checkpoint. An interrupted write shall not replace the last known-good checkpoint with a partially written one.

An in-process restart preserves the sampled logical resource time before executing
replacement initializers; it does not expose a temporary zero-time epoch. Task
registration uses that same sample as its new nominal-deadline baseline. A failed
replacement leaves the installed state and its clock unchanged. This is a product
lifecycle contract, distinct from restoring time after a power cycle.
Both warm and cold in-process restart stage the previous flat and hierarchical
process images before executing replacement initialization. Ordered configuration
actions then overwrite only their selected targets, including direct `%I`, `%Q`
and `%M` addresses. Unconfigured bytes, bits and hierarchical keys retain their
previous values; repeated or overlapping actions follow the initializer table's
order. A variable located at `%M` then publishes its initial or retained value
into exactly the bits and bytes it covers, so where an action and such a variable
cover the same byte, the variable's value is the one the first scan reads
(specification 11 §6.7). Image carry-over must not overwrite an initializer's
result after construction.
An initialization or budget failure leaves the complete installed state, images
and logical time unchanged. This specifies the portable image lifecycle alongside
the variable-retention rules of IEC 61131-3 §6.5.6; it does not change hosted 1.1
restart behavior or authorize input writes during PLC execution.
Warm in-process restart transfers retained global object graphs into replacement
storage, preserving aliasing and cycles while remapping instance and global
references to replacement identities. Owning POU-typed links retain object state; interface-typed links (including
aggregate members) are nonowning bindings, like references. A reference alone to a non-retained artifact root preserves its binding but
observes that root's reset state. Retained resource-variable globals are visible to replacement
initializers. Function statics retain their distinct AfterRestart initialization
policy; RETAIN does not turn a static into a retained resource-global root. Program-local retained scalar/aggregate values and edge phases
keep the existing hosted restoration order and retainability policy. Live
activation-local references cannot cross restart. Graph transfer consumes the
same admitted construction/work limits and commits only with successful full
replacement; this is not a durable serialization promise for live handles.

**RETAIN-03.** The product shall document its persistence guarantee: periodic checkpoint, stop checkpoint, or a stronger hardware-backed mechanism. “RETAIN supported” shall not imply that every last scan survives arbitrary power loss.

**RETAIN-04.** Flash erase/programming and filesystem/database work shall not introduce unbounded blocking in MCU or hosted bounded control cycles. Generate or schedule a bounded checkpoint and persist outside the critical path, or require STOP when the selected storage mechanism cannot provide the needed bound. Durable-acknowledgment requirements shall be preserved or explicitly changed through the policy review below.

**RETAIN-05.** Snapshot copying, background persistence, retry work, and queue capacity shall be bounded. Some platforms can stall code execution during flash operations; those operations shall remain prohibited in RUN until verified for the selected memory layout.

**Selected persistence profiles.** The initial F401 profile checkpoints only after outputs enter the controlled STOP/maintenance state; no internal-flash erase/program runs during RUN. Its power-loss guarantee is recovery of the last successfully completed compatible stop checkpoint, not the most recent scan. A stronger RUN-time retention guarantee requires a separately designed medium/power-fail mechanism and qualified timing. Ordinary stop checkpoints do not inherently require external storage. [E61]

For hosted bounded operation, capture a coherent checkpoint in admitted preallocated storage, publish it without waiting for disk, and persist on the storage worker. One shared capture serves a chip and a computer (`trust-runtime-core::retain::capture::RetainCapture`): it holds the save interval, the dirty mark and the unchanged-image skip that decide when a checkpoint is taken, and the staging image a platform refills in place at the established pre-output-sample checkpoint is reserved once, so a steady-state capture allocates nothing. The capture reads each retained variable where the store holds it: a value held in the bounded store's flat block (§6.2, MEM-12) is written from its leaves and its compound members straight into the staging image, without building a `Value`, and the payload is the same bytes as for the same value held as a `Value` (specification 11 §6.7), so a steady-state capture from the block allocates nothing either. Use a bounded latest-pending-snapshot mailbox: a pending snapshot may be superseded before worker ownership, while an in-progress/durable snapshot is never mutated. Define capacity/ownership transfer before implementation. Staging exhaustion faults before that cycle's normal output commit; a worker persistence failure is latched and faults at the next control boundary under the normal fault/output policy. Neither condition blocks the scan on storage. Expose the last durably completed sequence and failure state. A later persistence failure cannot retroactively cancel already published outputs. The durability guarantee is the last completed flush; queued/coalesced scans are not durable. This is the selected M3 bounded-profile behavior change, with restart, failure, output-order, and overload tests. Keep legacy synchronous behavior in the compatibility profile until that migration is explicitly released. [R12, R33] Released for computers on 3 December 2026 (checklist G414, under the owner's delegation of 25 November 2026): trust-runtime's scan no longer waits for the retain file. Its retain writer, a thread of its own, writes the captured image while the next scans run, one write at a time; a newer due image is captured once that write ends, as a chip's is (below), and a failed write fails the next scan before physical outputs (specification 11 §6.7). The computer keeps no pending-snapshot mailbox and reports no durable sequence; those stay with the bounded profile.

The reviewed hosted cycle can call `maybe_save_retain_store()` before normal output writes. The initial extraction preserves this behavior in hosted compatibility compositions. The bounded profile above deliberately changes failure/acknowledgment timing and needs its own release notes and tests; it is not a behavior-preserving file move. A compatibility build retaining unbounded persistence shall not claim bounded-profile compliance. [R12]

**Between scans.** A chip drives the shared capture and the checkpoint log through a persister,
`retain::checkpoint::CheckpointPersister` in `trust-runtime-core`. At the pre-output-sample capture
checkpoint it starts a checkpoint when the shared save rule says a save is due (specification 11
§6.7) and the staged image differs from the image it last wrote; the capture's reserved staging
buffer is refilled in place and the persister copies the staged image into a payload buffer reserved
once for the admitted retain image, so starting a save allocates nothing. A checkpoint that is still
being written is never started twice: a newer due image waits until the pending checkpoint commits
and is then offered again, so no save is lost. The persister advances a checkpoint by one log step
at a time — one erase unit, or at most the number of program bytes the caller's idle time allows —
between scans, at most one step per call. A program step is sized to the idle time; an erase unit
cannot be split, so on a flash whose erase takes longer than the time left before the next release
(a C6's external flash erases a 4 KiB sector in up to about 0.4 s with interrupts off) the next scan
starts late, and that lateness is reported like that of any late scan. A step that fails ends
that checkpoint without committing it and latches the failure; the caller takes it once as
`RuntimeError::RetainStore` and fails its next scan with it before physical outputs, while the newest
committed checkpoint stays readable. A stop or shutdown completes the pending checkpoint and then
writes the newest staged image if it was not written, all steps at once, so the save completes before
the runtime is Stopped.

**The device runner.** The installed program's cycle holds this persister over the checkpoint store
its platform supplies: at each scan's pre-output-sample checkpoint at which the save rule says a save
is due and no checkpoint is being written, it captures the retained values and offers them (at any
other scan the persister would not use a capture, so none is made), the resource loop advances one
step between scans with the store's per-step program budget, and a stop or shutdown completes the pending checkpoint and the newest image before the
resource reports Stopped. No step runs inside a scan, and a failure a step or a start latched fails
the next scan with `RuntimeError::RetainStore` before physical outputs, as a computer's failed retain
save does. The capture of the retained values is reserved for the program's largest payload when the
program loads, and grown, keeping its room, before an online change commits, so no capture and no save
grows it (MEM-09). A warm start reads the newest committed checkpoint into the persister's own payload
buffer, which the store reserved for the largest payload, so it takes no second buffer; it decodes the
checkpoint with the shared codec and applies it by name (specification 11 §6.7); an empty log or a
`mode = "none"` project starts the retained values with their declared initial values.

### 10.1 Checkpoint log in flash

A chip keeps its retain checkpoints in the two checkpoint slots of its chip file, `checkpoint_a`
and `checkpoint_b` (Appendix H). This section defines how they are written and read: the chips'
form of RETAIN-01 and RETAIN-02. Both are the same whichever persistence policy decides when a
chip writes a checkpoint. The shared core implements them (`retain::checkpoint` in
`trust-runtime-core`); the platform adapter only reads, programs and erases its flash.

**Flash.** A slot is one or more whole erase units: two 8 KiB pages on the STM32U5A9
(`checkpoint_a` and `checkpoint_b` at the end of bank 2, D.5) and four 4 KiB sectors on the
ESP32-C6 (`memory.spi_flash.erase_kib`). Erasing sets every byte to 0xFF. A program writes whole
program units at multiples of the unit: 16 bytes on the STM32U5A9, which programs a quad-word
(RM0456), and 4 bytes on the ESP32-C6, where `esp-storage` 0.10.0 writes 4-byte words. A program only clears bits; it never sets a bit back
to 1. The log programs only units that read as erased, so it programs each unit at most once
between two erases.

**Slot header.** A slot holds records only after its erase has completed and its header has been
programmed. The header is the slot's first 16 bytes:

| Offset | Bytes | Field |
|---|---|---|
| 0 | 4 | Magic `TRCS` |
| 4 | 2 | Format version, 1 |
| 6 | 2 | Reserved, 0 |
| 8 | 4 | Slot epoch: one more than the highest epoch of either slot when this one was formatted |
| 12 | 4 | CRC-32 of bytes 0 to 11 |

**Record.** The records follow the header, each starting at the next multiple of the program unit:

| Offset | Bytes | Field |
|---|---|---|
| 0 | 4 | Magic `TRCK` |
| 4 | 2 | Format version, 1 |
| 6 | 2 | Flags, 0 |
| 8 | 8 | Checkpoint sequence: one more than the highest sequence in either slot |
| 16 | 16 | Application identity: the first 16 bytes of the bytecode hash in the deployment record (§5.1) |
| 32 | 16 | Retain-schema identity: the first 16 bytes of the retain-schema identity in the deployment record (§5.1) |
| 48 | 4 | Payload length R, in bytes |
| 52 | 4 | CRC-32 of the payload |
| 56 | 4 | Reserved, 0 |
| 60 | 4 | CRC-32 of bytes 0 to 59 |
| 64 | C | Commit marker: `DONE`, repeated to fill C, the larger of 4 bytes and the program unit |
| 64 + C | R | Payload: the retained values as the retain codec encodes them (specification 11 §6.7) |
| 64 + C + R | | 0xFF up to the next multiple of the program unit |

Integers are little-endian. CRC-32 is CRC-32/ISO-HDLC, as in STBC and the retain file on a
computer. The commit marker has a fixed place after the header, so whether a record was committed
can be read even when its header is damaged. With 4-byte units a record takes 68 + R bytes, R
rounded up to a multiple of 4: a 16 KiB slot takes records of up to 16,300 payload bytes, and
⌊16,368 / (68 + R)⌋ records before it is erased again. With the STM32U5A9's 16-byte units the
commit marker is 16 bytes, so a record takes 80 + R bytes, R rounded up to a multiple of 16: a
16 KiB slot takes records of up to 16,288 payload bytes, and ⌊16,368 / (80 + R)⌋ records. The
sequence counts checkpoints; it is not an execution generation (RETAIN-01).

**Writing.** A checkpoint is written in this order: the record header, the payload, a read-back of
everything the write programmed, and the commit marker last. It goes after the last record of the
slot with the highest epoch, when that slot's log is not ended by a failing header and the record
fits in the erased space after it. Otherwise the log erases a slot unit by unit, programs its
header with the next epoch and writes the record there. It erases the slot that does not hold the
newest committed record; when neither slot holds one, the slot without the highest epoch, or
`checkpoint_a` when neither slot has a header. The slot that holds the newest committed record is
thus never erased, and no write programs over another record, so a write or an erase interrupted
at any byte leaves the previous checkpoint readable. Each erase of a unit and each program is a
step of its own, so a write can be spread over the time between cycles.

**Recovery.** At start the log reads each slot's records in order, from the first:

- A record is committed when its commit marker reads exactly as written, and valid when its header
  and its payload also pass their checks.
- A record whose header is valid but whose commit marker is not is absent: its write was
  interrupted, and the slot's log continues after it.
- A record whose header fails its check ends the slot's log.
- The newest committed record is the last committed record of the slot with the highest epoch that
  has one.

A warm start loads the newest committed record when it is valid. When its header or its payload
fails its check, the warm start fails, as it does for a damaged retain file on a computer
(specification 11 §6.7); an older record is not loaded in its place. A slot whose header fails its
check holds no log, but its records are read as well: when one of them is a valid committed record
with a higher sequence than the newest committed record, or there is no newest committed record,
the warm start fails too, because that slot's header is damaged. Otherwise, without a newest
committed record, the store is empty, as a missing retain file is. A commit marker damaged after
its write cannot be told from one whose write was interrupted, so its record is absent and the
record before it is loaded. The sequence and the identities come back with the payload; the
retained values are matched by name, as for the retain file (specification 11 §6.7).

## 11. Services and deployment

### 11.1 Non-control services

Hosted and MCU networking and management are adapters/services, not runtime-core dependencies. They may run on the same device without belonging in the VM. The full hosted product shall retain its supported services; a future MCU Modbus, CAN, or MQTT implementation shall use the same ownership boundary.

Workers shall exchange bounded messages or process-image snapshots with the control path. Polling budgets, queue overflow, stale-data limits, and critical versus noncritical failures shall be explicit. A network outage shall not make PLC execution wait indefinitely. The MQTT driver keeps at most 256 received messages for the control path; when a new message arrives at that bound it drops the oldest, counts every dropped message, and reports the driver as `degraded` with the stable detail `incoming queue overflow: <n> messages dropped` (the count since the driver started) from the first drop until the driver restarts. A chip keeps the smaller bounds its appendix names: fewer messages, at most so many payload bytes (a message larger than the whole queue is dropped and counted as well), smaller packets, and at most so many bytes waiting to be sent, where a handoff that does not fit waits as `mqtt output handoff pending` until the connection has taken enough, a handoff larger than the bound is not published (`the handoff of <n> bytes exceeds the <m>-byte outgoing buffer`), a session whose first packets do not fit fails to connect, and a keep alive's PINGREQ that does not fit is not sent. A degraded driver does not by itself fault the PLC or make aggregate health false, and because the overflow concerns received messages only, it does not unconfirm a safe-state handoff, which depends on the driver's output path (specification 11, safe-state handoff confirmation).

Compilation stays on the development computer. The runtime services of ARCH-11 run on every target as shared code, and the development tools present them the same way for every runtime.

**SERVICE-01.** Crate boundaries shall be treated as dependency boundaries, not process-fault isolation. Services may remain in the same process where their scheduling and communication contracts satisfy the selected profile. Stronger isolation requires an explicit thread/process design and its own failure tests; this migration shall not require a process-per-service architecture.

**SERVICE-02.** Rich hosted debugging, tracing, and diagnostic rendering shall remain outside bounded callbacks. Supported pauses, forcing, and online change shall have explicit state/boundary behavior and regression tests. Debugger/export reads shall pin or snapshot the appropriate generation under Section 11.3 and shall not keep unaccounted retired storage alive indefinitely. The same behavior and tests apply on every target (ARCH-11).

**SERVICE-03.** OPC UA (owner, 16 October 2026): the OPC UA server and client of trust-runtime
(specification 11) are one shared implementation in Rust that runs with and without an operating
system, on every target. It replaces the `opcua` library on Linux, macOS and Windows and keeps
their present behavior, which their existing tests pin; the chips get the same server and client
over their network links (ARCH-11, ARCH-12).

**SERVICE-04.** OpenOT telemetry (owner, 16 October 2026): the runtime produces the same OpenOT
records on every target (`[runtime.openot]`). On Linux, macOS and Windows it publishes them to the
shared-memory ring as today; a chip, which runs no other program, publishes them over its network
link.

**SERVICE-05.** Simulation (owner, 16 October 2026): `simulation.toml` (disturbances, couplings
and injected faults) works on every target, chips included, as it does in trust-runtime.

**SERVICE-06.** Debugging on a chip (owner, 18 October 2026) is the shared `debug` component of
ARCH-11 and specification 13: breakpoints, pause, continue, stepping, call stack, variables, watches,
conditional breakpoints, logpoints and `debug.evaluate`, with the access rights of specification 11
§6.9.5. The target needs no ST source text, no compiler, no HIR, no expression parser and no build
tooling for it. Statement spans and line tables come from the module's `LINE_TABLE` (specification 12
§6.13), and every expression it evaluates arrives compiled by the tool (specification 11 §6.13.2).
Its answers are trust-runtime's answers for the same artifact and state: the same resolution of
breakpoints and steps, the same freshness of read values (specification 11 §6.13.1), and a hold that
lasts until a continue or a stop (specification 11 §6.9). While a scan waits in a hold, the service keeps
serving the link and the platform feeds the hardware watchdog, so a long hold neither resets the chip
nor loses a queued request (TIME-04); only the wait and wake come from the platform adapter
(STATE-08).

**SERVICE-07.** Identify (specification 11, "Identify") is the shared `identify` component of
ARCH-11: the request, its timer, the blink and the `identifying` member of `status` are one
implementation in `trust-runtime-services`, and a platform supplies only the way to drive one
output. It has no restriction on the state of the resource (owner's rule: no restriction without his
approval): the platform ticks it where it hands out the outputs and in every pass of its loop in which
no scan runs, so a resource blinks while it is running, paused, stopped or faulted. trust-runtime on
Linux, macOS and Windows drives the output that `[runtime.identify] output` names, from the scan and
from the scheduler's paused, stopped and faulted waits. A chip's firmware drives no output for
`identify` yet, so a chip answers `identify_not_configured` and reports `identifying: false`; this is
a reported gap, not a rule (ARCH-13), and when a chip's firmware drives an output the same shared
component serves it unchanged, ticked in the runner's pass that runs `RunnerPlatform::idle`, which the
loop runs once per pass whether or not a scan is due.

### 11.2 Installation workflow

This is the installation of a program into a stopped runtime on every target. A running runtime also takes a new program by online change (Section 11.3) on every target, as trust-runtime does; this procedure shall not silently require STOP for any update that online change supports.

```text
1. Discover/read the device's capability and resource descriptor.
2. Compile the application and build its deployment metadata on the computer.
3. Check compatibility before transfer.
4. Put the controller into the stopped state, or use online change (Section 11.3).
5. Transfer/stage the artifacts over the control connection.
6. Independently validate and prepare them on the device.
7. Mark the new installation complete using an interruption-safe procedure.
8. Report the installed application identity and readiness.
9. Start through the configured start policy and the access rights of the control connection.
```

**DEPLOY-01.** MCU firmware and PLC application shall be separate concepts. Firmware is compiled for the CPU/board; STBC is the loadable PLC artifact. Changing only the PLC application should not require a new platform implementation.

**DEPLOY-02.** A board loads programs as trust-runtime does: over the control connection, stopped or by online change, with the same checks and access rights. A probe-flashed, embedded STBC fixture is acceptable for bring-up, but does not satisfy the release deployment gate.

**DEPLOY-03.** A failed transfer or power loss shall never select a partially installed application as valid. Dual slots are one option, not a universal requirement; devices without spare storage shall have a documented stopped/recovery installation procedure.

**DEPLOY-04.** The device shall reject a mismatched configuration/application pair, incompatible retain schema, unsupported required import, or insufficient memory without starting the candidate application.

**DEPLOY-05.** The development environment shall offer the board's resource sizes (memory and timing) in simulation; the board has the same features as every other target (ARCH-11). The simulated process model may differ, but the compiled PLC logic and runtime semantics shall not depend on changing the application for the simulator.

**DEPLOY-06.** Firmware verification shall not automatically establish authorization or authenticity of a separately downloaded PLC application. Define the application's identity, authorized deployment principals (the access rights of the control connection), integrity/authentication mechanism, key/trust handling where applicable, and any rollback policy independently. Bind bytecode, configuration, and declared contracts; enforce the selected policy at installation and activation. A bootloader may support firmware recovery without implementing these application-management obligations. [E23]

**Program identities and parameters.** `program.active` (Viewer) replies `{active, previous}`. Each member is `null` when the store holds no such program, and otherwise `{sequence, program_sha256, bytes}`: the install sequence, the SHA-256 of the program as its record names it, and the program's length in bytes. A runtime without a program store refuses `program.active` with `unsupported request`. A chip answers it from its program store without holding a container in memory: `active` is the committed container with the highest install sequence, which the next start runs, and `previous` is the other committed container; a chip reads the header of each, then the entry table and the deployment record, in reads of at most the program store's step budget (256 bytes on the ESP32-C6), and takes the program's SHA-256 from the record and its length from the entry table, so it reads no byte of the program. A member is `null` when the store holds no such container or when its entry table or its record fails its check (the record's CRC-32 and its decoding); the program itself is checked when it starts, not when `program.active` is asked. A chip keeps the identities it has read in its memory and answers from them until its store is written: a step of an install's commit or of an upload written into the store drops them, and the next `program.active` reads the store again (on the ESP32-C6 a `program.active` that reads the store takes 4.6 ms and one answered from memory 1.7 ms, 23 October 2026). A store whose containers cannot be ordered (two have one sequence) or whose flash cannot be read answers with that error, which is not kept. The transfer operations of PORT-05 and `bytecode.reload` read their parameters with one rule on every runtime, whatever the platform's JSON library: a number that is not a non-negative whole number is refused when it is the whole of `params` (`invalid params: parameters must be an object`), a JSON number in a member read as text is refused with `invalid params: <member> must be a string`, and a number that is not a non-negative whole number in a member read as a whole number is refused with `invalid params: <member> must be a whole number`. `bytecode.reload` takes either `bytes` or `transfer`, and a request that gives both is refused with `invalid params: give either bytes or transfer, not both`.

**The program's sources (`program.sources`).** `program.sources` (Viewer) names the sources of the program the resource runs, or, while it is Stopped, of the program it ran last, until a restart loads another, so that a tool can tell which of a project's files differ from it (specification 44 §5.3). It takes no parameters and replies `{program}`: `null` while the runtime holds no program, and otherwise `{source_sha256, files}`. `source_sha256` is the hash of the sources as written that the image's header carries (specification 44 §5.2), as 64 hexadecimal digits: a tool that works out the same hash over a project's sources knows whether the program was built from them, also from an image that holds no text. `files` lists the program's files in the order of its `FILES` table, each `{label, sha256}`: the file's label (specification 44 §5.3), which names a project's file by its path under the project folder with `/` separators, and the SHA-256 of the text that the image's `SOURCE` holds for it, as 64 hexadecimal digits, or `null` when the image holds no text for it, as a chip's image by default holds none. A computer answers from the image of the program its resource runs and a chip from the image of its installed program that it loaded; neither reads its project folder or its program store for it. A reply longer than the link's frame is held as every reply is (PORT-05).

**Program install (`program.install`).** `program.install {transfer}` (Admin) installs a complete `TRSTA002` container, taken from a finished transfer (PORT-05), as the program the runtime starts next. `bytecode.reload` changes the running program, which a computer with a program store then installs through the same store (§11.3), and it stays allowed while the resource runs. The install is refused unless the resource is Stopped, on every runtime (decision Q11), and a computer that was stopped by `shutdown` is Stopped (STATE-08). The refusal is `resource_not_running` with the resource state in its message, as `pause`, `restart` and `bytecode.reload` refuse a resource that cannot take them; a hung scan thread is refused as `bytecode.reload` refuses it. The deployment of the web interface (`POST /api/deploy`, Admin) installs into the same project folder and follows the same rule, with the same refusal in its `error` and `error_code` members and nothing written (specification 11 §6.8.2); so does its rollback (`POST /api/rollback`, Admin), which changes which program starts next, and a refused rollback changes no link. A platform without a program store answers `unsupported request` at this point and takes nothing. The request then takes its complete transfer. An upload that is not yet complete is refused with the session's own text and stays open. The checks below read a container written into a chip's store where it lies in its slot, with the header that the session kept (§5.1). A refusal after the transfer is taken uses it up, as `bytecode.reload {transfer}` does, so the client uploads again. The checks then run in this order, and the first failure is the reply, with nothing written: the container checks; the record and admission (DEPLOY-04); the retained-value check of specification 11 §6.7.1 (decision G13), which runs the new program's warm start with the retained values of the newest checkpoint on a chip, or of the retain file on a computer, and whose refusal is the warm start's own error, which names the retained value and its reason (for example `retain migration error 'invalid retained value for 'r': value 100 outside declared subrange 0..10'`); the dry-run preparation with the admitted limits, refused as `insufficient memory` with its numbers when the program needs more than those limits, and with its own error otherwise; the memory admission of §5.1.1 (MEM-12), which refuses a program whose memory figure is more than the memory the device has for programs, with both numbers (a computer has no maximum); and last, on a runtime that serves an HMI, the check of the active HMI's bindings against the new program (specification 39 §16.4 item 6), whose refusal has the error code `hmi_bindings_broken`, names each broken binding by file, line and message in its error and lists them in its result (`broken`), unless the request has `accept_broken_bindings: true`. A runtime that serves no HMI has no bindings to check. A download installs the program with the project's configuration (§11.2). An online change (§11.3) installs the program alone. On a computer the download's commit goes through the program store described below, and the reply carries the sequence that store gives it. On a chip it runs in Stopped, one step in each pass of the control loop, with the commit point last, and the reply waits for the last step (the next paragraph; §5.1; STATE-08). The reply is `{"status":"installed","sequence":n,"program_sha256":"<64 hex digits>","bytes":n}`, the identity `program.active` reports for the program; an install that accepted broken bindings also lists them (`broken`). The program runs from the next start (step 9 above). On a computer that is a `restart` of the stopped runtime (STATE-08), or the start of its process. A chip starts the installed program by a `restart` of the Stopped resource, which loads it in place (STATE-08), and at its next reset, whatever its cause (power-on, the USB link or the watchdog), because its boot selects the newest committed container (§5.1). A committed program that fails its checks, at a boot or at a `restart`, refuses the start with its reason and is not replaced by the other slot (Q12).

**A chip's commit.** A chip gives its control loop its program store, its transfer session and its retained-value check when it builds the loop, also when no program runs, so that a chip that booted without a program takes its first install over the link. The checks of `program.install` run in the pass of the loop that reads the request, in the order above. The chip's retained-value check (decision G13) reads the newest committed checkpoint through a second handle on the checkpoint slots, which it only reads (§10.1), as the warm start of the boot reads it. When the new program's record keeps retained values (`[runtime.retain] mode = "file"`), the check builds the new program, runs its warm start with the checkpoint's values and drops it. A checkpoint that fails its check, or a value that the warm start refuses, refuses the install with the retained-value error above. A chip with no checkpoint slots, a log with no committed checkpoint, or a new program that keeps no retained values has nothing to restore, and the check passes. A new program that cannot be built to try its warm start, because it exceeds its admitted limits for example, is refused with the check's own error, `the retained-value check could not run: <error>`, and not as retained values that cannot be restored. The check first prepares the new program with the limits that the heap allows now, those of an online change's candidate (§11.3) for the heap's free bytes less the reserve (the working memory, and the payload of the newest checkpoint when the new program's record keeps retained values), and drops the module, so that a program the heap cannot hold is refused before the shared dry run, which prepares it with the limits its record requested, can reset the chip. That refusal is the check's own error, `the retained-value check could not run: control error 'insufficient memory: a program of <n> bytes needs more than the <m> bytes of heap that remain for it (<r> bytes are free, <k> are kept in reserve)'`. No byte of the program store is written until all the checks have passed, and none is read but those of a container written into the store. The commit of an upload held in the heap then copies the container once, because the transfer is used up, and a copy that the heap cannot hold is refused with `no room to install a container of <bytes> bytes`; it orders the committed containers by reading the header of each slot, and it chooses its slot and its sequence (§5.1). The commit of an upload written into the store copies nothing: it writes the slot that the upload was written into, with the next sequence, and programs only the header and the magic (§5.1). The pass that reads the request writes no byte of the container.

**The reply waits.** From the moment the checks have passed, the reply to a chip's `program.install` is the one reply in flight (PORT-05). The loop writes it when the last step is done, and until then it reads no further request from the link: a request that arrives meanwhile waits in the link, so no `restart`, `shutdown` or second install runs in the middle of a commit. Each pass of the loop from then on takes one step in the order of §5.1: one erase unit, or the program or the read-back of at most the step budget (256 bytes on the C6), or the commit point. The pass returns without waiting, and it still does the platform's idle work and feeds the hardware watchdog (STATE-08, TIME-04). The last step programs the second half of the magic, and the `installed` reply is written in the same pass. A step that fails ends the install: the reply is that failure, `the program store's flash <erase, program or read> failed` or `the programmed bytes do not read back as written`, with the number of the request, the previous program stays selected (DEPLOY-03), and the loop reads requests again. A new host session does not stop the commit. The new program is the one the next boot selects (§5.1) and the one a `restart` loads (STATE-08), so a chip that is restarted or reset after the reply starts it.

**The longest step on the ESP32-C6** is the erase of one 4 KiB unit, up to about 0.4 s with the machine interrupts masked (Appendix D.2). A program or a read-back step of one 256-byte page takes a few milliseconds, which the bound of specification 11 §6.8.1 counts as 5 ms until the bench measures it, and the pass that reads the request takes the time of the checks. The C6's hardware watchdog (MWDT0, stage 0 with an interval of 4,000 ms, Appendix D.2) is fed in every pass (STATE-08, TIME-04), so a step of at most 0.4 s never starves it; the pass that reads the request must also finish within that interval. A container takes one erase for each 4 KiB, so its commit takes about 0.4 s for each of them in the worst case, and the reply comes after it. The scriptable client of specification 11 §6.8.1 reads a reply for 750 ms at most, so a client that installs reads this reply with the bound of its own that §6.8.1 gives, which is worked out from the container's size with these times. An upload written into the store takes the erases and the program steps as it arrives instead (§5.1): `transfer.begin` one erase, and each part of 4,096 bytes one erase and sixteen program and sixteen read-back steps of 256 bytes, about 0.4 s + 32 × 5 ms = 0.56 s at worst, and the install of such an upload then takes the steps of the header and the magic alone.

**The computer's program store.** A computer keeps each deployed project as a bundle, `bundles/<label>`. The link `current` names the bundle that runs and `previous` the one before it; both are symbolic links into `bundles`. A deployment copies the running bundle into a new `bundles/<label>`, writes its payload over the copy, and writes the record of the new program there. The copy includes the HMI that the runtime serves from the bundle, the active bundle in `hmi/` and the previous one in `.hmi-previous/` (specification 39 §16.2), so that a deployment or an install that brings no HMI leaves it as it is (specification 39 §16.4 item 6). The program is admitted before anything the runtime starts from changes: its record, its admission against the hosted device, and a dry-run preparation with the limits the record grants. A refused program leaves every bundle and link as it was. Each file is written through a temporary file that is synced, then renamed, and the folder is then synced, as the retain file is (specification 11 §6.7; G17). The commit is one rename of `current`; `previous` then takes the bundle that `current` named before, by a second rename. The renames of the links, and the creation of the new bundle's folder, are not yet followed by a sync of the folder that holds them, so after a power cut just after a deployment the previous program can come back, which is safe; the sync is a follow-up of slice S4-4. A stop before the commit leaves `current` on the bundle it named, and a stop after it runs the new bundle. A rollback changes the same two links in the same order, one rename each. A stop between its two renames leaves `current` on the bundle the rollback selected, which the next start runs; `previous` names that bundle too until the second rename, and no start reads it. A folder `bundles/<label>` that neither link names is an interrupted or refused stage: it blocks no label, and a deployment under that label removes it first. After a deployment every bundle except `current` and `previous` is removed. One deployment, install or rollback changes a project folder at a time, from whichever client, thread or process it comes: each takes the folder's deployment lock, a lock on the file `.deploy.lock` in the store folder, or in a project folder that has no store, before it reads a link, and holds it until its last write. One that finds the lock taken is refused with `another deployment, install or rollback is changing the project folder: try again when it has ended` and changes nothing. (Until 5 December 2026, checklist G400, two at once could each commit a bundle and then remove every bundle but the two it kept, so one could remove the bundle that the other had just made `current`, and two deployments in place could mix their files.) A bundle's install sequence is the decimal number in its `install-sequence` file, and a bundle without the file has sequence 0; a new bundle takes one more than the newer of the `current` and `previous` bundles. A project folder that is not a `current` link has no store. Its files are replaced in place, after its program is admitted, and `program.active` reports its own `program.stbc` as the active program, with sequence 0, its SHA-256 and length, and no previous program. If its deployment record, when it has one, does not admit that program, `program.active` reports no active program. A runtime started on the `current` link keeps its own files, its endpoint file, its project-local socket and its runtime ID, in the store folder and not in a bundle (specification 11 §6.8.0a), so that a deployment, an install or a rollback, which moves `current`, leaves them with the runtime and its clients find it through `current` afterwards. Its retain file lies there too when its path is relative (specification 11 §6.7), so the warm restart after an install starts the new program with the retained values that the install's retained-value check read, and so do its pairing file and its historian's files (specification 11 §6.8.0a).

**A computer takes the project's configuration** (16 December 2026, checklist G756; owner, 16 December 2026, on installing truST on a computer: "Do whats most professional and best for the user", and on its choices: "compare to TwinCAT/CODESYS, follow IEC; you decide"). A container's deployment record carries the project's configuration: section 7, with the drivers' parameters of section 8 and the flight recorder of section 10 (§5.1.1), the settings that a chip runs from (TARGET-01). IEC 61131-3 makes the resource and its tasks part of the program's configuration (IEC 61131-3:2013 §6.8.1), and CODESYS and TwinCAT download a controller's tasks and I/O configuration with its application while the controller keeps its own communication settings. `program.install` on a computer therefore takes the same configuration, so that a program downloaded to a computer, such as one that truST was installed on over SSH (TARGET-11), runs with the project's resource, tasks and I/O and not with the computer's:

- `runtime.toml` of the project folder takes the record's value at each key that section 7 carries: `resource.name`, `resource.cycle_interval_ms`, `[[resource.tasks]]`, `runtime.control.debug_enabled`, `runtime.control.start_paused`, `runtime.control.mode`, `runtime.log.level`, `runtime.events.capacity`, `runtime.retain.mode`, `runtime.retain.save_interval_ms`, `runtime.watchdog.enabled`, `runtime.watchdog.timeout_ms`, `runtime.watchdog.action`, `runtime.watchdog.hang_action`, `runtime.fault.policy` and `runtime.trace.flight_recorder`. A value that section 7 holds as none, a record without task overrides or an event capacity of 0, removes its key, so that the default applies as it does on a chip.
- `io.toml` holds the record's drivers, each with its parameters, in their order, and its safe state.
- Every other setting stays as the computer has it, as a chip keeps its `device.toml` (TARGET-02): the control endpoint and its token, `[runtime.tls]`, `[runtime.web]`, `[runtime.discovery]`, `[runtime.mesh]`, the retain file's path, and the services that section 7 does not carry. The edit keeps the comments and the order of the computer's `runtime.toml`.
- A file whose settings already have the record's values is not written, so a runtime that runs from the project folder in which the program was built keeps that folder's files as they are. A key whose value differs is written, and `io.toml` is written whole when a driver or the safe state differs.
- The files are part of the install. The deployment of the store above writes them with the program, and they are read with the runtime's own loaders and admitted with the program, its record and its admission running against them, before anything that the runtime starts from changes. A configuration that the loaders refuse, or a value that `runtime.toml` cannot hold, such as a cycle interval that is not a whole millisecond, refuses the install with the key and the reason and changes nothing. A rollback brings back the files that the previous program ran with.
- They take effect at the next `restart`, which loads the project's files with the program (specification 11 §6.8; STATE-08), as a chip takes the settings of the record of the program it loads: the resource and its tasks, the I/O, the control mode and the debug surface, the log level, the event store's capacity, the retain, watchdog and fault settings and the flight recorder. A project downloaded with `mode = "debug"` can therefore be debugged from that `restart` on, also on a computer that truST was installed on in production mode (17 December 2026, review of #1247: the restart kept the control mode and the debug surface that the process had started with, until the service started again). `runtime.control.start_paused` takes effect at the next start of the runtime, since only the start of the runtime or of the device pauses (specification 11 §6.8). A driver that the computer cannot open fails that start with the driver's reason, as it fails any start.
- A record whose section 7 was not filled, whose `resource.name` is empty, changes neither file.

**The deployment hold (`deployment.hold`).** A deployment is a sequence of requests, a stop, an install and a start, and on every runtime one client at a time runs one: the client takes the runtime's deployment hold, and while it holds it no other client installs a program, rolls one back or starts one (5 December 2026, checklist G400, as CODESYS lets one engineering instance at a time log in to an application of a controller from V3.5 SP17, CODESYS help, "Command: Login"). `deployment.hold` (Admin), without parameters, gives the hold to the client that asks when no other client holds it, and replies `{"hold": "<id>"}`: the runtime numbers the holds it gives from 1 since it started, the holds that requests take for themselves (below) among them, and a hold's id is its number in decimal. While another client holds it, the request is refused with the stable code `deployment_held` and the message `another client is deploying to this runtime: try again when its deployment has ended`. While a hold lasts, `program.install`, `firmware.install`, `restart`, `device.reset`, whose boot starts the program (TARGET-02), `bytecode.reload`, which changes the running program and on a computer installs it (§11.3), and the web interface's deployment and rollback (`POST /api/deploy` and `POST /api/rollback`, specification 11 §6.8.2) are accepted only when their `hold` member names it. Any other is refused with that code and message once its parameters are read, before the state of the resource is checked, so that it takes and writes nothing. `shutdown` is never refused for a hold: every client with the access may stop the program at any time. An install (`program.install` or `firmware.install`, and an online change on a computer, which installs its program), a deployment or a rollback that names no hold while no hold lasts holds the runtime itself until it has been answered, so that no client is given the hold in the middle of it and then sees its own install overwritten before its start: the request takes a hold as `deployment.hold` would, a deployment or a rollback names that hold in its `restart`, and until the request has been answered every other client is answered as while a client holds the runtime. The hold ends:

- when a start that names it is accepted: a `restart`, or a deployment or rollback with a `restart`;
- when `deployment.release {hold}` (Admin) names it, which replies `{"released": true}`, or `{"released": false}` for a hold that has already ended;
- 60 seconds after the runtime gave it or last received a request that named it, even one that
  it then refused for another reason;
- for a hold that an install, a deployment or a rollback took for itself, once that request has been answered;
- when the runtime's process ends or its chip resets.

A request whose `hold` names a hold that has ended is answered as one that names none, and a `hold` that is not a string is refused with `invalid params: hold must be a string`. Every other request, `status` and the check of a deployment (`POST /api/deploy/check`) among them, is answered whoever holds the runtime. (Until 5 December 2026, checklist G400, a client could install or start a program between the stop and the start of another client's deployment, so that a client could report its own program installed and started while another client's program ran.)

### 11.3 Hosted online change and execution generations

This subsection preserves the existing supported hosted online-change contract. The reviewed implementation documents a scheduler-cycle-boundary replacement with a warm restart at the entry point and retain handling; it does not establish a no-restart state migration. [R19]

```text
Prepare and validate candidate outside bounded execution
                         |
Check capability, memory/update peak, timing, and retain compatibility
                         |
Reach the permitted quiescent scheduler boundary
                         |
Perform the supported restart/retain transition and publish new generation
                         |
Invalidate or explicitly rebind permitted external handles
                         |
Retire previous generation after its last permitted reader; reclaim off path
```

H distinguishes executable-body replacement from schema-changing source reload.
An isolated candidate may preserve live retained object/reference graphs only
when the admitted storage declarations, construction roots, executable types,
POU identities and inheritance/interface mappings are congruent. Ordinary code
bytes and initializer bodies may change without changing that identity graph.
Otherwise, serializable retained scalars and aggregates migrate by symbolic
name through the shared TYPE_TABLE/default-recipe policy. An incompatible
retained live-object graph is rejected without replacing the installed owner;
H does not silently discard it or invent general object-schema migration.
Process-image intersections carry into candidate construction before its
configuration initialization; new image capacity starts at zero. Host driver,
protocol-worker and persistence objects survive replacement, while their PLC
bindings are prepared against the candidate and committed with it. Source-free
1.1 loading remains rejected; the legacy hosted path supplies explicit
non-executable construction context to the importer and preserves supplied
ordinary instruction bytes.

The boundary is the existing semantic transition point, not a claim that warm initialization or snapshot migration takes zero time.

**Online change as a request (`bytecode.reload`).** `bytecode.reload` (Admin) gives the program to the transaction of specification 11 §6.7.1 either as `bytes`, standard base64, or as `transfer`, a complete upload (PORT-05); its parameters are read as §11.2 states, and the optional `accept_broken_bindings` is `true` or `false` (the default). The first failing check is the reply, in this order: the parameters (`missing params`, `invalid params: <reason>` or `invalid bytecode: <reason>`, then `invalid params: accept_broken_bindings must be true or false`, then `invalid params: hold must be a string`); another client's deployment hold (`deployment_held`, §11.2), which a request whose `hold` names the hold in force passes; a hung scan thread; a resource that is Stopped, refused as `resource_not_running` with its state, because a stopped resource has no scan to apply the change; for `transfer`, the upload, which an unfinished or unknown id refuses with the session's own text; and last, on a runtime that serves an HMI, the bindings of its active bundle, which a program that breaks one refuses with `hmi_bindings_broken` unless the request has `accept_broken_bindings: true` (specification 39 §16.4 item 6). A request refused by the first four checks leaves its upload open. Once the upload is taken it is used up, also when the bindings or the scan then refuse the change, and the client uploads again. The change is queued to the scan and applied at its next boundary. The reply is `{"status":"reloaded"}`, with the bindings that the change accepted as broken (`broken`, each with file, line and message) when there are any; `reload timeout` when the scan did not take the change in time, which is then never applied; `resource stopped before the reload was applied` (`resource_not_running`) when a stop came first; `reload commit outcome is unknown` when the scan took it and its result did not arrive in time; or the error of the transaction when its preparation or commit refuses the change, with the previous program running as before. On a computer the request waits up to five seconds for the scan to take the change and, once it is taken, up to sixty seconds for its result. A change that commits becomes the installed program on a computer with a program store (16 December 2026, decided as the large PLC vendors do, in place of decision Q10's change held in memory: TwinCAT updates the boot project at an online change, and CODESYS creates its boot application with it): the runtime installs the change's program image through the store of §11.2, as a deployment of the program alone, without the checks that the change itself made, and the reply adds `installed`, `{"sequence":n,"program_sha256":"<64 hex digits>","bytes":n}`, the identity that `program.active` then reports and that a stop followed by a `restart`, or the next start of the process, runs (STATE-08). A store that refuses the program leaves the change running and the program installed before it as the installed program, and the reply is still `reloaded`, with the store's reason as `install_error`. A runtime without a program store, the IDE's shell, holds the change in memory, and its reply adds neither member. The install comes before the reply, which a client waits for as specification 11 §6.7.1 states. The decision rules above are shared code (`trust-runtime-services::loading::reload`), and only the queue and the wait belong to the platform. A chip does the same in its control loop, as set out in the paragraphs below; a chip whose firmware gives its loop no program loader, such as the STM32 firmware until its program store is built (checklist S4), answers `unsupported request`.

**Online change on a chip: the queue and the reply.** A chip's control loop takes `bytecode.reload` in the pass that reads the request (specification 11 §6.7.1). The shared rule admits it with the checks above, in the same order, and a loop whose program was lost to a failed load refuses it with `no installed program: <reason>` (`resource_not_running`). The admitted change is queued for the program's next boundary, where the loop does what a computer's scan thread does. The boundary is the one of STATE-08: while the program runs, when its next cycle is due; while it is paused in production mode, one cycle interval after the last boundary; and while it is faulted, at the end of each 10 ms poll of the faulted wait, where a change that succeeds recovers the resource, clears its fault and returns it to Running, as on a computer (specification 11 §6.6). At a boundary the stop is taken first, then the queued pauses and resumes, then the online change, then a pending restart, and then the scan, as a computer's scan thread drains its commands (the queued reload with its other commands, after the stop and before the pending restart). The reply is the one reply in flight (PORT-05) from the moment the request has passed its checks until the change is applied or refused: the loop reads no further request in that time, and a request that arrives meanwhile waits in the link, so no `shutdown`, `restart` or second reload runs between the queue and the commit. The reply is `{"status":"reloaded"}` when the change is applied, with the bindings that it accepted as broken as on a computer; the error of its preparation or of one of its checks when it is refused, the previous program running as before; and `resource stopped before the reload was applied` (`resource_not_running`) when a stop takes the program first, which drops the change. A change that no boundary takes within five seconds of its request is withdrawn and never applied, and the reply is `reload timeout`, as on a computer. A scan that the debugger holds (a breakpoint, a debug-mode pause or a step) reaches no boundary, and neither does a scan longer than five seconds. The loop's hold of a scan checks the five seconds in every pass, so a held scan does not keep the reply from being written, and the loop reads requests again once it is, so that a `resume` can be served. A paused program in production mode reaches a boundary every cycle interval, where the change is applied, and stays paused. A chip prepares and commits in one step and has no commit wait of a computer's sixty seconds, so `reload commit outcome is unknown` is not a chip's reply. While the change waits the loop serves no request, and it does everything else: it takes the program's boundaries and runs its scans, steps a pending checkpoint, does the platform's idle work and feeds the hardware watchdog, so a waiting change delays nothing but the requests behind its reply. The preparation runs at the boundary, in the control loop, and takes the time of preparing and constructing the module (the longest uninterrupted step of a load, which the bench measures against the C6's 4,000 ms hardware watchdog, Appendix D.2); the loop feeds the watchdog between the steps, and the scan after the change starts late by that time, as a computer's does (UPDATE-03).

**Online change on a chip: the memory check (UPDATE-06).** The candidate is prepared while the running program stays installed, so the heap holds the running program, the upload and the candidate at once. The candidate's preparation limits are those of §5.1.1 for a heap of the bytes that are free when the change is taken, less a reserve that the chip keeps for the machine (the limits of `device_limits`: the preparation bytes and the validation scratch scale with the heap, the counts are trust-runtime's and the call levels the main stack's, MEM-03; and an artifact no longer than those bytes, because an artifact longer than the heap that remains cannot be prepared in it). The reserve is the working memory that preparing and constructing a candidate takes beyond the two programs. The change reads no checkpoint (decision OC-1, below), so it keeps nothing for one. On the ESP32-C6 the working memory is 8,192 bytes (`ONLINE_CHANGE_WORKING_MEMORY_BYTES`); Appendix D.2 gives its measurement. A candidate that needs more than those limits, whichever limit refuses it (the artifact's length, the memory or the work of the decoder, the preparation budget, or the storage or the work of the validator, each of which the core reports as a limit and not as a damaged program), is refused with `insufficient memory: a change of <n> bytes needs more than the <m> bytes of heap that remain for it (<r> bytes are free, <k> are kept in reserve)`, and a candidate whose construction exceeds its construction allowance, the constructed values or the allocation bytes, with `insufficient memory: building a change of <n> bytes needs <x> more <allowance> after <u>, above the limit of <l> that the <m> bytes of heap that remain for it allow (<r> bytes are free, <k> are kept in reserve)`. A heap with no byte remaining is refused with the first text, since no program can be prepared in it, and a candidate whose static call depth is more than the call levels the chip's main stack holds is refused with `insufficient stack` and its numbers (MEM-03). The running program runs on unchanged. The upload is freed as soon as the candidate's module is prepared, whether or not the candidate is then refused. A candidate that passes these limits is then compared by its memory figure (MEM-12), with the capture of its retained values when the record keeps them, with the heap that remains for it once its upload is freed: the free bytes less the reserve, with the upload's bytes. A figure that is more is refused with `insufficient memory: a change of <n> bytes needs <f> bytes of memory, more than the <m> bytes of heap that remain for it once it is prepared (<r> bytes are free, <k> are kept in reserve)`. The same limits apply to the dry run of a chip's `program.install` (§11.2), whose texts name `a program` instead of `a change`. Its reserve is the working memory and, only when the new program's record keeps retained values (`[runtime.retain] mode = "file"`), the length of the payload of the newest committed checkpoint as well, because its warm start reads that checkpoint whole into the heap. The length is read from the checkpoint's record header, so the reserve holds the bytes that the dry run will really read and not the largest payload that a slot takes; it holds that largest payload when the header cannot be read, and nothing when the log holds no committed checkpoint. On the ESP32-C6, whose largest payload is 16,300 bytes, the install's reserve is 8,192 bytes for a record that keeps no retained values, and 8,192 bytes plus the newest payload (at most 24,492 bytes) for a record that keeps them.

**Online change on a chip: the lines.** The change keeps the running program's lines claimed, with the levels their outputs hold. The candidate is constructed with an empty process I/O, which drives nothing and claims no pin, and with the running program's settings, since the change brings no record: the cycle interval, the watchdog and fault policies, the safe state, the retain settings, the lines, the event capacity and the hardware watchdog interval stay as the installed container's record set them. Before the commit the candidate is checked against the running program's record, and a candidate that fails a check is dropped and the running program is as it was. (1) A binding of the candidate to an input or output address at which neither the record's `gpio` driver gives a line nor its other drivers an entry is refused with `the candidate binds <address>, which the running program's record gives no line or driver entry`; an address is covered by a line when the line is that bit, for a bit binding, or lies in one of the bytes, for a binding of a byte or more, by a driver's entry when they share a byte (an analog or PWM entry takes a word, a counter a double word, a CAN frame its `length` bytes; specification 11 §6.5), and a marker (`%M`) binding needs neither. The running program's drivers stay claimed with its lines. (2) As a computer's `validate_replacement_policy` refuses a replacement whose process image cannot take a `[[io.safe_state]]` entry of the running configuration, because a stop or a fault would write that value into the image, the change is refused with the error of that write when an entry of the running record is not a valid write of the candidate's process image. Before the commit the checkpoint store gets room for the capture of the candidate's retained values, keeping the room it has, so that the candidate's first capture grows nothing (MEM-09); a heap without that room refuses the change with `insufficient memory`. The commit then hands the lines to the candidate in one step that cannot fail: the running program's process I/O, which owns the claimed pins with the levels their outputs hold, and its checkpoint store, which owns the checkpoint flash and the log, change places with the candidate's empty ones, and the running program is dropped with the empty ones. No pin is released or claimed, no output is written and no safe state is applied between the commit and the candidate's first output commit; the lines hold their levels until the candidate's first scan publishes its outputs. That scan runs the tasks that are due, because the candidate's tasks continue the running program's schedule (decision OC-2, below), so the outputs that the program assigns are computed by the candidate's tasks and never take initial values for a cycle.

**Online change keeps the program's values** (owner, 19 October 2026, decisions OC-1 and OC-2: "do whats most professional and what beckhoff and codesys does"; "flickering outputs is shit"). On every runtime an online change carries the running program's state into the candidate, as CODESYS and TwinCAT do (checklist C1-23, C1-24): every variable of the candidate that the running program declares at the same place and by the same name takes that variable's current value, retained or not, function-block instances and their members included; a variable whose declaration changed keeps what fits (owner, 20 October 2026, "keep what fits": a simple value converted when the new type holds it, structure and function-block members by name, array elements by index), and anything else, like a new variable, takes its declared initial value, the change recording it as an event; a change never fails because of a value; and the retain file or checkpoint is not applied at an online change, because it holds older values (it stays the source of a restart after a stop or a power loss). The candidate's tasks continue the running program's schedule, so the first cycle after the change runs the tasks that are due, and outputs are written only from the candidate's values, never from initial values that no task has computed. Specification 11 §6.7.1 gives the rules and the events.

**Online change on a chip: the values.** The candidate takes its values as a computer's does (specification 11 §6.7.1). A chip builds it with the engine's replacement, the one body that a computer's online change runs: `prepare_replacement` of the borrowed engine state that a chip has and of the owned engine state that a computer has call one function, so that the two cannot drift apart (the paragraphs of H above hold for both). The candidate is constructed with its own declarations' initial values, and then every variable takes the value the running program holds, as it is in memory at the boundary, by the rules of specification 11 §6.7.1, as `apply_online_change_bytes` and `prepare_replacement` take them on a computer: a value whose type has the same shape in both programs is copied as bytes, an instance's members are carried into the candidate's instance at the same place, a reference names the same variable in the candidate or is NULL, and a changed declaration keeps what fits. The copy builds no value and allocates nothing; the events of the variables that did not keep their values as they were are bounded (32, then their count). Nothing is applied over these values (decision OC-1): a computer loads no retain store at the change and a chip reads no checkpoint, because the retain file and the checkpoints hold older values, saved at the project's interval and when the program stops; they stay the source of a warm restart after a stop or a power loss (§10.1; specification 11 §6.7). The process images are carried into the candidate's construction before its configuration initialization, as on a computer, and new image capacity starts at zero. Logical time is preserved: the program's time goes on from the clock, and the candidate's tasks continue the running program's schedule (decision OC-2): a task of the candidate takes the last activation, the level of its event input and the overruns of the running program's task of the same name, the IEC name compared without regard to case, so the first scan after the commit runs the tasks that are due; a task that the running program does not have takes the program's logical time at the commit as its first deadline, as a task registered at the program's start does (SCHED-05), that time being the time of the last cycle that started before the commit, because the program's time advances when a cycle starts (specification 11 §6.7.1), so it first runs in the first cycle after the commit and every interval after that time (owner decision of 19 November 2026; until then it first ran one interval or more after that time). The scan counter restarts at 0, the writes and forces that were queued go with the running program's Live Values and are cleared (specification 11 §6.9.2), the program's event store and metrics are kept, and the variables that did not keep their running values as they were are recorded as `online_change_value` events at the moment of the commit.

**Online change on a chip: the debugger and the installed program.** The variable handles of the running program end with it: the debugger retires them, as below, and the candidate's Live Values are new, so nothing that was queued for the running program reaches the candidate. The change installs the next generation of the running program's lineage, as a computer's does (UPDATE-04, installation generations): a reference or an instance identity taken before the change is refused as stale after it, with `ReferenceLifetime`, and a reference taken after it reads. The candidate's Live Values carry the generation that the change installed, so a force that names an instance by its identity after the change is resolved in it. The commit is at a boundary, where no scan is held, so no hold ends at it; the debugger keeps its breakpoints and its pause, as a computer's `invalidate_schema_observations` does (specification 13, "Hold duration": a configuration change does not release a hold), and it forgets what belonged to the old statements, the call depths, the steps, the thread identities and the last stop, which the next statement supplies again. A chip holds an online change in memory, because its loop writes no flash while a program runs (§5.1): it writes no program store, its reply adds neither `installed` nor `install_error`, `program.active` still reports the installed program, and a stop and a `restart`, or a reset, start the installed program in its place (STATE-08). The commit marks the loop's program as coming from no container, so the next `restart` of the Stopped resource loads the newest committed container, while a `restart` that finds the resource running or faulted restarts the changed program in place, as on a computer.

**UPDATE-01.** Installed module metadata/code shall be immutable per generation under MEM-07. Candidate construction shall happen outside bounded execution and shall not mutate the running generation. Failed validation, preparation, or update-memory admission shall leave the prior installed generation intact; a failed candidate shall never become executable.

**UPDATE-02.** Publication shall occur only at the defined quiescent scheduler boundary, with no in-flight instruction stream continuing in replaced code. Preserve the supported warm-restart/retain behavior and existing output policy. Do not introduce CODESYS-style no-restart migration, mid-scan replacement, or automatic full-state rollback as an incidental refactor. [R19, E18]

**UPDATE-03.** Account for preparation, coherent state/retain snapshot or copying, restart, publication, and output transition separately. Timing and state-transfer costs at the switch shall fit the admitted maintenance/update window or use an explicitly approved pause/STOP workflow. Preserve existing hosted functionality in the compatibility profile while resolving any bounded-profile conflict; do not describe an unbounded switch as a bounded scan.

**UPDATE-04.** PLC handles, debugger/export references, cached lookups, and service bindings shall carry or be validated against the applicable generation/lifetime. A stale reference shall fail explicitly unless a supported, checked rebinding operation intentionally replaces it. Define token wrap/reuse and restart/identity behavior; a repeated counter value shall not let an old handle alias an unrelated generation.

**Installation generations (MEM-07, UPDATE-04).** Every value reference carries the installation generation of the storage it was taken in. Instantiating an application starts its first generation. Each committed warm or cold restart and each committed replacement of the installed application constructs the next generation, on every target. A resource-only reconfiguration (§4.3.1) keeps the storage, the generation and every reference. A refused restart or candidate changes no generation. The generation is a 32-bit counter of one installation that never wraps and is never reused: once it is exhausted, a further restart or replacement is refused with `Overflow` before anything changes, which takes 2^32 − 1 restarts and replacements of one installation. A reference of another generation names no state. A storage read through it returns nothing; a checked read, write or function-block execution refuses it with `ReferenceLifetime` before any change; and no checked write or PLC assignment stores it, so every reference the PLC holds belongs to the installed generation. The warm-restart transfer of a retained reference (§11.3 above) binds it to the new generation, which is the checked rebinding this requirement allows; a copy of the same reference held outside the PLC stays stale. A host binds the references it holds, such as engineering aliases, task function blocks, I/O binding records and protocol client points, to the same declarations again when a restart or replacement commits and before the next cycle. If a declaration of the restarted application no longer resolves, the controller faults (UPDATE-07). A staged request that names an instance by identity carries its generation (§4.3.1). The check is one 32-bit comparison, independent of pointer width.

**UPDATE-05.** Retired module and state storage shall remain valid until all permitted execution, debugging, and export readers release it. Reclamation, last-owner destruction, and deallocation shall not run on a bounded control path. Use an appropriate ownership/pinning or snapshot mechanism; the design does not mandate a lock-free algorithm or a separate process.

**UPDATE-06.** Admission shall cover overlapping installed/candidate/retired generations and checkpoint/export buffers. Bound retained-reader lifetime or retained-generation capacity through explicit policy; a slow debugger shall not cause indefinite memory growth. Reject/defer additional candidates safely when capacity is exhausted rather than reclaim live storage.

**UPDATE-07.** A fault during or after the committed switch shall follow the documented restart/output recovery policy. Preparation rollback does not imply transactional rollback of already mutated application state or physical outputs. The next active identity, retain result, and readiness/fault state shall be observable and tested.

**UPDATE-08.** Qualification shall exercise updates with nested calls completed at the boundary, active debugger/export readers, queued management/I/O work, stale handles, exhausted overlap capacity, invalid candidates, and generation wrap/reuse simulation. Verify output behavior, old-storage lifetime, off-path reclamation, and the preserved restart/retain contract. These tests do not qualify live MCU update support.

Preserve UPDATE-01/02's existing boundary/warm-restart behavior as the hosted code is migrated. The extra bounded generation, reader-capacity, reclamation, and wrap/reuse machinery in UPDATE-03 through UPDATE-08 belongs to M3/M4H, where actual readers and lifetimes are inventoried. Scope A/B needs valid module ownership and no address-as-identity cache; it does not need a speculative multi-generation reclamation service. Use existing ownership where it satisfies the contract and record a reader class as absent when no actual surface can hold it.

### 11.4 Projects, device settings and hardware descriptions

A board is a runtime like trust-runtime on Linux, macOS and Windows (ARCH-11). Three kinds of
settings keep it that way:

| What | Files | Where they live | On Linux, macOS and Windows |
|---|---|---|---|
| What the PLC does | `runtime.toml`, `io.toml`, the program | the project | the same files with the same meaning |
| The device itself | `device.toml` | written onto the device | not used; the operating system holds these settings |
| The chip | `chips/<chip>.toml` | inside truST | not used |

**TARGET-01 — Same project.** A project for a board is the same as for any trust-runtime:
`runtime.toml`, `io.toml` and the program, with the same keys and meaning (specification 11 and the
configuration reference). I/O uses the same `io.toml` drivers; on a chip, the `gpio` driver's `line`
names a pin of the chip, for example `PD12` on the STM32U5A9 or a GPIO number on the ESP32-C6, and
the chip's other I/O (analog, PWM, counters, CAN) are drivers of the same file. A setting that needs
hardware the device lacks is refused when the project is deployed, with the reason (ARCH-13).

**TARGET-02 — Device settings.** A device without an operating system keeps the settings that the
operating system holds on Linux in `device.toml`, stored on the device and not in the project, so
that no password reaches the project: the device name; each network interface (Ethernet, Wi-Fi)
with DHCP or a fixed address; the Wi-Fi network name and password; Bluetooth; and the time server.
It also holds the few wiring values of the device that are not pins and that the firmware cannot
detect itself: the firmware measures the crystal frequency against the chip's internal clock and
identifies the Ethernet PHY over its management interface, and `device.toml` names them only when
detection is not possible. Pins are named in `io.toml`, as on Linux. It is written over the control
connection, the first time over USB, from `trust-runtime` and from the hardware canvas, with the
access rights of the control connection. Runtimes on Linux, macOS
and Windows use it only for the keys whose signatures they trust (specification 44 §5.11), in
truST's configuration folder of the user that runs them; the operating system holds their other
settings.

The file. `device.toml` has the sections `[device]` (`name`, a DNS label of 1 to 32 letters,
digits and hyphens, neither first nor last a hyphen), `[network.wifi]` (`ssid` of 1 to 32 bytes;
`password`, empty for an open network, a WPA2 passphrase of 8 to 63 printable ASCII characters or
a 64-digit pre-shared key; `address`, `dhcp`, the default, or a fixed IPv4 address with its prefix
length, `192.168.1.50/24`, with `gateway` and at most two `dns` servers, which are refused with
DHCP; `country`, the ISO 3166-1 alpha-2 code whose radio rules apply, without which the chip keeps
to the channels and power allowed everywhere), `[network.ethernet]` (`address`, `gateway`, `dns` as for Wi-Fi),
`[control]` (`token`, the control token, 16 to 128 printable ASCII characters without spaces, which
every control request must then carry and which grants Admin, as a computer's
`runtime.control.auth_token` does, specification 11 §6.9.6; `port`, the TCP port of the control
connection over the network, 9901 by default, ARCH-12), `[bluetooth]`
(`enabled`), `[time]` (`server`, a host name or an IPv4 address, TARGET-06), `[signing]`
(`trusted_keys`, at most 8 keys, each 64 hexadecimal digits, a signer's Ed25519 public key, or 128,
the signer's Ed25519 public key followed by its SLH-DSA-SHA2-128s public key, specification 44 §5.11) and
`[hardware]` (`crystal_hz`, `ethernet_phy`). Every section and key may be left out, except `ssid`
in a `[network.wifi]` that is given, which names the network; an unknown one
is refused. A key the chip has no hardware for is refused with the reason, for example
`network.ethernet: the ESP32-C6 has no Ethernet` (ARCH-13), and so is a crystal outside the chip
file's range.

On a chip. A chip keeps the file in the two sectors of its chip file's `device_a` and `device_b`
(the ESP32-C6: 0xD000 and 0xE000, D.2), each one erase unit, as a record of the magic `TRSTDS01`,
a sequence, the length and CRC-32 of the text, and the settings as JSON. The newer of two whole
records holds the settings; a write goes into the sector that does not hold the newest record,
with the next sequence, and is read back, so a write that power ends leaves the settings before it.
A whole record that the chip's firmware cannot read, such as one that a later firmware stored with
a setting this one does not know, still holds the settings: the chip does not take the older
record, whose control token or trusted keys its owner may have replaced since. It starts as a chip
without device settings, so with no network, except in two ways. It keeps the record's control
token, which it reads from the record's JSON alone, and a request on every link, USB among them,
must carry it (specification 11 §6.9.6), so that a record the chip cannot read never lowers the
access its owner set. And it admits no program (specification 44 §5.11). It answers `device.get`
with `the stored settings of sequence <n> cannot be read: <reason>`. The reason names a setting
that the firmware does not know, misses or finds twice, says why the text is no JSON, or says
where a value of another form is; it never quotes a value, since a value may be a password or a
token. `device.set` over USB stores settings it reads, into the other sector with the next
sequence, or the firmware that stored the record reads it again. A sector of the settings that the
flash cannot read may hold the newest record, so the chip takes it as a record it cannot read
(`the flash cannot read sector <n> of the device settings`), with the control token of the record
it reads, and `device.set` writes that sector. A record that the chip reads with a trusted key that
it cannot read, such as a later firmware's key form, gives it its other settings, and it admits no
program, naming the key (specification 44 §5.11).

Every firmware keeps the magic `TRSTDS01` and the record one JSON object, so that an earlier
firmware finds the newest record: a later firmware adds a setting as a new field and keeps
`control.token` a text.
`device.get` (Engineer) reports the stored settings with their sequence, the Wi-Fi password
replaced by `password_set` and the control token by `token_set`; neither leaves the chip. `device.set {settings}` (Admin)
checks the settings and stores them while the resource is Stopped, because the erase of a sector
masks the interrupts (D.2); they apply at the chip's next boot. `device.reset` (Admin) resets the
chip once its reply is sent, while the resource is Stopped and, while a client holds the deployment
hold, only when its `hold` member names it (§11.2), and the chip boots with its stored settings,
its program started as at any reset (STATE-08). The boot reads the settings before the
network and the program start. A computer answers the three requests with `unsupported request`
(specification 11, the device settings contract). The tools: `trust-runtime ctl device-get`,
`ctl device-set <device.toml>` and `ctl device-reset`, over any endpoint, the first time over USB.

**TARGET-03 — Chip descriptions.** truST describes each supported chip in `chips/<chip>.toml`:
processor and instruction set, flash and RAM sizes and layout, clock limits, its interfaces, and the
runtime components its firmware holds (ARCH-14).
truST builds one firmware per chip from it; there is no firmware, and no file, per board. Any board
with a supported chip and at least the flash the chip file's layout places (8 MB for the ESP32-C6)
runs that firmware: its pins are named in `io.toml` and its other wiring is detected or named in
`device.toml` (TARGET-02). A chip of a supported family needs only its chip
file. A new chip family
needs a platform adapter, written once: the drivers for its timer, watchdog, flash, pins, USB and
network links. Everything above the adapter is shared (ARCH-11). Appendix H defines the file.

**TARGET-04 — Installing truST on a device.** `trust-runtime` and the hardware canvas install the
truST firmware on a supported chip, over the chip's own USB boot loader or a debug probe, and
update it later over the control connection. After that, a project is deployed to the board as to
any trust-runtime. A chip on USB is found by the USB source of the one search of specification 11:
a passive listing that reads USB descriptors and never resets or writes a board (owner, 15 October
2026). A chip that already runs truST is listed as a truST runtime, reachable over USB and, when it
has a network, found on the network like any runtime (ARCH-12).

The first install. `trust-runtime firmware install --chip <chip> [--port <port>] <folder>` writes
the release's firmware folder of the chip (`bootloader.bin`, `partitions.bin`, `firmware.bin`)
through the chip's own boot loader, each file where the chip file's layout places it: on the
ESP32-C6 through its ROM's download mode over USB-Serial/JTAG (the library of espflash), the boot
loader at 0x0, the partition table at 0x8000 and the firmware into the first firmware slot at
0x10000, and it erases the boot loader's selection (`firmware_select`) so that the chip boots that
slot. The port is the one USB serial port with the chip file's `usb_bootloader` identity unless
`--port` names it; none or two such ports are refused with the ports named. A file that does not
begin with its magic (0xE9 for an ESP image, 0xAA 0x50 for a partition table) is refused before
anything is written. The program store, the checkpoints and the device settings are not written,
so a chip keeps its program, its retained values and its settings across an install. With
`--reset-settings` the install also erases the two sectors of the device settings (`device_a` and
`device_b`) and those of the pairings (`pairing_a` and `pairing_b`, where the chip file names them;
specification 11 §6.9.6), so the chip boots without a control token, without pairing tokens and
without a network, and its USB link is Admin again: the way back to a chip whose control token is
lost. It needs the chip on USB, as the
first install does; whoever holds the chip can read its flash as well, since the chips have no
read-out protection (TARGET-10), so it opens nothing a thief could not.

Updates over the control connection (the owner, 25 October 2026, "do whats professional, compare to
twin at and codesys": two firmware slots with a rollback, as ESP-IDF and the update of an embedded
CODESYS or TwinCAT device keep the running firmware until the new one has started). A chip keeps two
firmware slots and a boot loader that rolls back (on the ESP32-C6 ESP-IDF v5.5.1's boot loader built
with application rollback, `ota_0` and `ota_1` and the selection `otadata`). While its resource is
Stopped, `transfer.begin {"for": "firmware"}` opens an upload that the chip writes into the slot it
does not run from as the parts arrive, in the steps of an upload written into the program store
(§5.1), keeping the image's first 60 bytes in the session, so that the slot holds no bootable image
until the commit; a running resource refuses it as `resource_not_running`, because no flash is
erased while a program runs (Appendix D.2). `firmware.install {transfer}` (Admin, specification 11)
then has the chip check the image where it lies: on the ESP32-C6 the ESP image magic, chip id 13,
every segment inside the upload, the checksum, the appended SHA-256, no byte after the image, and
the application descriptor of truST's firmware (`trust-esp32c6`), whose version the reply reports.
The commit programs the kept bytes and reads them back, one step per pass, and selects the slot for
the next boot in the state `New`, in the selection entry that the running firmware does not use, so
the running firmware stays selectable. The reply is `{"status":"installed","version":"<version>",
"slot":"a"|"b","restarting":true}`; the loop answers no further request, and once the link has sent
the reply and 100 ms have passed the chip resets into the new firmware. The boot loader boots it
once on trial (`PendingVerify`). The new firmware confirms itself (`Valid`) when its boot is done:
the loop built, the program loaded and started or refused with its reason. A firmware that panics
or hangs before that is reset by the watchdog, and the boot loader then marks it `Aborted` and boots
the firmware before it, which reports the version it rolled back. `capabilities` reports a chip's
`firmware`: `{"slot", "version", "confirmed", "rolled_back"}` (specification 11); a computer reports
`null`, because its truST is updated by installing truST on it (TARGET-11), and refuses `transfer.begin {"for":
"firmware"}` and `firmware.install` with `unsupported request`. `trust-runtime ctl firmware <image>`
(specification 11 §6.8.1) runs the update: it reads `capabilities` and `status` first and refuses a
runtime without firmware slots and one whose program is not stopped before anything is uploaded,
uploads the image, installs it, connects again until the restarted chip answers `capabilities`, and
succeeds when the chip runs the installed version from the installed slot, confirmed; a chip that
rolled the update back fails the command with both versions. The program, its retained values and
the settings stay as they are, and the boot starts the installed program as at any reset
(STATE-08). The STM32U5A9's update uses its two flash banks with the bank swap, its first install
the ROM's DFU over USB; both are open until the board is on the bench (checklist N7).

**TARGET-05 — Versions.** The same version rules apply to every runtime: the tools read the
runtime's version over the control connection and, when the versions do not match, say which
update is needed. A runtime reports its truST version in `status.version`. The tools and the
runtimes of one truST release belong together, so when they differ the older of the two is to be
updated to the newer. Versions compare as release versions, `major.minor.patch`, a pre-release
(`-rc.1`) before the release it names, build metadata (`+...`) ignored (Semantic Versioning 2.0.0
§11); a version that does not read as one is updated to the tools' release. `trust-runtime ctl`
and the tools that open a device's link (`trust-dev test --device`, `trust-runtime conformance
--device`) write the update to their error output and then carry out the request, for example
`warning: the runtime runs truST 0.30.9 and these tools are truST 0.31.0: update the runtime to
truST 0.31.0`, or `...: update these tools to truST 0.31.1` for a newer runtime. The Devices panel
names the update in the runtime's inspector and offers `Update truST` only to a runtime that is to
be updated, never an older truST to a newer runtime (specification 25).

**TARGET-06 — Time.** Date and time functions use the device clock. A device without a battery-held
clock takes its time from a time source: the time server of `device.toml` when it has a network,
and the computer at the other end of its control connection, whose tools give it their own clock
with `clock.set` each time they open the connection (specification 11, the runtime clock
contract; the owner, 25 October 2026, "add a time source"). The time server is asked with SNTP
version 4 (RFC 4330) once the chip has an address, then every hour, and after a failure again
after a minute; a server named by a host name is looked up first at the name servers of the address
in use, DHCP's or the settings'. A reply is taken only from the server asked, when it answers the
request (its originate time is the request's transmit time) and its clock is synchronized (stratum 1
to 15, leap indicator not 3); a kiss-o'-death is not taken. The clock is set to the server's time
when the reply arrived, the round trip halved (RFC 4330 §5), as `clock.set` sets it, and `clock.set`
still sets it between two requests. `capabilities` reports the server, the clock's offset that the
last request corrected and why a request took no time (specification 11). It reports the time as
not set until a source sets it. Until then its clock counts from `DT#1970-01-01-00:00:00` at power-up, as a
computer's clock that nobody set does, and `CURRENT_DT` reads that: a program keeps running and
sees a date in 1970, as a PLC whose clock lost its backup does. A reply or event value that
carries the wall-clock time, such as the `time_ns` of a `feature_disabled` event, is `null` while
the time is not set, never an invented 0; trust-runtime on Linux, macOS and Windows always has the
time, so its replies stay as they are, and its operating system holds its clock, so it refuses
`clock.set`. A
device reports no `audit_dropped`: trust-runtime reports it when its audit logger thread has ended
and the channel to it refuses a record, and a device has no such thread or channel, since its
control loop hands each audit record to the platform's audit store in the pass that serves the
request.

**TARGET-07 — Diagnostics.** The same fault log, events and log levels as trust-runtime
(`[runtime.log]`), read over the control connection. `config.get` and `config.set` answer the log
level and the other settings every runtime has, from the installed program's deployment record as
`config.set` changed them; a chip runs none of a computer's own services and has none of their keys
(specification 11, the runtime configuration contract). A chip has no log output beside its event
store, which keeps every event whatever the level, as trust-runtime's store does.

**TARGET-08 — Outputs on a fault.** As on Linux: `io.toml` `[[io.safe_state]]` gives each
output's safe value, and `runtime.toml` `[runtime.fault]` and `[runtime.watchdog]` choose `halt`,
`safe_halt` or `restart`. A disconnected computer changes nothing; the runtime keeps running
(ARCH-07). An output's safe value is its `[[io.safe_state]]` entry when that is a Boolean, and
false, a de-energized output, otherwise. A chip's terminal fault path, a panic that ends the boot
(STATE-05), drives each configured output to that safe value, with the line's `invert`, before it
resets, as the stop and the fault paths do; it touches no pin that is not a configured output.
A program that a reset ended stays faulted after the boot, as trust-runtime's resource stays
faulted after a scan that did not return or that panicked (specification 11, hosted hang
supervision). The boot starts the program and, before its first scan, reads the reset (specification
11, `last_reset`). The hardware watchdog (TIME-04) resets the chip when a pass of the loop does not
return, whether or not `[runtime.watchdog]` is enabled; after its reset the resource faults with
`WatchdogTimeout` when `runtime.watchdog.hang_action` is `fault`, the default, and the safe outputs
follow the watchdog's action as after an overrun (`halt` and `safe_halt` drive them, `restart` does
not, and does not restart the program); with `abort` the program runs, as trust-runtime's service
manager starts its process again. After a panic the resource faults with `ResourcePanic` and the
record's location; a panic of an allocation that found no room records `no heap for <bytes> B,
<free> free` instead, the request and the heap's free bytes, since the allocator's location says
nothing of the program. The safe outputs follow `[runtime.fault]` as after a scan's panic on
trust-runtime (`safe_halt` drives them); a panic is never restarted automatically, under `restart`
either. The fault is logged at the program's time zero, `status` reports it, and a `restart` starts
the program. A power-on, a host reset and a requested restart end no program, so the program runs.
A boot that a reset ended while it loaded the installed program does not load it again: the boot
marks its load where a panic or watchdog reset keeps the mark and a power-on clears it, and the
next boot that finds the mark leaves the program unloaded, the resource faulted as the reset leaves
a program (`ResourcePanic` with the panic's location, or `WatchdogTimeout`), logged and reported by
`status`, with no output driven, since no program drove one; a `restart` loads the program again. A program whose load panics, for
example one whose memory the chip lacks, would otherwise reset the chip at every boot. A load that a
`restart` or an install starts is caught at the boot after its reset, whose own load is marked.

**TARGET-09 — Releases.** Each truST release includes the firmware for every supported chip, built
from the same version as trust-runtime, with SHA-256 sums (owner, 16 October 2026:
"the whole point was to release builds for stm32 and esp32").

**TARGET-10 — No read-out protection.** The owner wants to see the code on a device: "we dont
want read out protection, i want to be able to see the code" (16 October 2026). truST does not
enable read-out protection, flash encryption or secure boot on any chip; a debug probe can read the
firmware and the installed program.

**TARGET-11 — Installing truST on a computer.** `trust-runtime computer install` and the hardware
canvas install truST's runtime on a Linux computer over SSH, and later update and remove it, so that a
computer is set up the way a chip is (TARGET-04), from the tools and without a terminal (owner,
16 December 2026: "Shall we not fix the installation over ssh thru vscode?"). The computers source of
the one search finds the computer (specification 11, "Computers"); an address is typed only for a
computer that the search does not find. Rust performs every step; the panel starts it and shows each
step's progress and result (specification 25 §5.12).

- **Computers.** Linux with systemd and an SSH server, on x86-64 (`linux-x64`), 64-bit ARM
  (`linux-arm64`) or 32-bit ARMv7 with the 32 double-precision registers of VFPv3-D32 (`linux-armhf`,
  COMPAT-02), with glibc 2.28 or newer (specification 24). Before it writes anything, the install
  reads the computer's architecture (`uname -m`) and the width of its programs (`getconf LONG_BIT`),
  `/etc/os-release`, its glibc version, `/proc/cpuinfo` on ARMv7 (`vfpd32`), whether systemd runs,
  and the free space under `/opt`, under `/var` and in the signing-in user's home folder, where the
  package arrives. `x86_64` takes `linux-x64` and `aarch64` `linux-arm64`; a 64-bit ARM kernel that
  runs 32-bit programs, as Raspberry Pi OS's 32-bit edition does, takes `linux-armhf`, since every
  64-bit ARM CPU has the 32 registers of VFPv3-D32, and so does `armv8l`; `armv7l` takes
  `linux-armhf` when its CPU features name `vfpd32`. The install refuses a computer outside these
  with the first of these reasons that applies:
  - `this computer's CPU is <architecture>; truST runs on x86-64, 64-bit ARM and 32-bit ARMv7`, with
    the architecture as `uname -m` prints it, or `x86_64 with 32-bit programs`;
  - `this computer's CPU has 16 double-precision registers; truST's ARMv7 runtime needs the 32 of
    VFPv3-D32`;
  - `this computer has no glibc; truST needs glibc 2.28 or newer`, or `this computer has glibc
    <version>; truST needs 2.28 or newer`;
  - `this computer does not run systemd; truST's service needs it`;
  - `this computer has <free> MiB free under <folder>; truST needs <needed> MiB there`, with 256 MiB
    under `/opt`, 64 MiB under `/var` and 128 MiB under the home folder, which the reason names by its
    path; the free space is rounded down, and a folder that does not exist yet is measured at its
    nearest existing parent.

  A Windows or macOS computer is installed with the release's own installer.
- **Signing in.** SSH with a user name and a password, or with a key that the computer already
  accepts: truST's own key (below), a key of the user's SSH agent on Linux and macOS, or a key file
  that `--key` names. At the first connection the tools show the computer's host-key fingerprint as
  `ssh` prints it, `SHA256:` and the unpadded base64 of the SHA-256 of the key, and the user confirms
  it; truST keeps the confirmed key in its own known-hosts file, `ssh/known_hosts` in truST's data
  folder (specification 44 §4.6), in OpenSSH's format. A later connection whose key differs is
  refused, never accepted silently: `<computer>'s host key is <fingerprint>, not <known fingerprint>
  as truST knows it; check the computer, and if it was set up anew, remove its line from
  <known-hosts file>`. After a sign-in with the password, the install adds truST's key to that user's
  `~/.ssh/authorized_keys` with the comment `truST <name of this computer>`, so that an update and a
  removal sign in without the password; `sudo` still asks for it where the user's `sudo` needs one
  (Root rights; 17 December 2026, checklist G769). An update signed in with the password adds the
  key the same way. truST's key is an Ed25519 key, `ssh/id_ed25519` in truST's data folder,
  made at its first use and readable by its user alone. The password serves the sign-in and `sudo`
  during this one operation; it is never stored, never written to a log or a file, never put on a
  command line, and never sent anywhere else. A host key that the user does not confirm ends the
  operation with `the host key of <computer> was not confirmed, so truST did not sign in`; a password
  that is not given ends it with `no password was given for <user> on <computer>`, and one that the
  computer refuses with `<computer> refused the password of <user>`. The tools' SSH client checks
  the computer's Ed25519 host key, the one that OpenSSH makes by default, and signs in with Ed25519
  keys; a key file or an agent key of another type is passed over, so that the password is asked
  for. A computer that does not answer within 10 seconds is refused with `<computer> does not
  answer on port <port>`, and a command on the computer that has not ended after 10 minutes ends
  its step with `<computer> did not finish <command> within 10 minutes` (17 December 2026, G747b).
- **Root rights.** The software, the service user and the service need root: the install uses
  `sudo`, with the same password where `sudo` asks for one, or the root account when the user signs in
  as root. A user whom `sudo` refuses, or a computer without `sudo`, is refused with `sudo on <computer> refused <user>; sign in as a
  user who may use sudo, or as root`.
- **What is installed.** The runtime package of the tools' own release (TARGET-05),
  `trust-runtime-<platform>.tar.gz`, downloaded from that release into `packages/v<version>/` of
  truST's data folder, or taken from a file that `--from` names, for a computer or a tools' computer
  without the internet; the release's `SHA256SUMS` then lies beside that file. Its SHA-256 sum is
  checked against the release's `SHA256SUMS` before it is sent and again on the computer after it
  arrived; a sum that differs stops the install before anything is unpacked, with `<package> has the
  SHA-256 <sum>; the release lists <sum>`. A release whose `SHA256SUMS` lists no package for the
  computer's platform stops it with `the release v<version> lists no <package>`, and a file of
  `--from` that is the package of another platform with `<computer> needs <package>, not <file>`. The
  package is unpacked into `/opt/trust/releases/<version>/`, and `/usr/local/bin/trust-runtime` is a
  link to its `trust-runtime`. A release belongs to root, whoever packed the package: the install
  makes `/opt/trust` and `/opt/trust/releases` root's, with mode `0755`, also where they were made by
  hand, and unpacks the package with `umask 022` and without the owners and modes that the archive
  holds (`tar --no-same-owner --no-same-permissions`), so that no other user can change the runtime
  that the services run (17 December 2026, checklist G767: the release workflow packs the package
  as its runner's user, whose number another user can have on the computer). Before the release is
  put in place there, its `trust-runtime --version` must print `trust-runtime <version>`, the tools'
  release, or the install stops with `<package> holds <what it printed>, not trust-runtime
  <version>`. A computer whose `/usr/local/bin/trust-runtime` is
  anything but the link to a release in `/opt/trust/releases`, such as a `trust-runtime` installed by
  hand (`docs/public/operate/install-on-target.md`) or a link to another place, is refused at the check,
  before anything is written, by the install and by the update, with `<computer> has a trust-runtime
  that these tools did not install (/usr/local/bin/trust-runtime); stop its service and remove it, then
  try again`: a link put over it would make that runtime's own service run another release at its next
  start, unasked, as rustup refuses to install over a Rust that it did not install. The removal leaves
  such a file alone (17 December 2026, checklist G766; owner, 16 December 2026, on installing truST on a
  computer: "Do whats most professional and best for the user"). No compiler is installed: the tools build a program for the computer's CPU
  (`trust-runtime build --target`, specification 44 §4.4) and deploy it, as CODESYS and TwinCAT build
  on the engineering computer. The toolchain bundle can still be installed on a computer by hand
  (specification 44 §4.6).
- **The service.** A system user `trust`, without a login shell or a password, owns the runtimes'
  data. Each runtime is one instance of the unit `trust-runtime@<runtime>.service`, which runs
  `trust-runtime run --project /var/opt/trust/<runtime> --restart warm` as `trust`, starts at boot and
  is started again when it stops. Several runtimes on one computer are several instances (ARCH-15).
  A runtime's name, `--name`, is 1 to 32 ASCII letters, digits and underscores beginning with a letter,
  `plc` when none is given; it names the instance, the project folder and the resource, until the first
  program downloaded to it gives the resource the project's name (§11.2, "A computer takes the project's
  configuration"). A name that a
  runtime of the computer has is refused with `a runtime named <name> is installed on <computer>;
  choose another name, or update truST there`. A further runtime runs the computer's release, so a
  computer that has another release than the tools' refuses it with `<computer> runs truST <its
  version>, and these tools install <version>; update truST on <computer> first`. The unit
  grants what truST's I/O drivers need and no more: real-time priority and locked memory
  (`CAP_SYS_NICE`, `CAP_IPC_LOCK`), raw Ethernet for EtherCAT (`CAP_NET_RAW`) and server ports below
  1024, such as Modbus TCP's 502 (`CAP_NET_BIND_SERVICE`); `trust` joins the groups of the computer's
  serial ports and GPIO lines (`dialout`, `gpio`) where they exist. The project folder, its
  `.trust-runtime/` and its retained values belong to `trust`, readable by the group `trust`, so a user
  of the computer in that group may use `trust-runtime ctl` on the runtime.
- **Reaching the runtime.** The install writes the runtime's first project: an `io.toml` with the
  `loopback` driver, as `trust-runtime new` writes it, and a `runtime.toml` with the runtime's name; a
  control endpoint on the network, `tls://0.0.0.0:9901`, the port of a chip's control connection on the
  network (TARGET-02), for the computer's first runtime, and the lowest port above it that no runtime
  of the computer names for each further one; its web interface (specification 11, `[runtime.web]`) at
  `0.0.0.0:8080`, the default, for the computer's first runtime, and at the lowest port above 8080 that
  no runtime of the computer names in its `[runtime.web] listen` for each further one, a runtime that
  names none counting as 8080, so that two runtimes never take one port and the second one starts (16
  December 2026, review of #1243). Both listen on every IPv4 address of the computer, `0.0.0.0`, or, when
  the tools name the computer by an IPv6 address, on every IPv6 address, `tls://[::]:9901` and
  `[::]:8080`, so that the runtime answers at the address that the tools installed it at and reach it
  at (17 December 2026, review of #1247: a runtime installed at an IPv6 address listened on IPv4
  alone, and the install failed after it had enabled the service). The project also holds the certificate that `trust-runtime tls generate` makes on the computer for its
  addresses (specification 11 §6.8.0b; `[runtime.tls] mode = "self-managed"`); a control token, which
  grants Admin, made by the tools from their secure random source as a pairing token is, 32 bytes in
  unpadded URL-safe base64 (specification 11 §6.9.6); and discovery announced (`[runtime.discovery]
  enabled = true`, `advertise = true`). Its other settings are those that `trust-runtime new` writes,
  which the runtime's loader needs in every `runtime.toml`: the log at `info`, retained values in
  `retain.bin`, saved every second, the watchdog off and the fault policy `halt` (17 December 2026).
  The runtime runs without a program until the tools deploy
  one, as a chip does (§9, §11.2). The install hands the certificate's SHA-256 sum and the token to the
  tools: the panel keeps the token in VS Code's secret storage (specification 25 §5.2) and trusts that
  certificate for that runtime alone, so the first connection has no certificate warning. The install
  changes no firewall; a port that does not answer is reported as `<computer> does not answer on port
  <port>; a firewall on it may block the port`.
- **Ready.** The install starts the service and waits at most 30 seconds until the runtime answers
  `status` over its network endpoint with the token, then reports the runtime's version and its
  control endpoint, and the tools add the runtime to the fleet. A service that does not start is
  reported with the last 20 lines of its journal: `the runtime <name> did not start on <computer>; its
  journal ends:` and the lines. A runtime that answers `status` on the computer, asked as the user
  `trust` through its endpoint file, but not over the network, is reported as not answering on its
  port (above).
- **Update** (TARGET-05). A computer that runs the tools' release already is left as it is, and the
  update ends with `updated` and that version: no runtime is stopped. Otherwise the tools' release is
  unpacked into its own folder beside the running one.
  The install stops the service of each runtime that runs, points `/usr/local/bin/trust-runtime` at
  the new release, starts those services again, and waits at most 30 seconds until each of those
  runtimes answers `status` on the computer, asked as the user `trust` through its project's endpoint file (specification 11 §6.8.0a);
  a service started after the switch runs the new release. When a runtime does not answer, the install
  points back to the previous release, starts the services again and fails with both versions and the
  runtime's journal, `the runtime <name> did not answer on truST <new version>, so <computer> runs truST
  <previous version> again; its journal ends:` and the lines, the computer's counterpart of a chip's
  two firmware slots (TARGET-04). A switch that fails, such as a service that `systemctl` does not
  start, goes back the same way and fails with `switch ended with status <status> on <computer>: <its
  error output>; <computer> runs truST <previous version> again`, so that an update never leaves the
  runtimes stopped on the new release (16 December 2026, review of #1243); when the way back fails too,
  the failure names both. The newest release and the one before it are kept. The
  projects and their retained values stay as they are. Each release has a program library of its
  own (specification 44 §10.2), so a program built with an earlier release does not run on the new
  one: its runtime starts without it and waits Stopped with `no installed program: <reason>`, the
  library check's refusal (STATE-08), until the project, built with the new release, is installed
  again, which a `warm` restart then starts with the retained values, as an updated CODESYS or
  TwinCAT runtime waits for its application to be downloaded again. Such a runtime answers `status`,
  so the update does not go back for it (17 December 2026, checklist G768). The end of an update that
  switched the release says so: `<computer> runs truST <version>, updated from <previous version>.
  Build each project with truST <version> and download it again: until then its runtime waits in
  Stopped and keeps its retained values.`; one that found the tools' release changed nothing and
  ends with `<computer> runs truST <version> already.`
- **Removal.** `Remove truST` stops and disables every runtime instance and removes the unit, the
  releases and the link. The projects under `/var/opt/trust/`, their retained values and the user
  `trust` stay, unless the user chooses `Remove truST and its projects` (`--delete-projects`), which
  removes them too (specification 25 §5.2).
- **Command line.** `trust-runtime computer install --ssh <user>@<computer>[:<port>] [--name
  <runtime>] [--from <package>] [--key <file>]` installs a runtime, `computer update --ssh
  <user>@<computer>[:<port>] [--from <package>] [--key <file>]` updates truST on the computer, and
  `computer remove --ssh <user>@<computer>[:<port>] [--key <file>] [--delete-projects]` removes it.
  Each prints every step on its error output, and asks on its terminal for the confirmation of a new
  host key and, when no key works or `sudo` needs it, for the password, which it does not echo; when
  its input is not a terminal it asks nothing, so the host key is not confirmed and no password is
  given. An install ends with the runtime's endpoint, its certificate's SHA-256 sum and its token on
  the output. The command shows the token once and keeps it nowhere; it records the endpoint with
  the sum in truST's known runtimes (specification 11, 6.8.0b), so that `trust-runtime ctl --endpoint
  <endpoint>` trusts that certificate without `--cert-sha256`, and a removal deletes the lines of the
  computer's runtimes there. A known runtimes file that cannot be written changes nothing of the
  operation, and the command says so, with the sum to give `ctl`. A command that failed ends with
  its reason and the exit status 1 (17 December 2026, G747c). With `--json` each step is one JSON
  line on the output and each answer one JSON line on the input, for the panel:
  - a step, `{"step":<step>,"state":"started"|"done"}`, with the steps `connect`, `sign_in`, `check`,
    `package`, `send`, `install`, `service` and `ready` of an install or an update, and `connect`,
    `sign_in` and `remove` of a removal; `package` and `send` also report
    `{"step":<step>,"bytes":<bytes>,"total":<bytes or null>}`;
  - a question, `{"ask":"host_key","computer":<computer>,"fingerprint":<fingerprint>}`, answered with
    `{"host_key":true}` or `{"host_key":false}`, and `{"ask":"password","user":<user>,
    "computer":<computer>}`, answered with `{"password":<password>}`; an input that ends, or an answer
    of another shape, is a refusal;
  - the end, `{"result":"installed","runtime":<name>,"endpoint":<endpoint>,"cert_sha256":<sum>,
    "token":<token>,"version":<version>}`, `{"result":"updated","version":<version>}`,
    `{"result":"removed"}` or `{"result":"failed","step":<step>,"error":<reason>}`.

  A line that a person reads also carries `text`, the words that the terminal shows for it, so that
  the panel shows them as they are: a step that starts (`Connecting to 192.168.7.2 on port 22`), a
  question (the host key's words with its fingerprint, `Password of debian on 192.168.7.2`), and the
  end of an install, an update or a removal (`The runtime plc runs truST 0.46.0 on 192.168.7.2.`),
  which leaves out the endpoint, the sum and the token that the line's own fields hold. A failure's
  words are its `error` (17 December 2026, G758).
- **What it never does.** It changes no other service, package, firewall or network setting of the
  computer, and leaves no password on either computer. What it sends lies in `.trust-install/` of the
  signing-in user's home folder, readable by that user alone, and is removed at the end of the
  operation, whether it succeeded or failed. A command on the computer that fails otherwise ends its
  step with `<command> ended with status <status> on <computer>: <its error output>`.

## 12. Compatibility and numeric behavior

**COMPAT-01.** Extracted instruction semantics shall be behavior-preserving. A smaller MCU shall not silently narrow DINT/LINT, reinterpret signedness, change array bounds, remove reference checks, or change string truncation behavior.

**COMPAT-02.** Each hosted runtime or firmware shall expose a descriptor covering the program formats it runs; semantic/library, scheduling/I/O, and numeric contracts; admitted imports; type features; resource maxima; physical clock resolution; required output evidence; timing-evidence classification; and deployment/update capabilities. The installed application identity and applicable qualification record shall be queryable.

**COMPAT-03.** OOP method/interface calls, function-block state, and applicable standard-library functions shall be included in parity testing, not only arithmetic and a blinking LED.

**COMPAT-04.** Exact comparison tests shall cover integer/Boolean operations, defined byte encodings, stable faults, scheduler decisions, and observable state/output traces where matching initial state, logical input/time traces, imports, and numeric/environmental contracts require equality. An exact whole-trace claim includes all upstream numerical decisions; Boolean output bytes alone do not make a trace independent of floating-point differences. Physical timing observations remain separate platform evidence.

**COMPAT-05.** Floating-point behavior shall use the explicit contract in Section 12.1. Sharing Rust source shall not imply arbitrary bit identity for all CPUs, functions, NaN payloads, or hardware modes. Freeze intended semantics, ordinary and exceptional cases, and permitted function-specific tolerances. A tolerance-qualified result shall not imply bit-identical output traces; changes to the observable contract require explicit approval.

**COMPAT-06.** Cross-platform tests shall execute saved STBC under identical initial state and logical input/time traces on each claimed Linux, Windows, macOS, and MCU configuration for the common supported contract. Record strict versus tolerance-qualified expectations before comparison, including resulting control decisions. Host-only features require additional native regressions; neither removing them nor silently skipping cases establishes parity.

Hardware timing, electrical behavior, available memory, and protocol support remain target-specific. Semantic portability is not a guarantee of identical scan duration or identical physical pin behavior.

### 12.1 Numeric contracts and observable control decisions

**NUM-01.** The numeric contract shall specify relevant ordinary/exceptional behavior, including rounding/conversions, NaNs and any observable payload policy, signed zero, subnormal handling, floating-point hardware modes, and library/import versions. Existing intended IEC behavior remains the migration reference. An unsupported required numeric mode shall fail admission, not silently select host defaults. Canonicalization or an alternative implementation that changes existing observable behavior requires a compatibility decision. [E14, E15]

The initial qualification record has the following closed set of premises. Missing evidence leaves the affected claim unqualified; additions require a contract revision rather than an open-ended demand for unspecified proof.

| Premise | Required record/evidence |
|---|---|
| Inputs and operation semantics | Operand types and bit patterns, promotion/narrowing points, operation/evaluation order, exact versus tolerance-qualified domain, selected function/import, and fault behavior. |
| Compiler/code generation | Exact rustc/LLVM, target/CPU features, optimization/LTO and flags. No fast-math/algebraic reassociation or implicit FMA contraction of separately specified arithmetic; inspect representative generated kernels. Explicit fused operations used by a pinned math algorithm remain explicit and are qualified as fused. |
| Floating environment | Round-to-nearest ties-to-even; gradual underflow. Verify F401 FPSCR flush-to-zero is off and the corresponding hosted FTZ/DAZ controls are off where applicable. Record startup configuration and prevent callbacks/FFI from changing the admitted environment. |
| Math library | libm 0.2.16, resolved features and architecture-selected implementation; no nightly intrinsic/float features. Record actual feature unification for each graph, not just one manifest declaration. |
| Software arithmetic helpers | compiler_builtins/soft-float source version or commit and the target rustlib artifact hash tied to the exact Rust distribution. These sysroot helpers are not assumed to be pinned by the application Cargo.lock. |
| Observable results | Signed-zero, subnormal, NaN/non-finite/fault policy; per-operation accuracy reference/criterion and threshold/control outcomes. Run the saved ordinary, exceptional and boundary corpus on each claimed tuple. |

These premises bound the evidence task; they are not a substitute for an operation-specific result guarantee or numerical qualification, and passing a finite corpus is not an exhaustive proof for every input. Deterministic stateless behavior is claimed within the qualified domain/contract. Rust's unspecified-precision functions do not acquire a universal per-build bit-identity guarantee merely by being stateless. [E59, E63]

IEC 61131-3:2013 §6.6.2.5.8 requires the implementation to express numerical accuracy through implementation-specific dependencies and identifies range overflow/division by zero as errors. Table 28 covers numerical functions; Table 29 covers arithmetic functions including exponentiation. The standard does not prescribe a universal ULP tolerance. Document the chosen accuracy dependencies here; no IEC deviation is created merely by selecting a math library or platform profile. [E62]

**NUM-02.** Strict trace-equivalence claims shall require matching numeric and environmental contracts. Use common deterministic implementations, defined canonicalization, or another verified mechanism where the required observable behavior demands exactness. This does not require identical internal memory layouts or identical physical scan duration.

**NUM-03.** A tolerance-qualified contract shall state the function/operation, valid input domain, error criterion, exceptional cases, and permitted observable outcomes. Tests shall separately verify numeric error and the resulting Boolean decisions, alarms, and state transitions near thresholds. An unspecified numeric tolerance shall not excuse an arbitrary output mismatch or missed fault.

**NUM-04.** Expected traces shall label which observations require exact identity and which, if any, admit documented alternatives. Where the application requires an exact threshold decision and the implementation cannot guarantee it under the selected contract, reject that claim or supply an approved strict implementation; do not silently alter the application with a deadband or different comparison. Tests and reports shall not call tolerated control divergence bit-identical replay.

For example, `HeaterEnable := CalculatedTemperature < Setpoint;` can produce different Boolean outputs from two temperature results on opposite sides of the setpoint even if both satisfy a numeric tolerance. Exact output comparison therefore depends on the upstream numeric contract, not only the output's data type.

One well-defined numeric contract is sufficient for the first implementation. These requirements do not mandate several numerical backends. Rust and runtime documentation establish why exceptional-value/import behavior needs explicit treatment; they do not imply that ordinary arithmetic is arbitrary. [E14, E15]

**NUM-05.** Use one portable numeric implementation across adopting hosts/MCUs. Select `libm` 0.2.16 with its default `arch` feature enabled and no unstable features. This version is already locked through glam, num-traits and simba; Scope A adds a direct core edge, not a package-version upgrade. Its reviewed architecture module has no ARM32/RISC-V specialization, while retaining useful hosted sqrt/FMA paths. Disable or override a feature only for a demonstrated requirement, recorded and requalified under NUM-01. Inventory and route core exponentiation/TIME truncation and hosted numerical functions through the selected primitives. Preserve promotion, finite/narrowing checks, faults and conversions. Host adoption remains an explicit numeric compatibility migration with retained old oracles and reviewed new observations. [R23, R28, R37, E58, E59]

The initial contract distinguishes exact checked integer/Boolean behavior and individually qualified basic floating operations from tolerance-qualified exponentiation/transcendentals. Rust documents unspecified precision for `powf`, `sin`, `cos`, `tan`, `exp`, `ln`, `log10`, and `atan2`, among others; current hosted source therefore supplies no universal bit-equality guarantee. For each admitted non-exact function, record the input domain, accuracy criterion/reference, exceptional behavior, and allowed control observations before its fixture or profile is qualified. Reject an unsupported exact-trace claim. Using the same `libm` source is useful but not proof of bit identity: its feature-selected implementation, compiler, rounding/subnormal modes, and exceptional-value handling remain part of the evidence. Do not conflate `force-soft-floats` with a complete software emulation of all Rust arithmetic. [E58, E59]

An equivalent native `f32` implementation of REAL `+`, `-`, `*`, `/`, or `SQRT` is permitted; it is not automatically a behavior change. Roux's double-rounding result supports such equivalence under its binary-format and rounding hypotheses. Establish those hypotheses for the actual operand/promotion path, preserve fault and conversion behavior, and add differential boundary/subnormal/overflow/signed-zero tests. Do not generalize this result to mixed operands without checking conversions, to `**`, or to transcendental functions. No fast-math/algebraic reassociation is introduced. [R28, E60]

Scope A prepares a small numeric fixture with REAL/LREAL, exponentiation, TIME×REAL truncation, a selected nontrivial math import, and a threshold-controlled Boolean output. Freeze exact/tolerance expectations and the old/new oracle identities before A1's numeric batch; A4 integrates that contract with source-free execution. Scope B/M2E measures helper/code size and execution cost. F401 accelerates single precision only; the selected C6 target and the optional C3 target have no hardware floating-point extension, so both widths incur software arithmetic costs. These facts constrain workloads, not IEC type widths. [E25, E56, E57]

#### A1 numeric and layout acceptance record

The A1 finite numerical corpus, under IEC §6.6.2.5.8's implementation-specific
accuracy requirement, is defined below. It qualifies these inputs only; it is not
an all-input accuracy bound. The Rust constants and decimal references are fixed
independently of the new primitive calls in `portable_numeric_contract.rs`.

| Function | Input | Reference |
|---|---|---|
| SQRT | 2 | sqrt(2), Rust `SQRT_2` |
| LN | 2 | ln(2), Rust `LN_2` |
| LOG | 10 | 1 |
| EXP | 1 | e, Rust `E` |
| SIN | 0.5 | 0.479425538604203 |
| COS | 0.5 | 0.8775825618903728 |
| TAN | 0.5 | 0.5463024898437905 |
| ASIN | 0.5 | pi/6 |
| ACOS | 0.5 | pi/3 |
| ATAN | 1 | pi/4 |

For these LREAL cases, absolute error shall be at most
`8 * f64::EPSILON * max(1, abs(reference))`; REAL uses the reference rounded to
binary32 and `4 * f32::EPSILON * max(1, abs(reference))`. Lower/upper control
thresholds at reference minus/plus twice that tolerance have fixed greater/less
outcomes. This specifies test thresholds, not a deadband added to PLC programs.
The old std math calls remain test-only compatibility references, with old/new
bit patterns recorded in A1's log; no prior execution is implied by their source.

Exact cases cover SQRT(9) and its equality boundary in actual ST, 2**3, signed
zero, a retained REAL subnormal, basic REAL rounding, and duration truncation.
TIME scaling truncates toward zero on the operator path and, since 15
October, in the named helpers too (specification 07 §9, IEC 61131-3 Table 35). Domain/overflow/divide-by-zero
faults retain their existing call-site policy. The ST fixture also exercises
fractional exponentiation, SIN, TIME scaling and Boolean outputs. ATAN2 retains
its binary32 same-width path and binary64 mixed-width path. No f32 fast path,
fast-math or contraction flag is introduced.

Value-slot build guards are at most 32 bytes on 32-bit targets and 48 bytes on
64-bit hosts, with alignment at most 8. These are explicit A1 slot budgets, not
measured whole-runtime footprints or capacity admission for an application.
The native test records actual host size/alignment; target checks enforce their
compile-time bounds. Board preparation/heap/stack/FPSCR evidence remains B/E.
The evidence record identifies compiler/LLVM, features, target sysroot/helper
hashes and flags; missing platform floating-environment evidence stays unqualified.

## 13. Migration plan

| Step | Work | Exit gate |
|---|---|---|
| M0 — Freeze baseline and contracts | Record F401 identity and the provisional C6 build; freeze Scope A's compiler/dependency tuple, profile limits, math contract/fixtures, initializer format, and ownership interfaces. Confirm the register-tier and persistence decisions above, with target measurements still open. Record the wider modernization ledger. | Scope A has an explicit construction/format contract, oracle provenance, dependency graph, and acceptance list. Board availability and unmeasured resources remain honestly open. |
| M0U — Separate modernization scope | Implement Section 16's compiler/MSRV/edition/resolver, Node and dependency upgrades in a separately authorized scope and batch. Default order: Scope A, then Scope B on the frozen 1.95 baseline, then M0U before broad M2B migration. M0U is not an M1/M2A prerequisite. | Record extraction-before-modernization snapshots and compare like-for-like workloads. Earlier M0U ordering requires an explicit scope/baseline revision; it never silently joins A's batch. ESP32 hardware availability need not block modernization. |
| M1 — Isolated portable core builds | On Rust 1.95.0/edition 2021/resolver 2, fix dependency defaults, ordered-map hasher/constructors and exposed API compatibility; add portable math and CRC edges, target layout assertions and F401/C6 core CI checks. | Both core graphs check without host/HIR leakage. Account for source changes as well as manifests. Firmware linking/boot remains Scope B/M2E evidence. |
| M2A-H — Scope A: host compiler-free fixture | Relocate the complete byte-container decode/validate/materialization boundary and preserve host wrappers. Implement the 2.0 producer/version matrix/format tests, TYPE_TABLE-driven construction, shared-bytecode initializers, timers, executor/state and explicit context needed by the fixture. | Fresh headless loading excludes CompileSession/HIR/Expr. Complete legacy-format and 2.0 validation, initialization/state/fault and numeric oracles pass; hosted APIs and optimized tier remain intact. Source checks do not claim hardware success. |
| M2A-B — Scope B: F401 fixture execution | Link the same engine/artifact into NUCLEO-F401RE firmware with timer, PC13/PA5 process images, serial trace, controlled outputs, IWDG, and an instrumented bounded bring-up heap. | Real board traces match the Scope A contract; report flash/loadable sections, `.data`/`.bss`, preparation/RUN/heap peaks, target value sizes, MSP/IRQ headroom and numeric timing. Remaining scan allocations are explicit. Only M2A-H plus M2A-B closes M2A. |
| M2E — Early ESP32 execution checkpoint | Immediately reuse M2A artifacts and numeric cases on the selected physical ESP32, before waiting for M4H/M4 or freezing common interfaces around STM32 assumptions. | The same shared engine loads and executes the common corpus; record ESP32 memory, initialization, numeric, clock, and ownership results. Hardware absence is an open gate; continue independent hosted/F401 work. |
| M2B — Expand shared execution and hosted migration | Expand construction, dispatch, storage, task/cycle policy, and libraries; migrate the optional register tier with preparation-time lowering and host profiling adapters. Implement actual runtime-only/full/development feature compositions. | All claimed hosted targets adopt the common engine and preserve supported workflows, including optimized-tier regressions. The larger source-free corpus passes on its declared targets; runtime-only graphs genuinely exclude authoring/unselected services. |
| M3 — Bounded control and lifecycle paths | Complete compound storage/atomic retirement, fixed diagnostics, import bounds, persistence mailbox/stop checkpoints, actual generation lifetimes, and admission/capability/deployment records. Add no-CAS target checks here only if C3 is selected as an additional profile. | Normal, first-use, fault, limit, and lifecycle paths satisfy the applicable bounded contracts. Larger hosted limits remain; timing/descriptors/authentication and remaining release evidence feed M4H/M4/M5. |
| M4H — Hosted qualification | Qualify runtime-only/full/development builds, all claimed native OS/architecture adapters and supported workflows, numerical trace contracts, generation changes, wake/overload behavior, and baseline-relative performance. | Each claimed hosted target passes Section 14, with explained/approved regressions and its own timing classification. |
| M4 — F401 qualification | Complete real I/O, time, watchdog/fault handling, stopped application deployment, retain policy, disturbed/mixed-rate workloads, and extended tests. | F401 acceptance passes within its actual flash/RAM/stack and storage reservations with declared completion-level timing evidence. H7 results cannot substitute for this gate; M4H remains separate. |
| M5 — Required ESP32 qualification | Complete the adapter first exercised in M2E, then qualify the declared ESP32 profile with I/O, supervision, deployment, persistence, disturbances, and the common corpus. | One named ESP32 board/build passes its applicable Section 14 gates with the shared engine. Another MCU family or a compiler-only check cannot close this deliverable. |

**PLAN-01.** M2A shall occur before broad service migration or a full packed-value redesign. A linked firmware, a probe-loaded Boolean-only demo, or two host simulations shall not close this checkpoint. A bounded preparation heap and explicitly measured remaining scan allocations are permitted at bring-up, but the result shall not be labeled MCU-bounded qualification. This checkpoint proves the same execution architecture at both ends early; it is not a feature-complete MCU release.

Scope A and B use the same saved artifact/metadata and frozen numeric contract. Required initialization semantics use the versioned format contract from LOAD-10, not an optional record an older reader can skip. Expected behavior remains anchored in pre-migration fixtures and recorded compatibility changes; independently reimplementing the tested subset to obtain a passing board demo is prohibited.

M4H and M4 may proceed in parallel once their prerequisites are met. Existing tests shall remain registered with their native assertions during extraction; their execution follows the cadence below. Full native hosted qualification is required at completion even if the first narrow checkpoint uses one host. Do not block early MCU resource evidence on rewriting every hosted service, and do not drop hosted workflows to accelerate the MCU proof.

**PLAN-02.** ESP32 portability shall influence M0/M1 and receive the M2E physical checkpoint. M2E is a bring-up result, not M5 release qualification. Optional H7 work shall neither delay use of the available F401 nor replace the required ESP32 deliverable. Core adoption, bounded execution, and platform release qualification shall remain separately reportable so a difficult hosted service does not conceal progress or erase a remaining gate.

**Execution cadence.** Scope A is the aggregate of four bounded scopes, A1–A4 below, following the explicit 9 October 2026 planning decision. Each has one final validation batch; B and M0U remain separate. Finish the entire authorized scope and necessary test authoring before its batch. Preserve failures and obtain explicit authorization for another run; do not silently subdivide a scope to manufacture extra batches. Selecting these boundaries does not itself start implementation. Milestone labels do not create extra batches, and unrun gates remain unverified. The [implementation checklist](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/internal/testing/checklists/runtime-portability-implementation-checklist.md) records the current checkpoint, scope authorization, requirement coverage, and evidence; this specification remains the behavior authority.

Extraction, value-layout optimization, and intentional behavioral changes shall remain separate reviewable slices with the repository's dependency/architecture checks. The separation of compilation from execution is established in other runtime designs, but their published sizes are not truST targets or estimates. [E22]

Main carries Salsa 0.28.5 and rustls 0.23.45, including the required transitive dependencies, from the security update that resolved RUSTSEC-2026-0308 and RUSTSEC-2026-0285. A1 pins those exact versions, preserves the extraction compiler/edition/resolver and the existing query semantics, and ran the affected analysis and TLS regressions in its batch. This exception does not authorize broad modernization.

M0U uses the same cadence in its own scope. Scope A selects and freezes the existing compiler and the minimum portable dependency graph; it does not raise MSRV, migrate editions/resolvers, update Node/npm, or run MOD-06's modernization matrix. Broad package updates remain required work for the combined plan. Keep their ledger visible without making them hidden M2A prerequisites.

### 13.1 First implementation scopes

**Scope A — host source-free construction on Rust 1.95.0.** Keep edition 2021, resolver 2, and workspace MSRV 1.95. Includes M0 extraction decisions, M1 source/feature fixes, complete decoder/validator relocation, STBC 2.0 producer/container/version-policy/format work, SCHED-05's periodic scheduling correction, and M2A-H. Add only required direct portable dependencies at the existing locked versions. Excludes M0U, edition migration, broad dependency upgrades and MOD-06's WASM/npm/extension modernization batch. The fixture includes Boolean/integer logic, TON, an array, FB/interface state, nonzero defaults, changing-input initializers, NUM-05 math cases, and a 25 ms periodic counter task on exact 10 ms logical resource samples. Preserve host APIs/tier behavior and existing semantics except the recorded corrections, and author fresh-loader, initializer, scheduler, numeric and target-layout assertions. Proposed native test: `runtime_core_compiler_free_load`.

The periodic fixture registers at logical 0 ms with `SINGLE` FALSE and a zero counter. Samples at 0, 10, 20, …, 1000 ms shall produce 41 activations and zero overruns, the first at registration (SCHED-05, 19 November 2026). The saved oracle records nominal due times, activation samples, counter/state and missed-interval counts, including the initial 0, 30, 50, 80, 100 ms activation sequence. Under COMPAT-06, replay this same logical trace on every claimed native host and both F401/C6 boards. These are expected observations, not results of a run; physical clock, jitter and completion measurements remain separate.

Execute A1 → A2 → A3 → A4. Each is a complete implementation scope with its own frozen diff, review, and one consolidated validation batch. Scope A closes only when all four are verified and the integrated M2A-H fixture passes.

| Scope | Complete implementation slice | Required evidence in its final batch |
|---|---|---|
| A1 — Portable foundations | SCHED-05 readiness correction and native regressions first, as a separately reviewed change; workspace feature defaults; explicit portable ordered-map hasher/constructors with host API compatibility; direct locked libm edge and numeric routing/oracles; target value-layout assertions; isolated F401/C6 core CI lanes. | Both MCU core graphs, core tests including corrected readiness/case assertions, host `tasks` / `scheduler_resource`, numeric/control boundary assertions, host compatibility and required runtime vertical. Freeze the corrected scheduling contract and existing compiler tuple; no edition or broad dependency upgrade. |
| A2 — Shared loader and validator | Full container/decode/validate/materialization boundary in core, portable collections and CRC edge, host re-exports, and byte serialization ownership. Preserve the 1.x format and compatible diagnostics; include the authorized review expansion in §5.4. | Relocated unit tests and the complete existing container/metadata/resource-bound/section/helper/image/validation/optional-section corpus; malformed input and failed preparation remain rejected. Both isolated MCU graphs still check. |
| A3 — STBC 2.0 format and producer | Settle exact layouts before code; add executable initializer and construction metadata, compiler lowering, dual-major compatibility policy, producer/version selection and separate 2.0 fixtures. | 1.x regression and 2.0 encode/decode/validate/round-trip/negative cases. Keep existing hosted execution usable; candidate 2.0 emission is explicit until A4 integrates execution. No compiler-free execution claim yet. |
| A4 — Shared-engine integration | TYPE_TABLE construction, shared-dispatcher initializers, timers, execution state/context, headless source-free loading and the representative fixture, including A1's corrected periodic scheduling rule. Preserve hosted APIs and tier behavior. | `runtime_core_compiler_free_load`, integrated numeric/state/fault/oracle cases, inherited scheduler regressions, both MCU core graphs and the complete affected format/VM suites. Freeze the integrated saved-artifact oracle here. This closes M2A-H only; hardware remains B/M2E. |

The changing-input local initializer in the shared fixture is a reference to a
persistent array element selected by a changing method input, as specified in
specification 12 §11.5.10 and IEC 61131-3 Ed.3 §6.4.4.10.2–3. The producer preserves
the existing source constant-expression diagnostics. This fixture must demonstrate
per-call initializer evaluation in A4; acceptance of mutable scalar initializer
expressions is not introduced by the portability work.

**A3 format acceptance before A4.**

Before A4 depends on STBC 2.0, A3 must statically reject initializer writes whose
destination is not proven staging across every reachable path, share immutable
recipes only between equivalent visibility contexts, omit unused standard block
templates and prove edge/retain/partial/configuration/class authoring with native
tests. Spec 12 §11.5.8 and §11.5.11 own these rules. The revised saved fixture is
admission evidence until A4 executes it; runtime checks of mutable reference
contents remain mandatory.

At the start of A1, apply the reviewed draft's readiness arithmetic and core/case/host test changes, excluding its stale AGENTS.md and unsupported hosted-runner timing claim. Correct the late-sample test comments to describe injected logical time. Add the non-multiple host case in `tests/tasks.rs`: use `set_current_time` plus `execute_cycle` for exact 10 ms samples through 1 s, expecting 40 runs and zero overruns (33 runs follows from the old rule). Add a core case asserting due time 25 ms at sample 30 ms, `last_run = 25 ms`, then due time 50 ms at sample 50 ms with zero missed intervals. Retain jump/backward/saturation coverage. Review this small fix separately, finish the rest of A1 and run its one batch; do not add an intermediate run. A1's accepted baseline shall contain the correction and updated assertions. A4 only adds compiler-free fixture integration and the saved-artifact oracle for this requirement.

Include `cargo +1.95.0 test --locked -p trust-runtime-core` and `cargo +1.95.0 test --locked -p trust-runtime --test tasks --test scheduler_resource` in A1's consolidated builder batch, together with the required runtime vertical and remaining A1 gates; deduplicate overlapping suites. No standalone run is authorized for this correction. Non-blocking verification maintenance alongside A1's native tests adds the `verification/spec-gaps.toml` record and new-test mappings in `verification/runtime-anomaly-taxonomy.toml` beside `ANOM_MAP_WATCHDOG_REVIEW_C5ABDD0A`, using `scripts/verification` generators for IDs. Close implementation/test evidence only after the native assertions pass; metadata is not acceptance evidence itself and does not create another scope or batch.

All batches use the selected 1.95.0 toolchain on the builder. Include the required runtime vertical for runtime changes and architecture-doctor with `--full-map`, applicable diagram, format and lint checks for the affected boundaries. The retained corpus includes `runtime_core_behavior_lock`, `bytecode_vm_core`, `bytecode_vm_differential`, `runtime_restart`, `scheduler_resource`, `vars_retain`, `bytecode_container`, `bytecode_metadata`, `bytecode_decode_resource_bounds`, `bytecode_sections`, `bytecode_helpers`, `process_image`, `bytecode_validation`, `bytecode_optional_sections`, `bytecode_encoder`, `bytecode_roundtrip`, and `bytecode_verification_cases`, plus moved unit tests. The checklist assigns these to scopes; preserve native assertions and deduplicate overlapping commands within each batch. Later scopes rerun affected regressions because the implementation changed. Baseline executions, if missing, belong in the applicable planned batch against a preserved baseline snapshot. No hardware or firmware-link result is implied.

**Scope B — F401 execution and resource evidence.** Implements M2A-B using Scope A's artifact, expected observations, engine revision and Rust 1.95.0 build baseline. Include linked firmware, controlled boot/output/watchdog, physical trace comparison and flash/heap/MSP evidence in its batch. If earlier modernization is explicitly selected, update the build identity and comparison plan before B; do not mix A's compiler evidence with a different firmware tuple. Bring-up allocations remain measured, and zero-allocation qualification remains M3/M4. Preserve failed fit evidence. M2E repeats on C6 when available; any changed toolchain/profile needs its own declared evidence.

### 13.2 Contract and implementation timing

This table replaces the earlier unassigned P0/P1 labels. It assigns work to milestones without adding another priority-tag system.

| Work | Required before or within |
|---|---|
| Extraction compiler/features, loader/initializer representation, storage/limits, time/fault interfaces, numeric premises, register-tier destination | M0/Scope A on 1.95.0/2021/resolver 2. M0U is separately authorized and does not supply A's prerequisites. Physical measurements remain Scope B/M2E. |
| Fixture loading, construction/initialization, timers, shared dispatch, checked depths and fixed capacities selected for bring-up | Scope A/B; preserve stable fault and value/reference behavior. |
| SCHED-05 nominal-deadline correction and non-multiple task oracle | Implement first in A1, with updated native assertions in A1's one batch. A2 onward inherits the corrected baseline; A4 integrates the compiler-free fixture/oracle, then B/E and QH/QF/QE replay it. No additional scope or batch. |
| Broad hosted adoption and true runtime-only compositions; preserved update boundary/warm restart (UPDATE-01/02) | M2B, then native hosted acceptance. |
| Construction-only raw access, checked installed-state writes, separate debug scratch registry and explicit embedding API migration (HOST-09) | Contract selected before H ownership changes; implement and test in H/M2B. Deeper UPDATE-03 through UPDATE-08 machinery remains M3/M4H. |
| Bounded storage/import work; actual generation/reader capacity and retirement (UPDATE-03 through UPDATE-08); selected bounded persistence | M3, qualified by M4H/M4/M5 as applicable. No speculative reader subsystem in Scope A. |
| Full timing-admission record (§8.4/SCHED-02 through SCHED-04), release descriptor (COMPAT-02), production deployment authorization (DEPLOY-06), extended disturbances | Design the needed interfaces early; implement/qualify at M3/M4H/M4/M5 before a corresponding release claim. Scope A/B still validates all bytes, capacities, and outputs for its controlled fixture. |
| Full modernization ledger, platform acceptance, update/deployment/retain recovery, and exact or tolerance-qualified published claims | Required before closing the combined plan; independent UI/protocol upgrades need not block first-board feasibility. |

Implementation of ownership/data-flow changes updates `docs/diagrams/architecture/runtime-native-execution.puml` where affected; render/drift checks belong to that scope's batch. New crates/large-file policies follow architecture-doctor and recorded waivers where required. CHANGELOG and release-version rules apply when corresponding behavior is implemented/released, including STOP latency, numeric baseline, and persistence changes. A planning document is not a shipped feature or version bump.

## 14. Verification and acceptance

### 14.1 Required evidence

| Gate | Required result |
|---|---|
| Portable build | Separate actual STM32U5A9 and ESP32-C6 target checks plus linked firmware; no hosted/HIR leak or unresolved dependency/atomic assumption hidden by a combined host build. |
| Standalone loading | Fresh engines on every claimed hosted target and both selected MCU targets initialize from saved STBC and deployment metadata, including LOAD-10/11 initialization, without `CompileSession`, source parsing, harness initialization, or host-built runtime state. |
| Regression | Existing runtime behavior locks, scheduler/restart tests, reference checks, and relevant runtime vertical tests pass. |
| Frozen-artifact parity | Saved bytecode and baseline traces preserve the selected scheduling/numeric/import contracts, with exact or explicitly qualified expected observations. Two newly compiled identical implementations are not a sufficient oracle. |
| Memory and first-use behavior | Preparation, RUN, compound storage, checkpoints, and applicable candidate/retired-generation peaks fit usable regions. CPU/ISR stacks are separate. No bounded control-path allocator activity, including first use, rare branches, maximum-size operations, faults, and last-owner destruction. |
| Validated construction and negative admission | Raw decoded candidates cannot execute. Mutated bytecode/metadata, expanding counts, invalid jumps/references/imports, resource overflows, invalid generation identities, unauthorized/mismatched artifacts, and unsupported timing/numeric requirements are rejected without candidate output activation. |
| Timing and mixed-rate admission | Representative admitted workloads meet computation and required output-completion deadlines under the recorded envelope. Staggered/coincident fast/slow releases expose blocking and batch publication delay; incompatible cases are rejected or explicitly unqualified under SCHED-04. Overrun/hang recovery is tested separately from deadline success. |
| Clock and wake contract | Logical and physical clock domains cannot be accidentally interchanged. Wrap/discontinuity, expired waits, concurrent wake/token races, STOP during long idle waits, and hung synchronous work follow the stated policies. |
| I/O failure and completion evidence | Stale input, delayed transfer, failed/partial commit, and failed fault actuation report the actual available evidence. Obsolete queued normal outputs cannot silently override STOP/FAULT/replacement output policy. Driver acceptance is not reported as physical actuator completion. |
| Stopped persistence/deployment | Power interruption during checkpoints and MCU installation cannot select incomplete state/artifacts; identity, authorization, rollback policy, and restart behavior match the selected deployment contract. |
| Hosted online change | Invalid candidates leave the prior generation intact before switching. Valid changes preserve boundary/warm-restart/retain/output behavior; stale handles fail, active readers stay valid, overlap capacity is bounded, and old storage is reclaimed off the control path. Post-switch failures follow explicit recovery rather than an invented rollback guarantee. |
| OOP/application | Statically allocated FBs, methods, interface dispatch, timers, bounded strings/arrays, value copies, and reference lifetimes work under the same admitted contract on host and hardware. |
| Numeric/control outcomes | Ordinary/exceptional values, conversions/modes, near-threshold branches, alarms, and state transitions obey NUM-01 through NUM-05. The portable math implementation and promoted-double costs are identified. Exact parity and tolerance-qualified alternatives are reported separately. |
| Extended disturbance qualification | Platform-appropriate longer runs and interference cases meet predeclared criteria; duration alone is not a proof of WCET or a statistical failure-rate claim. |
| Hosted platform matrix | Native execution tests pass on Linux, Windows, and macOS for each claimed OS/architecture; unavailable runners or failing jobs are not counted as support evidence. |
| Hosted compatibility | Existing supported configuration, CLI/API, debugging, HMI, communications, persistence/restart, and applicable online-change workflows pass their platform-specific regressions. |
| Hosted bounded execution | Control-thread/callback allocation instrumentation reports zero allocator operations in admitted normal and fault paths; non-control service allocations are attributed separately. |
| Hosted compositions | Runtime-only excludes compiler/HIR/IDE and unselected services; full/development builds retain the documented capabilities and shared engine. |
| Hosted resource and timing evidence | Before/after results satisfy M0 thresholds or have an explicit reviewed waiver; measurements separate core execution from OS wakeup and I/O/commit lateness. |
| Modernization | The MOD-01 inventory has a disposition for every in-scope dependency/tool; selected upgrades have locked resolutions, migration notes, and affected native/WASM/extension/protocol evidence under MOD-06. Compiler/edition and dependency changes preserve saved PLC observations. Retained constraints and advisory exceptions remain explicit. |
| Rust design boundaries | Reviewed APIs enforce validated construction, distinct clock/handle identities, and one mutable execution owner with borrowed prepared data. Existing malformed-input, aliasing, lifecycle, and fault assertions cover the resulting behavior; pattern names or shorter files are not acceptance evidence. |

An initial **integration gate**, not the complete qualification argument, is a 10 ms periodic task for at least 100,000 cycles: 1,000 seconds, or 16 minutes 40 seconds. Under its declared nominal envelope it shall show zero unexplained faults, zero bounded control-path allocator operations, and no missed configured deadlines. Deliberately injected faults/overruns belong in separately identified tests with explicit expected recovery; they are not successful deadline completions.

This workload is a proposal, not a measured truST result or a claim that 10 ms is suitable for every application. Extended soak and disturbance plans shall be fixed for the actual platform under TEST-03. Passing the integration gate shall not, on its own, qualify long-term reliability, all release phases, or all admitted applications.

Memory limits, acceptable footprint, required completion evidence, and timing headroom shall be frozen at M0 for the actual workload/platform. Do not publish a “64 KB runtime” or similar footprint until a release map, application sizes, per-region peaks, and stack evidence support it. Report runtime-only, application, adapter/helper, and complete-firmware costs separately. File size of an ELF with debug data shall not be substituted for loadable flash sections.

### 14.2 Regression applications

Use three complementary applications: a motor/valve sequence with interlocks and TON/TOF; a tank/pump application with analog values and multiple statically allocated equipment FBs accessed through interfaces; and a bounded stress application covering arrays, strings, nested calls, retain/restart, and fault cases.

These are test workload proposals, not new product/library requirements. Each shall have saved artifacts, fixed input/logical-time traces, and explicit expected outputs, state, and faults under the selected numeric contract.

Include SCHED-05's 25 ms task registered at 0 ms, its first nominal deadline, and sampled exactly every 10 ms from 0 ms, with `SINGLE` FALSE. Its COMPAT-06 oracle includes:

| Nominal due time | Activation sample | `last_run` after activation | Missed intervals |
|---|---|---|---|
| 0 ms | 0 ms | 0 ms | 0 |
| 25 ms | 30 ms | 25 ms | 0 |
| 50 ms | 50 ms | 50 ms | 0 |
| 75 ms | 80 ms | 75 ms | 0 |
| 100 ms | 100 ms | 100 ms | 0 |

Continue the exact 10 ms sample trace through 1000 ms: 41 activations, cumulative overrun count zero. Samples without a due deadline do not advance the periodic baseline or counter. This trace is mandatory in A4's compiler-free fixture and on every claimed host and both boards; the old rule's predicted 33 activations is a defect baseline, not an admitted alternative. With uninterrupted fixed-grid sampling, deadline-to-sample lateness is less than 10 ms. Real scheduling/load and physical completion need their own evidence under §8.4. Keep jump-over-multiple-intervals tests separate: one activation, `n - 1` missed, no replay.

The five control-course lessons with 20 ms tasks on 50/100 ms resource cycles are outside this correction. Their slower sampling still drops activations and counts overruns after the fix; any course configuration change belongs to the course owner.

Extend the corpus with mixed-rate fast/slow tasks at staggered and coincident phases; near-threshold numerical decisions; maximum-size compound operations and nested/indirect calls; malformed programs/imports; first-use and rare failure paths; and hosted online change with active debugger/export readers. The early M2A fixture is a mandatory representative subset, not a replacement for this corpus.

Also pin dynamic local initialization across repeated calls, first-use static state, initialized compound/FB state, and the NUM-05 numeric fixture. Use the same saved artifact/metadata and oracle for M2E. Size the shared workload within declared MCU capacities while retaining required behavior coverage; record larger hosted-only cases separately.

### 14.3 Commands and build gates

The following are proposed validation commands, not commands executed as part of this document update. Plan them in the single consolidated batch for the authorized implementation scope; use the remote builder, isolated target invocations, pinned toolchain/lockfile, and target leases required by the repository. They are not instructions to run cargo on the local editing machine.

```sh
cargo +1.95.0 check --locked -p trust-runtime-core --no-default-features \
  --target thumbv7em-none-eabihf

cargo +1.95.0 tree --locked -p trust-runtime-core --no-default-features \
  --target thumbv7em-none-eabihf -e features

cargo +1.95.0 check --locked -p trust-runtime-core --no-default-features \
  --target riscv32imac-unknown-none-elf

cargo +1.95.0 tree --locked -p trust-runtime-core --no-default-features \
  --target riscv32imac-unknown-none-elf -e features

cargo +1.95.0 test --locked -p trust-runtime --test runtime_core_behavior_lock

cargo +1.95.0 run --locked -p xtask -- architecture-doctor --full-map
```

Add exact linked-firmware commands for `trust-stm32f407` and the selected ESP32 composition, map extraction, and physical runners when those projects exist. Extend the existing Linux/macOS/Windows CI matrix with isolated runtime-only and saved-artifact tests rather than treating existing full-workspace tests as that proof. These checks are not assumed to pass on the reviewed baseline. Core checking alone does not measure size, prove linking, demonstrate bounded execution, or establish hardware readiness.

### 14.4 Hosted resource and performance assessment

**PERF-01.** M0 shall capture per-platform baselines and acceptance thresholds before optimization. Compare equivalent release builds and the same saved artifacts/traces, matching features, checks, scheduling/numeric/import contracts, preparation strategy, toolchain, hardware/OS, clock/cache settings, and I/O/load conditions. A feature-reduced new runtime-only build shall not be reported as an equivalent full-product improvement; report both comparisons separately.

For H's Linux-builder hosted non-regression gate, freeze the following criteria
before measurement; they are new H acceptance criteria, not historical results.
Run `call_binding`, `string_stdlib` and `refs_sizeof` sequentially under the same
Rust 1.99 release profile, full features and enabled register/tier-1 policy,
with 128 warmup cycles and 1,024 measured samples each (1,152 total cycles).
Compile each workload once to saved STBC 1.1 on committed U and load those exact
bytes in both builds. U applies the artifact to its matching source-built context;
H supplies that context only for construction metadata absent from 1.1. Pin the
input artifact and workload/configuration identities. H's internal enrichment
does not make the two internal containers identical. Record and compare every
warmup and measured logical cycle's watched values, task misses and fault state;
matching final values alone is insufficient. Retain all measured latency samples
and compute both quantiles by the same nearest-rank rule. Each workload runs five
paired rounds. A round is disturbed when, for either build, its median latency
differs by more than 10% from that build's median latency across the five rounds;
it is measured once more in the same order and the repeat replaces it. A repeat
that is disturbed again still counts, all samples including the disturbed round
are retained, and the thresholds below are unchanged (owner decision, 14 October
2026). Measure cycle execution
only; collect trace observations outside the timed interval.
Both reports shall show enabled tier-1, positive specialized-block execution and
matching hot thresholds/capacities; required watched values shall be resolved.
Against committed U
`19f3b6787`, every workload must have H/U median latency at most 1.10 in each
final round and H/U p99 latency at most 1.25, where each build's p99 is taken
over the measured samples of its five final rounds pooled; per-round p99 ratios
are recorded but do not decide the gate (owner decision, 14 October 2026). Every
workload must also have identical watched PLC values and cycle counts,
zero budget overruns, positive register execution and zero register-program
fallbacks in both builds. These ratios bound acceptable observed regression;
they do not claim a performance improvement or a real-time guarantee. Reject
missing, non-finite or non-positive latency data. A failed comparison requires
root-cause analysis and correction or an explicitly approved tradeoff; CLI exit
success alone does not satisfy the gate. Retain both raw reports and executable,
workload, compiler and configuration identities. Other native host measurements
remain unqualified until executed on those hosts.

H's private execution lookup caches may be derived directly from the already
validated and prepared grouped indexes. They shall preserve the same owner,
phase/trigger ranges, ordering and sparse identities. Preparation accounting
charges the actual construction algorithm and reserves its complete storage
before allocation; omitting redundant temporary owner lists shall not omit
validation or fault checks. This does not change admitted
language capabilities, hard flash partition bounds, or the reported flash-growth target.

**H acceptance exception, 12 October 2026.** The project accepts the measured
C21 Linux-builder `call_binding` median regression for the candidate and frozen
comparison identified in `docs/notes/runtime-portability/h-execution.md`.
The observed paired H/U median is 1.164359, exceeding the general 1.10 target;
it remains a recorded failure of that target, accepted as a specific trade-off.
The paired p99 is 1.096911 and satisfies 1.25. Reference and string workloads,
exact PLC traces, execution counters and zero overruns satisfy their requirements.
This exception permits H's remaining acceptance work to proceed; it does not
close that work or change the general targets. It grants no waiver for a different
runtime candidate, changed workload/configuration, another platform, physical
I/O completion, deadlines, memory/stack limits or correctness. Non-executable
changes and test-only configuration corrections may inherit this result when
production-source equivalence is recorded. A subsequent runtime change requires
a fresh assessment. Preserve the raw failed comparison and its identities.

Default attribution is extraction first: compare original and extracted code under Rust 1.95.0 with matching features/contracts, separately identifying the explicit portable-math and nominal-deadline scheduling changes. Historical executions of the scheduling defect are not correctness oracles for the corrected contract. Then compare extracted-before-M0U and extracted-after-M0U under their recorded compiler/dependency tuples. If modernization is explicitly scheduled first instead, preserve the modernized-before-extraction baseline. In either order, mixed end-to-end measurements do not identify a single cause, and `rust-version` does not identify a historical build compiler.

**PERF-02.** Report shipped and loadable-code sizes separately; runtime, application, adapter/helper, and service costs; preparation duration/peak memory; per-region steady RUN and compound storage; candidate/update/retirement/checkpoint peaks; CPU/interrupt and VM stacks; control-path allocator events; and core-only/full-workspace build/test cost. Do not confuse bytes stored in flash with extra prepared RAM or temporary loading duplication.

**PERF-03.** Measure release/wakeup lateness, task and batch execution, computation response, logical output submission, driver acceptance, and any observed bus-transfer/device-feedback completion separately. Preserve raw distributions and maxima under declared HMI, network, logging, storage, interrupts, and platform interference. Label unavailable physical observations honestly. Inject blocking, queue overflow, service failure, and delayed output work to verify the defined failure policy.

H diagnostic builds may collect native elapsed time for invocation preparation,
frame initialization, initializer evaluation, execution and cleanup. Collect
fixed-capacity counters during execution and export them afterwards, without
per-operation text formatting or log I/O. Report inclusive and exclusive time,
call counts, collector overflow/unbalanced spans and measured probe overhead.
Instrumented timings locate costs; PERF-01 acceptance uses uninstrumented builds.

**PERF-04.** Smaller artifacts, faster scans, lower jitter, and shorter builds are hypotheses, not consequences guaranteed by extraction. A gate passes only when declared requirements are met and regressions are explained/approved. Record missing evidence as missing. Longer tests, margins on observed maxima, and correct overrun faulting do not establish a mathematical WCET bound, a failure rate, or successful execution within a violated deadline.

> **Superseded in part** by specification 44: the owner's requirement holds, and compiled programs
> carry it out (specification 44 §14.3); the execution paths below were the bytecode engine's and
> were deleted with it (specification 44 §15).

**PERF-05. A small, fast runtime** (owner, 21 October 2026: "We shall have a small fast runtime ...
We need to fix the runtime. Thats prio 1"; checklist P1). A scan reaches a variable at the place
preparation gave it, and does no name lookup, type walk or general conversion for a scalar that the
program reads or writes:

- While no statement hook observes the instructions, a POU's own scalar variable and a scalar global
  that a static reference names are read and written in their leaf (MEM-12). The dispatcher runs
  REF_FIELD and the LOAD after it, or the SWAP and STORE after it, as one. A program's body, or the
  body of a function block no other one extends, that keeps no variable in its frame and holds only
  instructions compact code has an operation for runs from compact code that preparation builds,
  on a loop of its own. Either way each instruction an access covers is recorded as the fault site
  and charged its unit before its work (TIME-08, MEM-05); the instructions of one operation are
  charged at once when none of their charges would be refused or sample the deadline, which leaves
  the allowance, the next sample and the site where the charges one by one leave them (checklist
  P1-9); every other instruction's work is done by
  the dispatcher's own functions; and a store of a value the general path would convert or refuse
  is left to the general store. A scan therefore ends as on the general path: with the same result,
  the same charges, the same fault record and the same values.
- The statement hook is called only while the services observe statements, as a debugger's do. A
  hook that observes keeps every instruction on the general path. When the services' hook acts only
  at the statement starts the module's `LINE_TABLE` names, as both runtimes' hooks do, it is called
  only at those instructions, and the allocator's operations are counted only around those calls
  (checklist P1-10); a module without a `LINE_TABLE` offers it every instruction.
- An output or marker binding whose static reference names a scalar variable without a path is
  published from the variable's leaf.
- A standard function block of a persistent instance reads and writes its inputs, outputs and state
  at their places among its POU's declarations, which preparation finds by their names, and a call
  binds the block's formals at the same places. Preparation also finds where each of them lies in an
  instance's bytes, its declared type and its presence byte, so a call finds the instance once and
  reads and writes each variable where it lies. The call takes a persistent instance's POU from the
  instance table, not from its type's name. A BOOL, `TIME` or `LTIME` variable, among them the time
  of a timer's last call, an `LTIME`, and the native duration slots of an overloaded timer's `PT` and
  `ET`, are read and written as their leaves' bytes, as the flat store's codec reads and writes them
  (`memory::flat`): a byte other than zero is TRUE, a duration is eight little-endian bytes of
  nanoseconds and a slot's family byte follows them, 1 for an `LTIME`, a variable whose presence
  byte is clear holds no value, and a write marks it. A block reaches the
  same variables either way, so its results are unchanged.
- In a body that compact code covers, the operands are held as the values of their leaves, a stack
  of at most 16 that the loop keeps itself, while each is a scalar or an instance (checklist P1-9):
  a load decodes the variable's leaf, a store whose value is of the variable's primitive encodes it
  into the leaf, and the arithmetic and comparisons of two integers and the logic and equality of
  two BOOLs are computed by specification 10 §6.4 on the operands themselves. Any other operation
  is done by the general path's function on the operands as values. Before an operation that takes
  a reference, finds an operand that is no scalar, or would hold a seventeenth operand, the operands
  go onto the operand stack as values, in their order, and the body's remaining operations run as
  above on them.
- When every operation of such a body takes and leaves operands whose kinds follow from the body's
  variables, constants and operations alone, every path to an operation that a jump goes to brings
  operands of the same kinds there (a BOOL's short-circuit AND or OR keeps its left operand across
  its jump), and no operand is left when the body ends, preparation fixes each operand's kind
  (checklist P1-9): an
  integer, a BOOL, any other scalar, a function block instance, or the value a standard block call
  leaves. The body then runs on its operands' bits, an integer as its 64-bit value and a BOOL as 0
  or 1: a load reads the leaf's bytes, a store of the variable's primitive writes them, the
  arithmetic, comparison and logic chosen at preparation run by specification 10 §6.4, and an
  integer converted to an integer type, by a conversion that names the integer's own type or none,
  keeps its bits when the target type holds its value and is refused as an overflow when it does
  not (specification 07 §2.1), and a `TIME` converted to a `DWORD` by `TIME_TO_DWORD`, a conversion
  that names `TIME` or no source type, gives the bits of its whole milliseconds, truncated, and is
  refused as an overflow when it is negative or a `DWORD` does not hold them (specification 07
  §2.8). Each
  operation keeps the order, charges, deadline checks, refusals and hand-overs of the operation
  above, so the body ends with the same result, charges, fault record and values.
- A program's body that compact code covers, and that keeps no variable in a frame and initializes
  nothing in one, starts without the frame the dispatcher pushes: its entry makes the entry's
  checks and charges, checks the deadline when the body ends, as the dispatcher does at a frame's
  end, and pushes and initializes the frame only when an operation needs it (a hand-over, a call
  the dispatcher runs or a store the general path makes), which the dispatcher then ends.
- In a body that compact code covers, a standard conversion of one scalar argument, such as
  TIME_TO_DWORD, converts the argument where the call is: it checks the deadline before and after,
  binds and charges the argument and converts it as the call does, without the call's lookups of
  its symbol and names. An argument that the call reads through a reference, as the compiler
  passes a variable that the POU declares, or a variable of a function block instance it declares,
  is read from the variable's leaf. A text argument goes through the call. An integer converted to
  an integer type, by a conversion that names the integer's own type or none, is converted by the
  conversion's integer branch once the copy that the argument's binding makes is admitted, which is
  all that binding charges for an integer (specification 07 §2.1 gives the result: the value kept
  exactly, or `RuntimeError::Overflow` outside the target's range). A `TIME` converted to a `DWORD` is
  converted on its bits likewise, once the same copy is admitted, which is all a `TIME` argument's
  binding charges too.
- In a body that compact code covers, a call of a standard function block that the POU declares
  itself, which binds values to inputs only, writes each bound input's value into its member where
  it lies and runs the block, with the call's checks of the deadline before and after it, its
  charges and its refusals. An unbound input keeps its value, as the call reads it and writes it
  back. The `PT` of an overloaded `TP`, `TON` or `TOF`, a native duration slot (§6.2), is such an
  input: its duration is written with its family, `TIME` or `LTIME`, as the call binds it. A call
  that binds an output, or whose argument is not a value of its input's type, goes through the
  call.
- In a body that compact code covers, a scalar variable that a function block declares itself, read
  through an instance of the block that the POU declares itself (a timer's Q or ET), is read in its
  leaf with the charges of its four instructions, when no other block extends the block. An
  overloaded timer's `ET`, a native duration slot, is read as the duration of the family it holds.
  A variable of an interface's type is read through the general path, since it may name another
  block.
- A cycle reaches each program it calls, a task's or a background one, and the program's instance
  at the places preparation found for the program's name, without comparing names.
- The engine calls the cycle hooks at a phase only when they observe it, each hook saying which
  phases it acts at (every phase but `AfterOutputSample`, which the output hooks decide), so a
  phase that no service acts at costs no call and no reading of the allocation count. A device's
  hooks act at the reading of the inputs, the capture of the retained values of a program that
  keeps them, the Live Values' writes and forces while any are queued, and the phases whose
  events and metrics the loop records.
- The retained values are captured only at a scan whose save is due (§10).
- When every input and marker binding names, without a path, a writable scalar variable of the
  primitive the binding declares, through a flat address of a scalar, and no two name one
  variable, the input synchronization decodes each binding from its image and writes the value
  into the variable's leaf. It charges what the general synchronization charges, in the same order,
  checks the deadline before each write, and writes back the leaves it wrote when it is refused, so
  the variables are as they were. A binding whose type is a BOOL, an integer, a bit string or a
  character, bound at the width of its type, holds in the image the bits its variable holds: it is
  sampled and published by copying its bytes, a BOOL's one bit as its 1 or 0, after the same
  checks and with the same charges. Preparation checks such a binding's address against every
  limit that does not depend on an image's length, so a scan checks only that the image holds the
  binding's bytes and makes the other checks, with their refusals, when it does not; and a scan
  finds the instance of a program whose variables the bindings name once for each run of that
  program's bindings.
- A device whose bindings are all flat scalars publishes its I/O snapshot at the end of a scan as
  a copy of the flat process images, with the scan's number and the addresses a force holds, and a
  request decodes the bindings from that copy when it reads the snapshot. Reading a flat scalar
  binding charges a scan nothing, and the deadline is checked before the outputs are written, so
  the scan ends as when it decoded them. A device that binds a text window or a hierarchical value,
  whose reads are charged, decodes the snapshot every scan.
- The metrics find the program or task a scan ran by its name without building a key, and keep
  the order and the sharing of entries that `status` reports.
- A scan applies the Live Values queues only when a write is queued or a force is active; idle
  queues would change nothing.

Speed is measured on the host by counting instructions (callgrind of the ignored probe
`runner::scan_cost_probe_tests` of `trust-runtime-services`), and on the ESP32-C6 by the scan and
cycle times that `status` reports and by sampling the program counter through the debug assistant.
The targets (the owner, 21 October 2026: "The target numbers are good as a start"), on the ESP32-C6
in production mode with no debugger attached:

- The OC-1 bench program `v1p` scans in under 0.1 ms. It is one program of 15 statements, run every
  100 ms: increments of four unsigned counters (one external, one retained and one inside an IF on
  the R_TRIG's output), assignments of constants to three variables (one bound to an output), a TON
  and an R_TRIG called with constant inputs, and five assignments to variables bound to marker
  double words: a copy, products and sums, and the conversions TIME_TO_DWORD, UDINT_TO_DINT and
  INT_TO_DINT.
- The cycle's own work, the cycle time less the scan times of the programs that ran, is under
  0.1 ms.
- A prepared program holds at most its container's bytes (MEM-14).

The scan and cycle times are the averages that `status` reports (`metrics.profiling` and
`metrics.cycle_ms`).

### 14.5 Definition of done

**Hosted migration is complete** when Linux, Windows, and macOS products use the shared engine, pass native compiler-free loading and contract-qualified trace tests, retain existing supported workflows including applicable generation changes, qualify their bounded control paths, and provide per-platform baseline-relative memory/timing evidence. Timing classification and unresolved compatibility/runner exceptions shall be stated explicitly; an unresolved exception is not a passed gate.

**The first MCU release is complete** when the ESP32-C6 and the STM32U5A9 boot into their controlled state, accept an authorized and independently validated application/configuration, admit its program image and run its compiled code (specification 44) under admitted resource/scheduling/numeric contracts, meet their required completion level within the recorded timing envelope, handle fault, restart, retain, and interrupted installation as specified, and offer every runtime service of ARCH-11 over their links (ARCH-12), tested from VS Code exactly as a trust-runtime is. Integration, disturbed/extended tests, and per-region resource evidence are all required; the release shall state its timing-evidence classification. A changed first-board selection requires an explicit scope decision and preserves the F401 evidence status.

**The required ESP32 release is complete** when the named ESP32 board/build separately satisfies the same applicable MCU release gates for its declared profile. M1 core checking, firmware linking, or M2E trace parity alone is insufficient.

**The complete platform-support plan is finished only when hosted migration, the selected STM32 release, and the selected ESP32 release are qualified.** The combined v0.5 work also requires completion of Section 16's modernization acceptance. The hosted-plus-F401 delivery may be reported as an intermediate release, with ESP32 and any modernization work explicitly open. An embedded demonstration alone shall not close hosted migration; desktop simulation alone shall not close hardware qualification.

Adding a later board shall primarily require a target/BSP adapter, physical resource configuration, and the same qualification tests—not another VM implementation.

### 14.6 Qualification coverage and evidence package

**TEST-01.** The corpus shall cover mixed-rate nonpreemptive blocking and delayed publication, first invocation/rare branches, maximum admitted strings/arrays and call/reference depth, exceptional arithmetic, input staleness, driver/import failures and hangs, timer wrap/discontinuities, missed-wakeup races, service saturation, interrupted checkpoint/stopped installation, and applicable hosted generation replacement. Each case shall state its profile, expected fault/output behavior, and exact or tolerance-qualified oracle.

**TEST-02.** Every qualification package shall identify the source/build/artifact/configuration hashes, declared contracts, toolchain/flags, board or OS/architecture, clock/cache/memory layout, I/O topology, interference envelope, instrument versions/method, and raw results. Record memory categories from MEM-01/MEM-02 and timing observations from Section 8.4 separately. An observation of driver acceptance shall not be renamed physical output completion.

**TEST-03.** Each platform plan shall define extended soak duration, workloads and release-phase coverage, disturbance levels, allowed maintenance/checkpoint activity, and pass/fail criteria before qualification. Exercise relevant memory/service pressure and update/failure cases, not merely more repetitions of the nominal loop. Explain coverage gaps and residual uncertainty. Duration alone shall not support a mathematical worst-case bound or an unsupported statistical reliability estimate.

**TEST-04.** Qualification shall be separate for every claimed OS/architecture and MCU board/build configuration. Logical replay cannot substitute for actual scheduling, driver, interrupt, reset, watchdog, and physical-I/O evidence. Tests requiring independent supervision shall use actual available mechanisms or mark the target unqualified for that requirement.

**TEST-05.** Device-loader validation shall be fuzzed or systematically mutated across bytecode and bound metadata: section/count expansion, checked-arithmetic overflow, malformed jumps/calls/references/imports, invalid types and generation identities, capacity exhaustion, and application/configuration/profile mismatches. Verify that no unvalidated object becomes executable, no invalid candidate activates outputs, and failed preparation cannot corrupt the installed generation. Also exercise deployment-authorization and rollback policies rather than checking CRCs alone.

The evidence package shall identify whether timing support is measured-qualified or analytically supported, with the actual assumptions and supporting bounds. Defects discovered during extraction shall have their own regression cases and approved behavior changes. No absent runner, unexecuted command, or third-party benchmark shall be counted as truST qualification.

## 15. Decisions still requiring target evidence

The STM32 target is the STM32U5A9 on the Riverdi RVT50HQSNWC00-B (Appendix D.5); its revision and settings still need recording before hardware work. The NUCLEO-F401RE was the first board, and the STM32F407 the target from 16 to 17 October 2026 (D.4). The proposed ESP32-C6 board's availability, exact module/revision, and usable memory remain to be confirmed. Pin HAL/BSP/toolchain versions, actual memory reservations, I/O mapping, management transport, checkpoint medium, interrupt/watchdog policy, and time/space headroom for each build. No measured truST footprint or universal family support is supplied here.

M0 shall also freeze the hosted OS/architecture and service matrix, scheduling/numeric/import contracts, permitted timing-evidence classifications, application authentication/rollback model, and regression/measurement thresholds. Pin the production runtime/adapter build in qualification records; support shall not be inferred from portable Rust source alone.

Scope B determines whether bounded reservation plus prepared metadata fits F401, or whether a targeted shared storage improvement is needed. Account for flash/RAM placement, temporary duplication, native recursion, and IRQ stack headroom. Scope A first establishes LOAD-10's fresh-engine construction and same-dispatcher initialization. Freeze the selected C6 build, portable numeric implementation and explicit qualifier, and remaining build/format details before depending on them; do not infer portability from Cortex-M alone.

The required hosted update window, overlap capacity, generation token/reuse policy, reader lifetime limits, and restart/retain/output behavior shall be frozen before qualifying bounded online change. Preserve legacy supported workflows explicitly while resolving bounded-profile conflicts; do not silently add live MCU changes or no-restart migration.

### 15.1 Deferred alternatives and decision conditions

| Alternative | Position for this phase | Reconsider only when |
|---|---|---|
| Native PLC compilation | Outside the first migration; preserve a reasonable semantic boundary without building a generalized backend framework. | A workload misses an actual requirement and profiling identifies interpretation/dispatch as a significant remaining cost after storage/lookup issues are addressed. Compare total runtime/application/helper footprint, RAM, timing, checks, numerical behavior, and faults. |
| Replace STBC with WebAssembly | Not justified merely for platform portability. | A concrete interoperability, isolation, or maintenance benefit warrants a prototype that passes the same PLC semantic/resource gates. |
| Processor-specific assembly VM | No separate full VM; small reviewed optimizations remain possible under BUILD-05. | A measured hotspot has a useful improvement and retains a portable semantic reference and regression coverage. |
| RTOS or Embassy | A platform integration choice beneath the PLC contracts. | The selected board's drivers, interrupts, networking, waiting, and support requirements justify it; it shall not silently change PLC scheduling. |
| Preemptive or independently committed multi-rate PLC profile | Separate future behavior design, not an MCU-port prerequisite. | Admitted application requirements cannot be met under cooperative-resource-v1, and state/I/O consistency plus migration semantics are explicitly specified. |

These decision conditions reflect the research; alternative projects' footprint or performance results are not estimates for truST. No claim that bytecode or native code is universally smaller/faster follows from the selected architecture. [D02, E05–E09, E16]

**Recommended first implementation:** A1 portable foundations, then A2 loader/validator, A3 STBC 2.0 and A4 shared-engine integration, each on Rust 1.95.0/edition 2021/resolver 2 with one final batch. Together they complete Scope A. Scope B uses that artifact and baseline on NUCLEO-F401RE. Default M0U follows that feasibility checkpoint as its own scope; M2E uses C6 when available. Preserve the wider hosted, bounded-storage, modernization and release gates without combining their validation into A implicitly.

## 16. Modern Rust and dependency modernization

The objective is a current, maintainable, reproducible dependency baseline that supports the declared products and targets. Review every project dependency, then adopt the newest suitable stable release or record the concrete reason for another choice. A larger version number does not demonstrate compatibility, maintenance, security, smaller firmware, or better PLC timing. This section plans future implementation; no repository manifest or lockfile was upgraded during this revision.

### 16.1 Observed baseline and proposed selection

Scope U selects the Rust 1.99.0/edition 2024/resolver 3/MSRV 1.99 and Node
24.21.0 candidates below. The refreshed MOD-01 decisions and pending qualification
are recorded in `docs/notes/runtime-portability/u-dependency-decisions.md` and the
implementation checklist. Baseline observations in this section describe the
pre-modernization source. Selection, installation and lock resolution do not
establish qualification. Every runtime function remains enabled on all existing
platform compositions, with unchanged F401 flash/heap/stack acceptance margins.


The proposed upgrades below apply to M0U only. Scope A/B uses Rust 1.95.0, edition 2021 and resolver 2. M0U is separately authorized, normally after the first host/F401 checkpoint, and cannot silently expand A's validation. Raising MSRV later also requires matching builder/CI/release tools and editor/local analysis toolchains; 1.95 diagnostics or checks no longer validate code requiring 1.99. Build/test execution remains on the builder under repository rules.

The reviewed workspace declares Rust **1.95 as its minimum supported Rust version (MSRV)**, edition 2021, and resolver 2. There is no root toolchain pin. Most native CI jobs select floating `stable`; one MSRV job selects 1.95. These declarations do not establish the compiler that produced a historical binary. CI/release Node jobs currently select Node 20. [R25]

| Area | Proposed modernization baseline | Decision and compatibility consequence |
|---|---|---|
| Rust compiler | Rust **1.99.0**, the stable release published 1 October 2026. | Pin the exact version for development, builder, native CI, and release qualification. Refresh the candidate at implementation start, then freeze it for the evidence batch. [E38] |
| Workspace MSRV | **1.99** as the proposed new common floor. | This is an intentional increase from 1.95, enabling one supported modern baseline. Update package metadata, the MSRV job, contributor documentation, and release compatibility notes together. Do not continue claiming 1.95 support after using newer APIs. |
| Rust edition and Cargo resolver | Edition **2024**, workspace resolver **3**. | Separate source/manifest migration from compiler selection; a compiler upgrade does not change either setting. Set the resolver explicitly in this virtual workspace. Dependency editions need not all match. [E41] |
| MCU build targets | `thumbv7em-none-eabihf` and `riscv32imac-unknown-none-elf`. | Qualify the selected stable compiler against each HAL/startup/linker/dependency graph. C3/IMC is an optional later no-CAS profile; host-only tools and nightly fuzz/Miri instrumentation remain outside the product firmware contract. [E46, E56] |
| Node build tooling | Node **24.21.0**, the observed latest Node 24 LTS patch. | Replace the repository's Node 20 build baseline; the official release table marks 20 EOL and 26 Current. Refresh and pin the supported LTS patch at implementation start. This does not change Node embedded inside supported VS Code releases. [E47] |
| Crates, npm, and build tools | Dated stable candidates in Appendix F and the MOD-01 ledger. | Resolve compatible feature/peer/tool combinations, preserve support requirements, and pin the actual result in lockfiles and tool configuration. A prerelease or floating Git revision needs a concrete requirement. |

**MOD-01.** Maintain a dependency decision table covering all first-party Cargo manifests, all three npm projects and their lockfiles, both fuzz projects, direct and transitive dependencies, Git revisions, vendored/patch overrides, and the tool installations/actions/container bases used by CI, packaging, documentation, and firmware. Each entry or coherent dependency family shall identify its current resolution, candidate, feature/target constraints, migration owner, decision, reason, and acceptance evidence. Use the existing work checklist rather than introducing a management framework. The 74-crate/30-npm inventory is the starting direct-dependency snapshot; it is not an exhaustive audit of tools, transitive advisories, or vendored code. [D05, R25, R26]

Scope includes project-owned tools such as `wasm-pack`, matching `wasm-bindgen` tooling, `cargo-deny`, `cargo-audit`, cross/fuzz/test tools, documentation Python packages, and selected HAL/flash/probe tools. The workflows currently contain both pinned installations and floating installations, including the MkDocs packages. Record these explicitly. Updating unrelated machine packages or user-installed plugins is outside this repository modernization work. Ignored prototype/vendor manifests are not silently converted to first-party product code. [R25]

**MOD-02.** Freeze and record the selected compiler, MSRV, edition, resolver, target triples, linker/SDK/HAL versions, features, and lockfile hashes. Keep the stable product baseline and optional instrumentation toolchains distinct. A selected package or target incompatibility shall lead to an explicit revised candidate or bounded retention decision; do not silently introduce nightly product requirements, lie about target atomics, or lower an existing support guarantee. Publish the MSRV increase with the implementation release, not as an already-completed result of this document.

### 16.2 Edition and dependency migration work

**MOD-03.** Review edition migration as a behavior-sensitive change. In particular, inspect temporary destruction/lock lifetimes, newly unsafe APIs, public interfaces, and edition-affected macros before adopting automatic suggestions. Existing runtime test helpers use process-global `std::env::set_var`/`remove_var`; Rust 2024 makes those calls unsafe. Prefer explicit configuration injection or child-process `Command::env` for the tests' actual need. An automatically inserted unsafe block is not a safety argument, and `forbid(unsafe_code)` boundaries shall remain intact. [R27, E42, E43]

Rust 2024's resolver improves Rust-version-aware selection; it does not prove `no_std`, atomics, deterministic numeric behavior, or firmware fit. Explicit workspace dependency features and separate target invocations remain required by BUILD-03/09. Review WASM link/import behavior too: Rust 1.96 changed undefined-symbol handling for `wasm32-unknown-unknown`. Exercise the actual `trust-wasm-analysis` bundle rather than weakening linker checks to hide migration failures. [E40, E41, E45]

**MOD-04.** Upgrade dependencies in reviewable families, preserving the full requested modernization scope. Allow breaking-version migrations when justified, but include their API/behavior changes and native acceptance work. Cargo-compatible patches and npm peer-compatible updates are candidates, not automatic proof. Review API changes even within `0.x` crate families; preserve exact pins when they encode a still-valid interoperability contract. Resolve transitive problems through maintained parent packages or reviewed replacements before introducing overrides. [E45]

| Dependency family | Work specific to this repository |
|---|---|
| Core collections, strings, errors, and portable math | Select `no_std`/allocation/atomic features explicitly. Updating `smol_str` to 0.3.6 does not remove `Arc`; apply MEM-10/11 ownership work instead of relying on the version bump. Recheck value size, clone/drop behavior, formatting, and numeric helpers on both MCU graphs. [E46] |
| HIR, parser, language protocol, and WASM | Salsa and other API migrations belong in their owning crates. Preserve query invalidation/cancellation, diagnostics, LSP interoperability, generated WASM/JavaScript integration, and the existing syntax/semantic corpus. Keep the compiler out of firmware. |
| Hosted protocols, TLS, I/O, and persistence | Review optional features and real protocol/device compatibility. The existing `deny.toml` lists exceptions involving OPC UA, hosted HTTPS/TLS, and Zenoh dependencies; reassess their actual resolved paths. The observed latest `opcua` is still 0.12.0, so maintenance remediation may require a separately reviewed stack migration. This document neither clears those exceptions nor approves a particular replacement. [R26, D05] |
| Simulation and numeric dependencies | The Rapier upgrade is a simulation behavior migration, including determinism and saved scenarios. Keep it separate from PLC math/executor changes so changed observations have an identifiable cause. |
| VS Code, frontend, and capture tools | Review TypeScript/Vite/language-client major changes, React/editor packages, peers, bundling, and test browser versions together. Match Node API typings to the minimum actual runtime each component supports; the registry's latest `@types/node` is not that runtime. Keep the existing VS Code support contract unless explicitly revised. |
| Git, vendored code, and build/release tools | Review the five OpenOT Git dependency declarations at their pinned revision, vendor patches, CI actions/images, tool versions, and generated assets. Record upstream provenance and local modifications; moving everything to upstream HEAD is not a reproducible update. |

All entries receive an `upgrade`, `replace`, or `retain` decision with a reason. “Already latest” is a version observation, not a security result. Retention is acceptable when the recorded compatibility or maintenance decision warrants it; missing review or failing validation is open work. Preserve advisory expiry/ownership policy and required checks. Do not use `npm audit fix --force`, broad Cargo patches, changed snapshots, or relaxed warnings merely to make the batch green.

### 16.3 Useful Rust features and limits

**MOD-05.** Adopt a language/library feature where it removes a concrete defect risk, clarifies ownership, or replaces necessary custom code. Confirm its minimum compiler, target availability, allocation/work behavior, and semantic effect. Modernization does not require rewriting already-clear code or using every newly stabilized feature. Some useful APIs below already work on 1.95; they are design options, not reasons by themselves to raise the compiler floor.

| Feature or idiom | Concrete use | Bound or review condition |
|---|---|---|
| Rust 2024 `let` chains | Flatten short dependent validation conditions where clearer than nested branches. | Prefer ordinary `match` when the error branches differ; review temporary lifetimes. [E43, E44] |
| Safe `slice::get_disjoint_mut` (stable since 1.86) | Access a small fixed number of distinct slots without a custom unsafe helper. | It checks bounds and overlap with quadratic work in the number of indices. Preserve legal IEC alias behavior using the appropriate sequential/copy path; this API must not redefine the language's aliasing rules. [E55] |
| `core::fmt::NumBuffer` and integer `format_into` (1.98) | Replace custom integer-to-text allocation in a bounded diagnostic or transport renderer when needed. | Retain structured fault codes in the engine; budget buffer/work and avoid adding rendering to the scan merely because formatting can be allocation-free. [E39] |
| `core::assert_matches!` (1.96) | Clear native assertions for admission/fault variants with payload checks. | Apply while authoring relevant tests; avoid unrelated mass rewrites. [E40] |
| Borrowed slices, checked conversions, `Option::take`, and `mem::replace` | Express prepared data, explicit absence, and ownership transfer using existing language/library mechanisms. | Preserve valid state on every return/error path; default values, value copies, and destructor effects still count against MEM-04/06/09. [E53] |

The 1.98 algebraic floating-point methods permit transformations that can change numeric results. They shall not replace PLC arithmetic, math imports, or threshold calculations under the existing numeric contract. An intentional numerical-contract change requires its own decision and Section 12 evidence. New raw-pointer/layout, variadic, or allocation APIs in newer Rust releases do not justify unsafe core code or bypassing bounded storage. [E38, E39]

Use existing standard facilities in the appropriate layer. For example, hosted code already uses `OnceLock`; that is not permission to add lazy first-use work to RUN. Async runtimes, Embassy, and ESP-IDF/FreeRTOS remain platform/service composition choices under Section 15.1. Their availability does not justify making VM opcodes async or changing common PLC scheduling.

### 16.4 Sequence and acceptance

M0U is a separate implementation scope, normally after A/B and before broad M2B. Preserve original, extracted-before-modernization and modernized source/build records with the saved artifacts/oracles. Freeze all M0U changes before its own consolidated batch. This sequence does not require a compiler/edition upgrade before extraction. An explicitly changed ordering still uses separate scopes and equivalent baselines; any new checkout follows the canonical AGENTS/skills bootstrap rule. A successful Rust 1.95 run does not validate 1.99, and neither result transfers automatically to a different firmware build.

**MOD-06.** For the separately authorized M0U scope, finish implementation and necessary tests before one deduplicated builder/platform batch. Include its affected runtime, syntax/HIR/LSP/protocol, isolated MCU graph/link, WASM/browser, extension and dependency/license/advisory checks. This is not Scope A's batch definition. Include physical qualification when making claims for the new tuple; older-board results remain evidence only for their recorded build. Existing release gates apply before a requested push/release. Failed/unavailable checks stay open and another run requires explicit authorization.

Modernization evidence shall freeze the actual tracked and nonignored new source,
deleted paths, and canonical instruction sources. Regenerate tracked assets shipped
inside the runtime or extension before freezing; their bytes remain source inputs.
Reject changed bytes, added source paths, file-kind changes and Unix executable-bit
changes during validation. Freeze regular-file versus symbolic-link identity and
the link target as well as resolved content; retain explicit missing-file records.
Unix executable bits come from the working tree, not only the Git index. Hosts
without Unix mode bits record that absence explicitly. A byte-only historical
snapshot lacks this identity contract and shall not be accepted by the current
checker. Instruction-directory inventory shall reject symbolic-link directories,
including configured roots and their ancestors inside the checkout, rather than
following them. Expected rendered diagrams and public-document
images are separate generated outputs with their own identities. Rust owns this
comparison. Source-freeze manifests shall be stored outside the canonical source
checkout; both creation and checking reject destinations that resolve inside it,
including symlink aliases. Creation shall refuse to replace an existing manifest.
Do not exempt a caller-selected source path from the inventory to accommodate the
manifest. Rust also owns decoding of the existing disposable-database runner's generated
environment file. Treat that file as data, reject malformed/duplicate/unexpected
entries, pass settings only to the gate's child process, and never print credentials.
The required real-database workflow shall invoke that Rust decoder instead of
loading generated credentials into the workflow environment or bypassing it with
the shell gate. Generated settings are authoritative: remove all accepted runner
and database names, including derived CA paths, from the child's inherited
environment before applying decoded values. Missing inputs shall not be satisfied
by stale parent settings. Unrelated build and evidence settings remain inherited.
These tooling contracts do not weaken product tests or establish qualification
from source review alone.

Selected CI tool versions shall replace older cached executables before the gate
uses them. The shared worker-import gate installs its locked frontend dependencies
before importing its build configuration. Browser launch/probe validation has a
bounded lifetime, reports the actual executable/version and startup diagnostics,
and terminates task-owned subprocesses on failure. Rust owns this lifecycle;
Node retains rendered HTML and transport wiring. These prerequisites preserve
every rendered fixture and assertion and do not extend a failing outer timeout.
The browser lifecycle command qualifies Unix-host process groups used by the
builder and Ubuntu editor jobs; unsupported hosts fail before launching a child.
Native Windows runtime CI remains separate from this rendered qualification.

The firmware build command shall retain its newly linked ELF and linker map in
the requested evidence directory and record both identities. A cached Cargo
success does not prove that an undeclared linker-map side effect still exists.
Request the map on the final binary link, require a non-cached binary artifact
and a new nonempty map, and reject occupied evidence destinations. Subsequent
inspection, footprint and installation consume that retained pair rather than
guessing a Cargo target path or accepting a map from an earlier link. These
artifact rules do not change the reviewed firmware flags or overflow policy.

The modernization deliverable is complete when every in-scope dependency/tool has a current disposition, all selected migrations and lockfiles are implemented, the support/MSRV/tool documentation agrees, and the applicable evidence passes. Report retained versions and exceptions plainly; do not label a qualified subset “all packages latest.” Saved PLC traces and NUM-05 outcomes must remain compatible across the selected build changes. Attribute performance changes according to PERF-01 rather than presenting compiler gains as evidence for extraction.

### A4 execution-cost and diagnostic contract

Preparation builds immutable owner/slot/member, initializer, edge-input and root
indexes once, and accounts their memory/work against preparation limits. An ordinary
store or reference lookup must not scan the complete program layout; frame entry
must not rescan the entire initializer table. Lookup work is bounded by the selected
index, inheritance/path depth and the values actually processed. One prepared
standard-library registry is reused for admission, instantiation and restart.

Dynamic-reference type discovery shall use a prepared storage-kind/slot index
when executing the prepared module. Keep every candidate alias in original
reference-table order, then check its path and physical invocation owner;
conflicting selected type metadata remains an error. Legacy or temporary modules
without that index retain the same full discovery semantics. Reject impossible
storage kinds, slots and paths before resolving an instance owner. Index lookup
and candidate/path visits are bookkeeping under TIME-08 and are not charged.

A native output transaction preserves atomic copy-back by staging or journaling
only its actual destination values, including aliases and suspended-frame targets.
Sampling stages only input-bound values. Sampling and output publication do work
proportional to the bindings and data actually encoded, never to unused bytes of
the admitted image; this is bookkeeping under TIME-08 and is not charged, except
the TEXT normalization of a sampled STRING/WSTRING value. A 3,000-
declaration program executing 2,000 scalar stores in a scan, a resource sampling
2,000 distinct scalar input bindings, and a resource with a 1 MiB marker image
and sparse bindings must run under the default work limit;
raising that limit is not a substitute for removing whole-state work.

There is one authoritative work budget per execution entry, shared across nested
calls, initializers and helpers. TIME-08 defines what it charges and TIME-09 which
allowance a construction entry uses. Allocation charges remain a separate quantity.
Physical deadline checks use a bounded work stride and explicit entry/completion
checks; charging each individual work unit does not itself call the physical clock.
For a cycle or typed engineering write, the completion deadline is checked after
fallible staging and immediately before committing outputs or the destination.
A failed deadline check must leave publication/destination state unchanged; there
is no fallible post-publication deadline check that reports failure after commit.
Native callbacks still cannot be forcibly interrupted by these cooperative checks.
Borrowed reference loads/stores must not allocate an owned path merely to run a
policy check. Native allocation assertions cover the hosted field-reference path.

Optional no_std caches are accelerators: a failed interior borrow is a cache miss,
not a runtime panic. Dedicated fault identities in spec 12 §11.5.8 distinguish
storage protections, lifetime/visibility violations and profile/resource rejection.
Runtime state groups lifecycle, work, process-image and construction bookkeeping;
internal VM representation is exposed only through the hosted compatibility facade
and documented portable entry points.

A4 correction evidence includes 2.0 execution of TOF, TP, counters, triggers,
bistables, falling edges, hierarchical I/O, an injected mid-cycle deadline and a
forged dynamic initializer store denied outside staging. Physical board replay
belongs to scopes B/E and does not form part of RTP-A4-02 software closure.

## 17. Rust design patterns for this runtime

A4 execution ownership: each source-free invocation has a checked live activation
identity that no other activation of its top-level entry uses (§4.3.1). A nested
call temporarily transfers its caller's local vector
into the engine's reference-addressable storage, then restores that same vector on
both successful and failed return. No local snapshot is substituted for live aliasing.
References to the current activation resolve against its active frame; references to
suspended ancestors resolve against the transferred storage. Releasing an activation
invalidates its references. Initialization staging has a distinct activation identity,
and recursive aggregate lifetime checks apply before writes, returns and commits.
Legacy hosted sentinel references remain confined to the 1.x compatibility adapter.



The **Rust Design Patterns** book is a useful community reference for tradeoffs and idiomatic implementation. Rust's API Guidelines, Edition Guide, and Embedded Rust Book provide complementary guidance. The choices below are truST design recommendations derived from those sources and the reviewed code; the books do not prescribe a PLC architecture or prove this implementation. [E48–E55]

**DESIGN-01.** Choose a pattern to solve a named problem at an existing boundary. Prefer direct structs, enums, functions, ownership, and small traits; introduce an abstraction only when it clarifies current responsibilities or enforces a required invariant. The shared engine and thin adapters remain the architecture. Clearer code and preserved behavior take priority over line count, pattern count, or speculative future flexibility.

| Pattern / idiom | Where it fits this plan | Keep the implementation small and correct |
|---|---|---|
| Validated construction; a small typestate boundary | `DecodedCandidate` becomes an executable prepared module only through the checked LOAD-07/09 preparation path. Private fields and `Result` constructors prevent a production bypass. | Reuse the real validator. Types distinguish raw and admitted data, while bytecode/resource checks still occur at runtime. No general typestate framework is required. [E52, E54] |
| Newtypes and meaningful enums | Distinct logical/physical time, durations, program/slot/type identities, and generation-aware handles in Sections 6/7/11. | A type alias does not provide this distinction. Validate conversion, width, wrap, and generation at boundaries; preserve the explicit wire encoding. Use a nonzero type only when zero is actually forbidden. [E49] |
| Exclusive ownership with borrowed immutable data | One owner of `ExecutionState` borrows `PreparedModule` metadata; compact IDs address prepared storage under MEM-10/11. | Keep thread synchronization in the hosted owner/adapter where required. Avoid cloning to silence the borrow checker, while retaining PLC value-copy, snapshot, and lifetime semantics. [E53] |
| Small mechanism traits and explicit composition | Implement clock, process-image I/O, persistence, waiting, and supervision ports in host/F401/ESP32 adapters. | Inject concrete implementations when composing the runner. A borrowed `&mut dyn Port` does not require heap allocation; choose static or dynamic dispatch where its actual call/code-size cost matters. Do not parameterize every opcode or add a dependency-injection container. [E50] |
| Enums and exhaustive transitions | Runtime STOP/RUN/FAULT, installation candidates, and generation-switch results. | Use explicit transition functions and the existing state contracts. Runtime events still need runtime checks; compile-time types are most useful at construction boundaries, not as a second controller-state model. [E49, E54] |
| RAII and explicit fallible completion | Scoped hosted resources, installation staging, and off-control-path generation retirement. | Keep required persistence/output commit explicit and error-reporting. `Drop` must not introduce blocking I/O, hidden flushes, allocator work, or unbounded destruction on bounded paths. [E52] |
| Move/take/replace instead of incidental clones | Ownership transfer and reuse of prepared scratch/state where lifetimes allow it. | Account for replacement defaults, error recovery, and dropped old values. Never turn a required independent PLC value into shared mutable storage just to remove a clone. [E53] |
| Plain configuration, with a builder only when useful | Board/engine configuration and preparation outside RUN. | A constructor plus a configuration struct is sufficient for small APIs. Add a builder only when real optional/dependent inputs make it clearer; keep validation centralized and do not add a builder dependency by default. [E51] |

**DESIGN-02.** Type design shall reinforce the existing memory, admission, fault, time, and generation contracts without replacing their runtime checks. Public APIs shall make ownership and fallibility apparent. Keep domain fault/error records independent of human-readable host formatting and transport serialization; required diagnostics stay fixed and bounded. Place malformed-input, aliasing/copy, capacity, and state-transition assertions in the native owning tests when those behaviors change. Do not write tests that merely assert the presence of a pattern or wrapper.

**DESIGN-03.** Review each shared-core/platform change against these boundaries and the repository's architecture checks. Keep preparation separate from bounded execution, transport separate from PLC policy, and one shared implementation of IEC semantics. Use existing modules and crates unless another boundary has a concrete responsibility. Maintain relevant ownership/data-flow diagrams with implementation. General backend registries, generic state-machine engines, visitor frameworks for every opcode, broad `Arc<Mutex<_>>` conversion, and whole-VM async conversion need an actual requirement; none is part of this plan.

Apply the Ponytail simplicity guidance already recorded in AGENTS.md together with these choices. Preserve requested scope, error handling, useful modules, and acceptance evidence. Modern syntax and shorter code are useful only when they make the required behavior easier to understand and maintain.

---

## Appendix A — Source register

Repository references R01–R19 retain commit `be8d81a4a7ab16ca7554b8be0f4723161ec1a47b`. R20–R37 record 9 October source checks at `9a15065725c17da2c912055f1509368d3fd01d6c`, before the corresponding specification edits; dependency-source rows identify locked versions separately. Use the original base URL for R01–R19 and the recorded current HEAD for later repository paths. These are source findings, not a full audit or reproduced execution evidence.

Repository base URL:

```text
https://github.com/johannesPettersson80/trust-platform/blob/be8d81a4a7ab16ca7554b8be0f4723161ec1a47b/
```

| Reference | Repository path / reviewed area |
|---|---|
| R01 | `Cargo.toml` — workspace members, dependencies, edition/MSRV, release settings. |
| R02 | `crates/trust-runtime-core/src/lib.rs` — portability boundary and modules. |
| R03 | `crates/trust-runtime-core/Cargo.toml` — default/std/hir feature structure and dependencies. |
| R04 | `crates/trust-runtime/Cargo.toml` — hosted product dependencies/features. |
| R05 | `crates/trust-runtime/src/lib.rs` — host ownership and compatibility surface. |
| R06 | `crates/trust-runtime/src/runtime/core.rs` and its included submodules — host Runtime state; the reviewed top-level file has 151 lines. |
| R07 | `crates/trust-runtime/src/runtime/vm/mod.rs`, lines 1–240 — dispatch dependency and VM metadata. |
| R08 | `crates/trust-runtime-core/src/vm/stack.rs` — operand stack storage and push behavior. |
| R09 | `crates/trust-runtime-core/src/value/types.rs`, lines 1–230; `value/mod.rs` — allocated compound model and HIR-gated helpers. |
| R10 | `crates/trust-runtime/src/io/driver.rs` — process-image and health contracts. |
| R11 | `crates/trust-runtime/src/scheduler.rs`; `scheduler/clock.rs`, lines 1–180 — hosted runner and clock responsibilities. |
| R12 | `crates/trust-runtime/src/runtime/cycle.rs`, lines 1–280 — cycle order, debug hooks, retain path, task execution. |
| R13 | `docs/internal/testing/checklists/runtime-core-host-split-execution-checklist.md` — opening scope/non-goals and Phase 1 behavior-lock sections. |
| R14 | `crates/trust-runtime-core/src/bytecode/mod.rs`, lines 1–150; `crates/trust-runtime/src/bytecode/mod.rs` — version, reader/errors, existing format ownership. |
| R15 | `crates/trust-runtime/tests/runtime_core_behavior_lock.rs`, lines 1–190 — compiler-built fixture initialization and I/O boundary fixture. |
| R16 | `crates/trust-runtime/src/runtime/vm/budget.rs` — instruction-budget accounting. |
| R17 | `crates/trust-runtime/src/runtime/io_subsystem.rs`, lines 1–220 — fault-output attempts and reporting. |
| R18 | `crates/trust-runtime-core/src/vm/mod.rs`, lines 1–180 — shared helpers and tests. |
| R19 | `crates/trust-runtime/src/runtime/online_change.rs` — pinned implementation/contract examined in the 8 October research review; scheduler-boundary replacement, warm restart, and retain handling. |
| R20 | `crates/trust-runtime/src/runtime/bytecode.rs`, especially `apply_bytecode_module`, `apply_resource_metadata`, and `validate_task` — loading assumes programs/instances already exist. |
| R21 | `crates/trust-runtime/src/runtime/vm/local_init.rs` and `local_init/expr.rs`; `crates/trust-runtime-core/src/bytecode/format/refs_consts.rs` — HIR/harness initialization dependency and constant-only `init_const_idx` metadata field. |
| R22 | `crates/trust-runtime/src/memory.rs` — named storage and `RwLock` lookup caches. |
| R23 | `crates/trust-runtime/src/stdlib/numeric.rs`, especially `unary_real` and `expt` — promoted `f64` evaluation and hosted math functions. |
| R24 | `Cargo.lock`, workspace/core manifests, and locked `smol_str` 0.2.2 `src/lib.rs` — direct/transitive `Arc` dependency; actual target graph remains to be built. |
| R25 | Root/workspace and fuzz Cargo manifests; `editors/vscode`, `crates/trust-runtime/web/ide-frontend`, and `scripts/captures` package manifests/lockfiles; `.github/workflows/{ci,release,docs-captures,demo-pages,salsa-hardening}.yml`; `justfile` — compiler/MSRV/edition/resolver, package and CI tool baselines. D05 lists the 21 inventoried package manifests. |
| R26 | `deny.toml`, Cargo Git declarations, and `[patch]`/vendor configuration — existing advisory exceptions and source policy, not a newly executed audit. |
| R27 | `crates/trust-runtime/src/runtime/vm/register_ir/tests/support.rs`, `runtime/vm/register_ir/tests/tier1/state_deadline_buffers.rs`, hosted OPC UA/OpenOT test helpers — process-global environment mutation relevant to Rust 2024 migration. Hosted security/trace/web sources also already use `OnceLock`. |
| R28 | Core `program_model/ops/numeric_arith.rs`, `ops/time_ops.rs`, `ops.rs` and numeric promotion helpers — floating pow/trunc calls, finite/narrowing checks, and native mixed-type/overflow tests. |
| R29 | Core `program_model/{expr,initializers}.rs`, `value/defaults.rs`, `bytecode/{mod,format/pou,format/types,format/refs_consts}.rs`; host `runtime/vm/local_init*`; specification 12 §§4.2/6.11/7.11/8 — HIR initializer execution, address-keyed cache, existing metadata, and version/unknown-section rules. |
| R30 | Host `runtime/vm/{call,frames,stack}.rs`; core `vm/limits.rs`, `bytecode/limits.rs`, and `value/types.rs` — native recursion, dynamic storage, host-scale limits, and target layout measurement needs. |
| R31 | Host local-init/call/stdlib/error/stack paths and `memory.rs`; core `value/types.rs`, `vm/const_pool.rs`, `error.rs`, `retain.rs` — allocation/refcount/name-lookup sites summarized in Appendix E. |
| R32 | Host `runtime/vm/register_ir.rs` and its lowering/interpreter/tier modules; `docs/internal/testing/checklists/architecture-improvements.md`, ARCH-VM-19/20/27/28/31 — optimized hosted baseline, preparation/profiling split, and historical benchmark criteria. |
| R33 | `runtime/vm/dispatch.rs`, `scheduler/clock.rs`, resource runner/handle, `runtime/cycle.rs`, retain snapshot/store/codec — 32-instruction stack polling, no-op hosted wake, same-thread supervision, synchronous pre-output persistence. |
| R34 | `runtime/core.rs`, host manifest, and specifications 11/12 — unconditional hosted composition, inaccurate clock-only portability sentence, and current versus planned format contracts. |
| R35 | Core `value/types.rs`, `retain.rs`, `vm/const_pool.rs`, and applicable tests; cached `indexmap` 2.14.0 `src/map.rs` and `rustc-hash` 2.1.2 `src/lib.rs` — no_std hasher/constructor requirements, std-only aliases, ordered behavior and exposed map APIs. |
| R36 | Host `bytecode/{format/module,decode,validate,encode,metadata}.rs` and submodules; reader/util compatibility re-exports, runtime apply/VM, six version-assumption integration surfaces and the tracked OSCAT `.stbc` fixture — complete relocation/version scope and crc32fast use. |
| R37 | Cargo.lock and cached `libm` 0.2.16 manifest/architecture sources, `crc32fast` manifest — existing libm resolution through glam/num-traits/simba, default arch selection, and the additional no_std CRC dependency edge. |

External references E01–E04 retain the 6 October provenance, E05–E23 the 8 October research, and E24–E62 the 9 October platform/modernization reviews. E59/E63 were consulted for the follow-up numeric qualification. Older entries are not asserted to be wholly refreshed; none supplies truST execution measurements.

**E01 — Embedded Rust Book, no_std.** Distinguishes the portable core from hosted facilities and optional allocation.

```text
https://doc.rust-lang.org/stable/embedded-book/intro/no-std.html
```

**E02 — embedded-hal 1.0 documentation.** Peripheral driver traits, fallible APIs, scope boundaries, and companion I/O crates.

```text
https://docs.rs/embedded-hal/1.0.0/embedded_hal/
```

**E03 — Cargo features and dependency resolution.** Dependency defaults and feature unification; separate invocations for isolated feature sets.

```text
https://doc.rust-lang.org/cargo/reference/features.html
https://doc.rust-lang.org/cargo/reference/resolver.html
```

**E04 — rustc target documentation.** Cortex-M4/M7 bare-metal target family and CPU/FPU distinctions.

```text
https://doc.rust-lang.org/rustc/platform-support/thumbv7em-none-eabi.html
```


### Design input references

Historical inputs and artifact hashes are preserved in the
[research notes](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/research-notes.md). They are
non-normative provenance; no build or implementation step depends on files in a
personal directory.

**D01 — Original proposal.** Version 0.2; archived identity in the research notes.

**D02 — Architecture research.** The 8 October research review and its amendment mapping are retained in the notes.

**D03 — Version 0.3 input.** Historical design input; superseded by this specification.

**D04 — Version 0.4 input.** Earlier target/implementation review; superseded decisions are identified in the review archive.

**D05 — Dated dependency snapshot.** [Registry inventory](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/trust-runtime-modernization-inventory-2026-10-09.json), SHA-256 `6a088873d343cced6c536442fdd32e63cf0687017c64bf62ad12cea4d1e9f6d0`. The 9 October snapshot covers 74 direct registry crates, 30 npm packages and five Git declarations across 21 manifests. Refresh candidates in M0U; this is not a resolved upgrade set or advisory audit.

**D06 — Version 0.5 and earlier review.** Historical modernization input and the 17-finding v0.4 review; archived with their original evidence limitations.

**D07 — Version 0.6 and follow-up review.** The eight-finding review, source checks, dispositions and original v0.6 hash are recorded in the research notes.

The following primary sources were cited in D02 as consulted on 8 October 2026. They support design rationale, not newly reproduced tests, release compatibility, or a certification claim. Historical/archived material is identified. This revision incorporates that supplied research rather than claiming another online verification.

| Reference | Source and relevant scope | Address |
|---|---|---|
| E05 | CODESYS, device-manufacturer overview: modular runtime and native application generation. | `https://www.codesys.com/device-manufacturers/why-codesys/` |
| E06 | WAMR maintainers, project README and platform-porting guide: engine/product/compiler boundaries and execution modes. Component footprints are not truST firmware estimates. | `https://github.com/wasm-micro-runtime/wasm-micro-runtime` ; `https://github.com/wasm-micro-runtime/wasm-micro-runtime/blob/main/doc/port_wamr.md` |
| E07 | Beremiz project overview: compilation through C/native runtime organization. | `https://beremiz.readthedocs.io/en/latest/overview.html` |
| E08 | IronPLC runtime overview: bytecode and cooperative scheduling. Not evidence of industrial maturity. | `https://www.ironplc.com/reference/runtime/overview.html` |
| E09 | Wasmi Labs, execution-engine redesign, 28 May 2024: historical external/internal representation separation. | `https://wasmi-labs.github.io/blog/posts/wasmi-v0.32/` |
| E10 | ROS 2 design guidance, introduction to real-time systems: historical preparation/timed-execution guidance. | `https://design.ros2.org/articles/realtime_background.html` |
| E11 | CODESYS task documentation: priority/scheduling choices. | `https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_f_reference_task.html` |
| E12 | CODESYS bus-cycle documentation: task buffers versus bus transfer and I/O consistency. | `https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_buscycle_task.html` |
| E13 | Wasmtime Config API: fuel/epoch mechanisms and blocking native-call limits. | `https://docs.wasmtime.dev/api/wasmtime/struct.Config.html` |
| E14 | Rust f32 documentation: numeric/NaN behavior. | `https://doc.rust-lang.org/core/primitive.f32.html` |
| E15 | Wasmtime deterministic-execution guidance: numeric/import/environment contracts. | `https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html` |
| E16 | Embassy framework overview: platform/executor choices and cooperative execution. | `https://embassy.dev/` |
| E17 | Wasmtime Pulley interpreter: internal execution representation. | `https://docs.wasmtime.dev/examples-pulley.html` |
| E18 | CODESYS online-change documentation: pointer/relocation cautions and restart semantics different from truST's pinned contract. | `https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_online_change.html` |
| E19 | Linux kernel real-time hardware guidance: cache/memory/platform interference. | `https://docs.kernel.org/core-api/real-time/hardware.html` |
| E20 | Microsoft driver scheduling guidance: Windows preemption/timing limitations, not qualification of a particular real-time extension. | `https://learn.microsoft.com/en-us/windows-hardware/drivers/kernel/always-preemptible-and-always-interruptible` |
| E21 | Apple Kernel Programming Guide, archived: historical soft-real-time scheduling discussion, not current-release qualification evidence. | `https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/KernelProgramming/scheduler/scheduler.html` |
| E22 | Wasmtime minimal embedding: separation of execution from shipped compilation. Configuration-specific sizes are not transferable. | `https://docs.wasmtime.dev/examples-minimal.html` |
| E23 | MCUboot design: image validation and interrupted updates, not a complete PLC application authorization protocol. | `https://docs.mcuboot.com/design.html` |

Additional primary sources consulted on 9 October 2026:

| Reference | Source and relevant scope | Address |
|---|---|---|
| E24 | ST, NUCLEO-F401RE product page: board model, expansion, onboard ST-LINK. | [NUCLEO-F401RE](https://www.st.com/en/evaluation-tools/nucleo-f401re.html) |
| E25 | ST, STM32F401RE product page and STM32F401xD/xE datasheet: CPU/FPU, flash/SRAM capacities, peripherals. | [Product](https://www.st.com/en/microcontrollers-microprocessors/stm32f401re.html); [datasheet](https://www.st.com/resource/en/datasheet/stm32f401re.pdf) |
| E26 | ST UM1724, Nucleo-64 MB1136: SWD/ST-LINK, board routing, LED/button/UART and solder-bridge configuration. Actual board revision must still be checked. | [UM1724](https://www.st.com/resource/en/user_manual/um1724-stm32-nucleo64-boards-mb1136-stmicroelectronics.pdf) |
| E27 | ST RM0368: STM32F401 memory/flash, timers, watchdog, debug and peripheral behavior. | [RM0368](https://www.st.com/resource/en/reference_manual/rm0368-stm32f401xbc-and-stm32f401xde-advanced-armbased-32bit-mcus-stmicroelectronics.pdf) |
| E28 | stm32-rs maintainers, `stm32f4xx-hal`: `stm32f401` device support; exact HAL/PAC version still to be pinned. | [stm32f4xx-hal](https://github.com/stm32-rs/stm32f4xx-hal) |
| E29 | Espressif, Rust hardware/tooling guidance: RISC-V versus Xtensa and C3 bare-metal target setup. | [Architectures](https://docs.espressif.com/projects/rust/book/introduction/hardware-overview.html); [C3 tooling](https://docs.espressif.com/projects/rust/no_std-training/02_2_software.html) |
| E30 | Rust 1.95.0 RV32IMC target definition: `atomic_cas = false`; source-level constraint, not a truST build result. | [Pinned target source](https://raw.githubusercontent.com/rust-lang/rust/1.95.0/compiler/rustc_target/src/spec/targets/riscv32imc_unknown_none_elf.rs) |
| E31 | `portable-atomic` maintainers: optional CAS/critical-section support and `portable-atomic-util`; an implementation option requiring platform review. | [API and feature guidance](https://docs.rs/portable-atomic/latest/portable_atomic/) |
| E32 | Rust `libm` maintainers: portable math functions for both float widths; no claim of equivalence to truST's current numeric results. | [libm](https://docs.rs/libm/latest/libm/) |
| E33 | Espressif, Rust ecosystem: `esp-hal`, radio runtime requirements, and `esp-rtos` integration. | [Crate overview](https://docs.espressif.com/projects/rust/book/introduction/ancillary-crates.html) |
| E34 | esp-rs maintainers, ESP-IDF Rust bindings/HAL/services: alternative platform integration and dependency boundary. | [ESP-IDF Rust workspace](https://github.com/esp-rs/esp-idf) |
| E35 | Earlier ESP-IDF interrupt guidance for its documented ESP32 configuration; background on flash/cache and IRAM handling, not qualification of the selected C6 bare-metal stack. | [Interrupt allocation](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/intr_alloc.html) |
| E36 | Earlier ESP32-C3-DevKitM-1 proposal: module/flash, USB-UART, pin/strapping details. The v0.6 first ESP32 proposal is C6; neither board's possession is asserted. | [DevKitM-1](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c3/esp32-c3-devkitm-1/user_guide.html) |
| E37 | ST AN4839: Cortex-M7 cache/DMA coherence for an optional later H7 profile; not the F401 memory model. | [AN4839](https://www.st.com/resource/en/application_note/DM00272913-.pdf) |

Additional modernization and Rust design sources consulted on 9 October 2026:

| Reference | Source and use | Primary reference |
|---|---|---|
| E38 | Rust Release Team: current stable compiler and 1.99 API changes. | [Rust 1.99.0](https://blog.rust-lang.org/2026/10/01/Rust-1.99.0/) |
| E39 | Rust Release Team: integer formatting and algebraic floating-point semantics. | [Rust 1.98.0](https://blog.rust-lang.org/2026/08/20/Rust-1.98.0/) |
| E40 | Rust Release Team: `assert_matches!` and WASM undefined-symbol behavior. | [Rust 1.96.0](https://blog.rust-lang.org/2026/05/28/Rust-1.96.0/) |
| E41 | Rust Edition Guide: edition selection and Rust-version-aware resolver 3, including virtual workspaces. | [Rust 2024](https://doc.rust-lang.org/edition-guide/rust-2024/index.html), [Cargo resolver](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html) |
| E42 | Rust Edition Guide: process environment mutation becomes unsafe; automatic migration does not establish safety. | [Newly unsafe functions](https://doc.rust-lang.org/edition-guide/rust-2024/newly-unsafe-functions.html) |
| E43 | Rust Edition Guide: `if let` temporary lifetimes and destructor/guard review. | [Temporary scope](https://doc.rust-lang.org/edition-guide/rust-2024/temporary-if-let-scope.html) |
| E44 | Rust Edition Guide: edition-gated `let` chains. | [Let chains](https://doc.rust-lang.org/edition-guide/rust-2024/let-chains.html) |
| E45 | Cargo maintainers: feature unification/defaults and SemVer compatibility rules. | [Features](https://doc.rust-lang.org/cargo/reference/features.html), [SemVer compatibility](https://doc.rust-lang.org/cargo/reference/semver.html) |
| E46 | Rust 1.99 target source and `smol_str` 0.3.6 implementation: upgrading does not remove the atomic ownership issue. | [RV32IMC target](https://raw.githubusercontent.com/rust-lang/rust/1.99.0/compiler/rustc_target/src/spec/targets/riscv32imc_unknown_none_elf.rs), [smol_str source](https://docs.rs/smol_str/0.3.6/src/smol_str/lib.rs.html) |
| E47 | Node.js maintainers: LTS/Current/EOL status and observed latest LTS patch. | [Node.js releases](https://nodejs.org/en/about/previous-releases) |
| E48 | Rust Design Patterns maintainers: pattern tradeoffs; community implementation guidance. | [Book introduction](https://rust-unofficial.github.io/patterns/), [Pattern selection](https://rust-unofficial.github.io/patterns/patterns/index.html) |
| E49 | Newtypes, meaningful types, and enum API guidance. | [Newtype](https://rust-unofficial.github.io/patterns/patterns/behavioural/newtype.html), [Rust API Guidelines: type safety](https://rust-lang.github.io/api-guidelines/type-safety.html) |
| E50 | Small interchangeable mechanisms and borrowed dynamic dispatch. | [Strategy](https://rust-unofficial.github.io/patterns/patterns/behavioural/strategy.html), [On-stack dynamic dispatch](https://rust-unofficial.github.io/patterns/idioms/on-stack-dyn-dispatch.html) |
| E51 | Builder tradeoffs and staged object construction. | [Builder](https://rust-unofficial.github.io/patterns/patterns/creational/builder.html) |
| E52 | Scoped resource ownership, validated constructors, and dependable destructor behavior. | [RAII](https://rust-unofficial.github.io/patterns/patterns/behavioural/RAII.html), [Rust API Guidelines: dependability](https://rust-lang.github.io/api-guidelines/dependability.html) |
| E53 | Borrowing and explicit ownership transfer; avoid incidental cloning. | [Cloning to satisfy the borrow checker](https://rust-unofficial.github.io/patterns/anti_patterns/borrow_clone.html), [mem::replace](https://rust-unofficial.github.io/patterns/idioms/mem-replace.html) |
| E54 | Embedded Rust Book: compile-time construction/state invariants and typestate. | [Typestate programming](https://docs.rust-embedded.org/book/static-guarantees/typestate-programming.html) |
| E55 | Rust library documentation: safe checked disjoint mutable slice access and its work bounds. | [slice::get_disjoint_mut](https://doc.rust-lang.org/std/primitive.slice.html#method.get_disjoint_mut) |
| E56 | Espressif's documented stable bare-metal C6/H2 target and Rust 1.99 IMAC target source. | [ESP Rust toolchains](https://docs.espressif.com/projects/rust/book/getting-started/toolchain.html), [RV32IMAC source](https://raw.githubusercontent.com/rust-lang/rust/1.99.0/compiler/rustc_target/src/spec/targets/riscv32imac_unknown_none_elf.rs) |
| E57 | Espressif C6 device and proposed DevKitC-1 board; separate HP/LP memory and board/module configuration. | [C6 datasheet v1.5](https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf), [DevKitC-1 guide](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32c6/esp32-c6-devkitc-1/user_guide.html) |
| E58 | libm maintainers: observed 0.2.16 API and architecture/intrinsic feature selection; not a cross-target accuracy certificate. | [libm documentation](https://docs.rs/libm/latest/libm/), [configuration source](https://docs.rs/crate/libm/latest/source/configure.rs) |
| E59 | Rust floating-point library contract: operation-specific guarantees and unspecified precision of power/transcendental methods. | [f64 documentation](https://doc.rust-lang.org/std/primitive.f64.html) |
| E60 | Pierre Roux, 2014, formal double-rounding results with format/rounding hypotheses, including underflow. | [Innocuous Double Rounding of Basic Arithmetic Operations](https://jfr.unibo.it/article/view/4359) |
| E61 | ST DS10086 Rev 5 §3.16/Table 45 and RM0368 Rev 6 §§3.3/3.5: backup registers, erase-sector layout, operation timing and stalled flash reads. | [Official datasheet](https://www.st.com/resource/en/datasheet/stm32f401re.pdf), [Official reference manual](https://www.st.com/resource/en/reference_manual/rm0368-stm32f401xbc-and-stm32f401xde-advanced-armbased-32bit-mcus-stmicroelectronics.pdf) |
| E62 | IEC 61131-3:2013 §6.6.2.5.8, Tables 28/29; variable/POU initialization context in Tables 14/19/40/47/48. Numerical accuracy dependencies must be stated; no universal ULP bound is prescribed. | Local standard text `docs/internal/standards/iec61131-3.txt`, numerical clause around lines 5762–5890; copyrighted standard is not added to Git. |
| E63 | Rust Reference numeric types, complementing operation-specific library contracts and recorded floating-point premises. | [Numeric types](https://doc.rust-lang.org/reference/types/numeric.html) |
| E64 | Pinned cortex-m-rt 0.7.5 linker script: vector placement, `_stext`, read-only data and `.data` load address constraints. | [Startup linker source](https://docs.rs/crate/cortex-m-rt/0.7.5/source/link.x.in) |
| E65 | LLVM address-significance metadata and LLVM 22.1.2 ELF ICF implementation; section folding is broader than Rust function-pointer comparisons alone. | [Address-significance tables](https://llvm.org/docs/Extensions.html#sht-llvm-addrsig-section-address-significance-table), [LLD ICF source](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.2/lld/ELF/ICF.cpp) |
| E66 | Rust documents that function-pointer address equality is not a unique function identity; this does not prove unrestricted whole-image folding safe. | [fn_addr_eq](https://doc.rust-lang.org/std/ptr/fn.fn_addr_eq.html) |
| E67 | Rust 1.95 supports source path-prefix remapping. It is a normalization measure, not by itself proof of reproducible firmware. | [Pinned compiler options](https://raw.githubusercontent.com/rust-lang/rust/1.95.0/src/doc/rustc/src/command-line-arguments.md), [Path remapping](https://doc.rust-lang.org/rustc/remap-source-paths.html) |
| E68 | Rust ownership and builder guidance: separate construction from use and transfer ownership without a surviving mutable borrow. Consulted 11 October 2026; design guidance, not PLC qualification. | [Rust Book: references and borrowing](https://doc.rust-lang.org/book/ch04-02-references-and-borrowing.html), [Rust API Guidelines: builders](https://rust-lang.github.io/api-guidelines/type-safety.html#builders-enable-construction-of-complex-values-c-builder) |
| E69 | CODESYS distinguishes one-time writes and persistent forces with defined execution timing. Its exact task-boundary policy is not adopted by truST. Consulted 11 October 2026. | [Forcing and writing variables](https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_forcing_values.html) |
| E70 | Beckhoff documents address changes during online change and pointer update conditions. This motivates explicit binding validity; truST retains its own warm-restart contract. Consulted 11 October 2026. | [POINTER](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2529453451.html), [Online change](https://infosys.beckhoff.com/content/1033/tc3_plc_intro/2528041355.html) |

## Appendix B — Revision history

| Version | Date | Change |
|---|---|---|
| 0.69 | 25 October 2026 | A chip's panic for want of heap says so, and a chip counts what a program keeps beside its figure (the portability checklist's T1 bench). §5.1.1: the debugger's buffer of stops of a program whose record enables debugging is counted with its figure at the install and the load (200 stops took 17,860 bytes of the C6's heap; the bench's debug program passed the check with Wi-Fi and ran out of heap at its start), and after its I/O drivers are claimed the heap must still hold the working memory, the checkpoint buffer and the debugger's buffer; the checkpoint buffer is taken without a panic when the heap has no block for it; `capabilities.heap` reports the chip's heap as it stands. TARGET-08: the reset record of a panic of an allocation that found no room holds `no heap for <bytes> B, <free> free`, the request and the free bytes, instead of the allocator's location, which named only `alloc.rs`: the bench's debug program with four drivers ran out of heap on a chip with Wi-Fi, and the record did not say how much it asked for. D.2: the drivers' bench numbers (ADC1, LEDC into PCNT, TWAI self-test), ADC1's readings disturbed while Wi-Fi runs (open), and the `modbus-tcp` driver on the C6 over a client link of the chip's network with the computer's scan-side deadline, benched against a server on the Pi. |
| 0.70 | 25 October 2026 | The `mqtt` driver on the chips (the portability checklist's S7). §11.1: a chip keeps smaller bounds on the MQTT driver's queue, by messages and payload bytes, on its packets and on its outgoing bytes, with what a handoff, a session's start and a keep alive do when the bytes do not fit. MEM-12: after the drivers are claimed the heap must also hold what they may still take while they run, and a driver takes its fixed buffers at its claim. D.2: the C6's `mqtt` driver, stepped by the idle work between the scans, its bounds, a broker named by a host name looked up with the chip's name servers, its orderly stop, and TLS and symbolic `mappings` refused as not yet on the C6; the `modbus-tcp` link's queues of two frames. |
| 0.71 | 26 October 2026 | The S7 MQTT bench (`s7m/run1`, `run2`) found two ways a chip's second install of a program failed for memory. MEM-12: a chip takes the checkpoint buffer, its checkpoint store's largest payload, at boot and lends it to each program that keeps retained values, so a start never asks a fragmented heap for that block; the memory for programs no longer keeps it aside. D.2: a dropped `modbus-tcp` or `mqtt` driver waits up to 200 ms for its connection to close in order and gives its socket back, so the program loaded next finds the memory free. |
| 0.68 | 25 October 2026 | Drivers, pairings and installs on the chips (the portability checklist's T1, S5, D1 and the documentation review; the owner, 25 October 2026: "do whats professional, compare to twin at and codesys and it must follow iec standard. so you deside. please finish the complete checklist"). §5.1.1: record version 2 adds section 8, each I/O driver's `params` as JSON, so that a chip runs every driver it carries out with a computer's keys, defaults and checks; a reader takes versions 1 and 2. D.2: the `analog`, `pwm`, `counter` and `can` drivers on the C6's ADC1, LEDC, PCNT and TWAI; the heap figures corrected to 180,160 bytes; GPIO24 to GPIO30 reserved for the SPI flash (H.2 reason `flash`); the pairings in `pair_a` at 0x7F6000 and `pair_b` at 0x7F7000, 4 KiB each, taken from the program store, whose slots are now 2,060 KiB at 0x3F0000 and 0x5F3000; a pairing write is the second flash write a running resource allows, measured on the bench. H.2: the layout keys `pairing_a` and `pairing_b`; H.5 rule 7 names the device settings and the pairings with the boot counter. TARGET-02: `ssid` is required in a given `[network.wifi]`. TARGET-03: the C6 needs 8 MB of flash. TARGET-04: `firmware install --reset-settings` erases the device settings and the pairings, the way back to a chip whose control token is lost. H.3: pairing is part of `access`, not `cloud`; the C6 holds `debug` and `deploy`, as benched on 24 October 2026. §11.3: an online change on a chip keeps the running program's drivers with its lines, and counts a binding that shares a byte with a driver's entry as wired. |
| 0.67 | 25 October 2026 | A load in the running loop (the portability checklist's L3). D.2, MEM-12: a `restart` that loads a newer program, or an install with a restart, measures the memory for programs again before it reads the program and refuses one that no longer fits; on the router, the bench's install with a restart panicked in the running loop, where the same program loaded at the next boot. The reset record keeps the end of a panic location longer than it, after `...`; it kept `panic`, which hid where that panic was. |
| 0.66 | 25 October 2026 | The memory a program has on a chip with Wi-Fi, and a boot that a program's load ended (the portability checklist's L3). D.2: the radio's arena is 56 KiB, the bench's peak of 47,864 bytes under load with a fifth more; it was 64 KiB. The network takes 38,588 bytes of the heap besides the arena, measured at boot; the text said about 26 KiB. PORT-06: the busy reply carries the `error_code` `server_busy`, and a client whose first request on a connection gets it connects again after 50, 100, 200, 400 and 800 ms; the bench's `install` right after a `shutdown` found the chip still closing the connection while it saved its retained values. PORT-06: the chip derives a WPA2 passphrase's key at boot, before its program starts; the radio's driver derived it at the first join and stalled the reference program's scans for about 0.85 seconds at every boot (ControlTask missed 86 activations of 10 ms; none with the 64-digit key). TARGET-08: a boot that a reset ended while it loaded the installed program does not load it again; the next boot leaves the program unloaded and the resource faulted as the reset leaves a program, and a `restart` loads it again. The bench installed a debug image whose figure (specification 44 §10.4, which 0.29 there makes count what a load keeps) let a chip with Wi-Fi admit it: its load ran out of heap, panicked, and the chip reset at every boot, about 470 times, until its device settings were erased. |
| 0.65 | 25 October 2026 | The chip on a Wi-Fi network at the bench (the portability checklist's L3). D.2: the firmware's `memcpy` copies from the first byte to the last, as the ROM's does, so a copy to a lower address that overlaps its source gives what `memmove` gives; its word table ran from the last word to the first, and the C6 then failed every WPA2 handshake at its third message, on the Pi's hotspot and on a router alike, while a build on the ROM's routines joined. The firmware's `tests/memory_routines/run.sh` checks the three routines under qemu-riscv32. PORT-06: the chip answers ping on its address, as networked PLCs do; its Wi-Fi stack did not. PORT-06, joining the network: 90 seconds after an attempt that its access point did not answer, with the radio asleep between attempts, so that an access point that kept the chip's association after a reset without leaving drops it (the Pi's access point did after about 45 seconds without an answer to its checks; attempts every 30 seconds, and the awake radio's answers to its checks, kept it for good); before a reset it makes itself the chip leaves its Wi-Fi network; the Pi's access point, which still held the chip's association after a reset without one, ignored the chip's next attempts to join ("AuthenticationExpired" at -19 dBm) until its own timeout. PORT-06, the client: `ctl` asks for the version and sends its request over one connection; it opened a second for the request, which the chip, still closing the first, answered `server busy`. PORT-06, the loop: while the link is down only the next attempt to join is due; before, the stack's timers, which cannot run without a link, woke the loop every millisecond. |
| 0.64 | 25 October 2026 | A chip on a network (the portability checklist's L3; ARCH-12; the owner, 25 October 2026, on the five open questions: "do whats professional, compare to twin at and codesys and it must follow iec standard. so you deside"). PORT-06: a chip whose device settings name a network interface starts it at boot and makes the first attempt to join then, without the program waiting; it joins again after a loss after 1, 2, 4, 8 and 16 seconds and then every 30; Wi-Fi as a WPA2-Personal or open station in the radio rules of the settings' country or of every country; the address from DHCP with the device name or from the settings; the control connection over TCP on `[control] port` (9901) only with a control token, which is then required on every link as on a computer and which `config.set` cannot clear; one client at a time, a second told `server busy` with its request's id; idle probes every 10 seconds and a silent client dropped after 30; the USB link and the network read in turn; at most 4 frames a pass, and the loop's wait ending at the network's next timer; the network in `capabilities`; `ctl --endpoint tcp://host:port` through the shared client. TARGET-02: `[control]` with `token` and `port`, `device.get` reporting `token_set`. D.2: the radio's code and data in RAM take 80 KiB of the program region, now 112 KiB (specification 44 0.28); with Wi-Fi settings the radio's arena of 64 KiB and the network's 26 KiB come from the heap at boot, the arena never shared with the PLC heap's free lists or counted among the scan's allocator operations, and the scheduler esp-rtos starts only then. Like a CODESYS or TwinCAT device, the chip keeps its credential in its own settings, not in the project. |
| 0.63 | 25 October 2026 | The device settings on a chip (the portability checklist's T2; the owner's TARGET-02, 16 October 2026, and "do whats professional", 25 October 2026). TARGET-02: `device.toml`'s sections and keys with their checks, a key for hardware the chip lacks refused with the reason (ARCH-13); a chip keeps the file in two sectors with a sequence and a CRC-32, the newer whole record winning; `device.get` (Engineer) without the Wi-Fi password, `device.set` (Admin) while Stopped, applying at the next boot, and `device.reset` (Admin) after its reply; a computer refuses the three. |
| 0.62 | 25 October 2026 | Installing and updating truST on a chip (the portability checklist's T4; the owner, 25 October 2026, on the five open questions: "do whats professional, compare to twin at and codesys and it must follow iec standard. so you deside"). TARGET-04: the first install, `trust-runtime firmware install`, writes the release's firmware folder through the chip's boot loader where the chip file places each part and erases the boot loader's selection; updates go over the control connection into the firmware slot that does not run, with `transfer.begin {"for": "firmware"}` and `firmware.install`, the image checked where it lies, its first bytes and the selection committed last, the chip reset after the reply, the new firmware on trial until its boot is done and rolled back by the boot loader otherwise, as ESP-IDF and embedded CODESYS and TwinCAT devices update; `capabilities` reports `firmware`, and `ctl firmware` runs the update and waits for the chip to run it. D.2: the ESP32-C6's boot loader is ESP-IDF v5.5.1's with rollback; `otadata`, `device_a`/`device_b`, `ota_0`/`ota_1` of 1,984 KiB, and the program store at 0x3F0000 of 4,128 KiB in two slots of 2,064 KiB, which supersedes decision O7 (a compiled program runs from at most 192 KiB of RAM, so no program loses room). H.2: the layout keys `firmware_b`, `firmware_select`, `device_a` and `device_b`. |
| 0.61 | 25 October 2026 | Merged from the USB lane of 19 October 2026 (its 0.36). §7.4 (PORT-05): the rules of the client, the host side of the byte-stream link (checklist L1a, USB as a way to reach a runtime). Opening a serial port sets DTR on, then RTS off, and nothing else, so the open does not reset the chip; a request longer than the 8,192-byte frame is refused before it is sent, with the chip's own text; text on the port is skipped, 65,536 bytes of it at most; a wait is 5 seconds, and 120 seconds for the reply to `program.install`; a reply head is read whole with `transfer.get`, checked against its CRC-32 and SHA-256, and aborted with `transfer.abort` on any failure; a port that went away (a reset or a power cycle enumerates it again) is reported plainly. Specification 11 §6.8.1 names the `serial://` endpoint and `ctl install`. |
| 0.60 | 25 October 2026 | The version rule (the portability checklist's T5; the owner's TARGET-05, 16 October 2026). TARGET-05: the tools and runtimes of one release belong together; the older of the two is to be updated to the newer, by release-version order; `trust-runtime ctl` and the tools that open a device's link say so on their error output and carry on; the Devices panel names the update in the inspector and offers `Update truST` only to an older runtime, never a downgrade. Before, nothing compared the versions, and the panel's tray would have offered `Update truST`, this tool's older firmware, to any runtime whose version differed. |
| 0.59 | 25 October 2026 | `config.get` and `config.set` on a chip (the portability checklist's T7; a chip works exactly like trust-runtime, the owner, 16 October 2026). TARGET-07: a chip answers both from its installed program's deployment record with the keys every runtime has, in trust-runtime's spellings, by the same shared rules; it commits before the reply, its program takes the watchdog, the fault policy and the retain save interval at its next boundary, a program that has ended takes none, its hardware watchdog's interval follows a new cycle watchdog timeout, and a control token it is given is required from then on (specification 11, the runtime configuration contract). Before, a chip answered both with `unsupported request`, and the record's log level was read by nothing. Found with it on the computer: `config.set` took any text as `log.level`, and the computer's log kept the level it started with; both now follow the contract. |
| 0.58 | 25 October 2026 | A program that a reset ended stays faulted after the boot (the portability checklist's T8; a chip works exactly like trust-runtime, the owner, 16 October 2026). TARGET-08: the boot starts the program and, before its first scan, faults it with `WatchdogTimeout` after a reset of the hardware watchdog when `runtime.watchdog.hang_action` is `fault`, as trust-runtime's supervisor faults a scan that did not return, and runs it with `abort`, as trust-runtime's service manager starts its process again; after a panic it faults with `ResourcePanic` and the panic's location, as trust-runtime faults a scan's panic, which no policy restarts. The safe outputs follow the watchdog's action after a hang and `[runtime.fault]` after a panic. Before, the chip ran its program again after either reset, so a hung or panicking program ran into the same fault in a loop of resets without saying so. |
| 0.57 | 25 October 2026 | A time source for a device without a battery-held clock (the owner, 25 October 2026, "add a time source"; specification 44 checklist N15): TARGET-06 adds the computer at the other end of the control connection as a time source beside the time server of `device.toml`, its tools giving the device their clock with `clock.set` each time they open the connection; a device's clock that nobody set counts from `DT#1970-01-01-00:00:00` at power-up and `CURRENT_DT` reads it, as a computer's clock that nobody set does. Appendix D.2: the ESP32-C6's wall clock, SYSTIMER from the crystal while it runs and, over a reset, the time with the LP timer's ticks in RTC fast memory, whose 128 bytes now take 64 bytes from the heap's LP SRAM region (16,256 bytes); the C6's heap, and its reply capacity, is 180,160 bytes, its main heap's 64 KiB that the deleted engine's RAM code took now counted (the capacity left them out), and its descriptor offers the wall clock. |
| 0.56 | 24 October 2026 | The bytecode engine and the STM32F407 track deleted (the owner, 24 October 2026, "n11, delete it"; specification 44 §15): every runtime runs programs compiled into a program image. §5.2, §5.4, §6.1, MEM-14 and the execution paths of PERF-05 carry a note pointing to specification 44, which superseded them; their text stays as the record of the engine. The STM32F407 chip file, its adapter, its firmware and the shared M2E fixture are deleted, which had no native target and ran the engine only; §1.2, the scope, D.4 and Appendix H say so, the supported chips being the ESP32-C6 and the STM32U5A9, and `inspect` takes the boards of those two. |
| 0.55 | 23 October 2026 | A faulted resource stops at `shutdown`, and requests cost less (the owner, 23 October 2026, on three questions: "i agree with your advice on all points, just make sure its professional and that we dont take short cuts"). STATE-08: `shutdown` of a Faulted resource stops it as it stops a running one, on a chip and on a computer: the outputs take the safe state again, the retained values are saved, and the resource is Stopped, or Faulted with the stop's own error when the stop fails; the fault of the program it stopped stays in `last_error` and `status` until the next start, and a process that ends Stopped with that fault exits with status 1. Before, a faulted resource stayed Faulted at `shutdown`, and a chip whose program faulted at every start took no install, as `program.install` needs Stopped (Q11). The remaining difference that a request delays a due cycle is stated with the ESP32-C6's costs (about 0.9 ms a request, 4.7 ms a `status`) until milestone M5 serves requests in a context the tasks preempt (specification 44 §16). §11.2: a chip keeps the identities `program.active` reports until a step of an install or a stored upload writes its store. |
| 0.54 | 23 October 2026 | An upload written into the store (the owner, 23 October 2026: "stream uploads into the inactive flash slot", the header last, the SHA-256 worked out as the parts arrive). §5.1: a chip whose resource is Stopped writes an upload into the slot that an install would write, `transfer.begin` erasing the slot's first unit, each part erased, programmed and read back in the install's steps, the container's 60-byte header kept by the session until the install programs it with the magic last; an upload begun while the resource runs stays in the heap. PORT-05: begin, part, completion, abort and the reply in flight for such an upload; a `restart` that starts the resource ends it. §11.2: the install's checks read such a container in its slot and its commit writes only the header and the magic. MEM-14: the ESP32-C6 maps each slot into a window of its own. Appendix D.2: the upload is flash work of the Stopped state. |
| 0.53 | 22 October 2026 | MEM-14, the program image in place, corrected to the owner's principle that what a scan reads stays in RAM ("Do as you suggest. Our goal is a professional runtime that can run on any hardware"): a chip reads only the storage layout and the initializer index where they lie in its slot's flash and keeps a compact record of each declaration and initializer on the heap; the reference table, the constant pool, the type table, the string table, the POU index and the native call symbols stay decoded; a program prepared from bytes it does not keep, a computer's or an online change's candidate, holds its tables decoded, each record as the part a scan reads and the rest in no more bytes than before, and keeps no image. |
| 0.52 | 22 October 2026 | MEM-14, the program image in place: a runtime reads its container's fixed-width tables where they lie, a chip in its slot's flash (the ESP32-C6 maps the slot's pages through its MMU, the STM32U5 reads its flash directly), a computer and an online change's candidate on the heap; §5.1: an install writes the slot that does not hold the program the runtime holds, and the boot prepares the program from the slot without copying the container to the heap; only a device that cannot read its flash in place still refuses a container longer than its heap. |
| 0.51 | 22 October 2026 | "The allocation count": every runtime keeps the count in 32 bits that wrap; the operations between two readings are their wrapping difference and the `status` totals add them in 64 bits; a chip's count is one word that each operation adds to atomically, read by one load, instead of 64 bits in two words and a mark (the owner, 22 October 2026: "I trust you, do what's most professional for a plc runtime"; the readings of the 64-bit count took 7.4% of t2q's busy samples on the C6, batch p2u). |
| 0.50 | 21 October 2026 | PERF-05, a small, fast runtime (owner, 21 October 2026; checklist P1): own and global scalars read and written in their leaves, compact code for the bodies it covers on a loop of its own, whose scalar operands it holds as their leaves' values and whose program bodies start without a frame (checklist P1-9), the statement hook called only while services observe statements, scalar output bindings published from their leaves, a standard function block's variables and formals reached at the places preparation found for them; TIME-08 names the compact loop among the executors that charge 1 unit per instruction; §10, the device runner captures the retained values only at a scan whose save is due. PERF-05's targets (the owner, 21 October 2026, "The target numbers are good as a start"): on the ESP32-C6 in production mode, the OC-1 bench program `v1p` scans in under 0.1 ms, the cycle's own work takes under 0.1 ms, and a prepared program holds at most its container's bytes. Appendix D.2: the C6's main heap is 32,832 bytes: 24 KiB of its 72 KiB arena hold RAM-resident code (owner, 21 October 2026, "Give code about 24 KiB of the 136 KiB program heap, leaving programs 112 KiB"), and so do 16,320 bytes more, which the heap takes from the LP SRAM as its third region, tried last (owner, 21 October 2026, "Use LP SRAM"), so its heap, and its reply capacity (PORT-05), stays 114,688 bytes. |
| 0.49 | 21 October 2026 | §11.3 and specification 11 §6.7.1: a task that the running program does not have counts its first activation from the program's logical time at the commit, the time of the last cycle that started before it (the program's time advances when a cycle starts), as both runtimes build the candidate; "from the commit" did not say which time. The C6 bench of OC-1 and OC-2 measured it: a 1 s task added by a change committed 135 ms after the last cycle's start first ran 0.903 s after the commit. |
| 0.48 | 21 October 2026 | MEM-03, "Call levels on a chip": the main stack decides a chip's call levels (owner, "Stack decides"): (window − 2,048 − base) / level, at most 1,024; a program whose static depth is more is refused at its install, its load and its online change with `insufficient stack`, and a recursive program's deep call by the depth check; a chip's constructed values, construction bytes and process image are trust-runtime's, and only its preparation bytes and validation scratch scale with its heap (owner, "Let memory decide"); the descriptor's maxima stay trust-runtime's. §11.3: the memory check's limits and refusals restated. Appendix D.2: the C6's window is 78 KiB, measured base 34,008 B and level 6,144 B, 7 levels; the linker guard and the build check require 82 KiB. Appendix D.5: the U5A9's main stack is 78 KiB, with the C6's figures until its bench. |
| 0.47 | 20 October 2026 | An online change carries every variable's value (checklist C1-24; decision OC-1, owner 20 October 2026 "keep what fits"). §11.3 and specification 11 §6.7.1: every variable of the candidate that the running program declares at the same place and by the same name takes its value, retained or not, the members of function-block instances included; a changed declaration keeps what fits (an elementary value converted when the new type holds it, structure and instance members by name, array elements by index) and the rest takes its initial value; a reference names the same variable in the candidate or is NULL; the retained live-object and subrange refusals of a change are gone, so no value fails a change; each variable that did not keep its value as it was is recorded as an `online_change_value` event, at most 32 per change and then their count. |
| 0.46 | 20 October 2026 | An online change applies no retain file and continues the task schedule (checklist C1-23; decisions OC-1 and OC-2). §11.3: the candidate keeps the retained values the running program holds and nothing is applied over them, a computer loads no retain store and a chip reads no checkpoint at the change; a chip's change keeps only its working memory (8,192 bytes on the ESP32-C6) in reserve, and the dry run of `program.install` keeps the payload of the newest checkpoint as well; the candidate's tasks keep the last activation, the event-input level and the overruns of the running program's task of the same name, so the first scan after the commit runs the tasks that are due and no output shows an initial value for a cycle. Appendix D.2: the C6's change and install reserves. |
| 0.45 | 20 October 2026 | The memory figure (checklist C1-21; owner, 20 October 2026: the device computes it, the deployment record stays unchanged). MEM-12: the figure's parts (the prepared program, the persistent block, the activation stack, the operand stack, the engine's own state, and the capture of the retained values when the runtime keeps them); construction reserves exactly what it counts, and a native test compares it with the allocator for every corpus program. §5.1.1: memory admission after preparation and before construction, refused with `runtime_deployment_refused` and both numbers; the device descriptor's memory for programs, measured by a chip at boot and reported as `capabilities.program_memory_bytes`, none on a computer. §11.3: an online change compares the candidate's figure with the heap that remains for it, and the checkpoint store gets room for the candidate's capture before the commit. Appendix D.2 and D.5: what the ESP32-C6 and the STM32U5A9 keep for the machine beside a program. `status` reports `metrics.program_memory` and `trust-runtime build` the figure on the computer (specification 11). |
| 0.44 | 19 October 2026 | Operands on the flat store (checklist C1-10). §6.3 "Reference buffers": the engine keeps at most 64 path and 64 index buffers; a reference whose path grows, a copied static path and a loaded reference variable take them, and a load, a store or a discard through a reference, a write that replaces a stored reference, a comparison of references and a refused assignment attempt give them back, with every charge unchanged. §6.3 "Places": on the flat store a load of an array or a structure whose leaves are numbers, bits, characters, times, dates and enumerations leaves it in the block, a store into a destination of the same type copies its bytes, checked and charged as a write of the value, and the engine reads it into a value before any instruction that may write or call, so a store stores the value its load read. Measured on the flat store (`scan_allocation_zero`): `arrays` 62 -> 0 and `references` 18 -> 0 allocator calls per scan after the first; the `copies` fixture proves the copies against the value store. |
| 0.43 | 19 October 2026 | The flat store built (checklist C1, MEM-12 stage B). §6.2 "The flat store": a region's block of bytes, reserved once and zeroed, holds every global and every persistent instance at its declared size and alignment, little-endian; a text leaf holds its length and characters inline, so the text store and its buffers are gone; a reference leaf is 16 bytes whose first byte says whether it holds a reference, and the region's reference table keeps the `ValueRef` under the leaf's byte offset until C1-11, so the reference records are gone; an instance leaf is 8 bytes, the identity and a byte that says whether it names one; each persistent instance lies in a range of the block, its own variables first and its base's after them, each root that holds bytes at a multiple of 8, which corrects 0.42's "function-block instances inline" in MEM-12. A function static and a native-state slot keep a presence byte after their value, so they read as the null value until their static action or native import gives them one, as in the value store. The construction charge counts the block, the reference table and the bookkeeping (12-byte range entries, 28-byte instance entries, 4-byte reference-leaf and 24-byte initial-value list entries). Value conversion: `Value::Null` writes zero bytes, and zero bytes read as the type's zero value, except an instance leaf that names no instance and an unbound native counter slot. MEM-14: the module's names are one buffer with end offsets, and the program, function, function-block, class and method maps are sorted arrays of name index and id, searched without regard to case (A4: names 1,017 bytes, name maps 232, the prepared module 16,460, from 24,671). |
| 0.42 | 19 October 2026 | Variables at their declared size and lean replies (owner, 19 October 2026; checklist C1, C7). MEM-12: flat blocks laid out at preparation from the TYPE_TABLE, every variable at its declared size and natural alignment (`BOOL` 1 byte, `INT` 2, `DINT` and `REAL` 4, `LREAL` and the temporal types 8, an enumeration its base type, `STRING[n]` a 2-byte length and `n` bytes of UTF-8, `WSTRING[n]` the length and `2n` bytes, structures and arrays packed, function-block instances inline, references 16 bytes), in the persistent block, the activation stack and the operand stack; values read and written in place, no heap allocation for a value, conversion to `Value` only at the engineering boundary; a memory figure per program, reported and checked at admission. MEM-13: a reply's text written into the link's frame or the held reply's parts, no JSON tree on a chip. MEM-14: the prepared program held compactly, measured part by part (A4: 24,671 bytes prepared for 6,412 of bytecode, 424 of them instructions), with names as offsets into one buffer, native call symbols as compact plans, tables of fixed-size entries, and the target of at most the container's bytes. MEM-06 requires the packed representation, MEM-11 names it, the store's unit becomes the declared size (C1-9e). §11.3: an online change keeps the running program's values, retained or not, maps them by name, place and type, applies no retain file, and continues the task schedule, so the outputs never show initial values (OC-1, OC-2). |
| 0.41 | 19 October 2026 | Online change on a chip (checklist S4-6c). §11.3: the interim sentence that a chip has no online change and answers `unsupported request` is replaced by the chip's online change, in six paragraphs: the queue and the reply (the change is applied at the program's next boundary, after the stop, the queued pauses and resumes and before a pending restart; the reply is the one reply in flight, so the loop reads no request until the change ends; a change no boundary takes within five seconds is withdrawn with `reload timeout`, also while the debugger holds a scan; a successful change recovers a faulted resource; a stop drops a waiting change); the memory check of UPDATE-06 (the limits of the heap's free bytes less a reserve, the `insufficient memory` refusals with their numbers, the upload freed as soon as the module is prepared); the lines (kept claimed with their output levels, a binding at an address the record gives no line refused, the running program's safe state checked against the candidate as a computer's `validate_replacement_policy` checks it, the lines and the checkpoint store handed over in one step that cannot fail); the values (the running program's retained values, then the newest checkpoint over them, by name; logical time preserved, the scan counter restarted, writes and forces cleared); the debugger (breakpoints and pause kept, observations retired) and the installed program (the change is memory only; a stop and a `restart` load the installed container). STATE-08 names the online change at the boundary and after a stop. §11.2: the check of a chip's install prepares the new program first with the heap-bound limits. Appendix D.2: the C6's online change, its reserve and the measurement it comes from. The chip builds its candidate through the engine's replacement, which the borrowed engine state of a chip and the owned engine state of a computer share as one function: the candidate installs the next generation of the running program's lineage, so that an identity taken before the change is stale after it (UPDATE-04), a congruent candidate keeps the retained function-block instances and references live, a candidate that is not congruent is refused when a retained live object cannot be serialized, and the process images are carried; the Live Values of the candidate carry the installed generation. §11.3 states no remaining difference between a chip's online change and a computer's in these points. The reserve of a change is the working memory (8,192 bytes on the ESP32-C6, twice the largest measured working memory rounded up to 8 KiB) and, only when the running record keeps retained values, the payload of the newest committed checkpoint, read from its record header (the largest payload when the header cannot say), where the first build reserved 24,576 bytes for every change; the validator's storage and work limits and the decoder's limits are worded as `insufficient memory` with their numbers, like the preparation limit (the bench's `invalid bytecode 'invalid section data: validation analysis storage limit exceeded'`), and the core reports them as limits by their type. STATE-08: a restart in place installs the next generation of the program's state, and the loop gives its Live Values that generation when the restart commits and when it takes a program, so that a force that names an instance by its identity after a restart is applied and not refused as stale. |
| 0.40 | 19 October 2026 | A chip holds a reply longer than the frame as a computer does (checklist S1d), where the bench found `trust-runtime ctl events --limit 200` over USB refused with `reply longer than 8192 bytes`. PORT-05, Transfer ids: the interim sentence that a chip's session holds a reply of one frame at most is withdrawn. PORT-05, Reply head and get: the bullet is split in four. Reply capacity and parts: a computer's reply capacity is 64 MiB and a chip's is its heap's capacity (139,264 bytes on the ESP32-C6), and a reply is written in parts of 4,096 bytes that are each taken from the heap when the writing reaches them and never reserved ahead, so that no part of a reply's text is one heap block longer than 4,096 bytes and a reply that fits the frame is still one line. Reply refusals: a reply above the capacity is refused with `reply longer than <capacity> bytes` and a reply the heap has no room for with `no room for a reply longer than <n> bytes`, where n is the bytes written when the heap had no room, in both the request is served and audited as served, and the work after the reply takes place; a runtime without a session refuses a reply longer than the frame. Held reply freed: the parts of a held reply are freed when a `transfer.get` has read its last byte, when `transfer.abort` names it, when a newer held reply replaces it, and at a reset, and its id is then `unknown transfer`. D.2: the C6's reply capacity, why its replies are written in parts, and the two tests that check them. |
| 0.39 | 19 October 2026 | The boot counter's two sectors are declared (checklist S4-6b, round 2). Appendix H.2: the optional layout keys `boot_counter_a` and `boot_counter_b`, named both or neither, each `{ start, kib }` of exactly one erase unit. H.5 rule 7: they lie inside the flash on erase-unit boundaries and overlap no other region, as every region does, and each is exactly one erase unit. D.2: the C6's file names them at 0x9000 and 0xA000, 4 KiB each, and `partitions.csv` declares them as the data partitions `bootcnt_a` and `bootcnt_b` of type 0x42, so that no tool and no later layout uses them; the host test `the_chip_file_names_the_boot_counter_sectors` and the xtask test of the partition table check them. |
| 0.38 | 19 October 2026 | A chip loads an installed program in place (checklist S4-6b). STATE-08: a `restart` of the Stopped resource that finds a committed container newer than the one the program came from (or that the boot refused) drops the program, its I/O lines, its checkpoint handle and its memory before it reads anything of the new one, then reads and admits the container as the boot does, prepares it, claims its lines, sets the hardware watchdog from its record and starts it in the requested mode (`warm` restores the newest checkpoint), with the program's records empty and the device's link, transfer session, audit sequence and program store staying; a program that cannot start leaves the resource Faulted with `no installed program: <reason>` and the next `restart` tries again; a `restart` with no newer container restarts the program in place; a chip without a program starts an installed one by `restart`. §5.1: a load reads the container as the boot does. §11.2: `program.active` on a chip, from the headers and records in reads of at most the step budget; a chip starts an installed program by `restart` and at its next reset. PORT-05: a chip's boot number is a counter in its flash, written once per boot; an id never repeats across boots. Appendix D.2: the program's module and services are freed with its cycle, and the C6's boot counter sectors. |
| 0.37 | 19 October 2026 | Program loading as built (checklist S4-7). §5.1: `cargo xtask portability pack-project` writes a `TRSTA002` container with install sequence 1, the sequence of a first commit, through the writer that every container is written by, so that a packed container written into slot A is a committed container and the first install after it writes slot B with sequence 2; the program store reads `TRSTA002` only, a `TRSTA001` container is not committed (0.36 counted it as sequence 0), and the refusal of a boot names the slot that holds one. §5.1.1: the boot's admission is `installation::admit_sequenced`. §11.2: a chip starts an installed program at its next reset, because it does not yet reload in place (slice S4-6b), and the reply to `program.install` is read with the bound of specification 11 §6.8.1: 4 s, plus 0.4 s for each 4 KiB erase unit, plus 10 ms for each 256 bytes of the container; the renames of a computer's links are not yet followed by a sync of their folder (a follow-up of slice S4-4). §11.3: `bytecode.reload` as a request, its refusals in order, its replies and that it is memory only; a chip has no online change yet. STATE-08: a chip without a program starts an installed one at its next reset. |
| 0.36 | 18 October 2026 | The chip's install and boot (checklist S4-6). §5.1: a `TRSTA001` container that the bench packer wrote is a committed container of install sequence 0, so it boots and an install after it takes sequence 1; the boot reads only the headers of the two slots, refuses a container longer than the heap's room before reading it, reads the chosen container once and releases it after the program is prepared. §5.1.1: a chip with a program store offers one slot, not the whole `application` region. §11.2: a chip's `program.install` commits one step in each pass of the control loop, its `installed` reply is the one reply in flight until the last step is done (the loop reads no further request meanwhile, PORT-05), a failed step is answered with its error and the request's number, and the longest step on the ESP32-C6 is the erase of one 4 KiB unit, up to about 0.4 s; the chip's retained-value check reads the newest checkpoint through a read-only handle, and a program that cannot be built for it has its own refusal, `the retained-value check could not run`. PORT-05: a chip's boot number is the boot counter it keeps across resets, and a chip's session takes an upload of one program slot at most. Appendix D.2: the `stbc` region holds the two program slots. |
| 0.35 | 18 October 2026 | STATE-08 and §11.2: a computer behaves like a chip when it is stopped (owner, 18 October 2026, decision Q11). `shutdown` stops the program and keeps trust-runtime running in the Stopped state, with its control server, web UI and other services; `restart` starts the installed program again, loading the bundle that the project folder names; the process ends on SIGINT or SIGTERM or by the explicit exit `shutdown` with `{"exit": true}`, which a chip answers as `shutdown`. A computer reports `program_control` `keeps_control`. An install, `program.install` and the web deployment alike, is accepted only while the resource is Stopped. |
| 0.34 | 18 October 2026 | Writes the owner's four debugging decisions (checklist S3, debugging on chips): the debug service (SERVICE-06) resolves breakpoints and stepping from the module's optional line table (specification 12 §6.13) on every target, needs no ST text, no compiler, no HIR and no expression parser, evaluates the compiled expression form (specification 11 §6.13.2), reads values from the published debug state (specification 11 §6.13.1), and keeps a hold until a continue or a stop (specification 11 §6.9, STATE-07). HOST-09's debug-expression row and LOAD-06's optional debug sections record it; no function is reduced on any target. |
| 0.33 | 18 October 2026 | The STM32U5A9 is the STM32 chip (owner, 17 October 2026): ARCH-10 and §1.2 name it. The STM32F407 track of 16 October 2026 is paused, and its chip file, adapter, firmware and evidence are kept (D.4). Appendix D.5 records the chip, the board, the adapter, the clock, the identity and the pins; its link, flash, RAM, console, firmware and evidence rows are left to S1b-8u-2, S1b-8u-3 and S1b-9u. Appendix H names `chips/stm32u5a9.toml` and the family `stm32u5`; H.2, H.5 rules 2, 4, 5, 7 and 8, and H.6 cover it. The chip joins the catalog, `build-firmware` and `inspect` with its firmware crate in S1b-9u. |
| 0.32 | 18 October 2026 | Appendix D.2, the C6 memory bullet: the main-stack window is 24 KiB, not 16 KiB, because the S1b-5b2 bench measured a 15,740 B high-water in the 16 KiB window, leaving 644 B untouched, below the 2 KiB headroom; the linker guard and the build check require the window plus a 4 KiB margin (28 KiB). Appendix D.4 keeps the STM32F407's 16 KiB window. STATE-08: a request that arrives while the next boundary is due waits for that boundary, and a boundary that is due again as soon as it is taken lets one request through per boundary, so a scan longer than its interval cannot starve the link; the list of remaining differences says a due cycle can wait for the one request being answered, where it said eight requests in one pass. |
| 0.31 | 18 October 2026 | §6.3, after MEM-09: construction reserves, per call depth, the call scratch that binds a call — its evaluated argument list, parameter flags, output bindings, preflighted targets and preflighted outputs, sized for the largest call site and the largest POU — and a call takes its depth's scratch and returns it on every path (completion, trap, refusal and abort), so a scan allocates no argument, flag, output-binding, target or prepared-output vector. Every result, charge and refusal is unchanged (TIME-08). |
| 0.30 | 18 October 2026 | §10, "The device runner": the chip's installed program holds the checkpoint persister over the checkpoint store its platform supplies; it captures the retained values and offers them at each scan's pre-output-sample checkpoint, the resource loop advances one step between scans with the store's per-step program budget so no step runs inside a scan, a stop or shutdown completes the save before the resource reports Stopped, and a latched failure fails the next scan with `RuntimeError::RetainStore` before physical outputs. A warm start decodes the newest committed checkpoint with the shared codec and applies it by name (specification 11 §6.7); an empty log or a `mode = "none"` project starts with the declared initial values. |
| 0.29 | 17 October 2026 | §7.4 (PORT-05): the control link on a byte stream, such as a chip's USB serial port: line framing as trust-runtime's socket, frames of up to 8,192 bytes on every chip's USB link, an oversized request dropped to its line feed and answered once with `request longer than <frame> bytes`, a reply longer than the frame replaced by `reply longer than <frame> bytes` until requests and replies travel in parts with program loading's transfer, `events.tail` and `faults` written event by event within the frame, one reply in flight, a reply without progress for 1 second dropped with the line-feed repair, a new host session, and the link's counters. STATE-08: a chip without an installed program, or with one it refused, serves the control connection in the Stopped state and refuses `restart` with `no installed program: <reason>` until a program is installed; a warm start after `shutdown` gives the RETAIN variables the values they had when the program stopped (IEC 61131-3 §6.5.6.1). |
| 0.28 | 18 October 2026 | §6.3, after MEM-09: construction reserves one frame payload per call depth (that depth's local slots and parameter-presence bits, sized for the largest POU) and one edge-input list and restore list, and a user or method call takes the locals of its frame from the reserved payloads; an activation binds its arguments into the payload, reads edge inputs and their restores from the reserved lists and returns the payload when its frame is popped on every path, and a scan allocates no locals, presence, edge-input or restore vector. Construction also reserves the bookkeeping scratch: initializer result slots, seed lists and owned-instance snapshots, the lifetime check's visited set, and `SIZEOF(type)` walks a fixed stack. Every result, charge and refusal is unchanged (TIME-08). §10, "Between scans": a chip's checkpoint persister starts a checkpoint when the save is due and the image changed, advances it one log step at a time between scans, completes it at a stop, and latches a failure as `RuntimeError::RetainStore`. |
| 0.27 | 17 October 2026 | §6.3, after MEM-09: preparation resolves every `CALL_NATIVE` site once into a call plan (each actual's formal index, the presence pattern, the output descriptors, and the callee: a function's prepared POU, a function block's POU, a method through the prepared owner and method table, a built-in function block's kind and parameters); a scan resolves no argument names and builds no uppercase type-name key, and an interface attempt compares prepared POUs while still charging the type-name bytes TIME-08 prescribes. Every result, charge and refusal is unchanged (TIME-08). |
| 0.26 | 17 October 2026 | §6.3 (MEM-02, MEM-09): construction sizes the per-call reservations to the program's static call depth instead of `max_call_depth`, counting every call target from every entry, a method and interface call over every implementing POU, and a nested instance declaration as the initialization it runs; a recursive call graph has no static depth and reserves for `max_call_depth`. `max_call_depth` remains the admission ceiling and the runtime depth check is unchanged. |
| 0.25 | 17 October 2026 | §6.3, after MEM-09: construction reserves the stack executor's operand, frame and pending-call storage from the operand demand that the validator records, the program activation's local slots, the initializer stacks, the output copy-back journal and the process-image staging, and charges them against the construction allocation allowance; RUN charges and refusals are unchanged (TIME-08). |
| 0.24 | 17 October 2026 | §5.1.1: the deployment record, `deployment-record.bin` next to `program.stbc`: its version-1 layout of six sections, the program, configuration and retain-schema identities, how a reader refuses a malformed record (`runtime_deployment_record_invalid`) and how a later version adds sections; the admission order that refuses a deployment before any state exists (`runtime_deployment_refused`); the device descriptor read by admission. HOST-02: the hosted product takes its limits from the record. |
| 0.23 | 17 October 2026 | §10.1: the checkpoint log in the chips' two checkpoint slots: the slot header, the record with its commit marker, the order of a write, and recovery, in which a damaged newest committed record fails the warm start, as a damaged retain file does on a computer. Appendix H: the checkpoint slots refer to §10.1. §5.2.1: the version-1 contract of every built-in function and function block (LOAD-06, PORT-02), with its IEC table, TIME-08 charges, failures and capability; preparation refuses an import without a contract or one that does not match it with `runtime_import_unsupported`, naming the import. §4.3.1 and §11.3 (MEM-07, UPDATE-04): every reference carries the installation generation it was taken in; each committed restart and replacement installs the next one, a resource-only reconfiguration keeps it, and exhaustion refuses the restart with `Overflow`; a reference of another generation names no state, a staged request that names an instance by identity carries its generation, and the host binds its own references again at each restart. |
| 0.22 | 17 October 2026 | ARCH-15: several runtimes on every host (owner, 17 October 2026). STATE-08 states the device runner's boundary rules: `restart` after `shutdown` starts the program as a new trust-runtime process would, a `restart` while running, paused or faulted restarts in place as trust-runtime does, and pause, resume, restart and shutdown take effect at the program's next boundary. TARGET-04: the USB source is a passive listing. TARGET-06: a wall-clock value is `null` while the device time is not set. §10: a variable located at `%M` publishes its initial or retained value over the bytes it covers after the configuration actions (specification 11 §6.7). HOST-02, §4.3.1, §6.2.1 and §17 A4: activation and per-call instance identities are reused per top-level execution entry, which removes the `Overflow` fault after 2^32 − 1 activations; they stay monotonic within an entry. Appendix D.2: the ESP-IDF v5.5.1 QIO bootloader. Appendix D.4: the STM32F407 adapter, the crystal measurement, the console and the evidence profile. Appendix H: the chip file format of TARGET-03. |
| 0.21 | 16 October 2026 | Owner corrections: adds the owner's requirements; the boards run the same runtime services as trust-runtime (ARCH-11) over any link (ARCH-12) without limits of their own (ARCH-13); ARCH-14 makes the runtime a set of components and gives each chip one firmware with every component it can hold, development boards being examples only; STATE-07 replaces the board restriction on forcing and breakpoints; removes the stopped-only installation, the physical commissioning authorization, the disabled radios and the exclusion of online change and protocol parity, which the v0.3 draft carried without the owner's approval; ARCH-02 now requires shared service code instead of excluding it; the STM32 target becomes the STM32F407 chip, firmware is developed for chips rather than boards, and network runtimes are found by the common discovery (ARCH-10, ARCH-12, Appendix D.4); adds Bluetooth as a link and a service, and §11.4: the same project files as Linux, `device.toml` for the settings an operating system holds, chip description files (one firmware per chip, no board files), installation and update of truST, versions, time, diagnostics and safe outputs (TARGET-01 to TARGET-09); SERVICE-03 selects one shared OPC UA implementation for every target; SERVICE-04 and SERVICE-05 put OpenOT telemetry (over the network) and simulation on the chips; TARGET-10 records that chips get no read-out protection. |
| 0.16 | 13 October 2026 | Owner-approved decision makes the 16 KiB F401 upper-flash growth target informational for hardware bring-up; the executable-region bound, sector reservations, and all other memory gates remain enforced. |
| 0.15 | 12 October 2026 | Selects uniform eight-byte temporal storage and SIZEOF in STBC 3.0, explicit legacy-layout imports, checked retained-layout compatibility, and management-write alias validation. Preserves every platform function and the external four-byte TIME codec. H corrections are authored, with review and validation tracked separately. |
| 0.14 | 11 October 2026 | Selects HOST-09's construction-only raw mutation, checked live writes, isolated debug parsing and transactional schema replacement. Explicitly narrows live Rust mutable-reference API compatibility without reducing PLC functions or hosted workflows. H implementation and native acceptance remain pending. |
| 0.13 | 10 October 2026 | Plans B-R2 sector-0 immutable firmware placement, explicit discontiguous load accounting and a 16 KiB upper-region bring-up margin. Preserves all functions, full admission, stable toolchain and overflow/fault handling. Measurements and implementation remain separately authorized. |
| 0.12 | 9 October 2026 | A3 admission proves staging-only writes across control flow; producer prunes unreachable standard blocks and shares recipes only between equivalent contexts. Adds edge/retain/partial/class authoring coverage and preserves the source/wire distinction. Execution remains A4. |
| 0.11 | 9 October 2026 | Clarifies the shared changing-input fixture as a reference initializer selecting persistent array storage under IEC §6.4.4.10.2–3; preserves existing scalar constant-expression source checks. A4 must prove per-call initialization; A3 authoring is not execution evidence. |
| 0.10 | 9 October 2026 | Moves the dependency-free SCHED-05 implementation and native regressions to the start of A1, separately reviewed within its existing batch. Removes deferred-defect baseline acceptance; A4 keeps fixture/oracle integration. Four scopes remain; no implementation or validation is asserted. |
| 0.9 | 9 October 2026 | Folds the periodic scheduling defect into Scope A/A4 as SCHED-05; aligns specifications 10/11, selects nominal deadlines for SCHED-01/CYCLE-03, and adds the 25 ms / 10 ms native and shared-artifact oracle. Implementation, validation, version bump and release remain deferred to the authorized implementation scope. |
| 0.72 | 26 October 2026 | Identify (specification 11, "Identify") joins the combined line as the shared component SERVICE-07, from the devices-and-connections line of 18 October 2026: the request, its timer, the blink and the `identifying` status member are one implementation in `trust-runtime-services`, a platform supplies only the way to drive one output, it is accepted and blinks in every state of the resource (running, paused, stopped or faulted, the scheduler's waits ticking it while no scan runs), and a chip answers `identify_not_configured` until its firmware drives an output. STATE-08 lists the identify output among the configuration that a restart from Stopped reads again. The gap is reported as ARCH-13 requires; no function is reduced on any target. |
| 0.73 | 6 November 2026 | A compiled program image imports nothing (specification 44 §6.9 compiles the program library into it), so §5.2.1's table of built-in import contracts, which the bytecode engine checked at preparation, is gone with LOAD-06's contract rules and the stable code `runtime_import_unsupported`. The record keeps its import section for the records of bytecode programs, which admission refuses by their version first; admission refuses a record that lists an import as a record of another program (§5.1.1, step 6). Checklist G5. |
| 0.74 | 18 November 2026 | Appendix D.2: the C6's RAM code holds the scan path and no more (checklist G217): a pattern of `rwtext_hook.x` matched the C6's GPIO type in the generic arguments of the runner's control path and drew 8.9 KB of it into RAM, which left the main stack 144 bytes above its floor; the two GPIO methods of a scan are in RAM by `#[ram]`, the process image by its module and type, and `build-firmware esp32c6` refuses a control path in RAM. |
| 0.75 | 19 November 2026 | Appendix D.2: a `pair.service`, which creates or replaces a service token (specification 11 §6.9.6; specification 48 RU-81), writes the pairing record between scans as a `pair.claim` does. |
| 0.76 | 18 November 2026 | The deployment record's version 3 (§5.1.1; specification 48 RU-79; checklist G211, under the owner's delegation of 17 November 2026): section 9 lists the Rust crates of the program image's crate table (specification 44 §5.12), each with its name, version, source and checksum, so that a deployed program says which Rust code it holds. The record takes the list from the image, as every tool that writes a record writes it from the image; the reading rules refuse a malformed list. Every tool writes version 3. |
| 0.78 | 25 November 2026 | The deployment record's version 4 (§5.1.1; specification 11 §6.8.1; specification 48 RU-59; checklist G197, under the owner's delegation of 22 November 2026): section 10 carries `[runtime.trace] flight_recorder`, the flight recorder's cycles, which a chip cannot read from `runtime.toml`, so that a chip keeps a flight recorder as a computer does (specification 11: every runtime keeps its flight recorder's trace alike). `trust-runtime build` and every tool that writes a record write version 4; a record of version 1 to 3 carries no flight recorder. |
| 0.77 | 19 November 2026 | SCHED-05 and the saved periodic oracle (owner decision of 19 November 2026, checklist G223): registration makes registration time a periodic task's first nominal deadline, so that the task is due at its start and at every interval after it, as the schedules of IEC 61131-3 Ed.3 §6.8.2 (Table 63) run it from t = 0; the 25 ms task sampled every 10 ms from 0 ms activates at 0, 30, 50, 80 and 100 ms, 41 times through 1000 ms. Computers and boards alike: the rule is the shared core's (specifications 10 §4.3 and 11, "Task readiness and overrun accounting"). |
| 0.79 | 2 December 2026 | MEM-12: `SIZEOF` counts a structure's padding to natural alignment, which the block keeps too; the length of a `STRING[n]` or `WSTRING[n]` stays outside it (specification 29 §1; checklist G108, under the owner's delegation of 25 October 2026 to follow CODESYS and TwinCAT). |
| 0.80 | 3 December 2026 | §10: a computer writes its retain file on a writer thread, so no scan waits for the storage (specification 11 §6.7; checklist G414). |
| 0.81 | 4 December 2026 | TARGET-02: an entry of `[signing] trusted_keys` is 64 hexadecimal digits, a signer's Ed25519 public key, or 128, the signer's Ed25519 public key followed by its SLH-DSA-SHA2-128s public key; still at most 8 entries (specification 44 §5.11, 0.61; checklist G450, the owner's decision of 4 December 2026). |
| 0.82 | 4 December 2026 | TARGET-02: a whole settings record that the chip's firmware cannot read, such as one a later firmware stored with a setting this one does not know, still holds the settings; the chip does not take the older record, whose control token or trusted keys its owner may have replaced, keeps of the settings only the control token, read from the record's JSON alone, admits no program and answers `device.get` with why, quoting no value. A sector that the flash cannot read is taken as such a record, where it was taken as erased. Every firmware keeps the magic `TRSTDS01` and adds settings as new fields. A trusted key that the firmware cannot read, such as a later key form, leaves the chip admitting no program, naming the key, where it skipped the key and, with every key skipped, checked no signature (checklist G450d, found by the G450a review and by its own; specification 44 §5.11). |
| 0.83 | 11 December 2026 | COMPAT-02: a computer runs compiled program images on a 32-bit ARMv7 CPU too, Linux on `armhf` (owner, 10 December 2026, issue #1128; checklist G553; specification 44 §4.4). |
| 0.84 | 16 December 2026 | Appendix D.6: the runtime runs as a WebAssembly module in any host that supplies the host interface of specification 44 §8.10. |
| 0.85 | 16 December 2026 | §11.3, §11.2 and STATE-08: an online change that commits becomes the installed program on a computer with a program store, as TwinCAT updates the boot project at an online change and CODESYS creates its boot application with it; the reply adds `installed`, or `install_error` when the store refuses the program, which leaves the change running. A chip holds the change in memory, because its loop writes no flash while a program runs. `bytecode.reload` follows the deployment hold as the installs do. Replaces decision Q10's change held in memory on a computer. |
| 0.86 | 16 December 2026 | TARGET-11: the tools install truST's runtime on a Linux computer over SSH (owner, 16 December 2026: "Shall we not fix the installation over ssh thru vscode?"), on a computer that the one search finds (specification 11, "Computers"): signing in once with a password and then with truST's key, checks before anything is written, the release package with its checked SHA-256 sum, a service per runtime under the user `trust`, a TLS control endpoint with a certificate made on the computer and a token made by the tools, the command `trust-runtime computer` with its JSON lines for the panel, an update that goes back to the previous release when the new one does not start, and the removal; TARGET-04 names it as the way a computer's truST is updated. |
| 0.87 | 16 December 2026 | §11.2: `program.install` on a computer writes the configuration of the container's record (section 7, with sections 8 and 10) into the project's `runtime.toml` and `io.toml`, keeping every other setting, as a chip runs from it (checklist G756; IEC 61131-3 §6.8.1; CODESYS and TwinCAT download tasks and I/O with the application). TARGET-11: the installed resource takes the project's name at the first download. |
| 0.88 | 17 December 2026 | TARGET-11: the install and the update refuse, at the check before anything is written, a computer whose `/usr/local/bin/trust-runtime` the tools did not install, a file copied there or a link to another place, and the removal leaves it; the removal names its choice as VS Code's dialog shows it, `Remove truST and its projects` (specification 25 §5.2). |
| 0.89 | 17 December 2026 | STATE-08: a computer starts without the program that its deployment record or its admission refuses, such as one built with an earlier release before an update, Stopped without a fault, as a chip's boot does (§5.1; checklist G768). TARGET-11: the install puts each release in place as root's, mode 0755, without the package's owners and modes (checklist G767). |
| 0.90 | 17 December 2026 | TARGET-11, "Reaching the runtime": the control endpoint and the web server listen on every IPv6 address when the tools name the computer by an IPv6 address. §11.2 and STATE-08: a `restart` of a stopped computer takes the project's control mode and debug surface, log level and event store's capacity, as a chip takes the record of the program it loads; `runtime.control.start_paused` takes effect at the next start of the runtime (review of #1247). |
| 0.91 | 18 December 2026 | MEM-05: a fault of library code has the block family, the part and the instance as its site (specification 44 NX-32), named from the image's tables, which a release image keeps too. |
| 0.92 | 18 December 2026 | MEM-15, fixed memory areas (owner: "Approved and fix it before release", decisions A to E; staged at 22:45 UTC, decisions F and G): a device divides its memory at boot into fixed areas with one owner each (program, retain, diagnostics, communication, I/O, firmware); the program area holds at most two generation runs, one contiguous span at each end; a generation's figure is the exact length of its run, computed on the device by one checked layout; services work within fixed capacities, the debugger's logpoint messages in a fixed number of bytes (G); no reset for memory, with the new reset cause `memory`; sizes from worst-case demand and the bench. Stage 1 (the program area on the C6 and the U5A9, the exact figure, the events' details budget) comes before the chips pull request; until a stage is built, the sections it replaces state what runs. |

Version 0.8 divides aggregate Scope A into A1–A4, with one final batch per explicitly
bounded scope, and adds the implementation checklist/current-checkpoint pointer.
The product requirement identifiers and architecture remain unchanged.

Version 0.7 separates M0U from Scope A/B, specifies portable map/hashers and full
bytecode relocation, bounds legacy-version compatibility, retains libm's default
feature with explicit numeric premises, and separates product requirements from
dated research. The [complete revision history](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/research-notes.md#revision-history-through-v06)
preserves earlier snapshots and decisions.

Version 0.17 (14 October 2026) replaces H's per-structure charge rules with the
TIME-08 cost model: instructions plus value-size work, with engine bookkeeping
never charged. TIME-09 moves construction to its own preparation-profile
allowance. Specifications 10 §runtime cycle and 12 §4.6 follow.

Version 0.18 (14 October 2026) adds HOST-04's guarantee for in-place leaf calls
and direct frame defaults: the general path's results, faults and charges, with no
handler storage reserved for a leaf call. PERF-01 gains the owner-approved rule for
disturbed rounds; its thresholds are unchanged.

Version 0.19 (14 October 2026) evaluates PERF-01's p99 over each build's five
final rounds pooled, by owner decision; per-round medians and both thresholds
are unchanged. Specification 32 names the hosted binding transaction that
installs MQTT mappings.

Version 0.20 (14 October 2026) records the corrections from the A01 coverage audit.
TIME-08 states each text, reference-growth, `SIZEOF` and `STRUCT OVERLAP` rate,
counting text in UTF-8 bytes; standard-library text work is charged (TIME-02) and
reference growth no longer depends on storage capacity. The STBC 3.0 checksum covers the
header (specification 12 §4.1). A zero work limit is unsupported. The
local-initializer acceptance case is worded to agree with specification 03 (E202).

## Appendix C — Amendment traceability

The [research amendment mapping](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/research-notes.md#earlier-research-amendment-traceability)
is historical provenance. Current implementation timing is defined by §13.2;
requirement identifiers in this specification remain authoritative. Review labels
such as REV-MODEL-05 are not product requirement identifiers.

## Appendix D — Target decisions and first-board feasibility

### D.1 NUCLEO-F401RE: first target until 16 October 2026

The owner selected the STM32F407 as the STM32 target on 16 October 2026 (Appendix D.4). This section remains as the record of scope B and its evidence. The firmware described here (`firmware/trust-nucleo-f401re`), the adapter's `stm32f401` feature and the `nucleo-f401re` board of `xtask portability` were retired 17 October 2026 (owner) and remain in git history.

NUCLEO-F401RE is the selected first reference board. Its role is to establish compiler-free execution and useful resource evidence on hardware already available. It is not yet a supported truST controller. [E24]

| Area | Initial decision | Evidence or remaining implementation decision |
|---|---|---|
| Board identity | NUCLEO-F401RE / STM32F401RE. | Before flashing, record probe identity, electronic device/revision/UID/flash-size registers, and the confirmed board model. Remote bring-up may proceed with PCB revision and package marking explicitly uninspected; do not represent electronic detection as physical inspection. Record those markings when available for final board qualification. |
| CPU/toolchain | Cortex-M4F; `thumbv7em-none-eabihf`; single-precision hardware floating point. | Pin Rust/LLVM and CPU/FPU flags; record actual clock. Up to 84 MHz is the part limit, not a measured or configured runtime speed. [E25] |
| HAL/runner | Start with `stm32f4xx-hal` and its `stm32f401` feature, architecture startup support, and one bare-metal runner owning the engine. | Pin compatible HAL/PAC/startup versions. No RTOS is required for the initial GPIO/timer/serial composition; any later executor remains outside PLC semantics. [E28] |
| SRAM | 96 KiB total device SRAM. | Deduct `.data`/`.bss`, CPU/IRQ stack, loader/preparation storage, all engine regions, queues, I/O buffers, and declared margin. Account for preparation and RUN peaks separately. Do not reserve desktop VM maxima. [E25] |
| Flash | 512 KiB total device flash. | Partition firmware, saved/deployable application, installation metadata, and durable retain/recovery storage at actual erase-sector boundaries. Count numeric helpers and all loadable sections. [E25, E27] |
| Clock/wake | A hardware timer supplies extended monotonic time; the runner implements PORT-03 wait/wake. | Select timer, prescaler, resolution, rollover extension, interrupt priorities, and reset epoch. Validate clock startup and wake races. |
| Initial physical I/O | Board user button and LED through process images; proposed logical bindings `%IX0.0` and `%QX0.0`. | UM1724 maps the relevant button to PC13 and LED/D13 to PA5 for this board. Confirm bridges/polarity on the actual revision; normalize them in the BSP. A physical smoke check supplements the richer M2A trace fixture. [E26] |
| Programming/management | Onboard ST-LINK/SWD for firmware bring-up; the control connection over USB, through the ST-LINK virtual COM port. The F401 has no network port; a network link needs an STM32 board with Ethernet, which the owner selects (ARCH-13). | Verify ST-LINK virtual COM routing and UART setup; distinguish probe-flashed firmware from the stopped STBC installation required for release. [E24, E26] |
| Fault supervision | Independent watchdog and explicit BOOT/STOP/FAULT output behavior. | Record watchdog clock/tolerance, timeout, debug-freeze behavior, and reset output state; service only under supervisor policy. [E27] |
| Persistence | Internal flash stop checkpoints; last completed compatible checkpoint survives power loss. | No last-scan retention promise. Specify separate valid/new checkpoint storage, interrupted-write recovery, endurance, and watchdog servicing during maintenance. External storage or power-fail hardware is needed only if the stronger selected policy requires it. [E61] |
| Numeric behavior | Preserve `REAL`/`LREAL` widths and NUM-05 evaluation rules. | Budget software double precision on M4F; no silent narrowing to make the fixture fit or run faster. |

**Feasibility decision.** Start with this board. Scope A establishes host construction and cross-target source/layout evidence; Scope B determines whether the shared application and preparation peak fit with stack/interrupt and driver headroom. Measure nested-call MSP high-water, not just the logical VM frame count. The desired result includes timers, bounded compound state, interface dispatch, and correct faults. No fixed footprint or maximum application size is promised before measurement.

**Scope B reference composition.** Freeze Rust 1.95.0, the hard-float Cortex-M4
target, HSI/PLL configured to 84 MHz, and the HAL/PAC/startup versions in the
firmware lockfile. TIM2 supplies 1 MHz monotonic ticks and SysTick supplies a
1 kHz non-allocating interrupt workload. Serial evidence uses USART2/ST-LINK VCP
at 230400 baud. Configured clock frequency is not independently calibrated clock
accuracy. Extend TIM2 rollover and require observations less than one full counter
period apart; record the reset epoch. GPIO polarity belongs to the board adapter.
M0U (11 October 2026) later moved the workspace and this firmware to Rust 1.99.0, edition 2024
and resolver 3. F401 board evidence recorded after M0U, including the 15 October 2026 replays,
uses that tuple, which the C6 composition shares (D.2).

The L2 link layout reserves sector 0 for vectors, sector 1 (16 KiB at
0x08004000) for a separately programmable application bundle, sectors 2 and 3
(two independent 16 KiB erase units at 0x08008000 and 0x0800C000) for future
checkpoint slots, and sectors 4–7 (448 KiB from 0x08010000 through 0x0807FFFF)
for executable firmware. Reserving checkpoint slots does not implement persistence,
checkpoint capacity admission or interrupted-write recovery. L2 replaces the
measured, failed L1 layout; its extra 96 KiB is declared capacity, not code reduction. The linker and host ELF inspector reject overlaps; a linked image may
not consume application or persistence space to conceal a fit failure. RAM
reserves a 72 KiB allocator arena, a 16 KiB MSP region and up to 8 KiB for other
statics. Admission work/allocation counters are cumulative logical charges and
must not be confused with measured live heap or native stack peaks. Report both.

**B-R2 placement contract (qualification pending).** Sector 0 may also hold
immutable firmware data after the complete, aligned vector table, ending before
0x08004000. The vectors remain at 0x08000000 and the reset handler/code remain in
sectors 4–7. This uses otherwise reserved capacity; it is not an engine-size reduction.
The application and two checkpoint erase units remain unchanged. Sector-0 data belongs
to the firmware image and must be installed/verified with its matching vectors/code;
application installation must preserve it. Linker assertions, ELF/load-segment checks
and the footprint report must account for both firmware regions separately, including
alignment and the RAM data load image. No segment or flattened firmware image may
silently program the intervening application/checkpoint sectors. Actual linked ELF
segments establish placement; equal section flags alone do not establish installability.
Use explicitly selected read-only sections with an overflow assertion, not an assumed
linker policy that automatically fills remaining space. [E61, E64]
The canonical size build may additionally normalize the core source root and
individual Cargo registry roots to distinct short namespaces, preserving relative
file names and recording every original-to-normalized mapping in its build report.
Private standard-library descriptor arrays may have named static storage so the
linker can select those complete read-only inputs, decimal-formatting tables and
compiler lookup tables explicitly. All descriptors/functions remain present; these
are representation and placement changes, not capability restrictions. Do not select
anonymous sections by unstable compiler hashes. Retain all sector bounds and prove
the final allocation in the map and ELF; shortened paths alone are not upper-region
code savings.

B-R2's hardware-bring-up flash gate is that loadable firmware stays within the upper
448 KiB executable region after alignment and preserves a valid sector-0 bound and all
reserved application/checkpoint regions. Report total occupied flash and free bytes per
region. Report whether the 16 KiB upper-region growth target is met, but do not reject a
physically in-range bring-up image solely for missing that target. The target does not
promise that future persistence/installation functionality fits and is not release
qualification. Retain stable Rust 1.95.0, all functions, full admission, overflow checks and panic/fault
recording. Safe ICF and normalized build paths may be the single default firmware
configuration after review and measurement; unrestricted ICF, nightly/build-std,
RUSTC_BOOTSTRAP, immediate-abort panics and capability cuts are outside B-R2. [E65–E67]

The reference firmware shall use the pinned compiler's default machine-outliner
pass count. Additional `machine-outliner-reruns` settings are not admitted: the
extra pass produced a Thumb helper that overwrote its incoming return address,
confirmed by the linked instructions and a hardware breakpoint. Build tooling
shall reject that override. Keep safe ICF, all IEC functions, admission checks,
overflow checks and panic/fault records. The 16 KiB growth target remains
informational for bring-up; actual flash bounds stay mandatory. Retain exact
compiler/flag identities and require hardware execution when qualifying future
code-generation changes; a smaller linked image is not execution proof.

The application bundle has magic `TRSTB002`, three little-endian u32 lengths at
offsets 8/12/16 and their CRC32 values at offsets 20/24/28. Its payload starts at
byte 32: the unchanged A4 main artifact, unchanged numeric artifact, then a GPIO
probe artifact. Check every length/range and CRC before preparation. This trusted
bench installation format is not the release authentication/deployment contract.

The additional GPIO artifact samples `%IX0.0` and publishes `%QX0.0`; it also
provides one through four nested POU levels for native stack measurement. Keep
the original A4 artifacts and oracle unchanged. Autonomous tests distinguish
actual PC13 samples from injected input-image values; both can drive real PA5
output readback. Unobserved button presses and optical LED inspection remain
unverified. Repaint only unused stack below the live MSP with interrupts masked,
preserve earlier peaks, and record at least 2 KiB observed stack/IRQ headroom.
These finite measurements do not claim exhaustive worst-case stack bounds.

Run the 25 ms tasks on hardware-timed 10 ms samples through 1000 ms and export
observed logical time, state, nominal deadlines and missed counts. Measure scan
time separately from serial export. Check BOOT/STOP/FAULT output-off readback,
then withhold independent-watchdog service deliberately and confirm its reset
flag and safe boot before declaring the run complete. A partial trace, missing
reset, explicit fault record, capacity failure or missed oracle row fails this
bring-up gate; never replace it with a host simulation result.

If the F401 does not fit, preserve the failed map/peak ledger and identify whether executable metadata, duplicated code, compound storage, initialization scratch, native stack, or linked helpers dominate. Prepare a targeted common-core improvement or an explicit application/target decision under the authorized scope; do not automatically rerun validation. The same failed gate remains open until an authorized run succeeds. An H7 may later provide a larger supported profile while the F401 result remains separately visible.

Internal-flash installation and persistence shall not erase the running firmware or the only recovery path. The reserved layout must preserve independent application installation; firmware and PLC application shall not become inseparable simply to fit the first board. A stopped recovery procedure is permitted under DEPLOY-03, but arbitrary power-loss retention of the last scan is not implied.

RM0368 describes four 16 KiB, one 64 KiB, and three 128 KiB sectors for this density; flash reads can stall during erase/program. DS10086 Table 45 lists erase times on a millisecond-to-second scale, with voltage/parallelism-dependent limits. Budget maintenance/watchdog behavior using the selected conditions. The part offers RTC backup registers, not a general backup-SRAM store. Do not reserve “256 KiB firmware + two 128 KiB sectors” before measuring linked size and proving the application/checkpoint recovery scheme fits; a single erase unit alone does not provide two independently recoverable checkpoint slots. [E61]

**Scope B-R1 footprint contract.** Preserve every currently admitted IEC operation,
standard function, error identity and device-side validation check. Firmware overflow
checks remain enabled. The expanded B-R1 scope includes compact preparation diagnostics,
targeted engine/retained-graph key representation reductions and measurement of safe
identical-code folding. It excludes the full M3 storage redesign and capability cuts. Use one compact CRC-32/ISO-HDLC implementation in
no_std core and firmware; the hosted std composition may retain crc32fast acceleration.
Both routes must produce identical wire checksums. Default standard-library descriptors
shall be immutable shared metadata; preserve custom hosted registration, replacement,
lookup and parameter signatures. Refactor only measured collection/sort sites with an
explicit ordering/capacity/work argument and native equivalence tests. Changes must not
reintroduce quadratic admission work or uncharged input-dependent operations. Dense or
sorted indexes are chosen per owner, not substituted wholesale for ordered containers.
The minimum runtime retains its current IEC capabilities throughout this scope.

Preparation/decode/admission diagnostics may use fixed reason identities and bounded
numeric context instead of allocating formatted text. Preserve rejection conditions,
stable public error codes and the information needed for hosted diagnostic rendering;
record any Rust diagnostic-API adaptation. Hosted messages remain available. Dynamic
application names or values must not be silently discarded when they distinguish a
fault. Narrow engine keys only with checked, injective encodings preserving identity,
ordering, generation/lifetime handling and the existing resource-accounting bounds.
Safe identical-code folding is an explicitly measured build choice, not an assumed
saving or permission to disable checks. Retain unchanged traces and fault behavior.
In the allocator-backed no_std API, section diagnostics retain typed reasons/context
and compare structurally; explicit rendering reproduces the hosted message. Hosted
`BytecodeError` text payloads and runtime error conversion stay compatible. Native
regressions shall assert both stable code and rendered detail across compositions.
`StandardLibrary::get` may return a borrowed function/signature view rather than an
owned-entry reference; registration, replacement, case matching and all signatures
stay identical. These are Rust representation adaptations, not PLC feature differences.
Scheduler sorting is bookkeeping bounded by the admitted task count and is not
charged (TIME-08); preserve priority/due/index ordering.


**Uniform PLC function contract.** Every supported platform composition shall retain
the same currently supported IEC operations, standard functions, conversion directions
and truST assertion operations. Neither a device profile nor `no_std` may remove these
functions to meet footprint limits. This includes REAL/LREAL to and from STRING/WSTRING,
integer conversions and inferred/generic forms. Hardware resource limits and physical
I/O bindings remain explicit platform properties; they do not authorize a reduced PLC
function set. If the full runtime cannot fit a target, report that target as unsupported
or unqualified until shared implementation improvements satisfy its limits. Never make
the existing program corpus smaller to manufacture a successful hardware result.

B-R1 evidence shall retain a release linker map even on failure, compare actual total
and per-family footprint to the first B map, and report allocator peaks separately from
static reservations. Estimated savings are not acceptance evidence. One final build
cannot attribute an isolated causal saving to each overlapping source edit. If linked
firmware passes partition checks, execute the unchanged board corpus in the same batch.
An informational dependency exception requires an owner, explicit rationale/removal
condition and expiry of at most 90 days; audit both root and standalone firmware lock
graphs. No desktop dependency may be hidden by moving the adapter out of the workspace.

### D.2 ESP32: required second architecture

| Area | Proposed first profile | Decision to freeze or evidence required |
|---|---|---|
| Board/chip | ESP32-C6-DevKitC-1 with 8 MB flash, HP RV32IMAC core; owned since 15 October 2026. | M0 record: chip revision v0.2, eFuse block revision v0.3, 40 MHz crystal, chip ID 13, base MAC 20:6e:f1:17:04:c0, secure boot and flash encryption disabled; the factory flash image is retained with its SHA-256. Keep one PLC engine owner on the HP core. Another MCU family cannot satisfy ARCH-10. [E56, E57] |
| Rust/HAL | `riscv32imac-unknown-none-elf` with `esp-hal`; Wi-Fi as a network link (ARCH-12). | Pin compiler/HAL/startup/flash tools and linker layout. This is a stable bare-metal target, not the similarly named ESP-IDF target. [E56] |
| Atomic/ownership boundary | IMAC permits existing atomic-backed values during measured bring-up; no new atomic RMW dependency in core. | Retire them in the shared bounded-storage slice before M3. C3/IMC becomes an additional gate after that work if selected; portable-atomic alone does not rewrite `alloc::sync::Arc` consumers. [R24, E46, E56] |
| Numeric cost | No F/D floating-point extension on the selected target; REAL and LREAL use software arithmetic. | Measure numeric helpers/latency on C6 independently of F401; an ARM single-precision result is not a C6 estimate. Optional C3 also needs software floats. [E56, E57] |
| Memory/flash | Explicit usable internal-memory and linker/partition budget. | Record code/data/stack/driver reservations, preparation peaks, and actual module flash. Do not assume external RAM or treat LP memory as freely interchangeable HP engine SRAM. [E57] |
| Runner and I/O | One engine owner, timer wakeups, staged I/O, the control connection over Wi-Fi and USB. | Interrupts/callbacks notify the runner or fill staging buffers; they do not independently run PLC tasks or mutate its active state. Freeze pin/strapping and reset behavior. |
| Radio/services | Wi-Fi carries the control connection and the other network services (ARCH-11, ARCH-12). | Include the radio scheduler, interrupts, buffers, contention, and load in memory/timing qualification. Espressif documents background runtime requirements for its radio stack. [E33] |
| Alternative ESP-IDF composition | Available as an explicit platform integration choice if required drivers/services justify it. | Bind IDF, Rust wrapper, FreeRTOS/task, and synchronization versions; use the same core and PLC scheduler. Do not pull the desktop `trust-runtime` product into MCU firmware. [E34] |
| Flash interference and supervision | Forbid installation/erase during RUN in the initial profile. | Qualify later persistence against the C6 stack/memory placement. E35's earlier ESP32 IDF guidance is background, not C6 bare-metal proof; review the selected implementation before permitting flash work in RUN. |
| Milestones | M1 isolated core check, M2E linked firmware and saved-artifact execution, M5 qualification. | Missing hardware leaves physical gates open while independent host/F401 work proceeds. |

**C6 reference composition (M2E).** The C6 runs the same M2E fixture as F401: the same
application bundle bytes, oracle, record grammar and phase order, through the shared fixture crate
(Section 3.2). Only the board adapter and the values below differ. They were measured on the owned
board by two M0 probes on 15 October 2026 before any firmware was written.

- **Toolchain.** Rust 1.99.0, edition 2024, resolver 3 and `riscv32imac-unknown-none-elf`, the
  tuple of the F401 firmware, retired 17 October 2026 (owner). `esp-hal` is pinned to 1.2.2 with
  the `esp32c6` and `unstable` features; the timer-group watchdog, SYSTIMER alarm, reset reason,
  persistent RTC memory and USB-Serial/JTAG drivers are unstable API in that release.
  `esp-bootloader-esp-idf` 0.6.0 supplies the application descriptor and `esp-storage` 0.10.0
  the flash reads. The bench host flashes and reads back with `espflash` 4.6.0.
- **Bootloader.** M2E used the second-stage bootloader bundled with `espflash` 4.6.0, which
  reports `ESP-IDF v6.1-beta1-497-g14f663f003e`. Since 17 October 2026 the C6 uses a bootloader
  built from the ESP-IDF v5.5.1 release tag, configured for QIO and 8 MB (sha256
  `f5c0819843648a6692a563a4b2c933c9473fda7e42e7c13627f2acffb34208ce`). As ESP-IDF does for QIO,
  its image header says DIO: the chip's ROM loads the bootloader in DIO, and the bootloader sets
  the flash's quad-enable bit and switches to QIO itself. It is flashed with `espflash flash
  --bootloader <file> --flash-mode dio`; forcing a QIO header (`--flash-mode qio`) makes the ROM
  stop with `ets_loader.c 67`, which was the QIO failure seen with the beta bootloader. The
  M2E firmware ran with it in DIO and in QIO with the same records as with the beta bootloader
  apart from timing values.
- **Clock.** `CpuClock::max()` sets 160 MHz. SYSTIMER (16 MHz, 52 bits) supplies monotonic
  microseconds without a rollover extension. The machine performance counter CSR 0x7E2 counts CPU
  cycles from boot: 16,003,071 cycles in 100,018 µs. A 1 kHz SYSTIMER alarm interrupt only
  increments a counter, as SysTick does on F401 (100 interrupts in 100,011 µs). A 10 ms period is
  1,600,000 cycles. A reading of the monotonic clock while the CPU runs is the last SYSTIMER
  reading and the whole microseconds of the cycles counted since (checklist P1-6, PERF-05): a
  SYSTIMER reading requests an update, waits for it and divides 64-bit ticks, which a scan that
  checks its deadline at every standard call would pay each time, while the counter is one
  instruction and counts the same crystal. The reading after a wait, which stops the CPU, and one a
  second or more after the last SYSTIMER reading read SYSTIMER again, and a reading is never less
  than the one before it. At boot the firmware checks that the counter counts, at least half the
  cycles of 20 µs of SYSTIMER, and otherwise every reading reads SYSTIMER. The base a reading
  extends, the last SYSTIMER reading with its cycle count and the last reading given, lies in plain
  words that the main context alone reads and writes, since no interrupt handler reads the clock,
  so a reading takes no critical section (checklist P1-6). A reading and a span of
  the monotonic clock are whole nanoseconds, up to about 584 years (`ports::MonotonicInstant` and
  `ports::TimeSpan`), so a reading of microseconds becomes an instant by one multiplication; as a
  `Duration` of seconds and nanoseconds it took two 64-bit divisions, which the C6 makes in
  software, and a scan reads the clock at each deadline check (PERF-05).
- **Numeric environment.** `misa` reads 0x40903105: RV32 with I, M, A, C, N, U and X, and without
  F or D. REAL and LREAL therefore both use software floating point. IDENTITY reports `misa`, and
  the verifier requires the F and D bits clear.
- **Trace channel.** The native USB-Serial/JTAG port carries the `B1,` records through a bounded,
  non-blocking writer with the shared 512-byte and 100 ms record budget. A record that misses its
  deadline fails the run. The port stayed enumerated across three MWDT0 system resets with no
  record lost, so one USB connection serves flashing, reset and capture. The ROM and the
  second-stage bootloader print about 30 non-record lines at every boot. The C6 verifier profile
  admits printable non-record lines only before each boot's first IDENTITY record, at most 64 per
  boot, and reports their count. A non-record line anywhere else fails the run. The same port
  carries the control link (specification 34, PORT-05), and a watchdog core reset does not reset
  the USB-Serial/JTAG peripheral, so the firmware clears its CDC-ACM FIFOs and interrupt state as
  it binds the link at boot, and the link answers after any reset the firmware survives. A reply is
  written into the 64-byte IN FIFO one packet at a time, and its last packet is never a full 64
  bytes: a bulk transfer ends at a packet shorter than the endpoint's 64 bytes, and the host's
  CDC-ACM driver passes on what it has read only when a transfer ends or its read buffer (two
  packets) fills, so a reply whose last packet is a full one waits in the host until the next
  packet arrives. The bench met this on 23 October 2026: `status` replies of 1,984 bytes, 31 full
  packets, kept their last packet in the host until the next request, and the client gave up after
  5 seconds. The last 64 bytes of a reply therefore go out as a packet of 63 bytes and one of 1.
- **Wall clock.** The C6 has no battery-held clock (TARGET-06). It counts the time with SYSTIMER,
  which the 40 MHz crystal drives, as the offset of the Unix time from SYSTIMER's reading. Every
  10 seconds, and at each `clock.set`, the loop writes the time with the LP timer's ticks into RTC
  fast memory (24 bytes of `.rtc_fast.persistent`, with a mark and a check word), which every
  reset but a loss of power keeps. A boot after a reset adds the ticks the LP timer counted since
  that copy, converted with that boot's calibration of the RC oscillator that drives the timer
  (its period in `LP_AON_STORE1`), so a restart, a watchdog reset or a firmware update keeps the
  time to within the oscillator's error over those seconds. The LP timer is not used for the time
  since power-up: the bench (25 October 2026) found esp-hal's boot time, which adds the timer's
  whole time since power-up, 623 s off after a reset days after power-up, since each boot
  calibrates the oscillator anew. After a loss of power the time is not set until a tool sets it.
  The C6's descriptor offers the wall clock, and a program that calls `CURRENT_DT` installs
  (§5.2).
- **Supervision.** `esp_hal::init` disables the RTC and timer-group watchdogs. The firmware arms
  MWDT0 (TIMG0), stage 0 resetting the system, with F401's 4,000 ms interval. After the deliberately
  withheld feed the chip reports reset reason 0x07 (`CoreMwdt0`; the ROM prints
  `rst:0x7 (TG0_WDT_HPSYS)`). The bench host starts every run with a USB-Serial/JTAG reset, reason
  0x15 (`CoreUsbUart`). A power-on reset reports 0x01. No debugger is attached during M2E, so
  supervision during a debug halt is not evaluated; STATE-06 still applies before qualification.
- **Reset cookie.** F401's two-word cookie codec is stored in persistent RTC fast memory. It
  survives MWDT0 system resets and also USB-Serial/JTAG resets, and the host has no SWD path to
  clear it. The firmware therefore reads and clears it at every boot. With reason 0x07, a watchdog
  cookie completes the run. With reason 0x15 or 0x01, a leftover cookie is discarded and a new run
  starts; that reset is the explicit new boot. Any other reason with a cookie present halts with a
  FAIL record. Beside it, both chips keep the same fixed-size reset record (a magic, a version, a
  CRC-32 and a boot counter, with the cause and a short panic location, which keeps the end of a
  location longer than the record, its file and line, after `...`): the panic path writes it
  before a reset, and the next boot reads and clears it once, so a damaged record reads as no
  record. A watchdog reset runs no code, so when no record exists the next boot takes the cause
  from the chip's reset reason, MWDT0 (0x07), as specification 11 defines it.
- **GPIO.** The physical input is the BOOT button, GPIO9: active low with the internal pull-up. It
  is a strapping pin sampled only at reset, so the firmware reads it only after boot. The output is
  GPIO18, a plain pin with no board load, read back through its own pad input; the probe read back
  1, 0, 1, 0 as commanded. The RGB LED on GPIO8 is a WS2812, not a plain LED, so optical output
  stays unverified, as on F401.
- **Analog, PWM, counters and CAN (TARGET-01, the portability checklist's T1).** The drivers of
  specification 11 §6.5 run on the C6's peripherals that `chips/esp32c6.toml` lists: `analog`
  inputs on ADC1, whose channels 0 to 6 are GPIO0 to GPIO6, converted once per input at each cycle
  start with the chip's eFuse calibration at the attenuation of its whole range; the C6 has no
  digital-to-analog converter, so an `analog` output is refused. `pwm` outputs on the LEDC's six
  channels, outputs of one frequency sharing one of its four timers, with the finest duty
  resolution its 80 MHz clock allows at the frequency, at most 14 bits. `counter` inputs on the
  PCNT's four units, a `quadrature` counter using both channels of its unit. `can` on the two TWAI
  controllers, `TWAI0` and `TWAI1`, whose `tx` and `rx` the GPIO matrix routes to any pins but those
  the firmware keeps. A pin serves one line of one driver. The numbers the drivers depend on, the
  ADC's range among them, are measured on the bench and written here with their source: on
  25 October 2026 (`t1/run2`) ADC1 read 3,258 to 3,261 mV on a pad pulled up to the 3.3 V rail,
  the LEDC's 1 kHz output gave the PCNT 1,000 edges a second, and TWAI0 at 500 kbit/s carried a
  frame each cycle in self-test. With Wi-Fi running, the same pad read 4,057 mV: the radio disturbs
  ADC1's conversions, which is open (the readings are not to be trusted with Wi-Fi until it is
  fixed and measured again).
- **Modbus TCP (S7).** The `modbus-tcp` driver runs the shared exchange of specification 11 §6.5 over
  a TCP connection of the chip's network (`trust-platform-net` client links, one socket of 2 KiB
  buffers each way per driver, given back when its program is unloaded). As on a computer, the scan
  side waits for a fresh input snapshot, and for an output handoff, up to the fixed deadline of
  40 ms; a computer's worker thread makes the round trips meanwhile, and the chip polls its network
  in that time. A chip without a network refuses the driver with `modbus-tcp: the device serves no
  network: name one in device.toml`. Bench `s7/run1`, 25 October 2026: the C6 read two input
  registers and wrote two holding registers of a server on the bench Pi every 100 ms cycle over
  Wi-Fi, with no overrun; with the server stopped the driver's health degraded under `warn` and the
  program ran on, and it recovered when the server came back. A link's two queues hold two Modbus
  frames each (520 bytes), taken with the link.
- **MQTT (S7).** The `mqtt` driver runs the shared exchange of specification 32 over a TCP connection
  of the chip's network. A computer's worker thread carries the session between the scans; the C6's
  idle work steps it, so the keep alive goes out and what the broker sends reaches the exchange's
  queue, where the newest messages are kept, while no scan runs; the network wakes for the
  exchange's next timer. The scan reads the queue at the cycle start without waiting, and after the
  tasks waits up to 40 ms, polling its network, while an earlier handoff is on its way or a session
  is about to start, as a computer's scan waits for its worker. The C6's bounds (§11.1): packets of
  at most 1,024 bytes either way, 16 received messages and 1,024 payload bytes kept for the scan,
  2,048 bytes waiting to be sent, and the link's queues of 1,024 bytes each; the exchange's buffers
  and the link's queues are taken when the driver is claimed, and the received payloads (1,024
  bytes), the newest raw input payload (a packet) and the waiting copy of the output image are
  counted then as what the driver may still take (MEM-12). A session without a `client_id` is
  `trust-runtime-c6`. A broker named by a host name is looked up with the name servers of the chip's
  address (DHCP's or `device.toml`'s) at each connection, as the time server is; an IPv6 broker is
  refused, as the chip's network is IPv4. When the driver is dropped it ends the session in order
  (with Sparkplug B its NDEATH, then DISCONNECT) for at most 200 ms, the link sends what it queued
  before its FIN, and once the connection has closed both ways, within the same 200 ms, the socket
  and its buffers go back at once, so the program loaded next finds the memory free; a dropped
  `modbus-tcp` driver closes its connection the same way. The bench's second install of a program
  with an `mqtt` driver had failed the memory check while the old socket was still closing
  (`s7m/run1`). Two parts of the computer's driver are not on the C6 yet: TLS (`mqtts://`,
  `tls_*`), refused with `mqtt: tls: the C6 has no room for a TLS session beside a program ...`, as
  a TLS session needs a record buffer of up to 16 KiB each way (RFC 8446 §5.1), about 33 KiB,
  where a program with Wi-Fi has about 22 KiB; and
  symbolic `mappings`, refused with `mqtt: mappings: the C6 does not yet bind tags to the program's
  variables ...`, as their tags are bound to the program's variables by the runtime that holds its
  symbols, which a chip's record does not carry yet (the portability checklist's S7 records both).
- **Memory.** The main heap is 32,832 bytes: F401's 72 KiB allocator arena less the 24 KiB that
  RAM-resident code takes, so that the scan's code runs from RAM (the owner, 21 October 2026, "Give
  code about 24 KiB of the 136 KiB program heap, leaving programs 112 KiB"; checklist P1), and less
  16,320 bytes more for RAM-resident code, which the heap takes from the LP SRAM instead (the owner,
  21 October 2026, "Use LP SRAM"); the compiled-program firmware adds the 64 KiB that the deleted
  engine's RAM code took (specification 44 §10.3), so its main heap is 98,368 bytes and the heap
  180,160 bytes in all, beside the 112 KiB program region that holds the programs' code. The LP SRAM
  is the C6's 16 KiB at 0x50000000, less the 128
  bytes that hold the reset record, the boot counter and the wall clock's carried time
  (`.rtc_fast.persistent`) with their alignment, so the heap's third region is 16,256 bytes. It
  is the heap's third region, after the main heap and the 64 KiB reclaimed region, and an
  allocation is taken from it only when neither of the others has a block for it, because the HP
  CPU's loads and stores take 2.0 cycles there against 1.25 in HP SRAM (measured on the bench, 21
  October 2026). The C6's manual gives atomic access only to HP SRAM (ESP32-C6 TRM v1.2, §3.7.1);
  on the bench, the HP CPU's `amoadd.w`, `amoswap.w` and `lr.w`/`sc.w` on an LP SRAM word gave the
  results they give on HP SRAM, without a trap, and truST runs no other CPU, so any heap block,
  atomics included, may lie there. The heap of the interpreter firmware was 112 KiB in all, and the memory the chip measures for
  programs at boot (`program_memory_bytes`, §5.1.1), with the control loop built (checklist P1-11), is
  56,076 bytes (firmware p2o, 22 October 2026), against 80,652 with the 72 KiB main heap (firmware
  p1j, 21 October 2026), so an online change of a program the size of
  A4's (a host peak of 64,812 bytes) no longer fits. The
  esp-hal stack region spans the HP SRAM left after static data and RAM-resident code. The C6's main-stack window is 78 KiB at its
  top, below esp-hal 1.2.2's `_stack_start` (0x4086E610, a constant that inspection pins). The
  window was 16 KiB, as on F401, then 24 KiB after the S1b-5b2 bench measured a 15,740 B high-water
  in 16 KiB, 644 B untouched, below the 2 KiB minimum headroom. The C1-25 bench (21 October 2026)
  painted the whole 85,980 B region and read its high-water over JTAG: 18,612 B at boot with no
  program and 23,900 B after a `status`, and for programs whose chains of nested function blocks
  need 2, 3, 4 and 6 call levels 46,296, 52,440, 58,584 and 70,872 B after their install, 6,752 B
  less at their boot and 3,376 B less at an online change, so installing any program filled the
  24 KiB window. Each call level adds 6,144 B, and the install, the deepest path, takes 34,008 B
  before its first, so the 78 KiB window holds (79,872 − 2,048 − 34,008) / 6,144 = 7 call levels
  with the 2 KiB headroom (MEM-03). The install of a program that needs 9 levels, 89,304 B by these
  figures and more than the region, did not return, and the chip restarted. The window is 78 KiB and not the region because the region must keep a 4 KiB margin
  above it: the window ends where static data and RAM-resident code end, so a layout whose region
  cannot hold it lets the boot-time stack paint overwrite the allocator's own state, and the linker
  script asserts `_stack_start - _stack_end` is at least the 78 KiB window plus a 4 KiB margin
  (82 KiB), and `build-firmware esp32c6` reads the linked `.stack` region, reports it with its margin
  above the window, and fails below that margin. The linked `.stack` region of the C1-24 build is
  85,980 bytes, which leaves 6,108 bytes above the 78 KiB window. The STM32F407 keeps 16 KiB (D.4). Only the interpreter loop, the
  per-scan path and the per-call path of a standard call run from RAM (`rwtext_hook.x`). A pattern
  of that list matches a path anywhere in a symbol, a generic argument's too, so it names a module
  of the scan path whose types no control-path code takes as arguments; the C6's own GPIO type is
  an argument of every method of the resource loop, so the two GPIO methods a scan calls run from
  RAM by esp-hal's `#[ram]` instead of a pattern, which had drawn 8.9 KB of the runner's control
  path into RAM (checklist G217, 18 November 2026). The control path, the runner's stepped scans
  and debug reads (`runner::stepping`) and its program (`runner::program`), runs from flash, and
  `build-firmware esp32c6` refuses an image whose control path lies in RAM, judged by each
  function's own module. The
  standard functions and function blocks, REAL to text, string semantics, value display, date and
  time and sorting run from flash (57,500 bytes moved on 19 October 2026), so that the radio's RAM
  fits (checklist L3). Measured on the C6 with the perf bench program, the move costs 1.5 ms of its
  83.4 ms cycle (P1 23.0 to 24.5 ms, P2 21.9 to 23.4, P3 17.7 to 18.3, P4 unchanged); moving the
  call machinery as well would free 47,724 bytes more but makes call-heavy programs a third slower
  (P1 30.7 ms). So the code that every standard call runs stays in RAM: the native call's
  preparation, its bindings' target reads, the text-call check, the frame slots and the flattening
  of a reference of a variable access, and the deadline check; the builders of the bindings and the
  rest of the call machinery run from flash, where the code of the flat store, which every scan
  runs, took their room (checklist P1-7, 21 October 2026). The runner's boundary, into which the
  scan's timed window inlines, its wait and frame polling, esp-hal's alarm arming and interrupt
  dispatch, and the slice indexing and buffer drops the cycle calls run from RAM as well (7.1 KB):
  from flash they took 18% of the busy samples of a 2 ms cycle, and a change elsewhere in the code
  that moved them in the flash cache added 23 µs to each cycle (measured 21 October 2026). The
  firmware is built for size (`opt-level = "z"`) with LLVM's machine outliner limited to sequences
  that save at least 16 bytes (`-outliner-benefit-threshold=16`; checklist P1-7): the outliner moves
  repeated instruction sequences into fragments in flash, which RAM code then calls, and the
  fragments took about 10% of the busy samples of a scan. The threshold keeps the smallest
  fragments in their callers for 4.4 KB more RAM code; with the outliner off the RAM code grew by
  22.8 KB, more than the RAM left above the stack window (measured 21 October 2026). Built for size,
  the firmware copies every value of more than a few bytes by calling `memcpy`, and the ROM's,
  whose checks and loop take 60 to 100 cycles for a few words, took 17.6% of the busy samples of
  `v1p`'s cycle (firmware p2c, 21 October 2026). So the firmware links `memcpy` to its own, in RAM
  (`src/memcpy.rs`, `--defsym=memcpy=trust_memcpy`; checklist P1-7): a copy of at most 128 bytes
  whose two addresses lie at the same offset within a word copies its whole words through a table
  of word loads and stores and its other bytes one by one, a copy of at most 16 bytes at different
  offsets copies bytes, a copy of 17 to 128 bytes at different offsets makes each whole word of its
  destination from the two source words it straddles, read whole and shifted together, and a copy
  of more than 128 bytes goes on to the ROM's. Every copy runs from its first byte to its last, as
  the ROM's does, so a copy to a lower address that overlaps its source gives what `memmove` gives:
  C leaves such a copy undefined, but the Wi-Fi driver's closed libraries make it, and while the word
  table ran from the last word to the first, the C6 failed every WPA2 handshake at its third message
  (checklist L3, 25 October 2026). `tests/memory_routines/run.sh` of the firmware checks the three
  routines case by case under qemu-riscv32. Copies of 17 to 128 bytes at different offsets,
  mostly a program call's result of 59 to 79 bytes, took about 9.5% of the busy samples of `t2q`'s
  cycle on the ROM's (firmware p2l, 22 October 2026). For the same reason the firmware links
  `memset` and `memcmp` to its own, in RAM (`src/memset.rs`, `src/memcmp.rs`): a fill of at most
  128 bytes stores its whole words through a table of word stores and its other bytes one by one,
  a comparison of at most 32 bytes compares byte by byte, and any longer one goes on to the ROM's
  (`t2q` called the ROM's `memset` about three times a cycle and its `memcmp` about four times,
  firmware p2r). Interrupts
  use the same stack on RISC-V, so the window includes them. The allocator serves three heap regions on the C6, tried in
  this order: the main heap, the boot loader's reclaimed RAM and the LP SRAM. The firmware that runs compiled programs adds a
  fourth, the program region of specification 44 §10.3 (112 KiB the CPU executes, for programs' code and the images an online
  change uploads), which holds programs' blocks only and is not among the bytes for a program's data.
- **Wi-Fi (PORT-06; checklist L3).** The radio's closed driver keeps about 81 KB of code and data in
  HP SRAM whether or not the chip uses Wi-Fi, because its interrupt paths must run while the flash
  cache is off: its RAM code (`.rwtext.wifi`, 54,996 bytes), its data (`.data.wifi` and the growth of
  `.data` and `.bss`, about 25 KB) and the scheduler's statics, measured in the link of 25 October
  2026. The program region gave them 80 KiB: it was 192 KiB, and its 112 KiB still hold the
  reference workload's installed module (43,810 bytes) and its changed release image (67,848 bytes)
  at once (specification 44 §12.3). A chip whose device settings name a Wi-Fi network also takes,
  at boot and before the memory for programs is measured (MEM-12), the radio's arena, 56 KiB of the
  heap aligned past the program region's blocks so that it lies in the main heap's HP SRAM, which
  the radio's DMA reaches, and the network's sockets, line link and the scheduler's tasks, 38,588
  bytes of the heap (measured 25 October 2026). The arena is the bench's peak with a fifth more: it
  peaked at 47,864 bytes on the Pi's access point while a client polled the control connection 95
  times a second for a minute beside ping, and while a 90 KB program was installed over the network.
  On a router's busier network, with the computer on a weak link, an install over the network took
  it to 51,644 bytes, nine tenths of it, with no failure; `capabilities` reports its peak and its
  failures (`driver_memory`), and a failure only drops a frame, which TCP sends again. The driver's C allocations (`malloc`, `calloc`, `realloc`, `free` and their `_internal` forms, which
  the firmware exports over the arena, `src/radio_memory.rs`) never share the PLC heap's free lists
  and never count among the scan thread's allocator operations ("The allocation count"). A chip
  without Wi-Fi settings starts no radio and keeps the heap whole. The radio's scheduler, `esp-rtos`,
  makes the boot's context its main task, which runs the resource loop, and runs the driver's tasks
  above it; it takes SYSTIMER alarm 2 and the software interrupt `FROM_CPU_INTR0`, and starts only
  when the chip has Wi-Fi settings. A program's prepared module and its execution services
  are allocated on the heap when the program starts, and the program's cycle owns them: they are
  freed when the cycle is dropped, after the engine state, the I/O lines and the handle on the
  checkpoint flash (two registered unsafe sites, in `ProgramMemory` in `crates/trust-platform-esp32`).
  A `restart` that loads a newer container (STATE-08) therefore frees the old program before it reads
  the container, and the heap holds the container being prepared and one program, never two.
- **Program memory (MEM-12; checklist C1-21 and P1-11).** The C6 builds its resource loop at boot
  before it reads any container (STATE-08): its shell with the link's receive buffer, the event store
  at the C6's default of 200 events, which is also its maximum, the debugger's thread table and the
  loop's own box, with the program loader and the retained-value check the firmware gives it. It then
  measures the memory it has for programs (`loader::program_memory_bytes`): the heap's free bytes
  then, less the working memory of an online change, 8,192 bytes, which also holds the program's Live
  Values and services, and the largest payload that a checkpoint slot takes, 16,300 bytes, for the
  checkpoint store's buffer, which the warm start also reads the newest checkpoint into. The loop is
  built first because the heap's three regions are first-fit and a program takes them in many small
  blocks: a loop built after the program needs blocks that the program may have split, even when the
  free bytes are enough. The bench of 22 October 2026 found it with a main heap 24 KiB smaller: the
  C6 admitted `v1p` (27,502 bytes for 31,464), and the loop, built after it, found no free block for
  the 19,296 bytes of its event store and reset the chip at every boot. The `capabilities` reply
  reports the number as `program_memory_bytes`; an install, a load and an online change refuse a
  program whose figure is more (§5.1.1, §11.3). A load in the running loop, a `restart` that finds a
  newer program or an install with a restart, measures the memory again after the program before
  it is dropped and before the new one is read, with the same reserves, and refuses a program whose
  figure is more than that or than the boot's figure: what the services hold can leave less than at
  boot, and a load that runs out of heap panics (on the router, the L3 bench's install with a
  restart panicked in the running loop, 25 October 2026, where the same program loaded at the next
  boot). The bench of checklist C1-21d compared, for the bench
  programs, the figure each reports in `status` with the heap the C6 holds (see that checklist
  entry).
- **Long replies.** The C6's transfer session holds a reply of up to the capacity of its heap,
  180,160 bytes: the 98,368-byte main heap, the 64 KiB of the boot loader's reclaimed RAM and the
  16,320 bytes of LP SRAM that the firmware's `memory.rs` gives the allocator (Memory, above). `profile::transfer_session` names the figure
  `HEAP_CAPACITY_BYTES`, so a chip answers a read of its event store as a computer does (PORT-05):
  an `events.tail` of its full store of 200 events, at least 43 bytes each, is a reply of more than
  8,800 bytes, longer than the 8,192-byte frame, which the session holds and the client reads with
  `transfer.get`, and which is not refused.
  Each heap region is a first-fit allocator (`embedded-alloc` LLFF) whose reallocation allocates a
  new block and copies, and a running program takes much of the heap in many small blocks (a bench
  run with the 72 KiB main heap measured a capacity of 139,264 bytes, a peak of 62,616 bytes in use
  and 39,023 allocations),
  so no region can be relied on to have a free block of 30 KiB. A reply is therefore written in
  parts of 4,096 bytes, each taken from the heap when the writing reaches it, and an event read
  reserves no more than the part it is writing. A reply for which the heap has no room is refused
  with `no room for a reply longer than <n> bytes`, never cut and never an abort. The parts of a
  held reply are freed when its last byte is read, when it is aborted or replaced, and at a reset.
  The host test `the_c6_session_holds_replies_up_to_its_heap` checks the capacity, and
  `trust-runtime`'s test `a_long_reply_takes_no_heap_block_longer_than_a_part` checks with a
  counting allocator that a read of 200 events allocates no block longer than 4,096 bytes.
- **Online change.** The C6 applies `bytecode.reload` at the program's next boundary and writes no
  flash (§11.3). While it prepares the candidate, its 180,160-byte heap holds the running program,
  the upload and the candidate at once. The upload is freed as soon as the candidate's module is
  prepared, and the running program is dropped last, after the commit has moved its lines and its
  checkpoint store to the candidate, so the heap holds one program again. The candidate is built
  from the running program's state by the engine's replacement, which a computer's online change
  runs too, and lives in memory of its own (`ProgramMemory::replace`), so the memory of the running
  program is freed with that program. It is prepared with the limits of the heap's free bytes at
  that moment less the working memory of the change, `ONLINE_CHANGE_WORKING_MEMORY_BYTES`, 8,192
  bytes, and a program that needs more, by any limit of its preparation, is refused with
  `insufficient memory`. The change reads no checkpoint (§11.3, decision OC-1), so it keeps no room
  for one. The dry run of `program.install` takes the same limits less its own reserve
  (`install_reserve`, §11.2): the working memory and, only when the new program's record keeps
  retained values, the length of the payload of the newest committed checkpoint, which its warm
  start reads whole into the heap. That length is read from the checkpoint's record header
  (`newest_checkpoint_payload_len`), so the install's reserve holds the bytes that the dry run will
  really read: it is 8,192 bytes for a record that keeps no retained values, for a log that holds no
  committed checkpoint, and 8,192 bytes and the payload otherwise; it holds the largest payload that
  a slot takes, 16,300 bytes, only when the header cannot be read. The working memory comes from the
  host test
  `an_online_changes_heap_peak_is_the_two_programs_and_the_upload_within_the_room`, which counts the
  bytes live and changes the A4 program (6,412 bytes) to itself, a congruent change, to `numeric-v2`
  (6,024 bytes), to the bounded-C `retain` program (2,744 bytes) and to the bounded-C `calls`
  program (9,180 bytes), and the bounded-C `retained_blocks` program (3,164 bytes) to itself, a
  congruent change that copies a live function-block instance and reference. Each is measured once
  with a record that keeps no retained values and once with a record that keeps them, whose
  checkpoint slots hold a checkpoint of the running program's retained value, which the change
  leaves unread. The working memory, the most that the heap
  held at once beyond the running program and the candidate, was 1,200 to 3,994 bytes (20 October
  2026, with the flat store of MEM-12), the largest for `numeric-v2` with retained values. After the
  commit the heap held what the candidate holds when it is loaded alone, to within 78 bytes: 30,674
  bytes for the A4 program, and 47,092 bytes with retained values, whose 16,418-byte checkpoint store
  is moved to the candidate and not built again. The working memory is twice the largest
  measured, for the fragmentation of a first-fit heap that the host does not measure: 2 × 3,994 =
  7,988 bytes, rounded up to 8 KiB. The install's payload part is not measured: it is the length of the bytes that
  the dry run reads. The first bench build reserved 24,576 bytes for every change (twice the working
  memory and the largest payload, 2 × 3,383 + 16,300 = 23,066 bytes, rounded up to 24 KiB), and
  the bench found a 6,612-byte program refused for it with 55,276 bytes of heap free: 30,700 bytes
  remained, and the validator's storage limit for them is two thirds of that. The same test prints
  the peak of the validator's analysis storage of each program: 20,996 bytes for the A4 program,
  16,929 for `numeric-v2`, 11,354 for `retain`, 27,336 for `calls` and 13,009 for `retained_blocks`.
  A program is prepared only when at least three halves of its peak remain, which is 31,494 bytes for
  the A4 program: more than the 30,700 bytes that remained at the bench, and less than the 47,084
  bytes that remain there with the 8,192-byte reserve of a change. The
  peak of the bench's own program is not measured on the host. The figures of the
  working memory are the host's: its pointers are 64 bits wide and the C6's 32, and it counts no
  allocator overhead. The bench replaces them (checklist S4, Q14) and measures what the host
  cannot: the longest uninterrupted step of a change against the 4,000 ms hardware watchdog, and
  the decoded size of a large retained image.
- **Code placement.** Executed from flash through the 32 KB cache, one task activation retired
  188,838 instructions in about 1.77 M cycles (11.07 ms, over the 10 ms period): the core stalled
  on code fetches. Scan-time code therefore executes from HP SRAM. The firmware enables esp-hal's
  RAM-code linker hook (`ESP_HAL_CONFIG_USE_RWTEXT_LD_HOOK`) and selects the core's engine, call,
  dispatch, value, standard-library, process-image, memory, scheduling and numeric modules, the
  fixture loop, the adapter, the allocator and libm (about 303 KB). Load-time code (bytecode
  validation and decoding, preparation, construction) stays in flash. With that placement the same
  activation takes about 264,000 cycles (1.65 ms), and the slowest numeric scan 2.31 ms instead of
  8.50 ms. Inspection fails if the VM dispatch loop is not in HP SRAM. Soft-float and memory
  routines run from the chip's ROM.
- **Flash layout.** The bootloader sits at 0x0 and the partition table at 0x8000, per the ESP-IDF
  image format; the bootloader is truST's own build of ESP-IDF v5.5.1's with application rollback
  (`firmware/trust-esp32c6/bootloader`, TARGET-04). Partitions: `bootcnt_a` at 0x9000 and
  `bootcnt_b` at 0xA000 (4 KiB each), the boot counter's sectors (below); `otadata` at 0xB000
  (8 KiB), the bootloader's choice between the two firmware slots; `device_a` at 0xD000 and
  `device_b` at 0xE000 (4 KiB each), the device settings of TARGET-02; the two firmware slots
  `ota_0` at 0x10000 and `ota_1` at 0x200000 (1,984 KiB each, TARGET-04); `stbc` at 0x3F0000
  (4,120 KiB), the separately installable application bundle, up to the pairings; `pair_a` at
  0x7F6000 and `pair_b` at 0x7F7000 (4 KiB each), the pairings of specification 11 §6.9.6; and
  `ckpt_a` at 0x7F8000 and `ckpt_b` at 0x7FC000 (16 KiB each) at the end of the 8 MB flash, the
  checkpoint slots (below). `stbc` uses the custom partition type 0x40, the checkpoint slots type
  0x41, the boot counter's sectors type 0x42, the device settings type 0x43 and the pairings type
  0x44 (subtypes 0 and 1 in each pair), so the bootloader ignores them. `stbc` holds the two
  program slots of the program store (§5.1), `application_a` at 0x3F0000 and `application_b` at
  0x5F3000, 2,060 KiB each. The second firmware slot took 1,984 KiB of the 6,112 KiB that `stbc`
  had (the owner, 25 October 2026: "do whats professional"; it supersedes decision O7, the
  application taking all the flash the chip allows), and the pairings took 8 KiB more: the
  reference workload's image is 67,848 bytes, and a program larger than the 112 KiB program region
  of RAM runs from its slot (specification 44 §10.3), so a slot of 2,060 KiB still holds every
  program the chip can run. The firmware reads
  the header of each slot at boot, and the newest committed container once, into RAM through
  `esp-storage`, within the room the heap has; the RAM buffer is the container's length, never the
  slot's size. Apart from the checkpoint slots below, an install and an upload written into the
  store, both in the Stopped state (§5.1, §11.2), and the pairings, no flash write or erase happens
  during RUN. A `pair.claim`, `pair.service` or `pair.revoke` that changes the pairings writes their record between
  scans, in whatever state the resource is, as a computer writes its pairing file: the erase of one
  sector, then the program and the read-back of the record. The next scan can then start late by
  the erase, up to about 0.4 s, as after a checkpoint's erase step (below); the bench measures it. A `restart` that loads a newer container (STATE-08)
  reads that flash and writes none.
- **Boot counter.** The boot number of the transfer ids (PORT-05) is a counter in two 4 KiB sectors
  of the flash, at 0x9000 and 0xA000, in the gap between the partition table and the first
  firmware slot (the bootloader and the firmware keep no NVS there). A sector is a log of 512
  records of 8 bytes: a count `n` and its complement `!n`, as the
  reset cookie writes its words. Each boot reads both sectors, takes the highest count of a record
  whose two words agree, programs `n + 1` after the last record of that sector into erased flash and
  reads it back before the boot counts it. A record whose write power ended reads as no record, or as
  a whole record that no boot handed out, and the next boot counts above the highest whole record and
  writes after the torn one. When the sector is full the boot erases the other sector, which
  holds only older counts, and writes the record at its start, so the newest count is in flash at
  every instant. One sector erase is spent for 512 boots, and at one boot a second the count lasts
  136 years. The chip file names the sectors `boot_counter_a` (0x9000) and `boot_counter_b`
  (0xA000), 4 KiB each, and the reader refuses a file in which either is not exactly one erase unit
  or overlaps another region (Appendix H.2 and H.5), so that no later layout reuses them.
  `partitions.csv` declares them as the data partitions `bootcnt_a` and `bootcnt_b` (type 0x42,
  subtypes 0 and 1), so that no tool writes there. The host test
  `the_chip_file_names_the_boot_counter_sectors` checks that the chip file's regions are the
  sectors the counter writes, and the xtask test of the partition table checks `partitions.csv`
  against the chip file. The same count stamps the reset record, which keeps it in RTC fast memory
  (`BOOT_COUNT`); the firmware sets that copy from the flash count at every boot.
- **Checkpoint slots.** `checkpoint_a` and `checkpoint_b` are the chip file's two regions (§10.1),
  16 KiB each, with a 4-byte program unit and a 4 KiB erase unit. They are the only flash the RUN
  loop writes, and this is the one exception to the RUN row of the table above: the persister
  programs them between scans, at most one 256-byte page (`CHECKPOINT_STEP_BYTES`) per step, and
  erases a slot one 4 KiB sector per step. An erase holds the machine interrupts masked for up to
  about 0.4 s, and the bench must measure that time with the scan delay it causes. A record takes at
  most 16,300 payload bytes of a slot. `[runtime.retain] mode = "file"` saves into these slots and
  `path` is not used on a chip. The boot reads the newest committed checkpoint through the same
  flash driver, after the installed application is read.
- **Identity.** IDENTITY carries eight values: the chip ID from the running image header (13); the
  chip revision as major·100 + minor (2); the base MAC as its high 16 and low 32 bits; the flash
  size in KiB from the running image header (8192); the CPU clock in Hz; `misa`; and the reset
  reason. The verifier pins this board's MAC, as the F401 profile pins its UID.
- **Bench topology.** One USB cable connects the Raspberry Pi 5 bench host to the DevKitC-1's
  native USB port (GPIO12/13), addressed by its `/dev/serial/by-id` path, which contains the MAC.
  The F401's ST-LINK stays on its own port, and every command names its port explicitly.

The RISC-V choice exposes a different ISA, soft-float cost, interrupts, and platform stack early while keeping full value-model retirement off the initial dependency gate. A future C3/IMC or S3/Xtensa profile has its own toolchain/ownership and hardware gates; C6 qualification does not support the whole ESP32 family. If the target selection changes to C3, explicitly move atomic/string retirement before its first core build rather than promising both the old M1 timing and deferred storage work.

### D.3 Optional STM32H7 profile

An H7 is a later capacity/performance option, not the starting-board requirement. If selected, add a named board/HAL profile with memory-bank availability, DMA reachability, cache/MPU maintenance, clock/FPU setup, and watchdog/output behavior. ST's Cortex-M7 cache/DMA guidance applies to this profile; do not carry its memory assumptions into F401 or ESP32 code. Larger capacity does not waive the shared fixture or turn F401 failure into success. [E37]

### D.4 STM32F407: the STM32 target from 16 October 2026

Firmware is developed for the chip (ARCH-10). The first board is the owner's STM32F407G-DISC1. This track was paused on 17 October 2026 (D.5) and deleted with the bytecode engine on 24 October 2026 (the owner, "n11, delete it"; specification 44 §15): its chip file, adapter, firmware and the shared fixture remain in git history, and this section is their record.

| Area | Decision | Evidence or remaining work |
|---|---|---|
| Chip | STM32F407 (STM32F407VG on the DISC1): Cortex-M4 with single-precision FPU, up to 168 MHz, 1 MiB flash, 192 KiB SRAM including 64 KiB CCM, Ethernet MAC, USB OTG FS and HS. | Record the device ID, revision and flash size at M0. The CCM is reachable by the CPU only, not by DMA. |
| Board | STM32F407G-DISC1: on-board ST-LINK (USB 0483:3752, serial 0671FF575377524867063440), USB OTG FS on its micro-USB connector, no Ethernet PHY. | 16 Oct M0 record over SWD: DBGMCU_IDCODE 0x100F6413 (device 0x413, STM32F405/407, revision code 0x100F), flash size register 1024 KiB, CPUID 0x410FC241 (Cortex-M4 r0p1), UID 0x0034002D 0x34314715 0x35363630, target supply 2.87 V. |
| Links (ARCH-12) | The control connection over USB (OTG FS to the chip) and over Ethernet when the board has a PHY. | The DISC1 has no PHY; Ethernet is proved on a board or add-on with one. |
| Adapter | `crates/trust-platform-stm32f4`, one Cargo feature per chip: `stm32f407`, the default; the `stm32f401` feature and the F401 composition were retired 17 October 2026 (owner). What differs between the chips is data in `chip.rs`: system clock, flash sectors, RAM, device ID, ports and the pins the firmware keeps. Pins are named at run time; no pin of any board is in the adapter. Ethernet and USB are the next steps. | Authored 17 October 2026, not yet built or run. HAL 0.23.0, PAC 0.16.0, cortex-m 0.7.9 and cortex-m-rt 0.7.7 are the F401's versions; one engine owner as on the F401. |
| Clock | 168 MHz for SYSCLK and HCLK, APB1 42 MHz, APB2 84 MHz, from the PLL. The crystal is measured, not assumed (TARGET-02): after reset the chip runs from the 16 MHz HSI, the firmware starts the crystal, and TIM11 counts HSI cycles over 64 captures, each of eight edges of the crystal clock divided by 31 (RCC_CFGR.RTCPRE; TIM11 option register TI1_RMP = HSE_RTC). The figure is rounded to a whole MHz, between 4 and 26 MHz, when it is at most 1.2 % above or 5 % below one, and configures the PLL; above is tight because a crystal above the figure the PLL is told would run the chip above 168 MHz (for a crystal that is not a whole MHz, with the HSI inside its trim, at most about 0.5 % above). No crystal, no clean capture or an unlikely figure sends the PLL to the HSI. The startup record `B1,CLOCK,<HSE or HSI>,<measured Hz>,<crystal Hz>,<SYSCLK Hz>,<note>` follows each `B1,IDENTITY`, the first boot's and the watchdog boot's, and says which, and why. | The HSI is factory-trimmed to 1 % at 25 degrees (DS8626), so the measurement is no more exact than that. A crystal that is not a whole number of MHz is named in `device.toml` (TARGET-02). The route through TIM11 is unproven until the bench run. |
| Flash | 1 MiB in 12 sectors: 4 x 16 KiB, 1 x 64 KiB and 7 x 128 KiB (RM0090). Vectors in sector 0, firmware in sectors 4 to 9 (704 KiB from 0x08010000), the installed application bundle in sectors 10 and 11 (256 KiB from 0x080C0000), the checkpoint slots in sectors 2 and 3, and sector 1 unused. | The linker script asserts the vector size, the firmware start, and that the firmware's load image ends at or below 0x080C0000. |
| RAM | SRAM1 112 KiB and SRAM2 16 KiB form one block of 128 KiB at 0x20000000; the 64 KiB CCM at 0x10000000 is for the CPU only. The bench firmware keeps the fixture's 72 KiB allocator arena and 16 KiB main stack in the 128 KiB; the CCM is unassigned pending the services runner, whose stack and link buffers leave the rest of the CCM as the allocator's second heap region. | The footprint of the services runner decides what moves into the CCM. |
| Identity | The firmware checks DBGMCU_IDCODE device 0x413 and the flash size register, 1024 KiB, and stops on another chip. The device ID is shared by the F405, F407, F415 and F417; the build selects the chip. | The check is tested on the host against the M0 record above. |
| Pins (TARGET-01) | A line names a pin as `P`, a port letter A to K and a number 0 to 15: `PD12` (small letters are accepted). The chip table says which pins exist (ports A to I; port I has PI0 to PI11) and which the firmware keeps: PA2 and PA3 for the console, PA13 and PA14 for SWD, PH0 and PH1 for the crystal. A refused line says why. An output latches its safe level before it becomes an output, and `emergency_halt` drives every configured output to its safe level. The table check is a `const fn`, so the bench firmware asserts its wiring when it is built. | The DISC1 is configuration of the bench firmware, not of the adapter: LD4 (green) on PD12 (LD3 to LD6 are PD13, PD12, PD14 and PD15) and the user button B1 on PA0, which reads high while pressed. |
| Console | USART2 on PA2 (TX) and PA3 (RX), 230400 baud, 8N1, written at register level because the driver that owns every GPIO port also owns these pins. | ST's UM1472, as an ST community post quotes it, says the ST-LINK/V2-A's virtual COM port lines (ST-LINK_TX and ST-LINK_RX on U2 pins 12 and 13) are not connected to the F407's USART, so the DISC1 may give no console over its USB cable. The manual itself has not been checked for this entry; confirm on the owner's board. Until a link over USB exists the bench console is a 3.3 V USB-UART adapter on PA2 and GND. |
| Firmware | `firmware/trust-stm32f407`, for the chip. It runs the shared `trust-board-fixture` runner until the services runner replaces it. | Build and bench run pending. |
| Evidence | `cargo xtask portability build-firmware stm32f407` builds the chip's firmware from `chips/stm32f407.toml` (Appendix H); `inspect` and `verify` take the bench board's name `stm32f407g-disc1`. Inspection reads the sector map above: the vector table alone in sector 0, nothing loaded in sectors 1 to 3 or in the application's sectors 10 and 11, the firmware and the initial values of `.data` in sectors 4 to 9, the statics and the 72 KiB arena in the 112 KiB of SRAM below the 16 KiB main stack (0x2001C000 to 0x20020000, initial stack pointer 0x20020000), and nothing in the CCM. The verifier pins the chip words of the M0 record (DBGMCU_IDCODE and the three UID words), the 1024 KiB flash size and the 168 MHz clock, and requires exactly one `B1,CLOCK` record right after each of the two `B1,IDENTITY` records. It checks the record's fields: the source is HSE or HSI and goes with the note; SYSCLK equals the profile's 168 MHz; an HSE record has a crystal of 4 to 26 MHz that is the measurement rounded to a whole MHz; an HSI record has no crystal figure. It reads B1 as active high (the pin level equals the pressed flag; the C6's GPIO9 reads low while pressed) and bounds a scan at 10 ms of cycles, 1,680,000. | Authored 17 October 2026 and tested on the host with synthetic records only. The reader of the linked ELF and the form of a real capture are proved by the first build and bench run. |

### D.5 STM32U5A9: the STM32 target from 17 October 2026

Firmware is developed for the chip (ARCH-10). The first board is the owner's Riverdi
RVT50HQSNWC00-B, a 5-inch STM32 Embedded Display (owner, 17 October 2026); its display is not part
of this track. The STM32F407 track of D.4 is paused as of 17 October 2026 (D.5): its file, adapter,
firmware and evidence remain. The first slice of this track, S1b-8u-1, builds the chip, its pins and
its clock with no hardware run; the rows marked S1b-8u-2, S1b-8u-3 and S1b-9u are not built by it.

| Area | Decision | Evidence or remaining work |
|---|---|---|
| Chip | STM32U5A9NJH6Q: Cortex-M33 with TrustZone and a single-precision FPU, up to 160 MHz; 4 MB flash in two banks of 256 pages of 8 KiB, with read-while-write between the banks; 2512 KiB of SRAM: SRAM1 768 KiB, SRAM2 64 KiB, SRAM3 and SRAM5 832 KiB each (one block from 0x2000_0000), SRAM4 16 KiB at 0x2800_0000, and 2 KiB of backup SRAM at 0x4201_6400; one USB OTG_HS with an on-chip high-speed PHY; no Ethernet; TFBGA216. TrustZone is off by default, set by TZEN (bit 31 of FLASH_OPTR). Sources: DS13543 Rev 3 §3.4, §3.5, §3.55, Tables 2 and 171; AN5347 §2.1. | DEV_ID 0x481 (ST's `stm32u5a9xx.h` and the `stm32-data` record) and the factory TZEN value are unverified until the M0 record reads them on the part. |
| Board | Riverdi RVT50HQSNWC00-B (datasheet Rev 1.1): SWD on P3; USB on P6 (D−, D+ and ID, which floats for device mode); power on P10 (6.0 to 48.0 V); the user button S1 on PH3-BOOT0 and the user LED on PE5 (pp. 14 and 15); a CR1220 cell on BT1 for the VBAT domain. The 512 Mbit QSPI flash and the micro-SD slot are not used by this track. The board's CubeMX project sets HSE to 16 MHz in bypass mode on PH0 (`riverdi-50-stm32u5-lvgl`: `RCC.HSE_VALUE`, `PH0-OSC_IN`). | Whether the board's 16 MHz source is an oscillator or a crystal driven in bypass mode is unverified; the firmware checks that HSE is present and reports it (S1b-9u). |
| Links (ARCH-12) | USB on OTG_HS as a CDC-ACM device at full speed (DCFG.DSPD 01) on the chip's on-chip high-speed PHY, with VBUS sensing off through the session-valid override (GCCFG VBVALEXTOEN and VBVALOVAL; O2); no Ethernet. | S1b-8u-2b. The PHY sequence follows ST's sources (`stm32u5xx_ll_usb.c`, `stm32u5xx_hal.c`, and the CLKSEL codes in `stm32u5xx_hal.h`). The codes and register values are host-tested; the speed and the enumeration are unverified until the S1b-9u bench. |
| Adapter | `crates/trust-platform-stm32u5`: the chip table in `chip.rs`, the pin names of the shared STM32 crate `crates/trust-platform-stm32` (which the F407 adapter also uses), and the clock in `clock.rs`. Register-level against the `stm32u5` PAC 0.16.0 with feature `stm32u5a9`; no HAL crate. No board value is compiled in. | Host tests compare `chip.rs` with `chips/stm32u5a9.toml`; the register code is checked for `thumbv8m.main-none-eabihf`; no hardware run. |
| Clock | HSE of 16 MHz in bypass mode through PLL1 (M 4, N 80, R 2, Q 2) to SYSCLK and HCLK of 160 MHz; APB1, APB2 and APB3 undivided; voltage range 1 with the EPOD booster, the SMPS regulator and VDDIO2 valid; 4 flash wait states; the 48 MHz USB kernel clock from HSI48 (ICLKSEL) and the OTG_HS PHY reference from HSE (OTGHSSEL); clock security on while HSE runs. If HSE is not ready within a bounded wait, PLL1 runs from HSI16 and the clock record says so. The sequence follows the board's project (`SystemClock_Config` and `SystemPower_Config`) and OpenOCD's `stm32u5x.cfg`, which reaches the same 160 MHz from MSI. The runner's monotonic clock and wait are TIM2 at 1 MHz (PSC 159 on PCLK1 of 160 MHz), extended to 64 bits, with a CC1 compare armed at the wait's deadline and a WFI sleep (PORT-03; S1b-8u-2b). | The arithmetic is tested on the host (M 4, N 80 and R 2 give 160 MHz; 4 wait states; the 48 MHz choice). The register sequence is unverified until the bench run (S1b-9u). The TIM2 wait is unverified until that bench run; its compare arithmetic is host-tested. |
| Identity | The firmware checks DBGMCU DEV_ID 0x481 and the flash size register, 4096 KiB. The 96-bit UID at 0x0BFA_0700 is the USB serial number (S1b-8u-2). | Read at M0 (S1b-9u). DEV_ID is shared across the U5 family, so the flash size check is made as well. |
| Pins (TARGET-01) | A line names a pin as `P`, a port letter A to J and a pin number, as for the F407. Ports A to I have 16 pins; port J has PJ0 to PJ11; port K does not exist. The firmware keeps PA11 and PA12 (USB), PA13 and PA14 (SWD) and PH0 (the HSE in bypass mode). PC14 and PC15 are not kept in this slice; the slice that gives truST a wall clock adds them with reason `oscillator`. A refused line says why. | Host test: every port A to J round-trips, PJ12 and PK0 are refused, and each kept pin is refused with its reason. |
| Flash (S1b-8u-3) | The chip file's layout: the vectors in the first 8 KiB page of bank 1, the firmware of 2040 KiB from 0x0800_2000, the installed application of 2016 KiB as the rest of bank 2, and two checkpoint slots of 16 KiB (two 8 KiB pages each) at the end of bank 2. | Page erase and quad-word programming are S1b-8u-3. |
| RAM (S1b-8u-3) | Heap region A of 1 MiB: SRAM1, SRAM2 and the first 192 KiB of SRAM3. Statics in the rest of SRAM3. The main stack of 78 KiB at the top of SRAM5 (0x2025_C800 to 0x2027_0000), the C6's window: until this chip's bench measures its own base and level, its call depth uses the C6's (D.2), 7 levels (MEM-03). It was 32 KiB until 21 October 2026. Heap region B of 754 KiB below the stack, in SRAM5. | The map is written in S1b-8u-3, with the shared measurement crate; the bench (S1b-9u) measures the high-water against the 2 KiB headroom rule. |
| Console | None in the product firmware. The F407's USART2 console was a fixture of the paused track. | Decided with S1b-9u. |
| Program memory (MEM-12; checklist C1-21) | Measured at boot, before the program is prepared, with the chip's own sizes: the heap's free bytes then (the installed program stays in the flash), less its resource loop with the event store at the chip's maximum of 1,000 events (`Runner::heap_bytes`), and a reserve of 8,192 bytes for the replies and the program's Live Values and services (`PROGRAM_MEMORY_RESERVE_BYTES`). The chip keeps no retained values yet (retain mode `none`), so its figure has no capture. A program whose figure is more is refused before anything of it is constructed, and the chip serves the link stopped with the reason; `capabilities` reports the number as `program_memory_bytes`. | The reserve is unverified until the bench (S1b-9u). |
| Firmware (S1b-9u) | `firmware/trust-stm32u5a9`, built from `chips/stm32u5a9.toml`. Not part of S1b-8u-1. | Pending. |
| Evidence (S1b-9u) | `build-firmware stm32u5a9` and `inspect riverdi-rvt50hqsnwc00-b`, the M0 record and the bench steps of the slice. `inspect` refuses a linked image whose vector table is not alone at 0x0800_0000 in the 8 KiB vectors page; whose firmware or `.data` load image leaves 0x0800_2000 to 0x0820_0000; that puts a section or a load in the application (0x0820_0000 to 0x083F_8000) or a checkpoint slot (0x083F_8000 to 0x0840_0000); whose statics leave 0x2010_0000 to 0x201A_0000; or whose initial stack pointer is not 0x2027_0000 with the 32 KiB window below it. It names the section and the address. The CI portable lane checks the adapter for `thumbv8m.main-none-eabihf`. | The inspect checks and the lane are tested on the host with synthetic layouts only; the reader of a real linked ELF is proved by the first build and the bench run. Pending: the bench has not run. |

### D.6 WebAssembly: the runtime as a module from 16 December 2026

The runtime runs as a WebAssembly module in any host that supplies the host interface of
specification 44 §8.10 (the owner, 16 December 2026: the WebAssembly runtime is generic, and a host
that wants it adopts it). truST builds the module, tests it and documents the interface; a host, such
as a browser page, a simulator or an application, implements the interface, and truST holds no code
of any one host. The module is a device as a chip is: the same loop, services and kernel with the
chip platform of §7, and the host's facilities as its ports.

| Area | Decision | Evidence or remaining work |
|---|---|---|
| Module | `crates/trust-platform-wasm`, built for `wasm32-unknown-unknown` as `trust_platform_wasm.wasm`: the shared resource loop, services and kernel with `ChipPlatform`, whose ports call the host's imports. Every import and export of the interface is in one file, `src/abi.rs`. | CI's portable lane lints the crate for `wasm32-unknown-unknown`. A host that runs the module in CI is the next step. |
| Program | An image built for `wasm32v1-none` (specification 44 §4.4), whose module the host instantiates in the instance's memory and table after the instance checked it (specification 44 NX-18). | The module checks are tested on the host. |
| Cycle and time (ARCH-04, §8) | The host's monotonic clock and wait; simulation time at the speed the host gives (specification 46 §6.1). A host that steps its process may advance the clock to each wait's deadline. | |
| Process I/O (§9) | The input and output images, exchanged with the host at each scan, in place of the drivers that touch no real I/O; a record that enables any other driver is refused with the text of ARCH-13 (specification 44 NX-17), and a refusal of the host faults the scan as a driver's failure does. | The network drivers, `modbus-tcp` and `mqtt`, need the host's sockets, which the interface does not give (ARCH-13: reported, and the owner decides). |
| Link (ARCH-12) | The control protocol's requests and replies through the host, each request with its client, local or network. | |
| Storage (§10, TARGET-02) | Two program slots and two checkpoint slots of the sizes the host gives, and the two sectors of the device settings and of the pairings, 4,096 bytes each. | |
| Watchdog | The host's: it ends the instance and boots it again when the instance does not feed it. | |
| Firmware (TARGET-04) | None: the host loads the module. `firmware.install` is refused, as on a device without firmware slots. | |

## Appendix E — Implementation deliverables and acceptance ownership

These are future work items, not completed code or newly passing tests. Existing native tests supply behavior references; add missing assertions in the owning crate/physical harness while implementing the authorized scope. Execution follows Section 13's consolidated validation cadence.

| Deliverable | Current source boundary | Required resulting behavior and evidence |
|---|---|---|
| Complete bytecode loading and construction | Host `bytecode/format/module.rs`, `decode*`, `validate*`, `metadata.rs`, byte serialization and core reader/records; host `runtime/bytecode.rs` and `encoder/` | Move the full byte-container/decoder/validator/materialization boundary into core, with host compatibility surfaces and portable optional serialization. Keep compiler/runtime lowering and file/presentation adapters hosted. Implement 2.0 and the version matrix across producer, loader, validator, disassembler and format tests; then LOAD-10/11 preparation initializes a fresh engine without HIR. |
| Portable initialization | `runtime/vm/local_init.rs`, `local_init/expr.rs`, initializer helpers and metadata | Shared initialization plans preserve call-time evaluation, defaults, static ownership, compound copies, instance construction, and restart behavior. Initializer execution is included in work/storage budgets. |
| Shared executor/state | `runtime/core.rs`, `runtime/vm/`, `memory.rs`, core `value`/`vm` modules | Hosts and firmware call one execution implementation over prepared state. Host compatibility APIs remain available; selected optimized execution plans remain subject to parity/performance gates. |
| Bounded storage and ownership | `memory.rs`, operand/frame/local storage, compound values, caches, dependency manifests | Document and implement MEM-10/11; both MCU target graphs build; normal/first-use/fault/copy/drop paths stay within admitted storage and host threading contracts remain intact. |
| Portable standard primitives/math | `stdlib/fbs/`, `stdlib/numeric.rs`, relevant core helpers | Share timers/counters and admitted numeric functions; pin NUM-05 implementation; retain fixed logical-time traces and numeric/control oracles. |
| Platform compositions | New F401/ESP32 adapters and board firmware; existing hosted composition | Implement Appendix D mechanisms without processor-specific opcode behavior. Capture real reset, I/O, wake, watchdog, and stopped-installation evidence for each released board. |
| Native hosted/runtime-only qualification | Existing `.github/workflows/ci.yml` OS matrix and runtime behavior/restart/debug tests | Add isolated compiler-free consumer jobs and saved-artifact cases on each claimed OS/architecture. Preserve supported full-product workflows, then separately qualify bounded operation. |
| Modern compiler/dependency baseline | Root/member manifests and lockfiles, toolchain configuration, CI/release/docs workflows, `deny.toml`, all three npm projects | Separate M0U scope after the initial extraction/board checkpoint by default. Preserve extracted-before-modernization snapshots, implement MOD-01 dispositions and align MSRV/tool/support documentation. MOD-06 is its own batch, not A's. |
| Rust ownership/API design | Prepared loader, execution/storage, time and generation identities, state transitions, board/host composition | Apply Section 17 at those boundaries; preserve runtime checks and existing contracts. Native behavioral assertions and architecture evidence demonstrate the result, not pattern-count or line-count targets. |

The following observed allocation/lookup sites define concrete extraction work, not new independent architecture layers:

| Current site | Named deliverable / acceptance focus |
|---|---|
| `runtime/vm/local_init.rs`, `local_init/expr.rs` | Compile dynamic initializers to STBC; prepare instance/static storage and plans; preserve call-time/first-use semantics with no late HIR walker/cache construction. |
| Core `value/types.rs`, `retain.rs`, `vm/const_pool.rs`; relocated bytecode containers | Explicit no_std map hashers/constructors, std API compatibility, count/work bounds and insertion-order tests. Include portable CRC/alloc dependencies with complete decoder/validator relocation. |
| `runtime/vm/call.rs`, `memory.rs`, `vm/call/stdlib.rs` | **Dense POU/type/member/import identities**: reuse artifact IDs/vtable slots and prepare import signatures, arity, work/allocation/fault metadata. Remove repeated uppercase/name-key lookup from bounded dispatch. |
| Core `value/types.rs`, `vm/const_pool.rs`; host `vm/stack.rs`, `frames.rs` | Replace allocation-producing array/struct/string copies and per-call local Vec growth with admitted storage while preserving independent value semantics; account for existing Arc RMW and last-owner destruction. |
| Core `error.rs`, host `vm/errors.rs` | Fixed fault identity/context; move `SmolStr`/`format!` rendering off the bounded path without changing stable codes. |
| Core retain model; host retain snapshot/store and cycle integration | Replace name-keyed dynamic checkpoint capture on bounded paths; implement the Section 10 mailbox/durability policy and failure ordering. |
| `runtime/vm/register_ir*`, `dispatch.rs`, `scheduler/clock.rs` | Prepare optional optimized plans, move host profiling out, remove thread-local pool/Instant assumptions from shared execution, preserve deadline accounting, and implement wakeable hosted waits separately. |

These sites are grounded in R28–R33. Every touched path retains its native behavioral assertions; a table entry alone is not evidence of bounded execution.

For the early implementation scope, the minimum new acceptance set is: fresh-engine loading; nonzero and changing-input initialization; timer/array/interface state parity; the small numeric fixture; separate F401/ESP32 linking and dependency evidence; and per-region F401 preparation/RUN/stack/flash evidence followed by M2E on actual ESP32 hardware. The later release corpus retains every applicable Section 14 requirement. No test count, source move, or build-only result substitutes for those assertions.

## Appendix F — Dated dependency candidates

The [candidate table](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/research-notes.md#dated-dependency-candidates)
and [registry snapshot](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/trust-runtime-modernization-inventory-2026-10-09.json)
are dated research under D05, outside the normative specification directory.
Section 16 governs the separate modernization scope: refresh metadata, record
upgrade/replace/retain decisions, then freeze and qualify the selected graph.

## Appendix G — Design review record

| Review item | Disposition and pending evidence |
|---|---|
| H full review and temporal contract decision, 12 October 2026 | All source-review findings are accepted. The temporal width contradiction is resolved through uniform eight-byte storage and STBC 3.0, preserving explicit 1.1/2.0 ABI interpretation. Engineering writes validate reconstructed aliases before commit; retained physical layouts require compatible encoding and geometry. Native regressions and independent corrective reviews are authored; the checklist retains failed Full15 evidence and marks current corrections unverified. No platform functions are removed. |
| H mutation-lifecycle architecture review, 11 October 2026 | Independent source review identified unrestricted live storage/type-registry access as conflicting with admitted-state ownership and HOST-03. The owner delegated selection of the best behavior. HOST-03/09 now select construction-only raw access, checked live writes, scratch debug types and isolated schema candidates. Preserve live write timing and warm restart; document the Rust API migration. This revision records the contract only, not H implementation or validation. |
| A3 external review, 9 October 2026 | All findings and quality recommendations accepted. Spec 12 §11.5.8/11 define staging-write admission, shared contexts, compact templates, stable text and source/wire coverage. Checklist A3-R5/R6 owns implementation evidence; A4 runtime lifetime checks and actual execution remain mandatory. |
| Periodic-task phase defect, 9 October 2026 | Accepted as SCHED-05 with coordinated spec 10/11 amendments. The initial A4 placement is superseded by the sequencing review below. Reuse the draft readiness/regression changes, add missing non-multiple cases and discard the unsupported 75-runs-in-10-seconds hosted-runner claim. The reviewed pre-A1 code used sampled-time baselines; current implementation and validation status are recorded in the checklist. |
| Scheduling-fix sequencing review, 9 October 2026 | Accepted the review's four-batch alternative: implement and separately review the dependency-free fix first in A1, with its native regressions sharing A1's existing batch. A1 establishes the corrected scheduling contract for subsequent scopes. A4 keeps only fixture/oracle integration for this fix; metadata remains non-blocking maintenance. No new implementation authorization or fifth batch is inferred from the review. |
| A3 source-fixture admission, 9 October 2026 | Source checking correctly rejects mutable scalar initializers. Use `REF(history[delta])` against persistent FB storage for the changing-input case; keep those source diagnostics in both producers. The fixture also avoids the reserved STEP identifier. Source authoring and eventual A4 execution remain separate evidence. |

The [review archive](https://github.com/johannesPettersson80/trust-platform/blob/main/docs/notes/runtime-portability/research-notes.md) retains all
17 v0.4 dispositions and the eight v0.6 follow-up dispositions, including corrected
claims and unexecuted evidence. Current choices are expressed in the requirements
and milestones above; historical approval of a plan is not runtime or hardware
qualification. A1 fixes scheduling and freezes the corrected native and numeric
fixtures; A3 settles exact 2.0 layouts before
format implementation. A4 proves integrated source-free execution, and Scope B/M2E
supplies physical resource evidence.

## Appendix H — Chip description files

TARGET-03 describes each supported chip once, in `chips/<chip>.toml`. This appendix defines that
file. The supported chips are the ESP32-C6 (`chips/esp32c6.toml`) and the STM32U5A9
(`chips/stm32u5a9.toml`, D.5), whose file its adapter's tests read and check; both are in the
catalog, and `build-firmware` builds their firmware crates. The STM32F407 (D.4) was deleted with
the bytecode engine on 24 October 2026 and the STM32F401 of the NUCLEO-F401RE retired on
17 October 2026 (owner); neither has a file. A development board has no
file (ARCH-14): its pins are named in `io.toml` and its other wiring is detected or named in
`device.toml` (TARGET-01, TARGET-02).

### H.1 Reading a file

A chip file is TOML. Every key below is required unless the table names it for one family only;
`sources.measured_on` follows rule 10 of H.5. A key the format does not define, a missing key, a
value of the wrong type and a word outside a closed list are refused, and so is a file that breaks
a rule of H.5. Numbers are integers; addresses and IDs may be written in hexadecimal. Sizes are in
KiB.

### H.2 Keys

| Table | Key | Meaning |
|---|---|---|
| `[identity]` | `name` | The chip's name: the file's name without `.toml`, in small letters and digits. `build-firmware` takes it. |
| | `model` | The manufacturer's name for the chip, for example `STM32F407`. |
| | `family` | The platform adapter that drives the chip, which also decides how its pins are named: `stm32f4` (`crates/trust-platform-stm32f4`), `stm32u5` (`crates/trust-platform-stm32u5`) or `esp32` (`crates/trust-platform-esp32`). |
| | `device_id` | The number the chip reports for itself, by which the firmware and a probe recognize it. For the STM32 families (`stm32f4`, `stm32u5`): DEV_ID, bits 11:0 of DBGMCU_IDCODE, which the firmware checks at start and a debug probe reads; the firmware also checks that the flash size register equals `memory.flash.kib` (D.4, D.5). `esp32`: the chip ID that the ROM and espflash report and the firmware image header carries (D.2). |
| | `usb_bootloader` | `{ vid, pid }`: the USB IDs the chip shows while its own boot loader runs, through which truST is installed over USB (TARGET-04). The USB search recognizes a chip by them. |
| `[processor]` | `core` | The processor core. |
| | `isa` | Its instruction set. |
| | `rust_target` | The Rust target the firmware is built for. |
| | `fpu` | `none`, `single` or `double` precision. |
| `[clock]` | `max_hz` | The highest processor clock of the data sheet. |
| | `firmware_hz` | The clock the truST firmware runs the processor at. |
| | `crystal_min_hz`, `crystal_max_hz` | The crystals the chip's oscillator accepts. |
| `[memory.flash]` | `start`, `kib`, `sectors` | `stm32f4` and `stm32u5` only: flash in the chip's address space, from address `start`, of `kib`, with its erase sectors in address order as runs `{ count, kib }`. |
| `[memory.spi_flash]` | `erase_kib` | `esp32` only: flash on the chip's SPI flash interface, in the package or the module. Its size is the device's own and is read when truST is installed; `erase_kib` is its erase unit. |
| `[[memory.ram]]` | `name`, `start`, `kib`, `dma` | One entry per RAM region: its name in the reference manual, its first address, its size, and whether DMA reaches it (the F407's CCM is for the CPU only). |
| `[events]` | `default_capacity`, `max_capacity` | The newest events the chip's event store keeps when the project sets none, and the most a project may set (truST's own choice, H.4). The firmware sizes its event store with them, and admission refuses a project above the maximum (specification 11, the event store; §5.1.1 step 7). |
| `[layout]` | `vectors` | `stm32f4` and `stm32u5` only: the vector table. |
| | `bootloader`, `partition_table` | `esp32` only: the second-stage boot loader and the partition table. |
| | `firmware` | The truST firmware: its first slot when the file names `firmware_b`. |
| | `firmware_b`, `firmware_select` | The second firmware slot, of the size of `firmware`, and where the boot loader keeps which slot it boots (TARGET-04): optional, and a file names both or neither. |
| | `device_a`, `device_b` | The two sectors of the device settings, `device.toml` (TARGET-02): optional, and a file names both or neither. Each is `{ start, kib }` of exactly one erase unit, apart from every other region. |
| | `pairing_a`, `pairing_b` | The two sectors of the pairings (specification 11 §6.9.6): optional, and a file names both or neither. Each is `{ start, kib }` of exactly one erase unit, apart from every other region. |
| | `application` | The separately installed application (DEPLOY-01). |
| | `application_a`, `application_b` | The two program slots of the program store (§5.1): optional, and a file names both or neither. Each is `{ start, kib }` of the same size, inside `application`, on erase-unit boundaries and apart from the other slot and the checkpoint slots. |
| | `checkpoint_a`, `checkpoint_b` | The two checkpoint slots of the retain store, so that an interrupted write keeps the last good checkpoint (RETAIN-02); §10.1 defines their contents. |
| | `boot_counter_a`, `boot_counter_b` | The two sectors in which a chip keeps its boot counter (PORT-05; D.2): optional, and a file names both or neither. Each is `{ start, kib }` of exactly one erase unit, inside the flash, on erase-unit boundaries and apart from every other region, so that no tool and no later layout uses them. |
| `[interfaces]` | `usb`, `ethernet`, `wifi`, `bluetooth`, `uart`, `can`, `spi`, `i2c`, `adc`, `dac`, `timers`, `pwm` | The chip's peripherals of each kind, by the manufacturer's names. An empty list means the chip has none. An Ethernet PHY and other wiring belong to the board. |
| `[gpio]` | `ports` | `stm32f4` and `stm32u5` only: `{ port, pins }` for each GPIO port, its pins counted from 0; a pin is named like `PD12`. |
| | `pins` | `esp32` only: the number of GPIOs, `GPIO0` upwards; a pin is named like `GPIO18`. |
| | `reserved` | `{ pin, reason }` for each pin the firmware keeps for itself, which `io.toml` cannot use; `reason` is `console`, `debug`, `flash`, `oscillator` or `usb`. |
| `[firmware]` | `crate` | The firmware crate's directory, under `firmware/`. |
| | `bin` | Its binary. |
| | `components` | The runtime components the firmware holds (H.3). |
| `[sources]` | `documents`, `measured`, `measured_on`, `unchecked` | Where the values come from (H.4). |

Layout regions are `{ start, kib }`. Their addresses are bus addresses in `memory.flash` and flash
offsets in `memory.spi_flash`. The pins are those of the chip's largest package; a board's package
may have fewer, and its `io.toml` names only pins it has.

### H.3 Components

**Specification 52.** Its step 2 replaces this catalogue with RC-41's: `communication`, `modbus-rtu` and `ethercat` give way to the system components `net`, `serial`, `can` and `ethernet-frames`, and Bluetooth devices move to `discovery`.

The component names are a closed list. Each is one runtime service of ARCH-11, the same code on
every target (ARCH-14):

| Component | What it is |
|---|---|
| `engine` | The engine, `trust-runtime-core`: bytecode execution, tasks and cycles, the process image. |
| `control` | The control connection and its protocol: status, start, stop and restart, resource states and faults, events and log. |
| `live-values` | Live Values: read, write, force and release. |
| `debug` | Debugging (specification 13). |
| `deploy` | Program loading, including online change. |
| `access` | Access rights: tokens, roles and pairing, TLS and signed deployment. |
| `discovery` | Discovery and the mesh (ARCH-12). |
| `communication` | The communication services: the `io.toml` drivers, and Bluetooth devices where the chip has Bluetooth. |
| `web-hmi` | The web pages and the HMI. |
| `modbus-rtu` | The `modbus-rtu` driver on the chip's UARTs. |
| `ethercat` | The `ethercat` driver on a chip with an Ethernet controller. |
| `opcua` | The OPC UA server and client (SERVICE-03). |
| `ads` | The Beckhoff ADS client and server. |
| `cloud` | The runtime cloud and the fleet. |
| `observability` | The historian with its alerts, and the Prometheus metrics. |
| `openot` | OpenOT telemetry (SERVICE-04). |
| `simulation` | Simulation (SERVICE-05). |

A firmware holds `engine` and lists each further component once it holds it, as measured. The
ESP32-C6 firmware holds `engine`, `control` and `live-values`, as its bench measured them on
18 October 2026 (the control requests of S1b-5 and Live Values at the pins), and `debug` and
`deploy`, as its bench measured breakpoints, stepping and Live Values writes of a compiled program,
and its online change, on 24 October 2026; the STM32F407 firmware holds `engine` alone. Several resources in one configuration,
and several runtimes on one chip (ARCH-15), are not components: every firmware runs them, and how
many runtimes fit a chip is measured and reported (ARCH-13). Linux, macOS and Windows run every
component and have no chip file. The tools offer what the device's chip file lists and refuse a
project that needs a component it lacks, naming the chips whose files list it (ARCH-14).

### H.4 Measured and data-sheet values

A value is the manufacturer's, from the documents in `sources.documents`, or truST's own choice
(the layout, the firmware clock, the firmware and its components, and the `[events]` default and
maximum), unless `[sources]` says otherwise. `measured` lists the values that were read on a chip,
and `measured_on` says on which device and when. `unchecked` lists manufacturer values that the
repository's records do not yet confirm; a reviewer checks them against the documents before a tool
relies on them. An entry is a key path such as `identity.device_id`. A path through an array of
tables names that key in every entry (`memory.ram.dma`); a path to a table or an array names all of
it.

### H.5 Rules

The reader refuses a file that breaks one of these rules:

1. `identity.name` is the file's name, of small letters and digits. `model`, `core`, `isa`,
   `bin` and every name in a list are not empty.
2. For `stm32f4` and `stm32u5`, `device_id` is 1 to 0xFFF, the twelve bits of DEV_ID.
3. `firmware_hz` is more than 0 and at most `max_hz`; `crystal_min_hz` is more than 0 and at most
   `crystal_max_hz`.
4. The Rust target is of the family's architecture, `thumb` for `stm32f4` and `stm32u5` and `riscv32` for
   `esp32`, and it agrees with the FPU: an `eabihf` target has an FPU and an `eabi` target none; a
   RISC-V target's letters are the instruction set (`riscv32imac` is `RV32IMAC`), and its F or D
   letter is the FPU.
5. `stm32f4` and `stm32u5` describe their flash in `memory.flash` and `esp32` in `memory.spi_flash`, and neither
   in the other. The sectors add up to `kib`. The flash, every sector run, RAM region and layout
   region, and the erase unit hold at least 1 KiB; there is at least one RAM region; an `esp32`
   chip has at least one GPIO.
6. The RAM regions have different names, lie below 4 GiB and overlap neither one another nor
   `memory.flash`.
7. The layout has the family's regions and no others: `vectors` for `stm32f4` and `stm32u5`;
   `bootloader` and `partition_table` for `esp32`. Each region lies inside `memory.flash` and
   starts and ends on a sector boundary, or, in SPI flash, on a multiple of `erase_kib`. No two
   regions overlap. `vectors` starts at the first byte of the flash, where the processor starts,
   and `bootloader` at offset 0, where the ROM loads it. A file names `boot_counter_a` and
   `boot_counter_b`, `device_a` and `device_b`, and `pairing_a` and `pairing_b` each both or
   neither, and each is exactly one erase unit: one sector, or in SPI flash `erase_kib`.
8. Each name is listed once in each list of `interfaces`, in the ports, the reserved pins, the
   components and the documents. `stm32f4` and `stm32u5` have `ports`, with letters A to K and
   1 to 16 pins each, and no `pins`; `esp32` has `pins` and no `ports`. A reserved pin is named in
   its family's form and is a pin of the chip.
9. `firmware.crate` is a directory under `firmware/`, and the components include `engine`.
10. `sources.documents` is not empty. Every path in `measured` and `unchecked` names a key outside
    `[sources]`, and no path is listed twice or inside another listed path. `measured_on` is given,
    and not empty, exactly when `measured` is not empty.
11. The event store's capacities form a range: 1 <= `default_capacity` <= `max_capacity` <=
    1,000,000.

### H.6 Where the files are read

The crate `crates/trust-chips` reads and checks chip files and embeds, as the catalog of supported
chips, the files of the chips whose firmware crate is in the repository, in which no two files have
one name. It depends on no firmware or
platform adapter, so `trust-runtime` (its command line, and the USB search and installation of
TARGET-04) and `xtask` can use it; the adapters use it only in their host tests.
`cargo xtask portability build-firmware <chip>` builds the firmware of a chip in the catalog from its
file: its crate, binary and Rust target. `inspect` takes a bench board: `esp32c6-devkitc-1` or
`riverdi-rvt50hqsnwc00-b`, whose first bench run is still to come (S1b-9u). A bench profile holds the bench's own values, such as the
button's polarity, the fixture's memory budget and the module's flash, and takes its chip values
from the chip's file. Host tests compare the adapters' chip data with the files: the STM32U5A9 table in its
`chip.rs` and the C6 profile with its boot counter sectors. The xtask tests compare the firmware's
linker scripts and partition table, the inspector's regions and the verifier's pinned chip IDs
with them. A chip value is thus written once, in its file, and checked wherever code repeats it.
