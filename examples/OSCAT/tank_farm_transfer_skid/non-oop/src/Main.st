(* The classic tank farm, one function block called once per 100 ms scan: two areas of two tanks,
   tanks 1 and 2 in area 1, tanks 3 and 4 in area 2. Each tank's high alarm, OSCAT's HYST, is on
   above 90 % and off below 85 %. A new alarm is unacknowledged until the operator acknowledges it,
   and stays so even when its tank falls back; an acknowledgement never clears an alarm whose tank
   is still high. An area stop stops the transfers of both its tanks until a reset. This stop is an
   operating stop; an emergency stop belongs to the plant's hardwired safety. *)
FUNCTION_BLOCK TankFarmClassic
VAR_INPUT
    Levels : ARRAY[1..4] OF REAL;
    StopArea1 : BOOL;
    StopArea2 : BOOL;
    ResetStops : BOOL;
    Acknowledge : BOOL;
END_VAR
VAR_OUTPUT
    Stopped : ARRAY[1..4] OF BOOL;
    AlarmActive : ARRAY[1..4] OF BOOL;
    AlarmUnacked : ARRAY[1..4] OF BOOL;
    ActiveCount : INT;
    UnackedCount : INT;
END_VAR
VAR
    High : ARRAY[1..4] OF HYST;
    AcknowledgeEdge : R_TRIG;
    Index : INT;
END_VAR

AcknowledgeEdge(CLK := Acknowledge);
ActiveCount := INT#0;
UnackedCount := INT#0;
FOR Index := INT#1 TO INT#4 DO
    High[Index](In := Levels[Index], HIGH_LIMIT := REAL#90.0, LOW_LIMIT := REAL#85.0);
    IF High[Index].Q AND NOT AlarmActive[Index] THEN
        AlarmUnacked[Index] := TRUE;
    END_IF;
    AlarmActive[Index] := High[Index].Q;
    IF AcknowledgeEdge.Q THEN
        AlarmUnacked[Index] := FALSE;
    END_IF;
    ActiveCount := ActiveCount + BOOL_TO_INT(AlarmActive[Index]);
    UnackedCount := UnackedCount + BOOL_TO_INT(AlarmUnacked[Index]);
END_FOR;
IF StopArea1 THEN
    Stopped[1] := TRUE;
    Stopped[2] := TRUE;
END_IF;
IF StopArea2 THEN
    Stopped[3] := TRUE;
    Stopped[4] := TRUE;
END_IF;
IF ResetStops THEN
    FOR Index := INT#1 TO INT#4 DO
        Stopped[Index] := FALSE;
    END_FOR;
END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Farm : TankFarmClassic;
    Levels : ARRAY[1..4] OF REAL;
    StopArea1 : BOOL;
    StopArea2 : BOOL;
    ResetStops : BOOL;
    Acknowledge : BOOL;
END_VAR

Farm(Levels := Levels, StopArea1 := StopArea1, StopArea2 := StopArea2, ResetStops := ResetStops, Acknowledge := Acknowledge);
END_PROGRAM
