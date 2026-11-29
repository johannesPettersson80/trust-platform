FUNCTION_BLOCK ZoneModel
(* A simulated climate cabinet, not a room: called once per 100 ms scan, its temperature settles in
   a first-order lag of 20 s towards 15 C ambient plus 0.15 K per % of heating, starting at StartC. *)
VAR_INPUT
    HeaterPercent : REAL;
    StartC : REAL;
END_VAR
VAR_OUTPUT
    TemperatureC : REAL;
END_VAR
VAR
    Started : BOOL;
    Settled : REAL;
END_VAR
IF NOT Started THEN
    TemperatureC := StartC;
    Started := TRUE;
END_IF;
Settled := REAL#15.0 + REAL#0.15 * LIMIT(REAL#0.0, HeaterPercent, REAL#100.0);
TemperatureC := TemperatureC + (Settled - TemperatureC) * REAL#0.1 / REAL#20.0;
END_FUNCTION_BLOCK

(* Composition role: TemperatureZoneController composes one zone's filter, controller and alarm,
   and the simulated cabinet: Update advances the cabinet with the last command, the OSCAT OOP
   library's Pt1Filter smooths its temperature (1 s), its PidController in automatic (KP 20 % per K,
   TN 20 s) works out the heating, and the zone alarms outside 5 to 30 C. *)
FUNCTION_BLOCK TemperatureZoneController
VAR
    Cabinet : ZoneModel;
    Filter : Pt1Filter;
    Controller : PidController;
    StartValue : REAL;
    CommandValue : REAL;
    AlarmValue : BOOL;
    FilteredTemperatureValue : REAL;
END_VAR

METHOD PUBLIC Initialize
VAR_INPUT
    StartC : REAL;
END_VAR
VAR
    Limits : RealRange;
    Gains : PidGains;
END_VAR
StartValue := StartC;
Limits.Low := REAL#0.0;
Limits.High := REAL#100.0;
Gains.Kp := REAL#20.0;
Gains.Tn := REAL#20.0;
Gains.Tv := REAL#0.0;
Filter.Initialize();
Filter.Configure(TimeConstant := T#1s, Gain := REAL#1.0);
Controller.Initialize();
Controller.Configure(Gains := Gains, Limits := Limits, SupervisionBand := REAL#0.0, Offset := REAL#0.0);
END_METHOD

METHOD PUBLIC Update : REAL
VAR_INPUT
    TargetTemperature : REAL;
END_VAR
Cabinet(HeaterPercent := CommandValue, StartC := StartValue);
FilteredTemperatureValue := Filter.Update(Sample := Cabinet.TemperatureC);
CommandValue := Controller.Update(Actual := FilteredTemperatureValue, Target := TargetTemperature);
AlarmValue := (FilteredTemperatureValue < REAL#5.0) OR (FilteredTemperatureValue > REAL#30.0);
Update := CommandValue;
END_METHOD

PUBLIC PROPERTY Command : REAL
GET
    Command := CommandValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Alarm : BOOL
GET
    Alarm := AlarmValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY FilteredTemperature : REAL
GET
    FilteredTemperature := FilteredTemperatureValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The rig's program: it sets both zones up in its first scan and runs them in every scan. *)
PROGRAM Main
VAR
    ZoneA : TemperatureZoneController;
    ZoneB : TemperatureZoneController;
    Configured : BOOL;
    ZoneACommand : REAL;
    ZoneBCommand : REAL;
    AnyAlarm : BOOL;
END_VAR

IF NOT Configured THEN
    ZoneA.Initialize(StartC := REAL#21.0);
    ZoneB.Initialize(StartC := REAL#18.0);
    Configured := TRUE;
END_IF;
ZoneACommand := ZoneA.Update(TargetTemperature := REAL#23.0);
ZoneBCommand := ZoneB.Update(TargetTemperature := REAL#22.0);
AnyAlarm := ZoneA.Alarm OR ZoneB.Alarm;
END_PROGRAM
