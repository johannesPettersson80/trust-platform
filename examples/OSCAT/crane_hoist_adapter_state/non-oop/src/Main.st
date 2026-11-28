(* The classic crane controller: one function block. It decodes both drives' status words inline,
   runs the motions in one CASE and counts the hoist's operating time with OSCAT's ONTIME. State 0
   is parked, 10 lifting, 20 travelling, 30 lowering and 90 a fault. *)
FUNCTION_BLOCK ClassicCraneController
VAR_INPUT
    HoistStatus : WORD;
    HoistFaultWord : WORD;
    TravelStatus : WORD;
    TravelFaultWord : WORD;
    LiftCommand : BOOL;
    TravelCommand : BOOL;
    LowerCommand : BOOL;
    UpperLimit : BOOL;
    Overload : BOOL;
    ResetCommand : BOOL;
END_VAR
VAR_OUTPUT
    StateId : INT;
    NormalizedFaultCode : DWORD;
    HoistUp : BOOL;
    HoistDown : BOOL;
    TravelRun : BOOL;
    Alarm : BOOL;
    HoistRunSeconds : UDINT;
    HoistStarts : UDINT;
END_VAR
VAR
    HoistFault : BOOL;
    TravelFault : BOOL;
    Fault : BOOL;
    HoistRunMeter : ONTIME;
END_VAR

(* The ABB hoist drive and the Siemens travel drive both report a fault in bit 3 of their status
   word; the fault code takes the vendor's namespace. *)
HoistFault := (WORD_TO_DWORD(HoistStatus) AND DWORD#16#0008) <> DWORD#0;
TravelFault := (WORD_TO_DWORD(TravelStatus) AND DWORD#16#0008) <> DWORD#0;
IF HoistFault THEN
    NormalizedFaultCode := DWORD#16#A0000000 OR WORD_TO_DWORD(HoistFaultWord);
ELSIF TravelFault THEN
    NormalizedFaultCode := DWORD#16#50000000 OR WORD_TO_DWORD(TravelFaultWord);
END_IF;
Fault := HoistFault OR TravelFault OR Overload;

CASE StateId OF
    0:
        IF Fault THEN
            StateId := 90;
        ELSIF LiftCommand AND NOT UpperLimit THEN
            StateId := 10;
        ELSIF TravelCommand THEN
            StateId := 20;
        ELSIF LowerCommand THEN
            StateId := 30;
        END_IF;
    10:
        IF Fault OR UpperLimit THEN
            StateId := 90;
        ELSIF NOT LiftCommand THEN
            IF TravelCommand THEN
                StateId := 20;
            ELSIF LowerCommand THEN
                StateId := 30;
            ELSE
                StateId := 0;
            END_IF;
        END_IF;
    20:
        IF Fault THEN
            StateId := 90;
        ELSIF NOT TravelCommand THEN
            IF LiftCommand AND NOT UpperLimit THEN
                StateId := 10;
            ELSIF LowerCommand THEN
                StateId := 30;
            ELSE
                StateId := 0;
            END_IF;
        END_IF;
    30:
        IF Fault THEN
            StateId := 90;
        ELSIF NOT LowerCommand THEN
            IF LiftCommand AND NOT UpperLimit THEN
                StateId := 10;
            ELSIF TravelCommand THEN
                StateId := 20;
            ELSE
                StateId := 0;
            END_IF;
        END_IF;
    90:
        (* A fault holds until a reset with its cause gone and no motion commanded. *)
        IF ResetCommand AND NOT Fault AND NOT LiftCommand AND NOT TravelCommand AND NOT LowerCommand THEN
            StateId := 0;
        END_IF;
END_CASE;

HoistUp := StateId = 10;
HoistDown := StateId = 30;
TravelRun := StateId = 20;
Alarm := StateId = 90;
HoistRunMeter(IN := HoistUp OR HoistDown, RST := FALSE, SECONDS := HoistRunSeconds, CYCLES := HoistStarts);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Crane : ClassicCraneController;
    StateId : INT;
END_VAR

Crane(HoistStatus := WORD#16#0004, HoistFaultWord := WORD#16#0000, TravelStatus := WORD#16#0400, TravelFaultWord := WORD#16#0000, LiftCommand := TRUE, TravelCommand := FALSE, LowerCommand := FALSE, UpperLimit := FALSE, Overload := FALSE, ResetCommand := FALSE);
StateId := Crane.StateId;
END_PROGRAM
