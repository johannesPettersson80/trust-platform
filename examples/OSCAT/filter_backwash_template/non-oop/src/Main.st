(* The classic backwash controller: one function block. A start, on the rising edge of
   StartBackwash, runs the sequence by its own clock: drain for 60 s (step 10), backwash until the
   medium's time (step 20: 300 s for sand, 420 s for carbon, FilterType 2), rinse until the filtered
   turbidity is below the medium's limit (step 30: 2.0 NTU for sand, 1.0 for carbon), then ready for
   service (step 100). OSCAT's FT_PT1 smooths the turbidity with a time constant of 5 s, so that one
   clear sample does not end the rinse. A loss of flow during the sequence stops it in a fault
   (step 90) until the next start. *)
FUNCTION_BLOCK ClassicBackwashController
VAR_INPUT
    FilterType : INT;
    StartBackwash : BOOL;
    TurbidityNtu : REAL;
    FlowOk : BOOL;
END_VAR
VAR_OUTPUT
    SequenceStep : INT;
    BackwashValve : BOOL;
    RinseValve : BOOL;
    ReadyForService : BOOL;
    FilteredTurbidity : REAL;
END_VAR
VAR
    StartEdge : R_TRIG;
    Clock : TON;
    Running : BOOL;
    TurbidityFilter : FT_PT1;
    ElapsedSeconds : DINT;
    RequiredSeconds : DINT;
    TurbidityLimit : REAL;
END_VAR

StartEdge(CLK := StartBackwash);
IF StartEdge.Q THEN
    Running := TRUE;
END_IF;
Clock(IN := Running, PT := T#1h);
TurbidityFilter(in := TurbidityNtu, T := T#5s, K := REAL#1.0);
FilteredTurbidity := TurbidityFilter.out;
IF FilterType = INT#2 THEN
    RequiredSeconds := DINT#420;
    TurbidityLimit := REAL#1.0;
ELSE
    RequiredSeconds := DINT#300;
    TurbidityLimit := REAL#2.0;
END_IF;
IF Running THEN
    ElapsedSeconds := DWORD_TO_DINT(TIME_TO_DWORD(Clock.ET)) / DINT#1000;
    IF NOT FlowOk THEN
        SequenceStep := INT#90;
        Running := FALSE;
    ELSIF ElapsedSeconds < DINT#60 THEN
        SequenceStep := INT#10;
    ELSIF ElapsedSeconds < RequiredSeconds THEN
        SequenceStep := INT#20;
    ELSIF FilteredTurbidity > TurbidityLimit THEN
        SequenceStep := INT#30;
    ELSE
        SequenceStep := INT#100;
        Running := FALSE;
    END_IF;
END_IF;
BackwashValve := SequenceStep = INT#20;
RinseValve := SequenceStep = INT#30;
ReadyForService := SequenceStep = INT#100;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Backwash : ClassicBackwashController;
    StartBackwash : BOOL;
    FlowOk : BOOL;
    TurbidityNtu : REAL := REAL#1.5;
    StepId : INT;
END_VAR

Backwash(FilterType := INT#1, StartBackwash := StartBackwash, TurbidityNtu := TurbidityNtu, FlowOk := FlowOk);
StepId := Backwash.SequenceStep;
END_PROGRAM
