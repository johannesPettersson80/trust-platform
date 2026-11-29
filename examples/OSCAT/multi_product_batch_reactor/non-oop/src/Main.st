(* The classic batch reactor, one function block called once per 100 ms scan. A press of start runs the
   selected recipe through its steps, numbered from the recipe, 110 to 160 for recipe 1:
   - x10 charge: the acid recipe, 1, waits until the charge has brought the pH below 6.8;
   - x20 heat: full steam until the product is 1 K below the recipe's temperature;
   - x30 hold: OSCAT's CTRL_PI holds the temperature with the steam valve, and the hold time counts
     while the product is within 2 K of it;
   - x40 sample: the temperature is still held until the laboratory releases the sample, and for the
     polymer recipe, 2, the pH is at least 6.5;
   - x50 cool: full cooling until the product is at 40 °C or below; then the batch is complete, until
     the start command goes off.
   The agitator runs at the recipe's speed through the batch. An abort, a lost emergency stop or a
   breached pressure relief, an open lid during a batch or at a start, a product above 95 °C, or an
   unknown recipe is an alarm: steam and agitator stop and the cooling opens fully, until a reset once
   the cause has gone. A reset never starts a batch; that takes a new press of start. The temperatures,
   holds and speeds are illustrative, and the times far shorter than a real batch's. *)
FUNCTION_BLOCK BatchReactorClassic
VAR_INPUT
    StartCommand : BOOL;
    AbortCommand : BOOL;
    LidClosedA : BOOL;
    LidClosedB : BOOL;
    EStopHealthy : BOOL;
    PressureReliefIntact : BOOL;
    AlarmReset : BOOL;
    RecipeId : INT;
    ProductTemp : REAL;
    PH : REAL;
    SampleOk : BOOL;
END_VAR
VAR_OUTPUT
    State : INT;
    SequenceStep : INT;
    SteamValve : REAL;
    CoolingValve : REAL;
    AgitatorSpeed : REAL;
    BatchComplete : BOOL;
    AlarmActive : BOOL;
    AlarmCode : DWORD;
END_VAR
VAR
    StartPressed : R_TRIG;
    Hold : TON;
    Heating : CTRL_PI;
    ActiveRecipe : INT;
    Target : REAL;
    HoldTime : TIME;
    RecipeAgitator : REAL;
    Phase : INT;
    LidsClosed : BOOL;
    Holding : BOOL;
END_VAR

StartPressed(CLK := StartCommand);
LidsClosed := LidClosedA AND LidClosedB;
IF State <> INT#900 THEN
    IF AbortCommand OR NOT EStopHealthy OR NOT PressureReliefIntact THEN
        State := INT#900;
        AlarmCode := DWORD#16#A001;
    ELSIF NOT LidsClosed AND ((State = INT#100) OR StartPressed.Q) THEN
        State := INT#900;
        AlarmCode := DWORD#16#A002;
    ELSIF ProductTemp > REAL#95.0 THEN
        State := INT#900;
        AlarmCode := DWORD#16#A003;
    END_IF;
END_IF;
Phase := SequenceStep MOD INT#100;
Hold(IN := (State = INT#100) AND (Phase = INT#30) AND (ProductTemp >= Target - REAL#2.0), PT := HoldTime);
CASE State OF
    0:
        IF StartPressed.Q THEN
            CASE RecipeId OF
                1:
                    Target := REAL#55.0;
                    HoldTime := T#20s;
                    RecipeAgitator := REAL#60.0;
                2:
                    Target := REAL#72.0;
                    HoldTime := T#30s;
                    RecipeAgitator := REAL#80.0;
                3:
                    Target := REAL#35.0;
                    HoldTime := T#10s;
                    RecipeAgitator := REAL#40.0;
            END_CASE;
            IF (RecipeId >= INT#1) AND (RecipeId <= INT#3) THEN
                ActiveRecipe := RecipeId;
                SequenceStep := RecipeId * INT#100 + INT#10;
                State := INT#100;
            ELSE
                State := INT#900;
                AlarmCode := DWORD#16#B001;
            END_IF;
        END_IF;
    100:
        IF (Phase = INT#10) AND ((ActiveRecipe <> INT#1) OR (PH < REAL#6.8)) THEN
            SequenceStep := SequenceStep + INT#10;
        ELSIF (Phase = INT#20) AND (ProductTemp >= Target - REAL#1.0) THEN
            SequenceStep := SequenceStep + INT#10;
        ELSIF (Phase = INT#30) AND Hold.Q THEN
            SequenceStep := SequenceStep + INT#10;
        ELSIF (Phase = INT#40) AND SampleOk AND ((ActiveRecipe <> INT#2) OR (PH >= REAL#6.5)) THEN
            SequenceStep := SequenceStep + INT#10;
        ELSIF (Phase = INT#50) AND (ProductTemp <= REAL#40.0) THEN
            SequenceStep := SequenceStep + INT#10;
            State := INT#800;
        END_IF;
    800:
        IF NOT StartCommand THEN
            State := INT#0;
        END_IF;
    900:
        IF AlarmReset AND NOT AbortCommand AND EStopHealthy AND PressureReliefIntact AND LidsClosed AND (ProductTemp <= REAL#95.0) THEN
            State := INT#0;
            AlarmCode := DWORD#0;
        END_IF;
END_CASE;
Phase := SequenceStep MOD INT#100;
Holding := (State = INT#100) AND ((Phase = INT#30) OR (Phase = INT#40));
Heating(ACT := ProductTemp, SET_POINT := Target, KP := REAL#10.0, KI := REAL#1.0, LL := REAL#0.0, LH := REAL#100.0, RST := NOT Holding);
IF (State = INT#100) AND (Phase = INT#20) THEN
    SteamValve := REAL#100.0;
ELSIF Holding THEN
    SteamValve := Heating.Y;
ELSE
    SteamValve := REAL#0.0;
END_IF;
IF ((State = INT#100) AND (Phase = INT#50)) OR (State = INT#900) THEN
    CoolingValve := REAL#100.0;
ELSE
    CoolingValve := REAL#0.0;
END_IF;
IF State = INT#100 THEN
    AgitatorSpeed := RecipeAgitator;
ELSE
    AgitatorSpeed := REAL#0.0;
END_IF;
BatchComplete := State = INT#800;
AlarmActive := State = INT#900;
END_FUNCTION_BLOCK

(* The reactor's program: the commands, contacts and measurements from the inputs, the temperature in
   tenths of a degree and the pH in hundredths, and the valves and the agitator in percent to the
   outputs. *)
PROGRAM Main
VAR
    Reactor : BatchReactorClassic;
    StartCommand : BOOL;
    AbortCommand : BOOL;
    LidClosedA : BOOL;
    LidClosedB : BOOL;
    EStopHealthy : BOOL;
    PressureReliefIntact : BOOL;
    SampleOk : BOOL;
    AlarmReset : BOOL;
    RecipeIdRaw : INT;
    ProductTempRaw : INT;
    PhRaw : INT;
    SteamValveRaw : INT;
    CoolingValveRaw : INT;
    AgitatorSpeedRaw : INT;
    BatchCompleteOut : BOOL;
    AlarmOut : BOOL;
END_VAR

Reactor(StartCommand := StartCommand, AbortCommand := AbortCommand, LidClosedA := LidClosedA, LidClosedB := LidClosedB,
        EStopHealthy := EStopHealthy, PressureReliefIntact := PressureReliefIntact, AlarmReset := AlarmReset, RecipeId := RecipeIdRaw,
        ProductTemp := INT_TO_REAL(ProductTempRaw) / REAL#10.0, PH := INT_TO_REAL(PhRaw) / REAL#100.0, SampleOk := SampleOk);
SteamValveRaw := REAL_TO_INT(Reactor.SteamValve);
CoolingValveRaw := REAL_TO_INT(Reactor.CoolingValve);
AgitatorSpeedRaw := REAL_TO_INT(Reactor.AgitatorSpeed);
BatchCompleteOut := Reactor.BatchComplete;
AlarmOut := Reactor.AlarmActive;
END_PROGRAM
