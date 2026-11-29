(* In simulated time, at the task's 20 ms, with a cell that the test plays: the robot reports done 10
   scans after it sees the start and drops done 2 scans after it sees the start drop; a picked box
   leaves the infeed and the next comes 15 scans later; the full pallet leaves 5 scans into the
   exchange and the empty one is ready 10 scans after that. The first pick starts in cycle 2 and is
   done in cycle 12; the place waits until the robot has dropped that done, in cycle 14, and is done
   in cycle 24. The fourth box is placed in cycle 102, when the pallet exchange starts, and the empty
   pallet is ready in cycle 117: one pallet complete. Cycles from a simulation of the same scans.
   Catches a job that finishes without the robot, a place started while the robot still reports the
   pick done, and a pallet exchanged after every box, all as this example had them. *)
{attribute 'test_cycle' := 'T#20ms'}
TEST_PROGRAM PalletizerFillsAPalletByHandshake
VAR
    Palletizer : PalletizerController;
    Cycle : INT;
    RobotDone : BOOL;
    BoxPresent : BOOL := TRUE;
    PalletReady : BOOL := TRUE;
    JobScans : INT;
    DropScans : INT;
    Picks : INT;
    RejectScans : INT;
    BoxDue : INT;
    IndexScans : INT;
    PalletDue : INT;
    FailedPick : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Palletizer.Initialize();
END_IF;
(* The robot: done 10 scans after it sees the start, dropped 2 scans after it sees the start drop. *)
IF Palletizer.RobotStart THEN
    JobScans := JobScans + 1;
    DropScans := 0;
    IF (JobScans >= 10) AND NOT RobotDone THEN
        RobotDone := TRUE;
        IF Palletizer.RobotJob = INT#1 THEN
            Picks := Picks + 1;
            IF Picks <> FailedPick THEN
                BoxPresent := FALSE;
                BoxDue := Cycle + 15;
            END_IF;
        END_IF;
    END_IF;
ELSE
    JobScans := 0;
    IF RobotDone THEN
        DropScans := DropScans + 1;
        IF DropScans >= 2 THEN
            RobotDone := FALSE;
        END_IF;
    END_IF;
END_IF;
(* The reject pusher clears the box in 3 scans; a new box comes 15 scans after one has gone. *)
IF Palletizer.Reject THEN
    RejectScans := RejectScans + 1;
    IF (RejectScans >= 3) AND BoxPresent THEN
        BoxPresent := FALSE;
        BoxDue := Cycle + 15;
    END_IF;
ELSE
    RejectScans := 0;
END_IF;
IF (BoxDue > 0) AND (Cycle >= BoxDue) THEN
    BoxPresent := TRUE;
    BoxDue := 0;
END_IF;
(* The pallet conveyor: the full pallet leaves 5 scans into the exchange, the empty one is ready 10 later. *)
IF Palletizer.PalletIndex THEN
    IndexScans := IndexScans + 1;
    IF IndexScans = 5 THEN
        PalletReady := FALSE;
        PalletDue := Cycle + 10;
    END_IF;
ELSE
    IndexScans := 0;
END_IF;
IF (PalletDue > 0) AND (Cycle >= PalletDue) THEN
    PalletReady := TRUE;
    PalletDue := 0;
END_IF;
Palletizer.Update(BoxPresent := BoxPresent, PalletReady := PalletReady, RobotHealthy := TRUE, PickVacuumOk := Picks <> FailedPick,
                  RobotDone := RobotDone, FaultReset := FALSE);
IF Cycle = 1 THEN
    ASSERT_EQUAL(EXPECTED := INT#10, ACTUAL := Palletizer.StateId);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Palletizer.RobotJob);
    ASSERT_FALSE(IN := Palletizer.RobotStart);
ELSIF Cycle = 2 THEN
    ASSERT_TRUE(IN := Palletizer.RobotStart);
ELSIF Cycle = 12 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Palletizer.StateId);
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Palletizer.RobotJob);
    ASSERT_FALSE(IN := Palletizer.RobotStart);
ELSIF Cycle = 13 THEN
    ASSERT_FALSE(IN := Palletizer.RobotStart);
ELSIF Cycle = 14 THEN
    ASSERT_TRUE(IN := Palletizer.RobotStart);
ELSIF Cycle = 23 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Palletizer.StateId);
ELSIF Cycle = 24 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Palletizer.StateId);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Palletizer.BoxesOnPallet);
ELSIF Cycle = 102 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Palletizer.StateId);
    ASSERT_TRUE(IN := Palletizer.PalletIndex);
    ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Palletizer.BoxesOnPallet);
ELSIF Cycle = 116 THEN
    ASSERT_EQUAL(EXPECTED := INT#30, ACTUAL := Palletizer.StateId);
ELSIF Cycle = 117 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Palletizer.StateId);
    ASSERT_EQUAL(EXPECTED := DINT#1, ACTUAL := Palletizer.CompletedPallets);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Palletizer.BoxesOnPallet);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* In simulated time, at the task's 20 ms, with the same cell. The first pick ends without vacuum in
   cycle 12: the pusher rejects the box, which is gone in cycle 15. The next box is picked and its
   place starts in cycle 43; the robot faults in cycle 50, which stops the job. A reset in cycle 55,
   with the robot still faulted, changes nothing; the one in cycle 65, with the robot healthy again,
   returns to waiting. Cycles from a simulation of the same scans. Catches a box placed although the
   gripper never held it, a fault that holds for ever, as this example's did, and a reset while the
   robot is still faulted. *)
{attribute 'test_cycle' := 'T#20ms'}
TEST_PROGRAM PalletizerRejectsAndHoldsAFault
VAR
    Palletizer : PalletizerController;
    Cycle : INT;
    RobotDone : BOOL;
    BoxPresent : BOOL := TRUE;
    PalletReady : BOOL := TRUE;
    JobScans : INT;
    DropScans : INT;
    Picks : INT;
    RejectScans : INT;
    BoxDue : INT;
    IndexScans : INT;
    PalletDue : INT;
    FailedPick : INT := 1;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Palletizer.Initialize();
END_IF;
(* The robot: done 10 scans after it sees the start, dropped 2 scans after it sees the start drop. *)
IF Palletizer.RobotStart THEN
    JobScans := JobScans + 1;
    DropScans := 0;
    IF (JobScans >= 10) AND NOT RobotDone THEN
        RobotDone := TRUE;
        IF Palletizer.RobotJob = INT#1 THEN
            Picks := Picks + 1;
            IF Picks <> FailedPick THEN
                BoxPresent := FALSE;
                BoxDue := Cycle + 15;
            END_IF;
        END_IF;
    END_IF;
ELSE
    JobScans := 0;
    IF RobotDone THEN
        DropScans := DropScans + 1;
        IF DropScans >= 2 THEN
            RobotDone := FALSE;
        END_IF;
    END_IF;
END_IF;
(* The reject pusher clears the box in 3 scans; a new box comes 15 scans after one has gone. *)
IF Palletizer.Reject THEN
    RejectScans := RejectScans + 1;
    IF (RejectScans >= 3) AND BoxPresent THEN
        BoxPresent := FALSE;
        BoxDue := Cycle + 15;
    END_IF;
ELSE
    RejectScans := 0;
END_IF;
IF (BoxDue > 0) AND (Cycle >= BoxDue) THEN
    BoxPresent := TRUE;
    BoxDue := 0;
END_IF;
(* The pallet conveyor: the full pallet leaves 5 scans into the exchange, the empty one is ready 10 later. *)
IF Palletizer.PalletIndex THEN
    IndexScans := IndexScans + 1;
    IF IndexScans = 5 THEN
        PalletReady := FALSE;
        PalletDue := Cycle + 10;
    END_IF;
ELSE
    IndexScans := 0;
END_IF;
IF (PalletDue > 0) AND (Cycle >= PalletDue) THEN
    PalletReady := TRUE;
    PalletDue := 0;
END_IF;
Palletizer.Update(BoxPresent := BoxPresent, PalletReady := PalletReady, RobotHealthy := NOT ((Cycle >= 50) AND (Cycle < 60)),
                  PickVacuumOk := Picks <> FailedPick, RobotDone := RobotDone, FaultReset := (Cycle = 55) OR (Cycle = 65));
IF Cycle = 12 THEN
    ASSERT_EQUAL(EXPECTED := INT#40, ACTUAL := Palletizer.StateId);
    ASSERT_TRUE(IN := Palletizer.Reject);
    ASSERT_FALSE(IN := Palletizer.RobotStart);
ELSIF Cycle = 15 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Palletizer.StateId);
    ASSERT_FALSE(IN := Palletizer.Reject);
ELSIF Cycle = 43 THEN
    ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Palletizer.StateId);
    ASSERT_TRUE(IN := Palletizer.RobotStart);
ELSIF Cycle = 50 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Palletizer.StateId);
    ASSERT_FALSE(IN := Palletizer.RobotStart);
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Palletizer.RobotJob);
ELSIF Cycle = 55 THEN
    ASSERT_EQUAL(EXPECTED := INT#90, ACTUAL := Palletizer.StateId);
ELSIF Cycle = 65 THEN
    ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := Palletizer.StateId);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* The handshake on its own: with the robot's done still high from its last job, a new run waits; the
   start comes once done has dropped, and done finishes the job. Catches a start that does not wait
   for the robot to drop its done. *)
TEST_PROGRAM RobotHandshakeWaitsForTheRobotToDropDone
VAR
    Handshake : RobotHandshake;
END_VAR

Handshake(Run := TRUE, RobotDone := TRUE);
ASSERT_FALSE(IN := Handshake.Start);
Handshake(Run := TRUE, RobotDone := FALSE);
ASSERT_TRUE(IN := Handshake.Start);
Handshake(Run := TRUE, RobotDone := TRUE);
ASSERT_TRUE(IN := Handshake.Done);
ASSERT_FALSE(IN := Handshake.Start);
Handshake(Run := FALSE, RobotDone := TRUE);
ASSERT_FALSE(IN := Handshake.Done);
END_TEST_PROGRAM
