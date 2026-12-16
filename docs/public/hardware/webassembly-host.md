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
| Build a program for it | `trust-runtime build --target wasm32v1-none` |
| Install the program | `transfer.begin`, `transfer.part` and `program.install` over the host's link, as on a chip |
| A complete host to start from | `crates/trust-runtime/tests/wasm_runtime/host.rs`, on the Wasmi engine |

## The Module

```bash
rustup target add wasm32-unknown-unknown
cargo build -p trust-platform-wasm --target wasm32-unknown-unknown --profile wasm-release
```

The module is `target/wasm32-unknown-unknown/wasm-release/trust_platform_wasm.wasm`. It imports
18 functions of the module `trust`, and exports five functions, its `memory` and its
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
| `read`, `program`, `erase` | storage that outlives the instance, in eight areas with a flash's rules |
| `random` | bytes from a cryptographically secure generator |
| `bind`, `unbind` | the program's own module, instantiated in the instance's memory and table |
| `reset`, `diagnostic` | a reset that the control link asked for, and text for the host's log |

Specification 44 NX-19 gives each function's arguments, results and rules. The host checks every
pointer and length it is given, and never calls the instance from inside one of its imports.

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
slots, and two sectors each of the device settings and the pairings. An erased byte reads `0xff`,
`program` writes whole 4-byte units into erased bytes, and `erase` erases whole units of 4,096 bytes.
The instance alone decides what the areas hold. When the host boots a new instance on the same
areas, it starts the installed program warm, with its retained values, as a chip does at power-on.

## The Reference Host

`crates/trust-runtime/tests/wasm_runtime/host.rs` is a complete host in Rust on the
[Wasmi](https://github.com/wasmi-labs/wasmi) engine. truST's tests run the release module on it: they
check the module's imports and exports against the interface, install ST programs over the link, run
their scans on the host's process image, change a program online, keep the retained values across a
boot, and run a program on simulation time. Start a host of your own from it.
