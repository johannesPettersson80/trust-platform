(* The classic HTST pasteurizer's flow diversion, one function block called once per 100 ms scan.
   The recipe sets the temperature and the hold: milk (1) 72.0 °C for 15 s, cream (2) 75.0 °C for
   20 s. The holding tube holds 50 l, so the product spends 50 l divided by the flow in it: the most
   flow that still gives the hold is 200 l/min for milk and 150 l/min for cream. The flow diversion
   valve sends the product forward only when the temperature at the tube's end has been at least the
   recipe's, and the flow at most its limit, for the whole hold time, so that every litre in the
   tube was held hot enough for long enough; otherwise it diverts the product back to the balance
   tank, at once. A divert while product flows is an alarm. *)
FUNCTION_BLOCK ClassicPasteurizer
VAR_INPUT
    RecipeId : INT;
    ProductTemp : REAL;
    FlowLpm : REAL;
END_VAR
VAR_OUTPUT
    Forward : BOOL;
    Divert : BOOL := TRUE;
    Alarm : BOOL;
    RequiredTemperature : REAL;
    MaxFlowLpm : REAL;
END_VAR
VAR
    HoldTime : TIME;
    InSpec : TON;
END_VAR

IF RecipeId = INT#2 THEN
    RequiredTemperature := REAL#75.0;
    HoldTime := T#20s;
    MaxFlowLpm := REAL#150.0;
ELSE
    RequiredTemperature := REAL#72.0;
    HoldTime := T#15s;
    MaxFlowLpm := REAL#200.0;
END_IF;
InSpec(IN := ProductTemp >= RequiredTemperature AND FlowLpm <= MaxFlowLpm, PT := HoldTime);
Forward := InSpec.Q;
Divert := NOT Forward;
Alarm := Divert AND FlowLpm > REAL#0.0;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Pasteurizer : ClassicPasteurizer;
    RecipeId : INT := INT#1;
    ProductTemp : REAL;
    FlowLpm : REAL;
END_VAR

Pasteurizer(RecipeId := RecipeId, ProductTemp := ProductTemp, FlowLpm := FlowLpm);
END_PROGRAM
