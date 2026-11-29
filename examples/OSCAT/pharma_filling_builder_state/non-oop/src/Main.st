(* The classic vial filler, one function block called once per 50 ms scan. The recipe is valid with
   a volume above 0 up to 100 ml, a pump speed above 0 up to 100 % and a weight window whose high
   limit is above its low one. A new vial, the rising edge of VialPresent, starts with StartCommand:
   prime (10) for one scan, fill (20) with the pump running until FillDone, then check the weight
   (30) once the scale has settled for 300 ms. Inside the window the vial is complete (100); outside
   it is rejected (40) and the reject gate opens. Either way the filler waits until the vial has
   left before it takes the next one, so that no vial is filled twice. A fill that has not finished
   after 5 s stops the pump in a fault (90) until a reset. *)
FUNCTION_BLOCK ClassicFillingController
VAR_INPUT
    StartCommand : BOOL;
    VialPresent : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
    VolumeMl : REAL;
    PumpSpeedPct : REAL;
    LowWeightG : REAL;
    HighWeightG : REAL;
END_VAR
VAR_OUTPUT
    StateId : INT;
    PumpRun : BOOL;
    RejectGate : BOOL;
    Faulted : BOOL;
    RecipeValid : BOOL;
    Completed : UDINT;
    Rejected : UDINT;
END_VAR
VAR
    VialEdge : R_TRIG;
    NewVial : BOOL;
    InState : TON;
    NextId : INT;
END_VAR

RecipeValid := VolumeMl > REAL#0.0 AND VolumeMl <= REAL#100.0 AND PumpSpeedPct > REAL#0.0 AND PumpSpeedPct <= REAL#100.0
               AND HighWeightG > LowWeightG;
VialEdge(CLK := VialPresent);
IF VialEdge.Q THEN
    NewVial := TRUE;
END_IF;
IF NOT VialPresent THEN
    NewVial := FALSE;
END_IF;
InState(IN := TRUE, PT := T#1h);
NextId := StateId;
CASE StateId OF
    0:
        IF StartCommand AND NewVial AND RecipeValid THEN
            NextId := INT#10;
            NewVial := FALSE;
        END_IF;
    10:
        NextId := INT#20;
    20:
        IF FillDone THEN
            NextId := INT#30;
        ELSIF InState.ET >= T#5s THEN
            NextId := INT#90;
        END_IF;
    30:
        IF InState.ET >= T#300ms THEN
            IF WeightG >= LowWeightG AND WeightG <= HighWeightG THEN
                NextId := INT#100;
                Completed := Completed + UDINT#1;
            ELSE
                NextId := INT#40;
                Rejected := Rejected + UDINT#1;
            END_IF;
        END_IF;
    40, 100:
        IF NOT VialPresent THEN
            NextId := INT#0;
        END_IF;
    90:
        IF ResetCommand THEN
            NextId := INT#0;
        END_IF;
END_CASE;
IF NextId <> StateId THEN
    StateId := NextId;
    (* The new state counts its time from 0 in the next scan. *)
    InState(IN := FALSE);
END_IF;
PumpRun := StateId = INT#20;
RejectGate := StateId = INT#40;
Faulted := StateId = INT#90;
END_FUNCTION_BLOCK

(* The filler's program: a recipe of 10 ml at 45 % with a window of 9.8 to 10.2 g. *)
PROGRAM Main
VAR
    Filler : ClassicFillingController;
    StartCommand : BOOL;
    VialPresent : BOOL;
    FillDone : BOOL;
    WeightG : REAL;
    ResetCommand : BOOL;
END_VAR

Filler(StartCommand := StartCommand, VialPresent := VialPresent, FillDone := FillDone, WeightG := WeightG,
       ResetCommand := ResetCommand, VolumeMl := REAL#10.0, PumpSpeedPct := REAL#45.0, LowWeightG := REAL#9.8,
       HighWeightG := REAL#10.2);
END_PROGRAM
