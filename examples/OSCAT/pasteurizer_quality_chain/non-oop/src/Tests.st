(* In simulated time, at the task's 100 ms: milk at 72.5 °C and 200 l/min, the most flow that still
   holds it 15 s in the 50 l tube. The temperature and flow are in spec from cycle 1, so the product
   goes forward 15 s later, in cycle 151, not before. The temperature drops to 71.8 °C in cycle 300:
   the valve diverts in that scan. It is back at 72.5 °C from cycle 310, and the product goes forward
   again only after another 15 s, in cycle 460. Catches a valve that forwards before the tube has held
   its product hot enough, one that waits before it diverts, and one that forwards again at once. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicPasteurizerHoldsBeforeItForwards
VAR
    Pasteurizer : ClassicPasteurizer;
    Cycle : INT;
    Temperature : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle >= 300 AND Cycle < 310 THEN
    Temperature := REAL#71.8;
ELSE
    Temperature := REAL#72.5;
END_IF;
Pasteurizer(RecipeId := INT#1, ProductTemp := Temperature, FlowLpm := REAL#200.0);
IF Cycle = 150 THEN
    ASSERT_TRUE(IN := Pasteurizer.Divert AND Pasteurizer.Alarm);
    ASSERT_FALSE(IN := Pasteurizer.Forward);
ELSIF Cycle = 151 OR Cycle = 299 THEN
    ASSERT_TRUE(IN := Pasteurizer.Forward);
ELSIF Cycle = 300 OR Cycle = 459 THEN
    ASSERT_TRUE(IN := Pasteurizer.Divert);
ELSIF Cycle = 460 THEN
    ASSERT_TRUE(IN := Pasteurizer.Forward);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* Milk hot enough, 72.5 °C, but at 220 l/min, which holds it only 50 l / 220 l/min = 13.6 s in the
   tube: the valve never forwards. Cream at 75.5 °C and its limit of 150 l/min, 20 s in the tube,
   goes forward after 20 s, in cycle 201 of its run. Catches a flow check the wrong way round, as this
   example had it, forwarding only at 100 l/min or more, and a recipe with milk's numbers. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM ClassicPasteurizerDivertsTooMuchFlow
VAR
    Milk : ClassicPasteurizer;
    Cream : ClassicPasteurizer;
    Cycle : INT;
END_VAR

Cycle := Cycle + 1;
Milk(RecipeId := INT#1, ProductTemp := REAL#72.5, FlowLpm := REAL#220.0);
Cream(RecipeId := INT#2, ProductTemp := REAL#75.5, FlowLpm := REAL#150.0);
IF Cycle = 200 THEN
    ASSERT_TRUE(IN := Milk.Divert);
    ASSERT_TRUE(IN := Cream.Divert);
ELSIF Cycle = 201 THEN
    ASSERT_TRUE(IN := Milk.Divert);
    ASSERT_TRUE(IN := Cream.Forward);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM
