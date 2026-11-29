(* In simulated time, at the task's 100 ms: milk at 72.5 °C and 200 l/min, the most flow that still
   holds it 15 s in the 50 l tube. The temperature and flow are in spec from cycle 1, so the product
   goes forward 15 s later, in cycle 151, not before. The temperature drops to 71.8 °C in cycle 300:
   the valve diverts in that scan. It is back at 72.5 °C from cycle 310, and the product goes forward
   again only after another 15 s, in cycle 460. Catches a valve that forwards before the tube has held
   its product hot enough, one that waits before it diverts, and one that forwards again at once. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM PasteurizerHoldsBeforeItForwards
VAR
    Pasteurizer : PasteurizerController;
    Result : PasteurizerResult;
    Cycle : INT;
    Temperature : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Pasteurizer.Initialize();
END_IF;
IF Cycle >= 300 AND Cycle < 310 THEN
    Temperature := REAL#71.8;
ELSE
    Temperature := REAL#72.5;
END_IF;
Result := Pasteurizer.Update(RecipeId := INT#1, ProductTemp := Temperature, FlowLpm := REAL#200.0);
IF Cycle = 150 THEN
    ASSERT_TRUE(IN := Result.Divert AND Result.Alarm);
    ASSERT_FALSE(IN := Result.Forward);
ELSIF Cycle = 151 OR Cycle = 299 THEN
    ASSERT_TRUE(IN := Result.Forward);
ELSIF Cycle = 300 OR Cycle = 459 THEN
    ASSERT_TRUE(IN := Result.Divert);
ELSIF Cycle = 460 THEN
    ASSERT_TRUE(IN := Result.Forward);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Milk hot enough, 72.5 °C, but at 220 l/min, which holds it only 50 l / 220 l/min = 13.6 s in the
   tube: the valve never forwards. Cream at 75.5 °C and its limit of 150 l/min, 20 s in the tube,
   goes forward after 20 s, in cycle 201 of its run. Catches a flow check the wrong way round, as this
   example had it, forwarding only at 100 l/min or more, and a recipe with milk's numbers. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM PasteurizerDivertsTooMuchFlow
VAR
    Milk : PasteurizerController;
    Cream : PasteurizerController;
    MilkResult : PasteurizerResult;
    CreamResult : PasteurizerResult;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Milk.Initialize();
    Cream.Initialize();
END_IF;
MilkResult := Milk.Update(RecipeId := INT#1, ProductTemp := REAL#72.5, FlowLpm := REAL#220.0);
CreamResult := Cream.Update(RecipeId := INT#2, ProductTemp := REAL#75.5, FlowLpm := REAL#150.0);
IF Cycle = 200 THEN
    ASSERT_TRUE(IN := MilkResult.Divert);
    ASSERT_TRUE(IN := CreamResult.Divert);
ELSIF Cycle = 201 THEN
    ASSERT_TRUE(IN := MilkResult.Divert);
    ASSERT_TRUE(IN := CreamResult.Forward);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Milk at 200 l/min goes forward in cycle 151. The temperature dips to 71.5 °C in cycle 200, less
   than 1 K short: a new divert, which local recovery takes (1), and which holds while the product is
   diverted. Back at 72.5 °C from cycle 210, the product goes forward again in cycle 360. A dip to
   70.0 °C in cycle 400 is too deep to recover from, and the operator acknowledges it (2). A dip to
   70.0 °C in cycle 600, with no operator and no supervisor, aborts the batch (4). Each divert goes
   through the chain once. Catches a chain that runs in every scan of a divert, and a near miss taken
   for a fault. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM PasteurizerEscalatesEachDivertOnce
VAR
    Pasteurizer : PasteurizerController;
    Result : PasteurizerResult;
    Cycle : INT;
    Temperature : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Pasteurizer.Initialize();
END_IF;
Temperature := REAL#72.5;
IF Cycle >= 200 AND Cycle < 210 THEN
    Temperature := REAL#71.5;
ELSIF (Cycle >= 400 AND Cycle < 410) OR Cycle >= 600 THEN
    Temperature := REAL#70.0;
END_IF;
Result := Pasteurizer.Update(RecipeId := INT#1, ProductTemp := Temperature, FlowLpm := REAL#200.0,
                             OperatorAck := Cycle >= 400 AND Cycle < 420, SupervisorOnline := FALSE);
IF Cycle = 200 OR Cycle = 209 THEN
    ASSERT_TRUE(IN := Result.Divert);
    ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Pasteurizer.LastHandlerId);
ELSIF Cycle = 360 THEN
    ASSERT_TRUE(IN := Result.Forward);
ELSIF Cycle = 400 THEN
    ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Pasteurizer.LastHandlerId);
ELSIF Cycle = 600 THEN
    ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Pasteurizer.LastHandlerId);
    ASSERT_TRUE(IN := Pasteurizer.BatchAborted);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Each handler on its own, with the abort behind it: local recovery takes a temperature less than
   1 K short with the flow within its limit, and passes a deeper dip or too much flow on; the
   operator's handler takes an acknowledged divert, the supervisor's one while a supervisor is
   online. Catches a handler that takes what it is not for. *)
TEST_PROGRAM QualityAlarmHandlersTakeTheirDivertsAndPassTheRest
VAR
    Local : LocalRecoveryHandler;
    Operator : OperatorAcknowledgeHandler;
    Supervisor : SupervisorEscalateHandler;
    Abort : BatchAbortHandler;
    Event : QualityAlarmEvent;
END_VAR

Local.SetNext(NextHandler := Abort);
Operator.SetNext(NextHandler := Abort);
Supervisor.SetNext(NextHandler := Abort);
Event.RequiredTemperatureC := REAL#72.0;
Event.MaxFlowLpm := REAL#200.0;
Event.TemperatureC := REAL#71.0;
Event.FlowRateLpm := REAL#200.0;
ASSERT_EQUAL(EXPECTED := INT#1, ACTUAL := Local.Handle(Event := Event));
Event.TemperatureC := REAL#70.9;
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Local.Handle(Event := Event));
Event.TemperatureC := REAL#71.5;
Event.FlowRateLpm := REAL#210.0;
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Local.Handle(Event := Event));
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Operator.Handle(Event := Event));
Event.OperatorAck := TRUE;
ASSERT_EQUAL(EXPECTED := INT#2, ACTUAL := Operator.Handle(Event := Event));
ASSERT_EQUAL(EXPECTED := INT#4, ACTUAL := Supervisor.Handle(Event := Event));
Event.SupervisorOnline := TRUE;
ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Supervisor.Handle(Event := Event));
END_TEST_PROGRAM

(* The two recipes' numbers: milk 72.0 °C for 15 s, at most 200 l/min through the 50 l tube; cream
   75.0 °C for 20 s, at most 150 l/min. Catches a recipe with the other product's numbers. *)
TEST_PROGRAM PasteurizerRecipesGiveTheirNumbers
VAR
    Milk : MilkPasteurizer;
    Cream : CreamPasteurizer;
END_VAR

ASSERT_NEAR(EXPECTED := REAL#72.0, ACTUAL := Milk.RequiredTemperature(), DELTA := REAL#0.001);
ASSERT_EQUAL(EXPECTED := INT#15, ACTUAL := Milk.RequiredHoldSeconds());
ASSERT_NEAR(EXPECTED := REAL#200.0, ACTUAL := Milk.MaxFlowLpm(), DELTA := REAL#0.001);
ASSERT_NEAR(EXPECTED := REAL#75.0, ACTUAL := Cream.RequiredTemperature(), DELTA := REAL#0.001);
ASSERT_EQUAL(EXPECTED := INT#20, ACTUAL := Cream.RequiredHoldSeconds());
ASSERT_NEAR(EXPECTED := REAL#150.0, ACTUAL := Cream.MaxFlowLpm(), DELTA := REAL#0.001);
END_TEST_PROGRAM
