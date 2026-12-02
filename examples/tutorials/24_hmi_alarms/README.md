# Tutorial 24: Alarms in the HMI

You drive the tank of [`examples/hmi_tank_level`](../../hmi_tank_level/README.md) into each of its alarms and
handle them in the runtime display as an operator: acknowledge, shelve, a trip with its first out, and the reset.
It teaches how a program declares alarms with the Alarm library and how the display shows and operates them
(ISA-18.2, [specification 40](../../../docs/specs/40-alarm-library.md)).

## What you learn

- An alarm is an instance of an Alarm library block in the program, with its limit, deadband, priority and
  equipment. The runtime finds every instance by itself.
- The states of an alarm (ISA-18.2) and the operator's actions on them: acknowledge, shelve and unshelve.
- A trip: a latching alarm, the first out of its group, and the reset.
- Your own detection, a block that extends `Alarm.Alarm`, suppressed by design where it does not apply.

## What you need

- truST in VS Code, the `trust-runtime` command line from the truST release archive to run the runtime, and a
  browser on the same computer. No hardware: the runtime simulates the tank from `simulation.toml`.
- About 20 minutes.

## Step by step

1. In the truST side panel, choose **Start from example**, then **HMI tank level**. Pick a folder under **Select
   destination folder** and keep the name: VS Code opens the copy. In a terminal in that folder, build the
   project and run it, and leave it running:

    ```bash
    trust-runtime build --project .
    trust-runtime run --project .
    ```

    The first build needs the truST toolchain: if `build` says it is not installed, run
    `trust-runtime toolchain install` once.

2. Open `src/Main.st`. The vessel T-101, the function block `TankVessel`, declares its level alarms as
   instances of the Alarm library's blocks (`trust-lsp.toml` names the library in `libraries/alarm` as a
   dependency) and calls them every scan:

    ```iecst
    VAR RETAIN
        High : LimitAlarm;
        HighHigh : LimitAlarm;
        Low : LimitAlarm;
        Rising : LevelRiseAlarm;
    END_VAR
        High(Value := Level, Limit := HighLimit, Deadband := 0.05,
            Message := 'T-101 level high', Priority := AlarmPriority#Medium);
        HighHigh(Value := Level, Limit := HighLimit + 0.3, Deadband := 0.05, Latching := TRUE, Group := Trips,
            Message := 'T-101 level high-high: inlet pump tripped', Priority := AlarmPriority#High);
        Low(Value := Level, Limit := LowLimit, Deadband := 0.05, Direction := LimitDirection#Low,
            Message := 'T-101 level low', Priority := AlarmPriority#Medium);
        Rising(Level := Level, OnDelay := T#2s, Suppressed := Auto,
            Message := 'T-101 level rising fast', Priority := AlarmPriority#Low);
    ```

    With `HighLimit` 2.5 m and `LowLimit` 0.3 m, the vessel's alarms are:

    | Alarm | Comes in | Returns to normal | Priority |
    | --- | --- | --- | --- |
    | T-101 level high | above 2.5 m | below 2.45 m | Medium |
    | T-101 level high-high | above 2.8 m | after **Reset trip**, below 2.75 m: it latches | High |
    | T-101 level low | below 0.3 m | above 0.35 m | Medium |
    | T-101 level rising fast | a rise faster than 0.05 m/s for 2 s | when the rise slows | Low |

    `LevelRiseAlarm`, at the top of the file, is the program's own detection. It extends the library's base,
    so it gets the states, the actions and the display of every other alarm, and it calls the base's
    `Evaluate` with its condition:

    ```iecst
    FUNCTION_BLOCK LevelRiseAlarm EXTENDS Alarm.Alarm
    VAR_INPUT
        Level : LREAL;
        MaximumRise : LREAL := 0.05;
        CycleTime : LREAL := 0.1;
    END_VAR
    VAR
        Previous : LREAL;
        Started : BOOL;
    END_VAR
        IF NOT Started THEN
            Previous := Level;
            Started := TRUE;
        END_IF;
        Evaluate(Condition := (Level - Previous) / CycleTime > MaximumRise);
        Previous := Level;
    END_FUNCTION_BLOCK
    ```

    The program `TankLevelControl` calls the vessel and the inlet pump P-101. The high-high level and the
    pump's motor overload, a `DigitalAlarm` in `InletPump`, trip the pump; both alarms latch and belong to the
    first-out group `Trips`. **Reset trip** on the screen sets `TripReset`, which resets the latched alarms and
    the group:

    ```iecst
    VAR RETAIN
        Vessel : TankVessel;
        Pump : InletPump;
        Trips : FirstOutGroup;
    END_VAR
        Vessel(Level := Level, HighLimit := HighLimit, LowLimit := LowLimit, Auto := Mode = PIDMode#Auto,
            Trips := REF(Trips), Reset := TripReset);
        Pump(Run := PumpRun, HighHigh := Vessel.TripLevel, Overload := OverloadTest,
            Reset := TripReset, Trips := REF(Trips));
        IF TripReset THEN
            Trips.Reset();
        END_IF;
    ```

    The alarms are `VAR RETAIN`, so an alarm keeps its state, acknowledgement and shelving across a warm
    restart. Nothing registers them: the runtime finds every alarm instance in the program.

3. Open <http://127.0.0.1:8080/hmi> in the browser. The Overview shows tank T-101: in the run the **Level**
   read 1.51 m, the **Setpoint** 1.50 m, the controller was in **Auto**, the inlet valve FV-101 was 49 % open
   and the pump P-101 was **Running**. The top bar says **No alarms** and **1 suppressed**, and the alarm list
   under the trend has the tabs **Active 0**, **Shelved 0**, **Suppressed 1** and **Out of service 0**.

    ![The Overview: the level at 1.51 m in Auto, no alarms, one suppressed](images/01-overview.png)

    Click **Suppressed 1**: it lists **T-101 level rising fast**, **Suppressed, condition clear**. While the
    controller is in Auto, `Suppressed := Auto` keeps this alarm off the active list, and the tab shows it so
    that nothing is hidden. Click **Active 0** to go back.

    ![The Suppressed tab with the rise alarm](images/02-suppressed.png)

4. Press **Log in** at the top right, and log in as `operator` with the password `operator`. The bar shows
   **operator**, the role **Operator**, and **Log out**.

5. Click the **Setpoint** card, type 2.6 under **Value**, and press **Send**. The controller opens FV-101 and
   the level climbs. When it passes 2.5 m, 37.5 s later in the run, **T-101 level high** comes in. The top bar
   says **1 alarm** and shows the alarm with its time, the **Level** card shows the orange triangle of a Medium
   alarm, and the list has its row: **Medium**, the time, the tag **Vessel**, the message, the level against
   its limit when the alarm came in, **2.5002 > 2.5000**, the state **Unacknowledged** and **Acknowledge**.

    ![The high-level alarm in the top bar, on the level card and in the list](images/03-high-level-alarm.png)

6. Click the row. Its details show the alarm `Tank.Vessel.High`, **Priority** Medium, **State**
   Unacknowledged, **Since** its time, **First out** No and **Raised** 1, and the actions its state allows:
   **Show equipment**, **Acknowledge**, **Shelve for** 15 min to 24 h, and a **Comment**. Press
   **Acknowledge**. The row says **Acknowledged** and stays in the list, because the level is still above the
   limit.

    ![The alarm's details and actions](images/04-alarm-details.png)

7. Click the row again and press **15 min** under **Shelve for**. The row leaves the active list: the top bar
   says **No alarms** and **1 shelved · 1 suppressed**. Click **Shelved 1**: it lists the alarm as **Shelved,
   condition active**.

    ![The shelved alarm, its condition still active](images/05-shelved.png)

8. Click the shelved row and press **Unshelve**, then click **Active 1**. The alarm is **Unacknowledged**
   again: its condition still holds, so it comes back as newly raised and nobody misses it. Leave it so.

9. In the mode selector choose **Manual**. Click the **Manual** field, type 100 and press **Send**: the valve
   opens fully and the level rises fast. About 2 s later **T-101 level rising fast** comes in, as its
   suppression ends in Manual. When the level passes 2.8 m, 3.6 s after the Send in the run, **T-101 level
   high-high: inlet pump tripped** comes in and trips the pump: P-101 shows **Fault**, the inflow stops and the
   level falls. The top bar says **3 alarms**, shows the high-high alarm and offers **Silence**, because a High
   alarm sounds until it is acknowledged or silenced. The **Level** card shows **3** with the red diamond of the
   highest priority: the card is bound inside the vessel, so it shows the vessel's alarms.

    ![The trip: three alarms, the pump's fault and the vessel's alarms on the level card](images/06-trip.png)

10. Click the high-high row. Its details say **Priority** High and **First out** Yes: it came first in the group
    `Trips` since the group's last reset, so it is the cause of the trip. Its actions add **Reset**. Press
    **Close**.

    ![The high-high alarm, the first out](images/07-first-out.png)

11. Choose **Auto**, and send the setpoint 1.5. The tripped pump stays off, so the tank drains, and the rise
    alarm goes back to the Suppressed tab. Below 2.45 m the high alarm returns to normal, but it stays listed
    as **Cleared, unacknowledged** until someone acknowledges it. Below 0.3 m, 22.6 s after the trip in the
    run, **T-101 level low** comes in. The high-high alarm stays active although the level is far below
    2.8 m, because it latched, and it is still the first out; the low alarm is not.

    ![The low-level alarm, the latched high-high alarm still active](images/08-low-level.png)

12. Press **Reset trip**. It resets the latched high-high alarm, whose condition is gone, and the group, and
    the pump runs again. The controller starts again from the closed valve and opens it gradually, so the
    level falls a little more, until the inflow meets the outflow: in the run, the reset came at 0.10 m, and
    the level fell for 2.7 s more, to 0.07 m. The later you reset, the lower the level and the less it falls,
    because less flows out. Above 0.35 m, the low limit and its deadband, the low alarm returns to normal,
    17.2 s after the reset in the run. The list holds three alarms, all **Cleared, unacknowledged**.

    ![Three cleared, unacknowledged alarms after the reset](images/09-cleared.png)

13. Press **Acknowledge** on each row. The list says **No active alarms**, the top bar **No alarms**, and the
    level climbs back toward the setpoint.

14. Click **Alarms** in the navigation. The page holds the alarm list and the **Events** log: each alarm's
    transitions and each operator action, newest first, with the time, the alarm, the user and, for an
    action, its outcome, such as **Confirmed · Acknowledge** and **Acknowledged · T-101 level high** by
    **operator**.

    ![The Alarms page and its event log](images/10-event-log.png)

15. Press **Log out**, and stop the runtime with Ctrl+C in its terminal.

## What happened

**The states of an alarm.** ISA-18.2 (IEC 62682; specification 40, §3.1) gives an alarm four states: normal;
active and unacknowledged; active and acknowledged; cleared and unacknowledged. In words: an alarm comes in
unacknowledged, **Acknowledge** says that someone has seen it, and it returns to normal only once its condition
is gone and it is acknowledged, so a cleared alarm that nobody saw stays listed (steps 11 to 13). Shelving, a
suppression by design and out of service each take an alarm off the active list without losing it, on a tab of
their own, and an alarm that leaves one of them while its condition holds comes back as newly raised (step 8).

**A limit and its deadband.** A high limit alarm comes in when its value rises above the limit and returns to
normal when the value falls below the limit less the deadband, so a value that wavers at the limit does not
raise it again and again. As a formula:

> comes in when x > L, returns when x < L − D (a low limit: x < L, then x > L + D)

where x is the value, L the limit and D the deadband. Worked with the run: T-101 level high has L = 2.5 m and
D = 0.05 m. It came in at 2.5002 m and returned to normal below 2.45 m as the tank drained. T-101 level low has
L = 0.3 m: it came in at 0.296 m and returned above 0.35 m.

**The drain after the trip.** With the pump tripped, nothing flows in and the tank drains through its outlet.
The outflow falls with the level, so the tank drains fast at first and slowly at the end. The tank's mass
balance, A · dh/dt = q_in − c · √h, with q_in = 0 gives the time to drain from h₀ to h₁:

> t = (2A / c) · (√h₀ − √h₁)

where A = 0.2 m² is the tank's area, c = 0.02 m^(5/2)/s the outlet's coefficient (`simulation.toml`), h₀ the
level at the trip, and h₁ the level at the low limit. Worked with the run: t = (2 × 0.2 / 0.02) · (√2.80 −
√0.30) = 20 × (1.673 − 0.548) = 22.5 s; the low alarm came in 22.6 s after the trip, in the next 100 ms scan.

**The rise in Manual.** The fully open valve lets in 0.05 m³/s. At 2.5 m the outlet lets out c · √2.5 = 0.02 ×
1.581 = 0.0316 m³/s, so the level rises at (0.05 − 0.0316) / 0.2 = 0.092 m/s, above the rise alarm's
0.05 m/s: it came in after its on-delay of 2 s, and the level passed 2.8 m about a second later.

**The first out.** The group `Trips` numbers the alarms that come in, in their order, and the first since the
group's last reset is the first out. When a trip brings a cascade of alarms, the first out tells its cause:
here the high-high level, not the low level that followed it. **Reset trip** resets the group, so that the
next trip has a first out of its own.

## Try it yourself

- Take an alarm out of service: while T-101 level high is active (after step 8, for example), log out and log
  in as `engineer`, whose password is `engineer`. The alarm's details now also offer **Take out of service**.
  Press it: the alarm moves to the **Out of service** tab and stays off the active list. Press **Return to
  service** in its details there, and it comes back on the active list, unacknowledged. An operator's details
  offer neither: taking an alarm out of service, for a broken instrument for example, needs the Engineer role.
- Add a comment: open T-101 level rising fast on the **Suppressed** tab, type a comment under **Comment**, and
  press **Add comment**. The event log on the Alarms page lists it with your user name.
- Let the rise alarm work in Auto: in `src/Main.st` change `Suppressed := Auto` to `Suppressed := FALSE`, build
  and run the project again, log in, and send the setpoint 2.6. T-101 level rising fast comes in about 2.5 s
  after the Send, a Low alarm that does not sound, and clears about 4 s later, as the rise slows: after every
  setpoint step the controller itself raises the level fast. That is why the example suppresses it in Auto.

## Reference

Files:

| File | Holds |
| --- | --- |
| `src/Main.st` | `LevelRiseAlarm`; `TankVessel` with the level alarms; `InletPump` with the overload trip; the program `TankLevelControl` in the task `Fast` (100 ms), and `Screens`, which calls `Hmi.Display`, in `ScreenTask` (250 ms) |
| `simulation.toml` | The tank: 0.2 m², an outlet of c = 0.02 m^(5/2)/s, starting at 1.5 m |
| `runtime.toml` | The runtime display's web server, its users, and what each role may change |
| `hmi/pages/overview.toml`, `hmi/pages/alarms.toml` | The Overview with its alarm list, and the Alarms page with the event log |
| `libraries/alarm` | An unchanged copy of the Alarm library |

Signals: `Tank.Level` (`%IL0`, the level in m from the simulation), `Tank.Inflow` (`%QL0`, the inflow in m³/s),
`Tank.Setpoint`, `Tank.Mode`, `Tank.ManualOpening` and `Tank.TripReset`, which the screens write, and the
alarms `Tank.Vessel.High`, `Tank.Vessel.HighHigh`, `Tank.Vessel.Low`, `Tank.Vessel.Rising` and
`Tank.Pump.OverloadTrip`.

The users: `operator` and `engineer`, whose demo passwords equal their names. Replace them with `trust-runtime
hmi-password` before real use. An operator acknowledges, shelves, unshelves and comments; taking an alarm out
of service and back needs the Engineer role.

To add an alarm to your own program, declare an instance of `LimitAlarm`, `DigitalAlarm`, `DeviationAlarm` or
`DiscrepancyAlarm`, or of your own block that extends `Alarm.Alarm`, in the function block of the equipment it
belongs to, and call it every scan. Specification 40 is the library's full contract, and specification 39,
§13.6, how the display shows alarms.
