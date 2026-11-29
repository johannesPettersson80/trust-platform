(* 2.5 mg/l is above the 2 mg/l at which the oxygen counts as high, so the basin needs no air and the
   blower stays off. The test used to assert aeration at 2.5 mg/l. Catches demand read the wrong way
   round. *)
TEST_PROGRAM WastewaterAerationClassicGatesPulseWithDemand
VAR
    Aeration : ClassicAerationControl;
END_VAR

Aeration(DissolvedOxygen := REAL#2.5);
ASSERT_FALSE(IN := Aeration.OxygenDemand);
ASSERT_FALSE(IN := Aeration.BlowerCommand);
END_TEST_PROGRAM

(* A day of the basin in simulated time, at the task's 100 ms: the dissolved oxygen is 2.5 mg/l for
   1 s, 1.5 mg/l until 6 s, 0.8 mg/l until 20 s, then 2.2 mg/l. High oxygen turns the demand off, and
   1.5 mg/l keeps it off inside the band. At 0.8 mg/l from cycle 61 the demand is on and the blower
   starts with its 3 s pause: on from cycle 91 (9 s) to cycle 110 and off in cycle 111 (11 s), on
   again from cycle 141 (14 s). At 2.2 mg/l in cycle 201 (20 s) the demand is off and the blower
   stops at once, in the middle of a pulse. Catches aeration that runs on high oxygen, as this
   example's did, pulses of the wrong lengths, and a blower that runs on after the demand. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM WastewaterAerationClassicPulsesWhileOxygenIsLow
VAR
    Aeration : ClassicAerationControl;
    Cycle : INT;
    Oxygen : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle <= 10 THEN
    Oxygen := REAL#2.5;
ELSIF Cycle <= 60 THEN
    Oxygen := REAL#1.5;
ELSIF Cycle <= 200 THEN
    Oxygen := REAL#0.8;
ELSE
    Oxygen := REAL#2.2;
END_IF;
Aeration(DissolvedOxygen := Oxygen);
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
