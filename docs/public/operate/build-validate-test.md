# Build, Validate, Test

## The Core Loop

```bash
trust-runtime build --project ./my-plc --sources src
trust-runtime validate --project ./my-plc
trust-dev test --project ./my-plc --output json
```

## What each command proves

### `build`

- parses and type-checks ST sources
- resolves project dependencies
- compiles them into the program image `program.tpi`, with its deployment
  record `deployment-record.bin` (the first build installs the compiler
  toolchain when none is installed)
- prints the program's size and [what it is made of](#what-a-programs-size-is-made-of)

### `validate`

- validates `runtime.toml`
- validates `io.toml`
- admits the program image as the computer admits it when it starts (its CPU
  and the image checks)

### `test`

- discovers ST tests in the project
- compiles an unfiltered project before reporting that it has no test POU
- runs them with configurable timeout and output format
- can list tests without executing them

## What A Program's Size Is Made Of

`build` prints how large the program image is and which part of the project takes the room, the
largest first. This is `examples/oscat_smoke`, a small project that uses the OSCAT library, built
for the ESP32-C6 with `--target esp32c6`:

```text
Debug image 405636 bytes: code 240392, read-only data 4877, starting memory 7392
     173468  library OSCAT
     152975  tables of names, types and statements
      28136  truST's own functions
      20044  Rust's library and other crates
      18744  the project
       7392  starting values
       4877  constants
Memory figure: 193673 bytes (areas 7388, stack 25660, bookkeeping 160617, retain capture 8)
```

The parts add up to the size of the image:

- **library …**: the Structured Text and the Rust code of one library
- **the project**: the project's own Structured Text and Rust code
- **truST's own functions**: the standard functions and function blocks, and the code that the build
  writes around the program
- **Rust's library and other crates**: what the Rust code needs beside its own
- **tables of names, types and statements**: what the debugger, the HMI and the other tools read of
  the program
- **starting values** and **constants**: the program's data

`build/build.json` holds the same figures for a script. To see what one library costs, build the
project with it and without it: the compiler puts small functions into their callers, where they
count for the caller.

`Memory figure` is the memory that the program needs while it runs, which is another matter than the
size of its image. When a library of the project has Rust code that keeps data of its own, the build
prints below it how many bytes that code needs more; a chip needs both.

A computer runs a program image of any size, whose `stack` may be at most 1 MiB. A chip keeps the program and its deployment record in a slot
of a fixed size ([Supported Chips](../hardware/supported-chips.md)). When no chip of the target has a
slot that holds the program, the build refuses it, and names both sizes and the parts.

## Run Tests In VS Code

Structured Text tests also appear in VS Code's native **Testing** view — no custom panel to learn. Open
the Testing view (the flask icon in the Activity Bar) to see your test files, run one test or all of them,
and read the result.

![The VS Code Testing view with a "ST tests: 3 passed, 0 failed, 0 errors" result](../assets/images/vscode/vscode-test-runner.png)

*Run Structured Text unit tests from the standard Testing view — here, 3 passed, 0 failed, 0 errors.*

## Worked Example

The unit-testing tutorial holds sources and tests, so it builds and runs its
tests:

```bash
trust-runtime build --project ./examples/tutorials/10_unit_testing_101 --sources src
trust-dev test --project ./examples/tutorials/10_unit_testing_101 --output json
```

`validate` checks a project that a runtime runs, with its `runtime.toml` and
`io.toml`; the tutorial has neither, so on it `validate` reports `missing
runtime.toml`. Validate a shipped runtime project instead:

```bash
trust-runtime validate --project ./examples/memory_marker_counter
```

![Validation success](../assets/images/terminal/validate-success.gif)

*Figure:* A clean `validate` pass against a shipped project. This is the
config/bundle safety gate before runtime troubleshooting.

![Build failure with a syntax error](../assets/images/terminal/build-failure.gif)

*Figure:* A deliberate one-line build break in a temporary project copy. This is
the shape of a compile failure, not placeholder garbage syntax.

## Test JSON Output And JUnit Output

Use JSON output when an agent or CI parser needs machine-readable results:

```bash
trust-dev test --project ./my-plc --output json
```

Use JUnit output when your CI system expects test-report artifacts:

```bash
trust-dev test --project ./my-plc --output junit
```

![JUnit test output](../assets/images/terminal/test-junit.gif)

*Figure:* JUnit XML emitted from the unit-testing tutorial. This is the CI-safe
artifact shape to feed into a test-report parser.

Useful test options:

- `--list`
- `--filter <substring>`
- `--timeout <seconds>`
- `--output human|junit|tap|json`
- `--ci`

## CI Loop

For CI or automation:

```bash
trust-runtime build --project ./my-plc --ci
trust-runtime validate --project ./my-plc --ci
trust-dev test --project ./my-plc --ci --output junit
```

## Typical Failure Pattern

1. `build` fails:
   fix source code first.
2. `build` passes but `validate` fails:
   fix config shape or bundle/runtime mismatch.
3. `build` and `validate` pass but `test` fails:
   logic behavior is wrong even though the project is structurally valid.

## Related

- [Compile, Validate, Reload](compile-validate-reload.md)
- [trust-runtime CLI](../reference/cli/trust-runtime.md)
- [trust-dev CLI](../reference/cli/trust-dev.md)
- [Tutorials](../examples/tutorials.md)
