# Detect a jam on the OIP conveyor

Run this Structured Text controller against the
[Jam Detection project in Open Industry Project](https://github.com/Open-Industry-Project/Open-Industry-Project/tree/e24241506570856ba8a08973f003d9cee6bfa7ed/examples/projects/jam-detect).
The simulator supplies the belt, the box source, the photoeye, physics and both tests.
The truST program drives the belt and infeed.

## What you learn

Use the photoeye and a two-second timer to distinguish normal movement from a
blocked belt. Check the motion of the box independently of the PLC outputs.

## What you need

Use the truST repository and its matching toolchain. Check out the OIP revision
linked above and install its npm dependencies. OIP Desktop is optional.

## Step by step

1. Build the controller from the root of the truST repository.

```bash
trust-runtime build --project examples/oip/jam-detect --target wasm --adapter oip --json
```

2. Set `wasm` to the reported `module.path` and `manifest` to `description.path`.
   Use absolute paths from the same build.
3. In the OIP checkout, validate the module and run the two tests. The override
   leaves the original scene and its PLC source intact.

```bash
npm run check-module -- "$wasm" "$manifest"
npm run test-project -- examples/projects/jam-detect --module "$wasm" --manifest "$manifest" \
  --jobs 1 --trace Eye,BeltRun,JamAlarm --cargo 2,3,7.5,11.5 --junit jam-results.xml
```

## What happened

The first test requires a moving box to reach the downstream zone. The second blocks
a box, checks that the two-second timer stops the belt, restarts while the box is
still there and checks for a second alarm. Clearing the obstruction and resetting
lets the next box through. The test runner writes both results to `jam-results.xml`.

## Try it yourself

In OIP Desktop, open a copy of the project and choose **PLC → Load Compiled Program**.
Select both files from that generation. Press Play, then pulse Start. Watch the photoeye
as a box passes. The project tests supply the obstruction and the reset pulses automatically.

## Reference

| The machine supplies | Address | What the program does |
|---|---|---|
| Start | `%IX0.0` | Latch the belt on while Stop and the jam alarm are clear |
| Stop | `%IX0.1` | Turn off the belt and infeed |
| Reset | `%IX0.2` | Clear the latched alarm when the timer is clear |
| Eye | `%IX0.3` | Time how long a box blocks the eye while the belt runs |

`BeltRun` and `Infeed` are output bits 0 and 1 of byte 0. `JamAlarm` is bit 2.
The names are global because the independent OIP project wires bare tags. The direct
addresses tell the simulator which way each signal travels. `Line.Dwell.ET` is the
elapsed time on the program instance.

OIP controls simulation time. Its first periodic call can
come one 10 ms interval after the native scheduler's initial release.
