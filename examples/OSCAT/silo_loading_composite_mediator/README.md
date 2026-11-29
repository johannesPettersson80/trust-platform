# Silo Loading: One Line, Three Silos, Purge Before You Switch

A pneumatic conveying line fills three silos: a blower moves the air, a feeder puts the material
in, and a diverter at the end sends it to one silo. Run the classic version, one function block
around OSCAT's `HYST`, and the OOP version, in which the silos form a composite and a mediator owns
the line, and watch tests in simulated time fill two silos one after the other. You learn why a
diverter never moves with material in the line, why the emptiest silo goes first, and how a band
keeps a full silo from asking again for every few kilograms.

## What you learn

- When a silo is full or stops asking, the feeder stops first and the blower purges the line for
  10 s; only then is the route free. This example switched its diverter while material was still
  in the line, which blocks it or spills.
- The emptiest silo that asks and is not full gets the line, so the silo that needs material most
  is served first; a fixed order, as this example had, serves the first silo again and again.
- A silo is full above 90 % and ready again only below 85 %, `HYST`'s band, so it does not restart
  the line as soon as it falls below 90 %.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/silo_loading_composite_mediator/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/silo_loading_composite_mediator/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicSiloLoaderPurgesBeforeItSwitches (src/Tests.st) [2ms]
    PASS [2/2] TEST_PROGRAM::ClassicSiloLoaderPurgesWhenARequestDrops (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6215ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicSiloLoader` starts the purge when the
   active silo is full or no longer asks, and frees the route only when the purge has run:

    ```st
    Purge(IN := Purging, PT := T#10s);
    IF Purge.Q THEN
        Purging := FALSE;
        ActiveSilo := INT#0;
    END_IF;
    ```

    A free route goes to the emptiest ready silo, found by the function `EmptiestSilo`. The blower
    runs while a silo has the route, the feeder only while it is not purging, and the diverter of
    the active silo stays set through the purge.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/silo_loading_composite_mediator/oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/silo_loading_composite_mediator/oop
    PASS [1/3] TEST_PROGRAM::SiloLoaderPurgesBeforeItSwitches (src/Tests.st) [3ms]
    PASS [2/3] TEST_PROGRAM::SiloLoaderPurgesWhenARequestDrops (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::SiloNodeStaysFullUntilBelowEightyFive (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (8269ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `SiloNode` and `SiloFarm` both implement `ISiloNode`:
   a silo answers for itself, with the OSCAT OOP library's `HysteresisSwitch` for full, and the farm
   answers for its three silos. `TransferPathMediator.Grant` walks the farm's children to find the
   emptiest ready silo:

    ```st
    Candidate := Farm.GetChild(Index := Index);
    IF Candidate.Requesting AND NOT Candidate.HighLevel THEN
        IF NOT Found OR Candidate.LevelPct < LowestLevel THEN
    ```

    It holds the active silo, starts the purge and frees the route as the classic block does.
    `Main` sets the system up in its first scan and gives the feeder its own output.

5. Read `SiloLoaderPurgesBeforeItSwitches` in `oop/src/Tests.st`. Its `SiloModel` is the tests'
   silos: the silo whose diverter is set gains 0.125 % for each scan the feeder ran, a step that is
   exact in binary. With `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` the test
   runs for 603 cycles, a minute of simulated time.

## What happened

**The emptiest first.** Silos 1 and 2 ask, at 80 and 50 %. Silo 2, the emptiest, gets the line in
cycle 1 and fills by 1.25 % a second: 90 % in cycle 321, not yet full, as `HYST` needs more than
90 %, and 90.125 % in cycle 322, full. The second Try-it serves the fullest silo instead, and silo 1
gets the line in cycle 1.

**Purge, then switch.** In cycle 322 the feeder stops, and the blower purges the line with
diverter 2 still set until cycle 421. In cycle 422 the route is free and silo 1 gets it; it passes
90 % in cycle 503, purges, and in cycle 603 the blower stops, as silo 2, still above 85 %, is not
ready. A request that drops while a silo fills purges the line too: silo 3 stops asking in cycle
51, and its line purges until cycle 150. The first Try-it sets the purge time to 0, and the route
is free in the same scan, with the line still full. This example used to check a fixed order in
every scan: the diverter swung to silo 1 the moment it asked, in the middle of silo 2's load, and
nothing purged the line.

**The band.** A silo's switch is on above 90 % and off only below 85 %: at 87 % the silo is still
full, and it asks again at 84.5 %.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Conveying: the emptiest ready silo gets the route
    Conveying --> Purging: full, or no longer asks; feeder off
    Purging --> Idle: 10 s; blower off, route free
```

## Try it yourself

- Take the classic purge time away: in `non-oop/src/Main.st`, change
  `Purge(IN := Purging, PT := T#10s);` to `Purge(IN := Purging, PT := T#0s);` and run the classic
  tests again:

    ```bash
    trust-dev test --project examples/OSCAT/silo_loading_composite_mediator/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicSiloLoaderPurgesBeforeItSwitches src/Tests.st:49 [1ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 322, t = T#32100ms)
    FAIL [2/2] TEST_PROGRAM::ClassicSiloLoaderPurgesWhenARequestDrops src/Tests.st:83 [0ms]
        reason   : ASSERT_TRUE expected TRUE, got FALSE (cycle 51, t = T#5s)
    0 passed, 2 failed, 0 errors (6271ms)
    ```

    The route is free while material is still in the line. Change it back afterwards.
- Serve the fullest OOP silo first: in `oop/src/Main.st`, change
  `IF NOT Found OR Candidate.LevelPct < LowestLevel THEN` to
  `IF NOT Found OR Candidate.LevelPct > LowestLevel THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/silo_loading_composite_mediator/oop
    ```

    ```text
    FAIL [1/3] TEST_PROGRAM::SiloLoaderPurgesBeforeItSwitches src/Tests.st:50 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1 (cycle 1, t = T#0s)
    2 passed, 1 failed, 0 errors (8125ms)
    ```

    Silo 1, at 80 %, gets the line before silo 2, at 50 %. Change it back afterwards.
- Work out in which cycle silo 3, at 60 %, would be full if it asked alone, then check it with a
  test.

## Reference

- Patterns used: [composite](../../../docs/guides/oop-concepts-in-st.md#composite) and
  [mediator](../../../docs/guides/oop-concepts-in-st.md#mediator), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: the line's pressure, which tells a real loader whether the line is
  clear or blocking; a start delay between the blower and the feeder; the source of the material,
  a truck or a railcar; and the silos' own overfill switches, which belong to their safety.
- When not to use this: a line with one silo, where no route has to be chosen.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the silo, the farm, the mediator, the system and `Main`, and `oop/src/Tests.st`,
  the OOP project; each `Tests.st` holds the tests' silos. The OOP project's `io.toml` declares a
  Modbus TCP device at `127.0.0.1:1507` and an MQTT broker at `127.0.0.1:1883`, and its safe state
  stops the blower and the feeder and drops the diverters' commands; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `System.Silo1Request` | `%IX0.0` | IN |
| `System.Silo2Request` | `%IX0.1` | IN |
| `System.Silo3Request` | `%IX0.2` | IN |
| `System.Silo1LevelRaw` | `%IW2` | IN |
| `System.Silo2LevelRaw` | `%IW4` | IN |
| `System.Silo3LevelRaw` | `%IW6` | IN |
| `System.BlowerOut` | `%QX0.0` | OUT |
| `System.Diverter1Out` | `%QX0.1` | OUT |
| `System.Diverter2Out` | `%QX0.2` | OUT |
| `System.Diverter3Out` | `%QX0.3` | OUT |
| `System.FeederOut` | `%QX0.4` | OUT |
