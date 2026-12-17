# Run truST In A WebAssembly Host

The truST runtime also comes as one WebAssembly module. A host instantiates it: a browser page, a
Node.js program, a co-simulation tool or a program with its own WebAssembly engine. The host gives
the module a clock, storage, the control link and the process image through the host interface,
version 1 (specification 44 NX-19), and the module does the rest as the runtime of a chip does. It
answers the same control requests as every truST runtime, so VS Code, `trust-runtime ctl` and the
other tools work with it once the host carries the link to them.

| Task | Command or file |
| --- | --- |
| Build the runtime's module | `cargo build -p trust-platform-wasm --target wasm32-unknown-unknown --profile wasm-release` |
| Build a program for it | `trust-runtime build --target wasm32v1-none`, with its Rust POUs as for every target |
| Install the program | `transfer.begin`, `transfer.part` and `program.install` over the host's link, as on a chip |
| Run a device on this computer | `node crates/trust-platform-wasm/js/trust-node.mjs <module> --storage <folder> --listen unix://<socket>` |
| Host it in JavaScript | `crates/trust-platform-wasm/js/trust-host.mjs`, for browsers, Node.js, Deno and Bun |
| Host it in Rust | `crates/trust-runtime/tests/wasm_runtime/host.rs`, on the Wasmi engine |

## The Module

```bash
rustup target add wasm32-unknown-unknown
cargo build -p trust-platform-wasm --target wasm32-unknown-unknown --profile wasm-release
```

The module is `target/wasm32-unknown-unknown/wasm-release/trust_platform_wasm.wasm`. It imports
17 functions of the module `trust`, and exports five functions, its `memory` and its
`__indirect_function_table`:

| Export | What the host does with it |
| --- | --- |
| `trust_interface_version()` | refuses the module unless it returns 1 |
| `trust_boot(id, boot, cause, program, checkpoint)` | calls it once: the device's identity, the boot count, how the last instance on this storage ended, and the sizes of the program and checkpoint slots |
| `trust_simulation(speed)` | calls it before the first poll to run the program on simulation time, 1 to 100 times as fast |
| `trust_poll()` | calls it again and again: each call serves the link, runs a scan that is due and waits |
| `trust_resource_state()` | reads the state: 1 stopped, 2 running, 3 paused, 4 faulted |

## What The Host Gives

| Imports | The host's part |
| --- | --- |
| `monotonic_ns`, `utc_ms` | a clock that never goes back, and the wall clock when there is one |
| `wake_count`, `wait_until_ns` | its events, such as a request received, and the waits of the loop |
| `watchdog`, `feed` | a watchdog that boots the instance again when it stops feeding |
| `inputs`, `outputs` | the process image: the input bytes before a scan, the output bytes after it |
| `receive`, `send` | the control link: one JSON request or reply per call, at most 8,192 bytes |
| `read`, `write` | storage that outlives the instance, in eight areas of plain bytes |
| `random` | bytes from a cryptographically secure generator |
| `bind`, `unbind` | the program's own module, instantiated in the instance's memory and table |
| `reset`, `diagnostic` | a reset that the control link asked for, and text for the host's log |

Specification 44 NX-19 gives each function's arguments, results and rules. The host checks every
pointer and length it is given, and never calls the instance from inside one of its imports.

## The Program

`trust-runtime build --target wasm32v1-none` builds the project's program into a WebAssembly module
that the runtime's module binds, as a chip's runtime loads a program built for its CPU. A project
with [Rust POUs](../develop/rust-pous.md) builds the same way: its crate compiles into the program's
module, and the build refuses the same Rust as on every target, naming the POU or the `static`.

## The Process Image

The program's `AT %I…` and `%Q…` variables are bytes of the host's process image, at their byte
offsets and little-endian: `%IW0` is input bytes 0 and 1, `%QD4` output bytes 4 to 7. The host fills
the input image before each scan and takes the output image after it. When the program stops or
faults, the host is given the safe state of the project's `[[io.safe_state]]`, marked as such.

The project's I/O driver is `simulated`, or `sim`, `noop` or `none`: the host's image takes its
place. A program whose project names another driver, such as `modbus-tcp`, `mqtt` or `loopback`,
does not start, and `status` says why:

```text
the installed application uses the modbus-tcp driver, which the WebAssembly host does not carry out
```

## Time

The loop takes its cycle and its waits from `monotonic_ns`. A host that runs in real time returns
the time of its own clock. A host that drives a process in steps, such as a co-simulation, may move
its clock to the deadline of each wait at once: the run is then as fast as the host, and repeats
exactly. A 10 ms task then scans exactly 100 times in each second of the host's clock.

## Storage

The host keeps eight areas, which outlive every instance: the two program slots, the two checkpoint
slots, and two sectors each of the device settings and the pairings. A new area reads `0xff` in
every byte. `read` gives bytes of an area and `write` keeps bytes there as they are, on durable
storage before it returns. The host needs no rule of a flash: the instance programs and erases the
areas as a chip's flash does, and it alone decides what the areas hold. When the host boots a new instance on the same
areas, it starts the installed program warm, with its retained values, as a chip does at power-on.

## Clients And Access

Each request the host passes to `receive` names its client in 19 bytes: `0` for a local client, or
`4` or `6` for a network client, then its IPv4 or IPv6 address and its port. The device's access rules
read them as trust-runtime reads its own clients: a local client is trusted as trust-runtime's local
socket, and a network client as its TCP client, which needs the device's control token for more than
reading. Give the local tag only to a client that the host's own user controls, such as the program
that started the device or a socket that only that user may open. The host remembers which client
each request came from: `send` answers the client of the last request received.

## Several Devices

One instance is one device: one resource, its own memory, its own storage and its own link. A host
that runs several devices instantiates the module once for each, gives each its own eight storage
areas, and never passes one device's requests to another.

## Versions And Limits

The interface has a version, and a host implements exactly the versions it was built for. It calls
`trust_interface_version` first and boots no instance of another version, with a message that names
both:

```text
the instance implements host interface version 2; this host implements 1
```

A changed signature or contract, or an import added or removed, makes a new version; a runtime and a
host from different truST releases therefore never run on a contract that one of them does not keep.

The instance's memory and function table have no maximum: the instance grows its memory for each
program, and holds two programs during an online change; the host binds each program in the table
slots that an earlier program released, and grows the table only for the rest, so that loading
programs and changing them online keeps the table at the programs bound at once. A host that
limits them sets the limit above the instance's memory after a boot plus twice the largest
program's data and stack. A program that does not fit is refused as an
invalid image is, and the running program stays:

```text
the instance has no 1114112 bytes for the module's data and stack
the host did not bind the program's module
```

## Debugging And Workers

While the debugger holds a scan at a breakpoint or a pause, the instance stays inside `trust_poll`,
serves its link and waits in `wait_until_ns` until the next request. So a host that debugs blocks in
that wait and goes on receiving requests on another thread: the instance runs on a thread of its
own, in a browser a dedicated worker. A browser worker waits with `Atomics.wait` on a
`SharedArrayBuffer`, which a page has only when it is cross-origin isolated, served with these
headers:

```text
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

A host that cannot block returns from `wait_until_ns` at once and polls again at the deadline or at
the next request. It runs programs, Live Values and online changes as any host does, but it offers
no debugging. A host ends an instance for its watchdog and for `reset` by ending its thread or
worker, since a call in progress cannot end itself.

## The JavaScript Host

`crates/trust-platform-wasm/js` holds the host that truST ships for JavaScript engines.

`trust-node.mjs` runs a device on this computer under Node.js 20 or later. Its instance runs in a
worker thread whose waits block, so it debugs; its storage is a folder of files that outlives the
process:

```bash
node crates/trust-platform-wasm/js/trust-node.mjs \
  target/wasm32-unknown-unknown/wasm-release/trust_platform_wasm.wasm \
  --storage ~/trust-devices/line-1 \
  --listen unix:///run/user/1000/trust-line-1.sock \
  --listen tcp://127.0.0.1:4850
```

| Option | Clients |
| --- | --- |
| `--stdio` | the program that starts the device, on its standard input and output: a local client |
| `--listen unix://<path>` | local clients on a socket that only this user may open (Linux and macOS) |
| `--listen tcp://<address>:<port>` | network clients: Viewers until they send the device's control token |
| `--id <16 hex digits>` | the device's identity; by default the one the storage folder keeps |

Connect VS Code or `trust-runtime ctl` to `unix:///run/user/1000/trust-line-1.sock` to install and
debug, and set a control token in the device settings before you serve other computers over TCP. The
device's log goes to the standard error. A reset, a trap or a starved watchdog ends the instance, and
the host boots a new one on the same storage, which `status` reports as the last reset.

`trust-host.mjs` is the host itself, for a page, a simulator or a tool of your own:

```js
import { MemoryStorage, TrustInstance, steppedClock } from "./trust-host.mjs";

const clock = steppedClock();
const device = await TrustInstance.create(moduleBytes, {
  storage: new MemoryStorage(1 << 20, 64 << 10),
  clock,
  onReply: (text) => console.log(text),
  onOutputs: (bytes, safe) => plant.write(bytes, safe),
});
device.boot({ id: 1n });
device.link.push('{"id":1,"type":"status"}');
device.inputs = plant.read();
device.runFor(100_000_000); // 100 ms of the stepped clock
```

| Part | What it is for |
| --- | --- |
| `TrustInstance` | one device: `create`, `boot`, `poll`, `runFor` on a stepped clock, `runBlocking` in a worker |
| `MemoryStorage` | the eight areas in memory; any object with `read` and `write` works |
| `QueueLink` | requests within one thread, the default: no debugging |
| `SharedLink` | requests from another thread to the instance's worker, whose waits block: debugging |
| `engineClock`, `steppedClock` | real time, or a clock the host moves from deadline to deadline |

## The Rust Host

`crates/trust-runtime/tests/wasm_runtime/host.rs` is a complete host in Rust on the
[Wasmi](https://github.com/wasmi-labs/wasmi) engine. truST's tests run the release module on it: they
check the module's imports and exports against the interface, install ST programs over the link, run
their scans on the host's process image, change a program online, keep the retained values across a
boot, and run a program on simulation time. The same tests run the module under `trust-node.mjs`:
they install and run a program over its standard streams, read it as a network client, reset the
device, start a new process on the same storage, and send requests while the debugger holds a scan.
