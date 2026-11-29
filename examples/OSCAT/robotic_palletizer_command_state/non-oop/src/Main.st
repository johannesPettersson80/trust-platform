(* The classic palletizer, one function block called once per 20 ms scan. The robot picks each box
   from the infeed, job 1, and places it on the pallet, job 2; after the fourth box the pallet conveyor
   exchanges the full pallet for an empty one. The robot works by a handshake: the PLC gives the job
   number and a start, the robot reports done, the start drops, and a new job starts only once the
   robot has dropped its done again, so that the done of one job never finishes the next. A pick that
   ends without vacuum on the gripper has the box pushed off the infeed instead. A robot that is not
   healthy during a job is a fault, which holds until a reset with the robot healthy again.
   States: wait for a box 0, pick 10, place 20, exchange the pallet 30, reject the box 40, fault 90. *)
FUNCTION_BLOCK ClassicPalletizer
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    PickVacuumOk : BOOL;
    RobotDone : BOOL;
    FaultReset : BOOL;
END_VAR
VAR_OUTPUT
    StateId : INT;
    RobotJob : INT;
    RobotStart : BOOL;
    Reject : BOOL;
    PalletIndex : BOOL;
    BoxesOnPallet : INT;
    CompletedPallets : DINT;
END_VAR
VAR
    Started : BOOL;
    JobDone : BOOL;
    PalletLeft : BOOL;
END_VAR

CASE StateId OF
    0:
        IF BoxPresent AND PalletReady AND RobotHealthy THEN
            StateId := INT#10;
        END_IF;
    10, 20:
        IF NOT RobotHealthy THEN
            StateId := INT#90;
            Started := FALSE;
            JobDone := FALSE;
        ELSE
            IF NOT Started THEN
                Started := NOT RobotDone;
            ELSIF RobotDone THEN
                JobDone := TRUE;
            END_IF;
            IF JobDone THEN
                IF StateId = INT#20 THEN
                    BoxesOnPallet := BoxesOnPallet + INT#1;
                    IF BoxesOnPallet >= INT#4 THEN
                        StateId := INT#30;
                    ELSE
                        StateId := INT#0;
                    END_IF;
                ELSIF PickVacuumOk THEN
                    StateId := INT#20;
                ELSE
                    StateId := INT#40;
                END_IF;
                Started := FALSE;
                JobDone := FALSE;
            END_IF;
        END_IF;
    30:
        IF NOT PalletReady THEN
            PalletLeft := TRUE;
        ELSIF PalletLeft THEN
            PalletLeft := FALSE;
            CompletedPallets := CompletedPallets + DINT#1;
            BoxesOnPallet := INT#0;
            StateId := INT#0;
        END_IF;
    40:
        IF NOT BoxPresent THEN
            StateId := INT#0;
        END_IF;
    90:
        IF FaultReset AND RobotHealthy THEN
            StateId := INT#0;
        END_IF;
END_CASE;
RobotStart := ((StateId = INT#10) OR (StateId = INT#20)) AND Started AND NOT JobDone;
IF StateId = INT#10 THEN
    RobotJob := INT#1;
ELSIF StateId = INT#20 THEN
    RobotJob := INT#2;
ELSE
    RobotJob := INT#0;
END_IF;
Reject := StateId = INT#40;
PalletIndex := StateId = INT#30;
END_FUNCTION_BLOCK

(* The cell's program: the infeed, pallet and robot signals from the inputs, the robot's job and start,
   the reject pusher and the pallet exchange to the outputs. *)
PROGRAM Main
VAR
    Palletizer : ClassicPalletizer;
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    PickVacuumOk : BOOL;
    RobotDone : BOOL;
    FaultReset : BOOL;
    RobotMoveOut : BOOL;
    RejectOut : BOOL;
    PalletIndexOut : BOOL;
    RobotJobOut : INT;
END_VAR

Palletizer(BoxPresent := BoxPresent, PalletReady := PalletReady, RobotHealthy := RobotHealthy, PickVacuumOk := PickVacuumOk,
           RobotDone := RobotDone, FaultReset := FaultReset);
RobotMoveOut := Palletizer.RobotStart;
RejectOut := Palletizer.Reject;
PalletIndexOut := Palletizer.PalletIndex;
RobotJobOut := Palletizer.RobotJob;
END_PROGRAM
