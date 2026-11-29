# Warehouse Conveyor Merge: One Carton at a Time, Lanes in Turn

Three infeed lanes bring cartons to one outfeed conveyor, and the merge where they meet can take
one carton at a time. Run the classic version, one function block with the standard timers and
edge detectors, and the OOP version, in which a mediator decides which lane sends and each lane
counts its cartons with the OSCAT OOP library's `DwordCounter`, and watch tests in simulated time
send cartons through at the task's 50 ms. You learn why a lane keeps the merge until its carton
has passed, how lanes in turn share the outfeed, and what a jam and a stopped outfeed do to the
merge.

## What you learn

- A grant lets one carton go and holds until the carton has passed the photo-eye after the
  merge: handing the merge to another lane any earlier would cut the carton off.
- Lanes in turn share the outfeed: a fixed priority, as this example had, gives every carton to
  the first lane that has one and starves the lane at the end of the order.
- A gap of 0.5 s after each carton keeps the cartons apart; a jammed lane is passed over, and a
  stopped outfeed stops the release without losing the grant.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 15 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/warehouse_conveyor_merge_mediator/non-oop
    ```

    ```text
    Running 3 ST test(s) in examples/OSCAT/warehouse_conveyor_merge_mediator/non-oop
    PASS [1/3] TEST_PROGRAM::ClassicMergeServesTheLanesInTurn (src/Tests.st) [0ms]
    PASS [2/3] TEST_PROGRAM::ClassicMergeDoesNotCutACartonOff (src/Tests.st) [0ms]
    PASS [3/3] TEST_PROGRAM::ClassicMergeSkipsAJammedLaneAndWaitsForTheOutfeed (src/Tests.st) [0ms]
    3 passed, 0 failed, 0 errors (6285ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. After the gap, `ClassicMerge` looks for the
   next ready lane in turn after the last one:

    ```st
    FOR Offset := INT#1 TO INT#3 DO
        Candidate := (LastLane + Offset - INT#1) MOD INT#3 + INT#1;
        IF GrantedLane = INT#0 AND LaneReady(Candidate, Lane1Waiting, Lane2Waiting, Lane3Waiting, Lane1Jam, Lane2Jam, Lane3Jam) THEN
            GrantedLane := Candidate;
        END_IF;
    END_FOR;
    ```

    After lane 3 the turn comes back to lane 1. An `F_TRIG` on the exit eye ends the grant when the
    carton has passed, a `TON` times the gap, and an `R_TRIG` per lane counts each jam once. A lane
    is ready when a carton waits at its merge point and it is not jammed.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/warehouse_conveyor_merge_mediator/oop
    ```

    ```text
    Running 4 ST test(s) in examples/OSCAT/warehouse_conveyor_merge_mediator/oop
    PASS [1/4] TEST_PROGRAM::MergeServesTheLanesInTurn (src/Tests.st) [1ms]
    PASS [2/4] TEST_PROGRAM::MergeDoesNotCutACartonOff (src/Tests.st) [0ms]
    PASS [3/4] TEST_PROGRAM::MergeSkipsAJammedLaneAndWaitsForTheOutfeed (src/Tests.st) [1ms]
    PASS [4/4] TEST_PROGRAM::InfeedConveyorReleasesOnlyWhileGrantedAndClear (src/Tests.st) [0ms]
    4 passed, 0 failed, 0 errors (7643ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. Each `InfeedConveyor` knows its photo-eye, its jam and
   its cartons; `MergeMediator` holds the three lanes as `IInfeedConveyor` in an array, tries them
   in turn with `TryGrant`, and in every scan gives each lane its grant, once:

    ```st
    FOR Index := INT#1 TO INT#3 DO
        Lanes[Index].Grant(Granted := Index = GrantedLaneValue, OutfeedReady := DownstreamReady);
    END_FOR;
    ```

    A lane releases while it is granted, the outfeed is ready and it is not jammed. `Main` sets the
    merge up in its first scan.

5. Read `MergeServesTheLanesInTurn` in `oop/src/Tests.st`. Its `MergeExitModel` is the tests'
   photo-eye after the merge: a released carton is on it while its release has run for 21 to 26
   scans. With `{attribute 'test_cycle' := 'T#50ms'}` and `TEST_FINISHED()` the test runs for 200
   cycles, 10 s of simulated time, with a carton always waiting on every lane.

## What happened

**One carton at a time, lanes in turn.** The first gap ends in cycle 11 and lane 1 goes. Its carton
is on the eye from cycle 32 to cycle 37 and has passed in cycle 38, which ends the grant. After the
gap of 10 scans lane 2 goes, in cycle 48, then lane 3 in cycle 85 and lane 1 in cycle 122: one
carton every 37 scans, 1.85 s. By cycle 200 each lane has sent two. When lane 1's carton arrives
while lane 3's is crossing, lane 1 waits until cycle 48. Every cycle was worked out by hand from
the merge's rules and the eye. This example used to check a fixed priority in every scan, lane 2
first: a carton in the merge was cut off as soon as a lane before it in the order had one, and lane
3 got nothing while the others had cartons. The first Try-it starts every turn at lane 1, and lane
1 gets the second carton too.

**Jams and a stopped outfeed.** A jammed lane is passed over: lane 3 goes in lane 2's place in cycle
48. When the outfeed stops, from cycle 130, the granted lane's release stops and its grant holds;
its carton passes 20 scans late, in cycle 169, and lane 3 goes 10 scans after. The second Try-it
lets a lane release onto the stopped outfeed. Each jam counts once. The example's jam count used to
show the lanes jammed in that scan, and its granted count counted scans, not cartons.

**Blocks or components.** The classic block keeps the three lanes' signals in its own inputs. The
OOP merge knows each lane only through `IInfeedConveyor`: a fourth lane is one more
`InfeedConveyor` and a larger array, and the merge's rules do not change.

```mermaid
sequenceDiagram
    participant Main
    participant M as Merge (MergeMediator)
    participant L as Lanes (IInfeedConveyor)
    Main->>M: Update(photo-eyes, jams, outfeed ready, exit eye)
    M->>L: UpdateLane(waiting, jam), each lane
    M->>M: the carton has passed: grant ends; after the gap, the next ready lane in turn
    M->>L: Grant(granted, outfeed ready), each lane
    L-->>Main: releasing
```

## Try it yourself

- Give the classic merge a fixed priority: in `non-oop/src/Main.st`, change
  `Candidate := (LastLane + Offset - INT#1) MOD INT#3 + INT#1;` to `Candidate := Offset;` and run
  the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/warehouse_conveyor_merge_mediator/non-oop
    ```

    ```text
    FAIL [1/3] TEST_PROGRAM::ClassicMergeServesTheLanesInTurn src/Tests.st:49 [0ms]
        reason   : ASSERT_EQUAL failed: expected 2, actual 1 (cycle 48, t = T#2350ms)
    FAIL [3/3] TEST_PROGRAM::ClassicMergeSkipsAJammedLaneAndWaitsForTheOutfeed src/Tests.st:106 [0ms]
        reason   : ASSERT_EQUAL failed: expected 3, actual 1 (cycle 48, t = T#2350ms)
    1 passed, 2 failed, 0 errors (6216ms)
    ```

    Every turn starts at lane 1, which sends again while the others wait. Change it back
    afterwards.
- Let an OOP lane release onto a stopped outfeed: in `oop/src/Main.st`, change
  `ReleasingValue := Granted AND OutfeedReady AND NOT JammedValue;` to
  `ReleasingValue := Granted AND NOT JammedValue;` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/warehouse_conveyor_merge_mediator/oop
    ```

    ```text
    FAIL [3/4] TEST_PROGRAM::MergeSkipsAJammedLaneAndWaitsForTheOutfeed src/Tests.st:120 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE (cycle 140, t = T#6950ms)
    FAIL [4/4] TEST_PROGRAM::InfeedConveyorReleasesOnlyWhileGrantedAndClear src/Tests.st:146 [0ms]
        reason   : ASSERT_FALSE expected FALSE, got TRUE
    2 passed, 2 failed, 0 errors (7452ms)
    ```

    The lane pushes its carton into a merge whose outfeed stands still. Change it back afterwards.
- Shorten the gap to 0.25 s and work out the cycles in which the three lanes go, before you change
  the tests to match.

## Reference

- Patterns used: [mediator](../../../docs/guides/oop-concepts-in-st.md#mediator), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: each lane's own release control, which stops its belt when the
  next carton reaches the merge point; a timeout when a carton never reaches the eye; preference
  for a lane whose buffer is full; and resetting the counters.
- When not to use this: a merge that the conveyor supplier's zone controllers run, or a single
  infeed, which needs no merge.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the lane, the merge and `Main`, and `oop/src/Tests.st`, the OOP project; each
  `Tests.st` holds the tests' photo-eye. The OOP project's `io.toml` declares a Modbus TCP device at
  `127.0.0.1:1510` and an MQTT broker at `127.0.0.1:1883`, and its safe state stops all three
  releases; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Merge.Lane1Waiting` | `%IX0.0` | IN |
| `Merge.Lane2Waiting` | `%IX0.1` | IN |
| `Merge.Lane3Waiting` | `%IX0.2` | IN |
| `Merge.DownstreamReady` | `%IX0.3` | IN |
| `Merge.Lane1Jam` | `%IX0.4` | IN |
| `Merge.Lane2Jam` | `%IX0.5` | IN |
| `Merge.Lane3Jam` | `%IX0.6` | IN |
| `Merge.ExitEye` | `%IX0.7` | IN |
| `Merge.Lane1Release` | `%QX0.0` | OUT |
| `Merge.Lane2Release` | `%QX0.1` | OUT |
| `Merge.Lane3Release` | `%QX0.2` | OUT |
