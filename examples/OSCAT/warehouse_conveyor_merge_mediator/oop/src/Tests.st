(* The tests' photo-eye after the merge, not a conveyor: a carton released from a lane is on the eye
   while its release has run for 21 to 26 scans of 50 ms, so the eye is blocked for 0.3 s and
   clears 1.35 s after the release began. The count waits while the release stops, and starts
   again for the next carton. *)
FUNCTION_BLOCK MergeExitModel
VAR_INPUT
    Releasing : BOOL;
END_VAR
VAR_OUTPUT
    ExitEye : BOOL;
END_VAR
VAR
    Scans : INT;
END_VAR

IF Scans > INT#26 THEN
    Scans := INT#0;
END_IF;
IF Releasing THEN
    Scans := Scans + INT#1;
END_IF;
ExitEye := Scans > INT#20 AND Scans <= INT#26;
END_FUNCTION_BLOCK

(* In simulated time, at the task's 50 ms, all three lanes always have a carton waiting. The first
   gap ends in cycle 11, and lane 1 goes; its carton is on the eye from cycle 32 to cycle 37 and
   has passed in cycle 38, which ends the grant; after the gap of 10 scans lane 2 goes, in cycle
   48, then lane 3 in cycle 85, lane 1 in cycle 122, and so on, one carton every 37 scans. By
   cycle 200 each lane has sent two. Worked out by hand from the merge's rules and the eye. Catches
   a fixed priority, which starves the lanes after the first, a grant that ends before its carton
   has passed, and a merge without its gap. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM MergeServesTheLanesInTurn
VAR
    Merge : MergeMediator;
    Eye : MergeExitModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Merge.Initialize();
END_IF;
Eye(Releasing := Merge.Lane1Releasing OR Merge.Lane2Releasing OR Merge.Lane3Releasing);
Merge.Update(Lane1Waiting := TRUE, Lane2Waiting := TRUE, Lane3Waiting := TRUE, DownstreamReady := TRUE, ExitEye := Eye.ExitEye);
IF Cycle = 10 OR Cycle = 38 OR Cycle = 47 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 11 OR Cycle = 37 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Merge.GrantedLane);
    ASSERT_TRUE(IN := Merge.Lane1Releasing);
ELSIF Cycle = 48 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 85 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 122 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 200 THEN
    ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Merge.LaneCartons(LaneId := INT#1));
    ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Merge.LaneCartons(LaneId := INT#2));
    ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Merge.LaneCartons(LaneId := INT#3));
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Only lane 3 has a carton at first; lane 1's arrives in cycle 20, while lane 3's is crossing the
   merge. Lane 3 keeps the grant until its carton has passed the eye, in cycle 38, and lane 1 goes
   after the gap, in cycle 48. Catches a merge that hands the grant over in the middle of a
   carton. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM MergeDoesNotCutACartonOff
VAR
    Merge : MergeMediator;
    Eye : MergeExitModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Merge.Initialize();
END_IF;
Eye(Releasing := Merge.Lane1Releasing OR Merge.Lane2Releasing OR Merge.Lane3Releasing);
Merge.Update(Lane1Waiting := Cycle >= 20, Lane2Waiting := FALSE, Lane3Waiting := TRUE, DownstreamReady := TRUE, ExitEye := Eye.ExitEye);
IF Cycle = 11 OR Cycle = 30 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 48 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Merge.GrantedLane);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* All lanes have cartons; lane 2 is jammed until cycle 100, and the outfeed stops from cycle 130 to
   cycle 149. Lane 1 goes in cycle 11; lane 2 is passed over for lane 3 in cycle 48, and lane 1
   goes again in cycle 85; lane 2, clear again, goes in cycle 122. Its release stops with the
   outfeed and its grant holds: the carton passes the eye 20 scans later than it would have, in
   cycle 169, and lane 3 goes in cycle 179. The jam counts once. Catches a jammed lane that gets
   the grant, a grant lost when the outfeed stops, and a jam counted in every scan. *)
{attribute 'test_cycle' := 'T#50ms'}
TEST_PROGRAM MergeSkipsAJammedLaneAndWaitsForTheOutfeed
VAR
    Merge : MergeMediator;
    Eye : MergeExitModel;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Merge.Initialize();
END_IF;
Eye(Releasing := Merge.Lane1Releasing OR Merge.Lane2Releasing OR Merge.Lane3Releasing);
Merge.Update(Lane1Waiting := TRUE, Lane2Waiting := TRUE, Lane3Waiting := TRUE, Lane2Jam := Cycle < 100,
             DownstreamReady := Cycle < 130 OR Cycle >= 150, ExitEye := Eye.ExitEye);
IF Cycle = 11 OR Cycle = 85 THEN
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 48 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 122 OR Cycle = 168 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 140 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Merge.GrantedLane);
    ASSERT_FALSE(IN := Merge.Lane2Releasing);
ELSIF Cycle = 169 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Merge.GrantedLane);
ELSIF Cycle = 179 THEN
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Merge.GrantedLane);
    ASSERT_EQUAL(EXPECTED := DWORD#1, ACTUAL := Merge.LaneCartons(LaneId := INT#2));
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Merge.JamCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* A lane on its own: granted, it releases while the outfeed is ready and it is clear; a jam stops
   the release and counts once, however long it lasts; and the counter counts grants, not calls:
   two grants over five calls make two cartons. Catches a lane that releases while jammed and a
   counter that counts scans. *)
TEST_PROGRAM InfeedConveyorReleasesOnlyWhileGrantedAndClear
VAR
    Lane : InfeedConveyor;
END_VAR

Lane.Configure(LaneId := INT#7);
Lane.UpdateLane(Waiting := TRUE, Jam := FALSE);
ASSERT_TRUE(IN := Lane.Ready);
Lane.Grant(Granted := TRUE, OutfeedReady := TRUE);
ASSERT_TRUE(IN := Lane.Releasing);
Lane.Grant(Granted := TRUE, OutfeedReady := FALSE);
ASSERT_FALSE(IN := Lane.Releasing);
Lane.UpdateLane(Waiting := TRUE, Jam := TRUE);
Lane.Grant(Granted := TRUE, OutfeedReady := TRUE);
ASSERT_FALSE(IN := Lane.Releasing);
ASSERT_FALSE(IN := Lane.Ready);
Lane.UpdateLane(Waiting := TRUE, Jam := TRUE);
Lane.Grant(Granted := FALSE, OutfeedReady := TRUE);
Lane.UpdateLane(Waiting := TRUE, Jam := FALSE);
Lane.Grant(Granted := TRUE, OutfeedReady := TRUE);
ASSERT_EQUAL(EXPECTED := DWORD#2, ACTUAL := Lane.Cartons);
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Lane.JamCount);
END_TEST_PROGRAM
