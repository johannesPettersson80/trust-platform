(* A thermocouple's quality from its input card's raw value: the card reports a broken thermocouple
   as 32767 (16#7FFF), as many analog cards do; anything else is a good reading, 2. *)
FUNCTION TcQuality : BYTE
VAR_INPUT
    Raw : INT;
END_VAR

IF Raw = INT#32767 THEN
    TcQuality := BYTE#0;
ELSE
    TcQuality := BYTE#2;
END_IF;
END_FUNCTION

(* The classic temperature conditioning of three thermocouples on one point, one function block
   called once per 100 ms scan. With all three good the value is their median, so one drifting
   sensor cannot pull it; with two good, their mean; with fewer the quality is bad, 0, and the output
   holds. A value outside 0 to 400 °C is bad too. A step of more than 25 K from the last good value
   is held for two scans with the quality uncertain, 1, as a spike, and accepted on the third, as a
   real change. OSCAT's FT_PT1 smooths the value it tracks over 1 s in every scan. *)
FUNCTION_BLOCK ClassicTemperatureConditioning
VAR_INPUT
    Input1 : REAL;
    Quality1 : BYTE;
    Input2 : REAL;
    Quality2 : BYTE;
    Input3 : REAL;
    Quality3 : BYTE;
END_VAR
VAR_OUTPUT
    ConditionedValue : REAL;
    Quality : BYTE;
    RejectedCount : INT;
    ClampFault : BOOL;
END_VAR
VAR
    Good1 : BOOL;
    Good2 : BOOL;
    Good3 : BOOL;
    VotedValue : REAL;
    VoteGood : BOOL;
    LastGoodValue : REAL;
    HasLastGood : BOOL;
    SpikeScans : INT;
    Filter : FT_PT1;
END_VAR

Good1 := Quality1 = BYTE#2;
Good2 := Quality2 = BYTE#2;
Good3 := Quality3 = BYTE#2;
VoteGood := TRUE;
IF Good1 AND Good2 AND Good3 THEN
    VotedValue := MAX(MIN(Input1, Input2), MIN(MAX(Input1, Input2), Input3));
ELSIF Good1 AND Good2 THEN
    VotedValue := (Input1 + Input2) / REAL#2.0;
ELSIF Good1 AND Good3 THEN
    VotedValue := (Input1 + Input3) / REAL#2.0;
ELSIF Good2 AND Good3 THEN
    VotedValue := (Input2 + Input3) / REAL#2.0;
ELSE
    VoteGood := FALSE;
END_IF;
ClampFault := VoteGood AND (VotedValue < REAL#0.0 OR VotedValue > REAL#400.0);
IF NOT VoteGood OR ClampFault THEN
    Quality := BYTE#0;
ELSIF HasLastGood AND ABS(VotedValue - LastGoodValue) > REAL#25.0 AND SpikeScans < INT#2 THEN
    SpikeScans := SpikeScans + INT#1;
    RejectedCount := RejectedCount + INT#1;
    Quality := BYTE#1;
ELSE
    SpikeScans := INT#0;
    LastGoodValue := VotedValue;
    HasLastGood := TRUE;
    Quality := BYTE#2;
END_IF;
IF HasLastGood THEN
    Filter(in := LastGoodValue, T := T#1s, K := REAL#1.0);
    ConditionedValue := Filter.out;
END_IF;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Conditioning : ClassicTemperatureConditioning;
    Tc1Raw : INT;
    Tc2Raw : INT;
    Tc3Raw : INT;
END_VAR

Conditioning(Input1 := INT_TO_REAL(Tc1Raw), Quality1 := TcQuality(Raw := Tc1Raw), Input2 := INT_TO_REAL(Tc2Raw),
             Quality2 := TcQuality(Raw := Tc2Raw), Input3 := INT_TO_REAL(Tc3Raw), Quality3 := TcQuality(Raw := Tc3Raw));
END_PROGRAM
