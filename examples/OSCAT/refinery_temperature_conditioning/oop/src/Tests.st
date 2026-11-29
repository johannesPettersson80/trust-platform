(* In simulated time, at the task's 100 ms. Sensor 1 has drifted high: 140, 101 and 100 °C, all good,
   so the median is 101 °C, and the filter's first call gives it: 101.0. In cycle 20 all three read
   300 °C for one scan: a step of 199 K, held as a spike, quality 1, the output still 101.0. From cycle
   40 they read 200, 161 and 160 °C: held in cycles 40 and 41, accepted on the third scan, cycle 42,
   when the filter moves a tenth of the way, to 107.0. In cycle 60 sensors 2 and 3 fail: the quality
   is bad and the output holds on to 161 °C, 161 - 60 * 0.9^19 = 152.9 after its 19th step; they are
   back from cycle 70. From cycle 80 all three read 450 °C, above the range: bad again, and the output
   still settles towards 161 °C, 161 - 60 * 0.9^48 = 160.62 in cycle 89. Worked out by hand. Catches the mean of the first two sensors (120.5), a step locked out for good, and a
   failed vote that drops the value to 0 °C, all as this example had them. *)
{attribute 'test_cycle' := 'T#100ms'}
TEST_PROGRAM PipelineVotesHoldsAndAcceptsARealStep
VAR
    Conditioning : SignalConditioningPipeline;
    Cycle : INT;
    T1 : REAL;
    T2 : REAL;
    T3 : REAL;
END_VAR

Cycle := Cycle + 1;
IF Cycle = 1 THEN
    Conditioning.Initialize();
END_IF;
IF Cycle = 20 THEN
    T1 := REAL#300.0;
    T2 := REAL#300.0;
    T3 := REAL#300.0;
ELSIF Cycle >= 80 THEN
    T1 := REAL#450.0;
    T2 := REAL#450.0;
    T3 := REAL#450.0;
ELSIF Cycle >= 40 THEN
    T1 := REAL#200.0;
    T2 := REAL#161.0;
    T3 := REAL#160.0;
ELSE
    T1 := REAL#140.0;
    T2 := REAL#101.0;
    T3 := REAL#100.0;
END_IF;
Conditioning.Update(Input1 := T1, Quality1 := BYTE#2, Input2 := T2, Quality2 := SEL(Cycle >= 60 AND Cycle < 70, BYTE#2, BYTE#0), Input3 := T3,
                    Quality3 := SEL(Cycle >= 60 AND Cycle < 70, BYTE#2, BYTE#0));
IF Cycle = 1 THEN
    ASSERT_NEAR(EXPECTED := REAL#101.0, ACTUAL := Conditioning.ConditionedValue, DELTA := REAL#0.001);
ELSIF Cycle = 20 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#1, ACTUAL := Conditioning.Quality);
    ASSERT_NEAR(EXPECTED := REAL#101.0, ACTUAL := Conditioning.ConditionedValue, DELTA := REAL#0.001);
ELSIF Cycle = 41 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#1, ACTUAL := Conditioning.Quality);
ELSIF Cycle = 42 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := Conditioning.Quality);
    ASSERT_NEAR(EXPECTED := REAL#107.0, ACTUAL := Conditioning.ConditionedValue, DELTA := REAL#0.001);
ELSIF Cycle = 60 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Conditioning.Quality);
    ASSERT_NEAR(EXPECTED := REAL#152.9, ACTUAL := Conditioning.ConditionedValue, DELTA := REAL#0.05);
ELSIF Cycle = 89 THEN
    ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Conditioning.Quality);
    ASSERT_TRUE(IN := Conditioning.ClampFault);
    ASSERT_NEAR(EXPECTED := REAL#160.62, ACTUAL := Conditioning.ConditionedValue, DELTA := REAL#0.01);
    ASSERT_EQUAL(EXPECTED := INT#3, ACTUAL := Conditioning.RejectedCount);
    TEST_FINISHED();
END_IF;
END_TEST_PROGRAM

(* The card's 32767 is a broken thermocouple, bad; a reading is good. Catches a broken sensor counted
   as a reading of 32767 °C. *)
TEST_PROGRAM TcQualitySeesABrokenThermocouple
ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := TcQuality(Raw := INT#32767));
ASSERT_EQUAL(EXPECTED := BYTE#2, ACTUAL := TcQuality(Raw := INT#350));
END_TEST_PROGRAM

(* All three read 450 °C after a good 300 °C: above the range of 0 to 400 °C, so the clamp marks the
   value bad and the output holds on to 300 °C. Catches a clamp that passes 400 °C on as a reading, as
   this example did. *)
TEST_PROGRAM DecoratorPipelineClampMarksBadQuality
VAR
    Chain : SignalConditioningPipeline;
    Value : REAL;
END_VAR

Chain.Initialize();
Value := Chain.Update(Input1 := REAL#300.0, Quality1 := BYTE#2, Input2 := REAL#300.0, Quality2 := BYTE#2, Input3 := REAL#300.0, Quality3 := BYTE#2);
Value := Chain.Update(Input1 := REAL#450.0, Quality1 := BYTE#2, Input2 := REAL#452.0, Quality2 := BYTE#2, Input3 := REAL#451.0, Quality3 := BYTE#2);
ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Chain.Quality);
ASSERT_TRUE(IN := Chain.ClampFault);
ASSERT_NEAR(EXPECTED := REAL#300.0, ACTUAL := Chain.ConditionedValue, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* All three read -10 °C after a good 100 °C, impossible at a column's overhead: the clamp marks the
   value bad and the output holds on to 100 °C. Catches a clamp that passes 0 °C on as a reading. *)
TEST_PROGRAM DecoratorPipelineLowerClampMarksBadQuality
VAR
    Chain : SignalConditioningPipeline;
    Value : REAL;
END_VAR

Chain.Initialize();
Value := Chain.Update(Input1 := REAL#100.0, Quality1 := BYTE#2, Input2 := REAL#100.0, Quality2 := BYTE#2, Input3 := REAL#100.0, Quality3 := BYTE#2);
Value := Chain.Update(Input1 := REAL#-10.0, Quality1 := BYTE#2, Input2 := REAL#-10.0, Quality2 := BYTE#2, Input3 := REAL#-10.0, Quality3 := BYTE#2);
ASSERT_EQUAL(EXPECTED := BYTE#0, ACTUAL := Chain.Quality);
ASSERT_TRUE(IN := Chain.ClampFault);
ASSERT_NEAR(EXPECTED := REAL#100.0, ACTUAL := Chain.ConditionedValue, DELTA := REAL#0.001);
END_TEST_PROGRAM

(* Per-FB isolation: two pipelines running in parallel must not share
   filter state, last-good values, or rejected counts. *)
TEST_PROGRAM DecoratorPipelineParallelInstancesIndependent
VAR
    ChainA : SignalConditioningPipeline;
    ChainB : SignalConditioningPipeline;
    Value : REAL;
END_VAR

ChainA.Initialize();
ChainB.Initialize();
(* Drive ChainA into a spike-reject state *)
Value := ChainA.Update(Input1 := REAL#100.0, Quality1 := BYTE#2, Input2 := REAL#100.0, Quality2 := BYTE#2, Input3 := REAL#100.0, Quality3 := BYTE#2);
Value := ChainA.Update(Input1 := REAL#180.0, Quality1 := BYTE#2, Input2 := REAL#180.0, Quality2 := BYTE#2, Input3 := REAL#180.0, Quality3 := BYTE#2);
ASSERT_TRUE(IN := ChainA.RejectedCount >= INT#1);
(* ChainB stays steady - its rejected count must remain 0 *)
Value := ChainB.Update(Input1 := REAL#100.0, Quality1 := BYTE#2, Input2 := REAL#100.0, Quality2 := BYTE#2, Input3 := REAL#100.0, Quality3 := BYTE#2);
Value := ChainB.Update(Input1 := REAL#101.0, Quality1 := BYTE#2, Input2 := REAL#101.0, Quality2 := BYTE#2, Input3 := REAL#101.0, Quality3 := BYTE#2);
ASSERT_EQUAL(EXPECTED := INT#0, ACTUAL := ChainB.RejectedCount);
END_TEST_PROGRAM
