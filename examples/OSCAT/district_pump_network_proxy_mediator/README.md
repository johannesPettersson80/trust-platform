# District Pump Network: Remote Demands That Go Stale

A district pump station supplies its own area and two neighbouring districts, north and east,
whose demands arrive over a link. Run the classic version, one function block, and the OOP
version, in which a proxy stands in for each remote station and a mediator adds the demands, and
watch a test in simulated time lose north's link and let east's go quiet. You learn when a remote
value counts as stale, why a stale demand keeps its last good value instead of dropping to zero,
and how a proxy hides the link from the code that uses the value.

## What you learn

- A remote demand is fresh while its quality is good and it is at most 30 s old; a link that stops
  sending ages its value until it counts as stale.
- A stale demand keeps its last fresh value and raises the stale alarm: this example used to drop
  it to zero, and a district whose link failed lost its supply. In a water network, too little
  pressure is the worse failure: it can draw contamination in, where too much is handled by
  pressure-reducing valves.
- The proxy answers for the remote station: the mediator asks every station for its demand the
  same way and never sees the link.

## What you need

- This repository: both projects name the OSCAT library by its path in it, `libraries/oscat` and
  `libraries/oscat/oop`. And `trust-dev`, from the truST extension for VS Code or a release archive,
  on the `PATH`.
- About 10 minutes.

## Step by step

1. From the root of the repository, run the classic project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/district_pump_network_proxy_mediator/non-oop
    ```

    ```text
    Running 2 ST test(s) in examples/OSCAT/district_pump_network_proxy_mediator/non-oop
    PASS [1/2] TEST_PROGRAM::ClassicDistrictHoldsAStaleDemand (src/Tests.st) [1ms]
    PASS [2/2] TEST_PROGRAM::ClassicDistrictStopsWithoutSuction (src/Tests.st) [0ms]
    2 passed, 0 failed, 0 errors (6283ms)
    ```

2. Read the classic program, `non-oop/src/Main.st`. `ClassicDistrictPumpNetwork` takes a remote
   demand only while it is fresh:

    ```st
    IF NorthQualityGood AND NorthAgeSeconds <= INT#30 THEN
        NorthHeldM3H := NorthDemandM3H;
    ELSE
        RemoteStaleCount := RemoteStaleCount + INT#1;
    END_IF;
    ```

    `NorthHeldM3H` keeps the last fresh value. The pump's speed is 2 % per m³/h of the total, up to
    100 %, and without suction pressure the pump stops with a class A alarm.

3. Run the OOP project's tests:

    ```bash
    trust-dev test --project examples/OSCAT/district_pump_network_proxy_mediator/oop
    ```

    ```text
    Running 10 ST test(s) in examples/OSCAT/district_pump_network_proxy_mediator/oop
    PASS [1/10] TEST_PROGRAM::DistrictHoldsAStaleDemand (src/Tests.st) [2ms]
    PASS [2/10] TEST_PROGRAM::DistrictMediatorBalancesHealthyRemoteDemand (src/Tests.st) [0ms]
    PASS [3/10] TEST_PROGRAM::DistrictProxyCountsANeverFreshRemoteAsNothing (src/Tests.st) [0ms]
    PASS [4/10] TEST_PROGRAM::DistrictMediatorTripsOnLocalSuctionLoss (src/Tests.st) [0ms]
    PASS [5/10] TEST_PROGRAM::DistrictProxyTracksFreshAndStaleStateAcrossScans (src/Tests.st) [0ms]
    PASS [6/10] TEST_PROGRAM::DistrictProxyAgeBoundaryAtExactThirty (src/Tests.st) [0ms]
    PASS [7/10] TEST_PROGRAM::DistrictRemoteProxyStalenessRuleInIsolation (src/Tests.st) [0ms]
    PASS [8/10] TEST_PROGRAM::DistrictLocalProxyIsNeverStale (src/Tests.st) [0ms]
    PASS [9/10] TEST_PROGRAM::DistrictSuctionTripOverridesHealthyAggregate (src/Tests.st) [0ms]
    PASS [10/10] TEST_PROGRAM::DistrictPumpSpeedSaturatesAtHundredPercent (src/Tests.st) [0ms]
    10 passed, 0 failed, 0 errors (7418ms)
    ```

4. Read the OOP program, `oop/src/Main.st`. `LocalStationProxy` and `RemoteStationProxy` implement
   `IStationProxy`. The remote proxy takes a new demand only while it is fresh:

    ```st
    StaleValue := (NOT QualityGoodInput) OR (AgeSeconds > INT#30);
    IF NOT StaleValue THEN
        DemandValue := DemandM3H;
    END_IF;
    ```

    `DemandMediator.AcceptProxy` adds each station's demand and counts the stale ones, knowing them
    only as `IStationProxy`. `Main` sets the mediator up in its first scan.

5. Read `DistrictHoldsAStaleDemand` at the start of `oop/src/Tests.st`. With
   `{attribute 'test_cycle' := 'T#100ms'}` and `TEST_FINISHED()` it runs for 460 cycles, 46 s of
   simulated time: north's link fails from cycle 100 to cycle 199, and east's messages stop after
   cycle 150, so that its age counts up 1 s per 10 cycles.

## What happened

**Fresh demands.** The local demand is 20 m³/h, north's 15 and east's 10: 45 m³/h, and the pump runs
at 90 %.

**North's link fails.** In cycle 100 north's quality goes bad and its value reads 0. The station
keeps north's 15 m³/h, the speed stays at 90 %, and one remote counts as stale. North comes back in
cycle 200 with 18 m³/h: 48 m³/h, 96 %. This example used to drop a stale demand, and its test said
so: in cycle 100 the pump would have slowed to 60 %. The second Try-it takes the proxy's hold away,
and the link's 0 goes straight into the total.

**East goes quiet.** East's messages stop after cycle 150 and its last value stays. Its age reaches
30 s in cycle 450, still fresh, and 31 s in cycle 460, stale; its 10 m³/h still counts. The first
Try-it allows 60 s, and the stale alarm does not come in time.

**Blocks or components.** The classic block repeats the freshness rule for each remote. The OOP
proxy owns it once, and the mediator adds whatever the proxies answer: a third remote station is
one more proxy and one more `AcceptProxy` call.

```mermaid
sequenceDiagram
    participant Main
    participant M as Network (DemandMediator)
    participant L as Local (LocalStationProxy)
    participant R as NorthRemote, EastRemote (RemoteStationProxy)
    Main->>M: Update(demands, quality, age, suction)
    M->>R: UpdateProxy(demand, quality, age)
    R->>R: fresh: take the demand; stale: keep the last fresh one
    M->>L: DemandM3H
    M->>R: DemandM3H, IsStale
    M-->>Main: total, speed 2 % per m³/h, stale count
```

## Try it yourself

- Let the classic station wait 60 s for east: in `non-oop/src/Main.st`, change
  `IF EastQualityGood AND EastAgeSeconds <= INT#30 THEN` to
  `IF EastQualityGood AND EastAgeSeconds <= INT#60 THEN` and run the classic tests again:

    ```bash
    trust-dev test --project examples/OSCAT/district_pump_network_proxy_mediator/non-oop
    ```

    ```text
    FAIL [1/2] TEST_PROGRAM::ClassicDistrictHoldsAStaleDemand src/Tests.st:44 [1ms]
        reason   : ASSERT_EQUAL failed: expected 1, actual 0 (cycle 460, t = T#45900ms)
    1 passed, 1 failed, 0 errors (6207ms)
    ```

    East's silent link counts as fresh for half a minute longer. Change it back afterwards.
- Take the OOP proxy's hold away: in `oop/src/Main.st`, change `IF NOT StaleValue THEN` to
  `IF TRUE THEN` and run the OOP tests again:

    ```bash
    trust-dev test --project examples/OSCAT/district_pump_network_proxy_mediator/oop
    ```

    ```text
    FAIL [1/10] TEST_PROGRAM::DistrictHoldsAStaleDemand src/Tests.st:38 [0ms]
        reason   : ASSERT_NEAR failed: expected 45, actual 30, delta 0.0010000000474974513, diff 15 (cycle 100, t = T#9900ms)
    FAIL [3/10] TEST_PROGRAM::DistrictProxyCountsANeverFreshRemoteAsNothing src/Tests.st:72 [0ms]
        reason   : ASSERT_EQUAL failed: expected 40.0, actual 90.0
    FAIL [7/10] TEST_PROGRAM::DistrictRemoteProxyStalenessRuleInIsolation src/Tests.st:156 [0ms]
        reason   : ASSERT_NEAR failed: expected 7.5, actual 0, delta 0.0010000000474974513, diff 7.5
    7 passed, 3 failed, 0 errors (7385ms)
    ```

    The failed link's 0 reaches the total, and the pump slows from 90 to 60 %. Change it back
    afterwards.
- Add a west station with its own proxy and work out the speed when north and west both fail with
  12 m³/h each held.

## Reference

- Patterns used: [proxy](../../../docs/guides/oop-concepts-in-st.md#proxy) and
  [mediator](../../../docs/guides/oop-concepts-in-st.md#mediator), with
  [interfaces](../../../docs/guides/oop-concepts-in-st.md#interface) and
  [composition](../../../docs/guides/oop-concepts-in-st.md#composition).
- Multi-cycle tests in simulated time: specification 22, "Multi-cycle tests".
- What the example leaves out: a pressure loop on the network, which a real station would run on
  top of the demand; a limit on how long a stale demand is held; and the link itself, whose driver
  delivers the value, its quality and its age.
- When not to use this: a station that serves only its own area, which needs no remote demand.
- Files: `non-oop/src/Main.st` and `non-oop/src/Tests.st`, the classic project; `oop/src/Main.st`,
  the interface, the proxies, the mediator and `Main`, and `oop/src/Tests.st`, the OOP project. Both
  projects bind the same inputs and outputs. The OOP project's `io.toml` declares an MQTT broker at
  `127.0.0.1:1883`, for the remote demands, and a Modbus TCP device at `127.0.0.1:1515`, and its
  safe state sets the pump's speed to 0; its `runtime.toml` starts an OPC UA server.

### Integration map

| Tag | Address | Direction |
| --- | --- | --- |
| `Network.LocalDemandRaw` | `%IW2` | IN |
| `Network.NorthDemandRaw` | `%IW4` | IN |
| `Network.EastDemandRaw` | `%IW6` | IN |
| `Network.NorthAgeSeconds` | `%IW8` | IN |
| `Network.EastAgeSeconds` | `%IW10` | IN |
| `Network.NorthQualityGood` | `%IX0.0` | IN |
| `Network.EastQualityGood` | `%IX0.1` | IN |
| `Network.SuctionHealthy` | `%IX0.2` | IN |
| `Network.PumpSpeedRaw` | `%QW2` | OUT |
| `Network.StaleAlarmOut` | `%QX0.0` | OUT |
