(* The component against the classic blocks: at 2.5 mg/l the oxygen is high, so neither the
   component nor NOT HYST asks for air, and neither blower runs. The test used to assert aeration at
   2.5 mg/l. Catches a component that reads the demand the wrong way round. *)
TEST_PROGRAM WastewaterAerationOopGatePulseWithDemand
VAR
    Aeration : AerationControl;
    ClassicHigh : HYST;
    ClassicPulse : GEN_PULSE;
END_VAR

Aeration.Initialize();
Aeration.Update(DissolvedOxygen := REAL#2.5);
ClassicHigh(In := REAL#2.5, HIGH_LIMIT := REAL#2.0, LOW_LIMIT := REAL#1.0);
ClassicPulse(ENQ := NOT ClassicHigh.Q, PTH := T#2s, PTL := T#3s);
ASSERT_FALSE(IN := Aeration.OxygenDemand);
ASSERT_TRUE(IN := Aeration.OxygenDemand = NOT ClassicHigh.Q);
ASSERT_TRUE(IN := Aeration.BlowerCommand = ClassicPulse.Q);
END_TEST_PROGRAM

(* The demand follows the oxygen band: high oxygen, 2.5 mg/l, no demand; inside the band, 1.5 mg/l,
   still none; low oxygen, 0.5 mg/l, demand; back inside the band, 1.5 mg/l, the demand holds. The
   test used to assert demand on high oxygen. Catches demand without its band, which would turn
   off again at 1.5 mg/l. *)
TEST_PROGRAM WastewaterAerationGatesPulseAcrossDemandTransitions
VAR
    Aeration : AerationControl;
END_VAR

Aeration.Initialize();
Aeration.Update(DissolvedOxygen := REAL#2.5);
ASSERT_FALSE(IN := Aeration.OxygenDemand);
Aeration.Update(DissolvedOxygen := REAL#1.5);
ASSERT_FALSE(IN := Aeration.OxygenDemand);
Aeration.Update(DissolvedOxygen := REAL#0.5);
ASSERT_TRUE(IN := Aeration.OxygenDemand);
Aeration.Update(DissolvedOxygen := REAL#1.5);
ASSERT_TRUE(IN := Aeration.OxygenDemand);
END_TEST_PROGRAM

(* Once the oxygen has been low, the demand holds for many scans inside the band, until the oxygen is
   above 2 mg/l. Catches a demand that is worked out again without the band. *)
TEST_PROGRAM WastewaterAerationDemandStaysLatchedAcrossScans
VAR
    Aeration : AerationControl;
    I : INT;
END_VAR

Aeration.Initialize();
Aeration.Update(DissolvedOxygen := REAL#0.5);
FOR I := 1 TO 20 DO
    Aeration.Update(DissolvedOxygen := REAL#1.5);
END_FOR;
ASSERT_TRUE(IN := Aeration.OxygenDemand);
Aeration.Update(DissolvedOxygen := REAL#2.1);
ASSERT_FALSE(IN := Aeration.OxygenDemand);
END_TEST_PROGRAM

(* Boundary test: exact limit values. The implementation uses strict
   less-than for low and strict greater-than for high, so values at
   the limits land in the window. *)
TEST_PROGRAM WastewaterAerationExactLimitsLandInWindow
VAR
    OxygenDemand : HysteresisSwitch;
    DemandLimits : RealRange;
END_VAR

DemandLimits.Low := REAL#1.0;
DemandLimits.High := REAL#2.0;
OxygenDemand.Initialize();
OxygenDemand.SetLimits(Limits := DemandLimits);

(* Exactly at HIGH limit -> not above -> stays in default Q (FALSE) and Window TRUE *)
OxygenDemand.Update(MeasuredValue := REAL#2.0);
ASSERT_TRUE(IN := OxygenDemand.Window);
ASSERT_FALSE(IN := OxygenDemand.Q);

(* Above HIGH limit -> Q latches TRUE *)
OxygenDemand.Update(MeasuredValue := REAL#2.5);
ASSERT_TRUE(IN := OxygenDemand.Q);
ASSERT_FALSE(IN := OxygenDemand.Window);

(* Exactly at LOW limit -> Window again, Q holds latched value *)
OxygenDemand.Update(MeasuredValue := REAL#1.0);
ASSERT_TRUE(IN := OxygenDemand.Window);
ASSERT_TRUE(IN := OxygenDemand.Q);
END_TEST_PROGRAM

(* Per-FB isolation: drive a PulseGenerator without any hysteresis. The
   Enabled property should follow SetEnabled directly. *)
TEST_PROGRAM WastewaterAerationPulseGeneratorRespondsToEnableTransitions
VAR
    Pulse : PulseGenerator;
END_VAR

Pulse.Initialize();
Pulse.Configure(HighTime := T#2s, LowTime := T#3s);
ASSERT_FALSE(IN := Pulse.Enabled);

Pulse.SetEnabled(Enabled := TRUE);
ASSERT_TRUE(IN := Pulse.Enabled);

Pulse.SetEnabled(Enabled := FALSE);
ASSERT_FALSE(IN := Pulse.Enabled);
END_TEST_PROGRAM

(* Edge input: a measurement well below LOW limit on initial scan
   leaves Q at default FALSE (not latched on). *)
TEST_PROGRAM WastewaterAerationDeepLowInitialMeasurementHoldsQFalse
VAR
    OxygenDemand : HysteresisSwitch;
    DemandLimits : RealRange;
END_VAR

DemandLimits.Low := REAL#1.0;
DemandLimits.High := REAL#2.0;
OxygenDemand.Initialize();
OxygenDemand.SetLimits(Limits := DemandLimits);

OxygenDemand.Update(MeasuredValue := REAL#-5.0);
ASSERT_FALSE(IN := OxygenDemand.Q);
ASSERT_FALSE(IN := OxygenDemand.Window);
END_TEST_PROGRAM

(* A day of the basin in simulated time, at the task's 100 ms: the dissolved oxygen is 2.5 mg/l for
   1 s, 1.5 mg/l until 6 s, 0.8 mg/l until 20 s, then 2.2 mg/l. High oxygen turns the demand off, and
   1.5 mg/l keeps it off inside the band. At 0.8 mg/l from cycle 61 the demand is on and the blower
   starts with its 3 s pause: on from cycle 91 (9 s) to cycle 110 and off in cycle 111 (11 s), on
   again from cycle 141 (14 s). At 2.2 mg/l in cycle 201 (20 s) the demand is off and the blower
   stops at once, in the middle of a pulse. Catches aeration that runs on high oxygen, as this
   example's did, pulses of the wrong lengths, and a blower that runs on after the demand. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM WastewaterAerationPulsesWhileOxygenIsLow
VAR
    Aeration : AerationControl;
    Cycle : INT;
    Oxygen : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Aeration.Initialize();
END_IF;
IF Cycle <= 10 THEN
    Oxygen := REAL#2.5;
ELSIF Cycle <= 60 THEN
    Oxygen := REAL#1.5;
ELSIF Cycle <= 200 THEN
    Oxygen := REAL#0.8;
ELSE
    Oxygen := REAL#2.2;
END_IF;
Aeration.Update(DissolvedOxygen := Oxygen);
IF Cycle = 10 OR Cycle = 60 THEN
    ASSERT_FALSE(IN := Aeration.OxygenDemand);
ELSIF Cycle = 61 THEN
    ASSERT_TRUE(IN := Aeration.OxygenDemand);
    ASSERT_FALSE(IN := Aeration.BlowerCommand);
ELSIF Cycle = 90 OR Cycle = 111 THEN
    ASSERT_FALSE(IN := Aeration.BlowerCommand);
ELSIF Cycle = 91 OR Cycle = 110 OR Cycle = 141 OR Cycle = 200 THEN
    ASSERT_TRUE(IN := Aeration.BlowerCommand);
ELSIF Cycle = 201 THEN
    ASSERT_FALSE(IN := Aeration.OxygenDemand);
    ASSERT_FALSE(IN := Aeration.BlowerCommand);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
