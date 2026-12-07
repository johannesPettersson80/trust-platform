TEST_PROGRAM plcopen_motion_homing_public_types_resolve
VAR
    DirectionPositive : MC_HOME_DIRECTION;
    DirectionNegative : MC_HOME_DIRECTION;
    SwitchModeOn : MC_SWITCH_MODE;
    SwitchModeEdge : MC_SWITCH_MODE;
    ReferenceSignal : MC_REF_SIGNAL_REF;
END_VAR
DirectionPositive := MC_HOME_DIRECTION#mcPositiveDirection;
DirectionNegative := MC_HOME_DIRECTION#mcNegativeDirection;
SwitchModeOn := MC_SWITCH_MODE#mcOn;
SwitchModeEdge := MC_SWITCH_MODE#mcEdgeSwitchPositive;
ReferenceSignal.Signal := TRUE;
ReferenceSignal.PositionStamp := REAL#12.5;
ReferenceSignal.MarkerCode := UINT#7;
ASSERT_TRUE(DirectionPositive <> DirectionNegative);
ASSERT_TRUE(SwitchModeOn <> SwitchModeEdge);
ASSERT_TRUE(ReferenceSignal.Signal);
ASSERT_TRUE(ReferenceSignal.PositionStamp = REAL#12.5);
ASSERT_TRUE(ReferenceSignal.MarkerCode = UINT#7);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_simulated_signals_can_be_seeded
VAR
    Axis : AXIS_REF;
    SeedAxis : TRUST_MOTION_TestAxisSeed;
    SeedSignal : TRUST_HOME_TestSignalSeed;
    ProbeSignal : TRUST_HOME_TestSignalProbe;
    ReadAxisInfo : MC_ReadAxisInfo;
END_VAR
Axis.AxisId := UDINT#201;
Axis.InternalIndex := UINT#1;
SeedAxis(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyGrouped := FALSE,
    Grouped := FALSE,
    ApplyPowerStage := FALSE,
    PowerStage := FALSE,
    ApplyAxisError := FALSE,
    AxisErrorID := WORD#16#0000,
    ApplyActuals := FALSE,
    ActualPosition := REAL#0.0,
    SetPosition := REAL#0.0,
    CommandedPosition := REAL#0.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0,
    ApplyAxisInfo := TRUE,
    HomeAbsSwitch := TRUE,
    LimitSwitchPos := FALSE,
    LimitSwitchNeg := TRUE,
    Simulation := TRUE,
    CommunicationReady := TRUE,
    ReadyForPowerOn := TRUE,
    IsHomed := FALSE,
    AxisWarning := FALSE,
    ApplyMotionFlags := FALSE,
    ConstantVelocity := FALSE,
    Accelerating := FALSE,
    Decelerating := FALSE
);
SeedSignal(
    Axis := Axis,
    ApplyReferenceSignal := TRUE,
    ReferenceSignalActive := TRUE,
    ReferenceSignalPosition := REAL#88.0,
    ReferenceSignalCode := UINT#3,
    ApplyAbsoluteEncoder := TRUE,
    AbsoluteEncoderPosition := REAL#144.0,
    ApplyDistanceCoded := TRUE,
    DistanceCodedReady := TRUE,
    DistanceCodedPosition := REAL#233.0
);
ProbeSignal(Axis := Axis);
ReadAxisInfo(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadAxisInfo.HomeAbsSwitch);
ASSERT_TRUE(ReadAxisInfo.LimitSwitchNeg);
ASSERT_TRUE(ReadAxisInfo.Simulation);
ASSERT_TRUE(ProbeSignal.ReferenceSignalActive);
ASSERT_TRUE(ProbeSignal.ReferenceSignalPosition = REAL#88.0);
ASSERT_TRUE(ProbeSignal.AbsoluteEncoderPosition = REAL#144.0);
ASSERT_TRUE(ProbeSignal.DistanceCodedReady);
ASSERT_TRUE(ProbeSignal.DistanceCodedPosition = REAL#233.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_state_probe_helper_smoke
VAR
    Axis : AXIS_REF;
    SeedAxis : TRUST_MOTION_TestAxisSeed;
    ProbeState : TRUST_HOME_TestStateProbe;
END_VAR
Axis.AxisId := UDINT#2140;
Axis.InternalIndex := UINT#15;
SeedAxis(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#1234, ApplyActuals := TRUE, ActualPosition := REAL#12.0, SetPosition := REAL#12.0, CommandedPosition := REAL#12.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := TRUE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := TRUE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
ProbeState(Axis := Axis);
ASSERT_TRUE(ProbeState.Standstill);
ASSERT_TRUE(ProbeState.IsHomed);
ASSERT_TRUE(ProbeState.Position = REAL#12.0);
ASSERT_TRUE(ProbeState.AxisErrorID = WORD#16#1234);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_step_absolute_and_limit_switch_behaviors
VAR
    AxisAbsolute : AXIS_REF;
    AxisLimit : AXIS_REF;
    SeedAxisAbsolute : TRUST_MOTION_TestAxisSeed;
    SeedAxisLimit : TRUST_MOTION_TestAxisSeed;
    AbsoluteSwitch : MC_StepAbsoluteSwitch;
    LimitSwitch : MC_StepLimitSwitch;
    ReadStatusAbsolute : MC_ReadStatus;
    ReadStatusLimit : MC_ReadStatus;
    ReadPositionAbsolute : MC_ReadActualPosition;
    ReadPositionLimit : MC_ReadActualPosition;
    ReferenceSignal : MC_REF_SIGNAL_REF;
END_VAR
AxisAbsolute.AxisId := UDINT#202;
AxisAbsolute.InternalIndex := UINT#2;
SeedAxisAbsolute(Axis := AxisAbsolute, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
ReferenceSignal.Signal := FALSE;
AbsoluteSwitch(Axis := AxisAbsolute, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ASSERT_TRUE(AbsoluteSwitch.Busy);
ASSERT_TRUE(AbsoluteSwitch.Active);
ASSERT_TRUE(ReadStatusAbsolute.Homing);
ReferenceSignal.Signal := TRUE;
AbsoluteSwitch(Axis := AxisAbsolute, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ReadPositionAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ASSERT_TRUE(AbsoluteSwitch.Done);
ASSERT_TRUE(ReadStatusAbsolute.Homing);
ASSERT_TRUE(ReadPositionAbsolute.Position = REAL#10.0);

AxisLimit.AxisId := UDINT#203;
AxisLimit.InternalIndex := UINT#3;
SeedAxisLimit(Axis := AxisLimit, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := TRUE, HomeAbsSwitch := FALSE, LimitSwitchPos := TRUE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
LimitSwitch(Axis := AxisLimit, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
LimitSwitch(Axis := AxisLimit, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadStatusLimit(Axis := AxisLimit, Enable := TRUE);
ReadPositionLimit(Axis := AxisLimit, Enable := TRUE);
ASSERT_TRUE(LimitSwitch.Done);
ASSERT_TRUE(ReadStatusLimit.Homing);
ASSERT_TRUE(ReadPositionLimit.Position = REAL#20.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_step_block_behavior
VAR
    AxisBlock : AXIS_REF;
    SeedAxisBlock : TRUST_MOTION_TestAxisSeed;
    StepBlock : MC_StepBlock;
    ReadStatusBlock : MC_ReadStatus;
    ReadPositionBlock : MC_ReadActualPosition;
END_VAR
AxisBlock.AxisId := UDINT#204;
AxisBlock.InternalIndex := UINT#4;
SeedAxisBlock(Axis := AxisBlock, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepBlock(Axis := AxisBlock, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
SeedAxisBlock(Axis := AxisBlock, ResetDefaults := FALSE, ApplyState := FALSE, State := MC_AXIS_STATUS#mcDisabled, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepBlock(Axis := AxisBlock, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusBlock(Axis := AxisBlock, Enable := TRUE);
ReadPositionBlock(Axis := AxisBlock, Enable := TRUE);
ASSERT_TRUE(StepBlock.Done);
ASSERT_TRUE(ReadStatusBlock.Homing);
ASSERT_TRUE(ReadPositionBlock.Position = REAL#30.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_step_block_detection_time_behavior
VAR
    AxisBlockTimed : AXIS_REF;
    SeedAxisBlockTimed : TRUST_MOTION_TestAxisSeed;
    StepBlockTimed : MC_StepBlock;
    ReadStatusBlockTimed : MC_ReadStatus;
    ReadPositionBlockTimed : MC_ReadActualPosition;
END_VAR
AxisBlockTimed.AxisId := UDINT#214;
AxisBlockTimed.InternalIndex := UINT#14;
SeedAxisBlockTimed(Axis := AxisBlockTimed, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepBlockTimed(Axis := AxisBlockTimed, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#31.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#100ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
SeedAxisBlockTimed(Axis := AxisBlockTimed, ResetDefaults := FALSE, ApplyState := FALSE, State := MC_AXIS_STATUS#mcDisabled, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepBlockTimed(Axis := AxisBlockTimed, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#31.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#100ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepBlockTimed.Busy);
ASSERT_TRUE(NOT StepBlockTimed.Done);
SeedAxisBlockTimed(Axis := AxisBlockTimed, ResetDefaults := FALSE, ApplyState := FALSE, State := MC_AXIS_STATUS#mcDisabled, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepBlockTimed(Axis := AxisBlockTimed, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#31.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#100ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusBlockTimed(Axis := AxisBlockTimed, Enable := TRUE);
ReadPositionBlockTimed(Axis := AxisBlockTimed, Enable := TRUE);
ASSERT_TRUE(StepBlockTimed.Done);
ASSERT_TRUE(ReadStatusBlockTimed.Homing);
ASSERT_TRUE(ReadPositionBlockTimed.Position = REAL#31.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_reference_pulse_behavior
VAR
    AxisPulse : AXIS_REF;
    SeedAxisPulse : TRUST_MOTION_TestAxisSeed;
    StepPulse : MC_StepReferencePulse;
    ReadStatusPulse : MC_ReadStatus;
    ReadPositionPulse : MC_ReadActualPosition;
    ReferenceSignal : MC_REF_SIGNAL_REF;
END_VAR
AxisPulse.AxisId := UDINT#205;
AxisPulse.InternalIndex := UINT#5;
SeedAxisPulse(Axis := AxisPulse, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
ReferenceSignal.Signal := FALSE;
StepPulse(Axis := AxisPulse, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := ReferenceSignal, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReferenceSignal.Signal := TRUE;
StepPulse(Axis := AxisPulse, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := ReferenceSignal, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadStatusPulse(Axis := AxisPulse, Enable := TRUE);
ReadPositionPulse(Axis := AxisPulse, Enable := TRUE);
ASSERT_TRUE(StepPulse.Done);
ASSERT_TRUE(ReadStatusPulse.Homing);
ASSERT_TRUE(ReadPositionPulse.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_distance_coded_and_limit_errors
VAR
    AxisCoded : AXIS_REF;
    AxisTimeout : AXIS_REF;
    AxisBlockTimeout : AXIS_REF;
    SeedAxisCoded : TRUST_MOTION_TestAxisSeed;
    SeedAxisTimeout : TRUST_MOTION_TestAxisSeed;
    SeedAxisBlockTimeout : TRUST_MOTION_TestAxisSeed;
    SeedSignal : TRUST_HOME_TestSignalSeed;
    StepCoded : MC_StepDistanceCoded;
    StepAbsoluteTimeout : MC_StepAbsoluteSwitch;
    StepBlockTimeout : MC_StepBlock;
    ReadPositionCoded : MC_ReadActualPosition;
    ReadStatusCoded : MC_ReadStatus;
    ReferenceSignal : MC_REF_SIGNAL_REF;
END_VAR
AxisCoded.AxisId := UDINT#206;
AxisCoded.InternalIndex := UINT#6;
SeedAxisCoded(Axis := AxisCoded, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepCoded(Axis := AxisCoded, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
SeedSignal(Axis := AxisCoded, ApplyReferenceSignal := FALSE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := FALSE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := TRUE, DistanceCodedPosition := REAL#77.0);
StepCoded(Axis := AxisCoded, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadPositionCoded(Axis := AxisCoded, Enable := TRUE);
ReadStatusCoded(Axis := AxisCoded, Enable := TRUE);
ASSERT_TRUE(StepCoded.Done);
ASSERT_TRUE(ReadStatusCoded.Homing);
ASSERT_TRUE(ReadPositionCoded.Position = REAL#77.0);

AxisTimeout.AxisId := UDINT#207;
AxisTimeout.InternalIndex := UINT#7;
SeedAxisTimeout(Axis := AxisTimeout, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
ReferenceSignal.Signal := FALSE;
StepAbsoluteTimeout(Axis := AxisTimeout, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#2.0, SetPosition := REAL#5.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#100ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
StepAbsoluteTimeout(Axis := AxisTimeout, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#2.0, SetPosition := REAL#5.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#100ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepAbsoluteTimeout.Error);

AxisBlockTimeout.AxisId := UDINT#208;
AxisBlockTimeout.InternalIndex := UINT#8;
SeedAxisBlockTimeout(Axis := AxisBlockTimeout, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#1.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#1.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
StepBlockTimeout(Axis := AxisBlockTimeout, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#9.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#3.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
StepBlockTimeout(Axis := AxisBlockTimeout, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#9.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#3.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(StepBlockTimeout.Error);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_direct_absolute_finish_and_generic_home_behaviors
VAR
    AxisDirect : AXIS_REF;
    AxisAbsolute : AXIS_REF;
    AxisFinish : AXIS_REF;
    AxisGenericHome : AXIS_REF;
    SeedDirect : TRUST_MOTION_TestAxisSeed;
    SeedAbsolute : TRUST_MOTION_TestAxisSeed;
    SeedFinish : TRUST_MOTION_TestAxisSeed;
    SeedGeneric : TRUST_MOTION_TestAxisSeed;
    SeedSignal : TRUST_HOME_TestSignalSeed;
    HomeDirect : MC_HomeDirect;
    HomeAbsolute : MC_HomeAbsolute;
    FinishHoming : MC_FinishHoming;
    GenericHome : MC_Home;
    ReadStatusDirect : MC_ReadStatus;
    ReadStatusAbsolute : MC_ReadStatus;
    ReadStatusFinish : MC_ReadStatus;
    ReadStatusGeneric : MC_ReadStatus;
    ReadInfoDirect : MC_ReadAxisInfo;
    ReadInfoAbsolute : MC_ReadAxisInfo;
    ReadInfoFinish : MC_ReadAxisInfo;
    ReadInfoGeneric : MC_ReadAxisInfo;
    ReadPositionDirect : MC_ReadActualPosition;
    ReadPositionAbsolute : MC_ReadActualPosition;
    ReadPositionFinish : MC_ReadActualPosition;
    ReadPositionGeneric : MC_ReadActualPosition;
END_VAR
AxisDirect.AxisId := UDINT#209;
AxisDirect.InternalIndex := UINT#9;
SeedDirect(Axis := AxisDirect, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcHoming, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
HomeDirect(Axis := AxisDirect, Execute := TRUE, SetPosition := REAL#42.0, BufferMode := MC_BUFFER_MODE#mcAborting);
HomeDirect(Axis := AxisDirect, Execute := TRUE, SetPosition := REAL#42.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusDirect(Axis := AxisDirect, Enable := TRUE);
ReadInfoDirect(Axis := AxisDirect, Enable := TRUE);
ReadPositionDirect(Axis := AxisDirect, Enable := TRUE);
ASSERT_TRUE(HomeDirect.Done);
ASSERT_TRUE(ReadStatusDirect.Standstill);
ASSERT_TRUE(ReadInfoDirect.IsHomed);
ASSERT_TRUE(ReadPositionDirect.Position = REAL#42.0);

AxisAbsolute.AxisId := UDINT#210;
AxisAbsolute.InternalIndex := UINT#10;
SeedAbsolute(Axis := AxisAbsolute, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#5.0, SetPosition := REAL#5.0, CommandedPosition := REAL#5.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
SeedSignal(Axis := AxisAbsolute, ApplyReferenceSignal := FALSE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#84.0, ApplyDistanceCoded := FALSE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
HomeAbsolute(Axis := AxisAbsolute, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
HomeAbsolute(Axis := AxisAbsolute, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadStatusAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ReadInfoAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ReadPositionAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ASSERT_TRUE(HomeAbsolute.Done);
ASSERT_TRUE(ReadStatusAbsolute.Standstill);
ASSERT_TRUE(ReadInfoAbsolute.IsHomed);
ASSERT_TRUE(ReadPositionAbsolute.Position = REAL#84.0);

AxisFinish.AxisId := UDINT#211;
AxisFinish.InternalIndex := UINT#11;
SeedFinish(Axis := AxisFinish, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcHoming, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := TRUE, ActualPosition := REAL#10.0, SetPosition := REAL#10.0, CommandedPosition := REAL#10.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
FinishHoming(Axis := AxisFinish, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
FinishHoming(Axis := AxisFinish, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusFinish(Axis := AxisFinish, Enable := TRUE);
ReadInfoFinish(Axis := AxisFinish, Enable := TRUE);
ReadPositionFinish(Axis := AxisFinish, Enable := TRUE);
ASSERT_TRUE(FinishHoming.Done);
ASSERT_TRUE(ReadStatusFinish.Standstill);
ASSERT_TRUE(ReadInfoFinish.IsHomed);
ASSERT_TRUE(ReadPositionFinish.Position = REAL#15.0);

AxisGenericHome.AxisId := UDINT#212;
AxisGenericHome.InternalIndex := UINT#12;
SeedGeneric(Axis := AxisGenericHome, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
GenericHome(Axis := AxisGenericHome, Execute := TRUE, Position := REAL#11.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusGeneric(Axis := AxisGenericHome, Enable := TRUE);
ASSERT_TRUE(GenericHome.Busy);
ASSERT_TRUE(GenericHome.Active);
ASSERT_TRUE(ReadStatusGeneric.Homing);
GenericHome(Axis := AxisGenericHome, Execute := FALSE, Position := REAL#11.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatusGeneric(Axis := AxisGenericHome, Enable := TRUE);
ReadInfoGeneric(Axis := AxisGenericHome, Enable := TRUE);
ReadPositionGeneric(Axis := AxisGenericHome, Enable := TRUE);
ASSERT_TRUE(GenericHome.Done);
ASSERT_TRUE(ReadStatusGeneric.Standstill);
ASSERT_TRUE(ReadInfoGeneric.IsHomed);
ASSERT_TRUE(ReadPositionGeneric.Position = REAL#11.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_multi_step_sequence_finishes_in_work_area
VAR
    Axis : AXIS_REF;
    SeedAxis : TRUST_MOTION_TestAxisSeed;
    StepAbsoluteSwitch : MC_StepAbsoluteSwitch;
    StepReferencePulse : MC_StepReferencePulse;
    FinishHoming : MC_FinishHoming;
    ReadStatus : MC_ReadStatus;
    ReadInfo : MC_ReadAxisInfo;
    ReadPosition : MC_ReadActualPosition;
    ReferenceSignal : MC_REF_SIGNAL_REF;
END_VAR
Axis.AxisId := UDINT#213;
Axis.InternalIndex := UINT#13;
SeedAxis(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, Grouped := FALSE, ApplyPowerStage := FALSE, PowerStage := FALSE, ApplyAxisError := FALSE, AxisErrorID := WORD#16#0000, ApplyActuals := FALSE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.0, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#0.0, ApplyAxisInfo := FALSE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := FALSE);
ReferenceSignal.Signal := FALSE;
StepAbsoluteSwitch(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReferenceSignal.Signal := TRUE;
StepAbsoluteSwitch(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(StepAbsoluteSwitch.Done);
ASSERT_TRUE(ReadStatus.Homing);
ASSERT_TRUE(ReadPosition.Position = REAL#100.0);
ReferenceSignal.Signal := FALSE;
StepReferencePulse(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := ReferenceSignal, Velocity := REAL#0.5, SetPosition := REAL#101.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReferenceSignal.Signal := TRUE;
StepReferencePulse(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := ReferenceSignal, Velocity := REAL#0.5, SetPosition := REAL#101.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadStatus(Axis := Axis, Enable := TRUE);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(StepReferencePulse.Done);
ASSERT_TRUE(ReadStatus.Homing);
ASSERT_TRUE(ReadPosition.Position = REAL#101.0);
FinishHoming(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#1.0, Acceleration := REAL#0.5, Deceleration := REAL#0.5, Jerk := REAL#0.25, BufferMode := MC_BUFFER_MODE#mcAborting);
FinishHoming(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#1.0, Acceleration := REAL#0.5, Deceleration := REAL#0.5, Jerk := REAL#0.25, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ReadInfo(Axis := Axis, Enable := TRUE);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(FinishHoming.Done);
ASSERT_TRUE(ReadStatus.Standstill);
ASSERT_TRUE(ReadInfo.IsHomed);
ASSERT_TRUE(ReadPosition.Position = REAL#106.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_step_blocks_are_refused_while_disabled_and_in_errorstop
(* PLCopen Part 1 §2.1, which the homing step blocks of Part 5 follow as motion commands: in Disabled
   the FBs do not move the axis, and in ErrorStop no further motion command is accepted until a
   reset. Each of the five step blocks issued on a Disabled axis ends in Error with
   mcERR_NotPowered (16#0105), and in ErrorStop with mcERR_InvalidState (16#0100), and neither
   Busy, Active, Done nor CommandAborted, and starts no homing; when its Execute falls, its Error
   clears on that scan (Part 1 §2.4.1). The static blocks MC_HomeDirect, MC_HomeAbsolute and
   MC_FinishHoming are not refused without power: Part 5 §1.2 lets them home an axis 'without
   having power-stage set in the drive'. Catches a step block that homes an unpowered or faulted
   axis, a refusal that outlasts Execute, and a static block refused without power (G348b). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Faulted : MC_MoveAbsolute;
    StepAbsoluteSwitch : MC_StepAbsoluteSwitch;
    StepLimitSwitch : MC_StepLimitSwitch;
    StepBlock : MC_StepBlock;
    StepReferencePulse : MC_StepReferencePulse;
    StepDistanceCoded : MC_StepDistanceCoded;
    HomeDirect : MC_HomeDirect;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#216;
Axis.InternalIndex := UINT#16;
Seed(Axis := Axis, ResetDefaults := TRUE);
StepAbsoluteSwitch(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepAbsoluteSwitch.Error);
ASSERT_EQUAL(WORD#16#0105, StepAbsoluteSwitch.ErrorID);
ASSERT_FALSE(StepAbsoluteSwitch.Busy);
ASSERT_FALSE(StepAbsoluteSwitch.Active);
ASSERT_FALSE(StepAbsoluteSwitch.Done);
ASSERT_FALSE(StepAbsoluteSwitch.CommandAborted);
StepLimitSwitch(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepLimitSwitch.Error);
ASSERT_EQUAL(WORD#16#0105, StepLimitSwitch.ErrorID);
ASSERT_FALSE(StepLimitSwitch.Busy);
ASSERT_FALSE(StepLimitSwitch.Active);
ASSERT_FALSE(StepLimitSwitch.Done);
ASSERT_FALSE(StepLimitSwitch.CommandAborted);
StepBlock(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepBlock.Error);
ASSERT_EQUAL(WORD#16#0105, StepBlock.ErrorID);
ASSERT_FALSE(StepBlock.Busy);
ASSERT_FALSE(StepBlock.Active);
ASSERT_FALSE(StepBlock.Done);
ASSERT_FALSE(StepBlock.CommandAborted);
StepReferencePulse(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepReferencePulse.Error);
ASSERT_EQUAL(WORD#16#0105, StepReferencePulse.ErrorID);
ASSERT_FALSE(StepReferencePulse.Busy);
ASSERT_FALSE(StepReferencePulse.Active);
ASSERT_FALSE(StepReferencePulse.Done);
ASSERT_FALSE(StepReferencePulse.CommandAborted);
StepDistanceCoded(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepDistanceCoded.Error);
ASSERT_EQUAL(WORD#16#0105, StepDistanceCoded.ErrorID);
ASSERT_FALSE(StepDistanceCoded.Busy);
ASSERT_FALSE(StepDistanceCoded.Active);
ASSERT_FALSE(StepDistanceCoded.Done);
ASSERT_FALSE(StepDistanceCoded.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
StepAbsoluteSwitch(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(StepAbsoluteSwitch.Error);
ASSERT_EQUAL(WORD#16#0000, StepAbsoluteSwitch.ErrorID);
StepLimitSwitch(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(StepLimitSwitch.Error);
ASSERT_EQUAL(WORD#16#0000, StepLimitSwitch.ErrorID);
StepBlock(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(StepBlock.Error);
ASSERT_EQUAL(WORD#16#0000, StepBlock.ErrorID);
StepReferencePulse(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(StepReferencePulse.Error);
ASSERT_EQUAL(WORD#16#0000, StepReferencePulse.ErrorID);
StepDistanceCoded(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(StepDistanceCoded.Error);
ASSERT_EQUAL(WORD#16#0000, StepDistanceCoded.ErrorID);
HomeDirect(Axis := Axis, Execute := TRUE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(HomeDirect.Error);
HomeDirect(Axis := Axis, Execute := FALSE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Faulted(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Faulted(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
StepAbsoluteSwitch(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepAbsoluteSwitch.Error);
ASSERT_EQUAL(WORD#16#0100, StepAbsoluteSwitch.ErrorID);
ASSERT_FALSE(StepAbsoluteSwitch.Busy);
ASSERT_FALSE(StepAbsoluteSwitch.Active);
ASSERT_FALSE(StepAbsoluteSwitch.Done);
ASSERT_FALSE(StepAbsoluteSwitch.CommandAborted);
StepLimitSwitch(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepLimitSwitch.Error);
ASSERT_EQUAL(WORD#16#0100, StepLimitSwitch.ErrorID);
ASSERT_FALSE(StepLimitSwitch.Busy);
ASSERT_FALSE(StepLimitSwitch.Active);
ASSERT_FALSE(StepLimitSwitch.Done);
ASSERT_FALSE(StepLimitSwitch.CommandAborted);
StepBlock(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepBlock.Error);
ASSERT_EQUAL(WORD#16#0100, StepBlock.ErrorID);
ASSERT_FALSE(StepBlock.Busy);
ASSERT_FALSE(StepBlock.Active);
ASSERT_FALSE(StepBlock.Done);
ASSERT_FALSE(StepBlock.CommandAborted);
StepReferencePulse(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepReferencePulse.Error);
ASSERT_EQUAL(WORD#16#0100, StepReferencePulse.ErrorID);
ASSERT_FALSE(StepReferencePulse.Busy);
ASSERT_FALSE(StepReferencePulse.Active);
ASSERT_FALSE(StepReferencePulse.Done);
ASSERT_FALSE(StepReferencePulse.CommandAborted);
StepDistanceCoded(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(StepDistanceCoded.Error);
ASSERT_EQUAL(WORD#16#0100, StepDistanceCoded.ErrorID);
ASSERT_FALSE(StepDistanceCoded.Busy);
ASSERT_FALSE(StepDistanceCoded.Active);
ASSERT_FALSE(StepDistanceCoded.Done);
ASSERT_FALSE(StepDistanceCoded.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_static_blocks_home_an_unpowered_axis_and_keep_it_disabled
(* PLCopen Part 5 §1.2: MC_HomeDirect, MC_HomeAbsolute and MC_FinishHoming 'can also be called in other
   states than Homing making a home procedure possible without having power-stage set in the drive'.
   On a Disabled axis MC_HomeDirect sets its position and MC_HomeAbsolute the absolute encoder's (0.0
   here), each with the homed flag, and both leave the axis Disabled, so a move stays refused; MC_FinishHoming finishes without a relative move, and
   refuses a move either way with mcERR_NotPowered, also on the scan after its refusal when an earlier
   command of it was aborted. Catches a static homing block that takes an unpowered axis to
   Standstill, through which moves would then be accepted, a relative move made without power, and a
   refusal that shows the earlier command's abort on its next scan (G348g). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    HomeDirect : MC_HomeDirect;
    HomeAbsolute : MC_HomeAbsolute;
    Finish : MC_FinishHoming;
    Move : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
    ReadInfo : MC_ReadAxisInfo;
    ReadPosition : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#217;
Axis.InternalIndex := UINT#17;
Seed(Axis := Axis, ResetDefaults := TRUE);
HomeDirect(Axis := Axis, Execute := TRUE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcAborting);
HomeDirect(Axis := Axis, Execute := TRUE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HomeDirect.Done);
ASSERT_FALSE(HomeDirect.Error);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
ReadInfo(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadInfo.IsHomed);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#7.0);
HomeAbsolute(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
HomeAbsolute(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HomeAbsolute.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#0.0);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Error);
ASSERT_EQUAL(WORD#16#0105, Move.ErrorID);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Error);
ASSERT_EQUAL(WORD#16#0105, Finish.ErrorID);
Finish(Axis := Axis, Execute := FALSE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#0.0 - REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Error);
ASSERT_EQUAL(WORD#16#0105, Finish.ErrorID);
Finish(Axis := Axis, Execute := FALSE, Distance := REAL#0.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#0.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#0.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Done);
ASSERT_FALSE(Finish.Error);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#0.0);
Finish(Axis := Axis, Execute := FALSE, Distance := REAL#0.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Move(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Power(Axis := Axis, Enable := TRUE);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Finish.Busy);
Finish(Axis := Axis, Execute := FALSE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Power(Axis := Axis, Enable := FALSE);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Error);
ASSERT_EQUAL(WORD#16#0105, Finish.ErrorID);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Error);
ASSERT_FALSE(Finish.CommandAborted);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_static_blocks_end_motion_at_once_and_refuse_errorstop
(* PLCopen Part 1 §2.1: a change of state is reflected immediately when the command is issued, and in
   ErrorStop no command is accepted until MC_Reset. MC_HomeAbsolute at Standstill homes the axis at
   Standstill; MC_HomeDirect with mcAborting during a velocity move aborts the move and the axis is at
   Standstill with velocity zero on that very call, then at its new position; in ErrorStop all three
   static blocks are refused with mcERR_InvalidState, so a failed homing never reads as homed. Catches
   an aborted motion's state left standing with no command, a homing of a faulted axis, and a static
   block that leaves ErrorStop without a reset (G348g). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    HomeAbsolute : MC_HomeAbsolute;
    HomeDirect : MC_HomeDirect;
    Finish : MC_FinishHoming;
    Velocity : MC_MoveVelocity;
    Move : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
    ReadInfo : MC_ReadAxisInfo;
    ReadPosition : MC_ReadActualPosition;
    ReadVelocity : MC_ReadActualVelocity;
    ReadMotion : MC_ReadMotionState;
END_VAR

Axis.AxisId := UDINT#218;
Axis.InternalIndex := UINT#18;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
HomeAbsolute(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
HomeAbsolute(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HomeAbsolute.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
ReadInfo(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadInfo.IsHomed);
HomeAbsolute(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcAborting);
Velocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Velocity.Active);
HomeDirect(Axis := Axis, Execute := TRUE, SetPosition := REAL#3.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
ReadVelocity(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadVelocity.Velocity = REAL#0.0);
ReadMotion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_FALSE(ReadMotion.ConstantVelocity);
HomeDirect(Axis := Axis, Execute := TRUE, SetPosition := REAL#3.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HomeDirect.Done);
Velocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Velocity.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#3.0);
HomeDirect(Axis := Axis, Execute := FALSE, SetPosition := REAL#3.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
HomeDirect(Axis := Axis, Execute := TRUE, SetPosition := REAL#4.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HomeDirect.Error);
ASSERT_EQUAL(WORD#16#0100, HomeDirect.ErrorID);
HomeAbsolute(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HomeAbsolute.Error);
ASSERT_EQUAL(WORD#16#0100, HomeAbsolute.ErrorID);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#0.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Error);
ASSERT_EQUAL(WORD#16#0100, Finish.ErrorID);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#3.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_blocks_report_a_pending_axis_error
(* PLCopen Part 1 §2.1 and Figure 2 Note 1: an error in the axis takes it to ErrorStop, and the commands
   end with that error. A step block whose command the power off aborts with an axis error pending
   ends with Error and that error, not CommandAborted; MC_FinishHoming's relative move on a powered axis
   with an axis error pending ends with that error and takes the axis to ErrorStop, as a move does,
   without moving it. Catches a homing block that hides the axis error behind CommandAborted, and a
   relative move that ignores a pending axis error (G348g). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    ReferenceSignal : MC_REF_SIGNAL_REF;
    Power : MC_Power;
    Step : MC_StepAbsoluteSwitch;
    Finish : MC_FinishHoming;
    ReadStatus : MC_ReadStatus;
    ReadPosition : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#219;
Axis.InternalIndex := UINT#19;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
ReferenceSignal.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#1.0, SetPosition := REAL#0.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Power(Axis := Axis, Enable := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := ReferenceSignal, Velocity := REAL#1.0, SetPosition := REAL#0.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0200, Step.ErrorID);
ASSERT_FALSE(Step.CommandAborted);
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Finish(Axis := Axis, Execute := TRUE, Distance := REAL#5.0, Velocity := REAL#2.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Finish.Error);
ASSERT_EQUAL(WORD#16#0200, Finish.ErrorID);
ASSERT_FALSE(Finish.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#0.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_absolute_switch_step_run_to_its_switch
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's first step (mcOn, SetPosition 10) waits for its switch, and its second (mcOff, SetPosition
   20, buffered) waits behind it. When the switch comes on, the first step ends at 10 without
   feedback, under its own mode: the block's input then reads mcOff, which the signal does not meet.
   The second step starts at the next call with the switch off again, meets mcOff at once and ends
   with Done at 20, and the axis holds no command.
   Catches the stall in which the block forgets its first step, which then holds the axis in Homing
   for ever (the position stays 0 and the second step Busy), a released step that reads the block's
   inputs of the moment (it waits on mcOff), and Done reported for the first step. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#401;
Axis.InternalIndex := UINT#20;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
ASSERT_FALSE(Step.Done);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
ASSERT_FALSE(Step.Busy);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Homing);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_absolute_switch_step_run_on
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   A refused new Execute does not end the previous step either. Step's step (mcOn, SetPosition 10)
   waits for its switch; a new Execute with a negative Velocity is refused with 16#0001, and the
   block then reports only that error: Error without Busy or Active while Execute stays TRUE. When the
   switch comes on, the step ends at 10 without Done, and the error stays until Execute falls.
   Catches a block that goes on reporting its previous step (Busy beside Error, then Done with the
   error cleared while Execute is TRUE), and a refusal that forgets the step (the axis stays at 0). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#402;
Axis.InternalIndex := UINT#21;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#-1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0001, Step.ErrorID);
ASSERT_FALSE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#-1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Error);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.Active);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#-1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0001, Step.ErrorID);
ASSERT_FALSE(Step.Done);
ASSERT_FALSE(Step.Busy);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#-1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Error);
ASSERT_FALSE(Step.Done);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_full_buffer_refuses_the_new_execute_and_the_homing_steps_before_it_run_on
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's first step (mcOn, SetPosition 10) waits for its switch, and its steps to 20 and 30 fill the
   buffer, which holds two commands. Its fourth Execute is refused with the full buffer's 16#0400 and
   reports only that error. When the switch comes on, the first step ends at 10, and each of the
   others starts at the next call and meets mcOn at once: 20, then 30, all without Done.
   Catches a block that tracks fewer than three earlier steps (the axis stops at 10 or 20), and a
   refusal that forgets the steps before it (the axis stays at 0). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#403;
Axis.InternalIndex := UINT#22;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#30.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#30.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0400, Step.ErrorID);
ASSERT_FALSE(Step.Busy);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
ASSERT_TRUE(Step.Error);
ASSERT_FALSE(Step.Done);
ASSERT_FALSE(Step.Busy);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Step.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_limit_switch_step_run_to_its_switch
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's first step searches the positive limit switch (SetPosition 10), and its second, buffered,
   the negative one (SetPosition 20). When the positive switch comes on, the first step ends at 10
   without feedback, on the side it was started for: the block's Direction input then reads
   negative, whose switch is off. When the negative switch comes on, the second step starts and ends
   with Done at 20.
   Catches the stall (the position stays 0), a released step that watches the switch of the
   block's present Direction, and Done reported for the first step. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Step : MC_StepLimitSwitch;
END_VAR

Axis.AxisId := UDINT#404;
Axis.InternalIndex := UINT#23;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := TRUE, HomeAbsSwitch := FALSE, LimitSwitchPos := TRUE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
ASSERT_FALSE(Step.Done);
ASSERT_TRUE(Step.Busy);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := TRUE, HomeAbsSwitch := FALSE, LimitSwitchPos := FALSE, LimitSwitchNeg := TRUE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_limit_switch_step_run_on
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's step searches the positive limit switch (SetPosition 10). A new Execute with
   mcBlendingLow, which the homing blocks do not support, is refused with 16#0500 and reports only
   that error. When the switch comes on, the step ends at 10 without Done; the error stays until
   Execute falls.
   Catches Busy beside Error from the previous step, Done for it, and a refusal that forgets it. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Step : MC_StepLimitSwitch;
END_VAR

Axis.AxisId := UDINT#405;
Axis.InternalIndex := UINT#24;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0500, Step.ErrorID);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := TRUE, HomeAbsSwitch := FALSE, LimitSwitchPos := TRUE, LimitSwitchNeg := FALSE, Simulation := FALSE, CommunicationReady := TRUE, ReadyForPowerOn := TRUE, IsHomed := FALSE, AxisWarning := FALSE, ApplyMotionFlags := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
ASSERT_TRUE(Step.Error);
ASSERT_FALSE(Step.Done);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, LimitSwitchMode := MC_SWITCH_MODE#mcOn, Velocity := REAL#1.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_FALSE(Step.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_block_step_run_to_its_block
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's first step (TorqueLimit 4, SetPosition 30) drives against a block, and its second
   (TorqueLimit 8, SetPosition 40, buffered) waits behind it. Each start sets the axis's velocity to
   -1, outside the detection window of 0.2. With a torque of 5 and a velocity of 0.1 the first step
   meets its block and ends at 30 without feedback: under the block's TorqueLimit input of 8 it
   would not. The second step starts at the next call, at velocity -1, and ends with Done at 40 once
   the torque reaches 9 at a velocity of 0.1.
   Catches the stall (the position stays 0), a released step that reads the block's inputs of the
   moment, and Done reported for the first step. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Step : MC_StepBlock;
END_VAR

Axis.AxisId := UDINT#406;
Axis.InternalIndex := UINT#25;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#40.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#8.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#40.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#8.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
ASSERT_FALSE(Step.Done);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#40.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#8.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := TRUE, ActualPosition := REAL#30.0, SetPosition := REAL#30.0, CommandedPosition := REAL#30.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#9.0, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#40.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#8.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#40.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_block_step_run_on
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's step (TorqueLimit 4, SetPosition 30) drives against a block. A new Execute with a negative
   DetectionVelocityLimit is refused with 16#0001 and reports only that error. With a torque of 5
   and a velocity of 0.1 the step meets its block and ends at 30 without Done; the error stays until
   Execute falls.
   Catches Busy beside Error from the previous step, Done for it, and a refusal that forgets it. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Step : MC_StepBlock;
END_VAR

Axis.AxisId := UDINT#407;
Axis.InternalIndex := UINT#26;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#0.2, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#-1.0, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0001, Step.ErrorID);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#-1.0, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := TRUE, ActualPosition := REAL#0.0, SetPosition := REAL#0.0, CommandedPosition := REAL#0.0, ActualVelocity := REAL#0.1, SetVelocity := REAL#0.0, CommandedVelocity := REAL#0.0, ActualTorque := REAL#5.0, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#-1.0, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
ASSERT_TRUE(Step.Error);
ASSERT_FALSE(Step.Done);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcNegativeDirection, Velocity := REAL#1.0, SetPosition := REAL#30.0, DetectionVelocityLimit := REAL#-1.0, DetectionVelocityTime := TIME#0ms, TorqueLimit := REAL#4.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_reference_pulse_step_run_to_its_pulse
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's first step (SetPosition 40) waits for a reference pulse, and its second (SetPosition 50,
   buffered) waits behind it. The pulse's rising edge ends the first step at 40 without feedback.
   The second starts at the next call while the signal is still on: a signal that stays on is no
   pulse, so the step runs on, also at the call where the signal goes off, and the next rising edge
   ends it with Done at 50.
   Catches the stall (the position stays 0), a step that takes a level for a pulse or that does not
   follow the signal while it waits in the buffer (the second would end at its start), and Done
   reported for the first step. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepReferencePulse;
END_VAR

Axis.AxisId := UDINT#408;
Axis.InternalIndex := UINT#27;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#50.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#50.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#40.0);
ASSERT_FALSE(Step.Done);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#50.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Active);
ASSERT_FALSE(Step.Done);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#50.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Active);
ASSERT_FALSE(Step.Done);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#50.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#50.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_reference_pulse_step_run_on
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's step (SetPosition 40) waits for a reference pulse. A new Execute with mcBlendingHigh is
   refused with 16#0500 and reports only that error. The pulse ends the step at 40 without Done; the
   error stays until Execute falls.
   Catches Busy beside Error from the previous step, Done for it, and a refusal that forgets it. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepReferencePulse;
END_VAR

Axis.AxisId := UDINT#409;
Axis.InternalIndex := UINT#28;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingHigh);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0500, Step.ErrorID);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingHigh);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.Active);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingHigh);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#40.0);
ASSERT_TRUE(Step.Error);
ASSERT_FALSE(Step.Done);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, ReferenceSignal := Reference, Velocity := REAL#3.0, SetPosition := REAL#40.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBlendingHigh);
ASSERT_FALSE(Step.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_distance_coded_step_run_to_its_marks
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's first step waits for the distance-coded marks, and its second (buffered) waits behind it.
   When the marks give 77, the first step ends at 77 without feedback; the second starts at the next
   call, when they give 88, and ends with Done at 88.
   Catches the stall (the position stays 0) and Done reported for the first step. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Step : MC_StepDistanceCoded;
END_VAR

Axis.AxisId := UDINT#410;
Axis.InternalIndex := UINT#29;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := TRUE, DistanceCodedPosition := REAL#77.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#77.0);
ASSERT_FALSE(Step.Done);
ASSERT_TRUE(Step.Busy);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := TRUE, DistanceCodedPosition := REAL#88.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#88.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_distance_coded_step_run_on
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Step's step waits for the distance-coded marks. A new Execute with a negative TorqueLimit is
   refused with 16#0001 and reports only that error. When the marks give 66, the step ends at 66
   without Done; the error stays until Execute falls.
   Catches Busy beside Error from the previous step, Done for it, and a refusal that forgets it. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Step : MC_StepDistanceCoded;
END_VAR

Axis.AxisId := UDINT#411;
Axis.InternalIndex := UINT#30;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#-1.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0001, Step.ErrorID);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#-1.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.Active);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := TRUE, DistanceCodedPosition := REAL#66.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#-1.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#66.0);
ASSERT_TRUE(Step.Error);
ASSERT_FALSE(Step.Done);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#-1.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_home_direct_run
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis in Homing until the reference signal comes on and
   then ends at 100. Home's MC_HomeDirect to 5 waits behind it, and a second, to 7, waits behind
   that. The first starts at Home's call after Blocker's end and finishes the homing at 5 without
   feedback: Standstill. The second starts at the next call and ends with Done at 7.
   Catches the stall in which the block forgets its first command, which then holds the axis for
   ever (it stays in Homing at 100, Home Busy), and Done reported for the first command. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Home : MC_HomeDirect;
END_VAR

Axis.AxisId := UDINT#412;
Axis.InternalIndex := UINT#31;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Active);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
ASSERT_FALSE(Home.Active);
Home(Axis := Axis, Execute := FALSE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
ASSERT_FALSE(Home.Active);
Reference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
ASSERT_FALSE(Home.Done);
ASSERT_TRUE(Home.Busy);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#7.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_home_direct_run
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis in Homing until the reference signal comes on and
   then ends at 100. Home's MC_HomeDirect to 5 waits behind it. A new Execute with mcBlendingLow is
   refused with 16#0500 and reports only that error. After Blocker's end the first command finishes
   the homing at 5 without Done: Standstill; the error stays until Execute falls.
   Catches Busy beside Error from the previous command, Done for it, and a refusal that forgets it
   (the axis stays in Homing at 100). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Home : MC_HomeDirect;
END_VAR

Axis.AxisId := UDINT#413;
Axis.InternalIndex := UINT#20;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := FALSE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0500, Home.ErrorID);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_FALSE(Home.Busy);
Reference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Home(Axis := Axis, Execute := TRUE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
ASSERT_TRUE(Home.Error);
ASSERT_FALSE(Home.Done);
Home(Axis := Axis, Execute := FALSE, SetPosition := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_FALSE(Home.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_home_absolute_run
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis in Homing until the reference signal comes on and
   then ends at 100. Home's MC_HomeAbsolute waits behind it, and a second waits behind that. The
   first starts at Home's call after Blocker's end and finishes the homing at the absolute encoder's
   11 without feedback. The second starts at the next call, when the encoder reads 13, and ends with
   Done at 13.
   Catches the stall (the axis stays in Homing at 100) and Done reported for the first command. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Home : MC_HomeAbsolute;
END_VAR

Axis.AxisId := UDINT#414;
Axis.InternalIndex := UINT#21;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
Home(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
ASSERT_FALSE(Home.Active);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#11.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#11.0);
ASSERT_FALSE(Home.Done);
ASSERT_TRUE(Home.Busy);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#13.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#13.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_home_absolute_run
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis in Homing until the reference signal comes on and
   then ends at 100. Home's MC_HomeAbsolute waits behind it. A new Execute while the axis belongs
   to a group is refused with 16#0101 and reports only that error. With the axis out of the group
   again, the first command starts after Blocker's end and finishes the homing at the encoder's 12
   without Done; the error stays until Execute falls.
   Catches Busy beside Error from the previous command, Done for it, and a refusal that forgets it
   (the axis stays in Homing at 100). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Home : MC_HomeAbsolute;
END_VAR

Axis.AxisId := UDINT#415;
Axis.InternalIndex := UINT#22;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcBuffered);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := TRUE, Grouped := TRUE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0101, Home.ErrorID);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyGrouped := TRUE, Grouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Home.Busy);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#12.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Home(Axis := Axis, Execute := TRUE, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#12.0);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0101, Home.ErrorID);
ASSERT_FALSE(Home.Done);
Home(Axis := Axis, Execute := FALSE, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Home.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_buffered_new_execute_lets_the_previous_finish_homing_run
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis in Homing until the reference signal comes on and
   then ends at 100. Home's MC_FinishHoming by 3 (dynamics 3, 4, 5) waits behind it, and a second,
   by 4 (dynamics 6, 7, 8), waits behind that. The first starts at Home's call after Blocker's end:
   it finishes the homing at 100 + 3 = 103 without feedback, with its own dynamics. The second starts
   at the next call and ends with Done at 103 + 4 = 107, with its dynamics.
   Catches the stall (the axis stays in Homing at 100), a released command that takes the block's
   inputs of the moment (the first would end at 104, with dynamics 6, 7, 8), Done reported for the
   first command, and a buffered MC_FinishHoming that does not resolve its dynamics when it starts
   (the first's 3, 4, 5 stay for the second). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Home : MC_FinishHoming;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#416;
Axis.InternalIndex := UINT#23;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
Home(Axis := Axis, Execute := FALSE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#4.0, Velocity := REAL#1.0, Acceleration := REAL#6.0, Deceleration := REAL#7.0, Jerk := REAL#8.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
ASSERT_FALSE(Home.Active);
Reference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#4.0, Velocity := REAL#1.0, Acceleration := REAL#6.0, Deceleration := REAL#7.0, Jerk := REAL#8.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#103.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
ASSERT_FALSE(Home.Done);
ASSERT_TRUE(Home.Busy);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#4.0, Velocity := REAL#1.0, Acceleration := REAL#6.0, Deceleration := REAL#7.0, Jerk := REAL#8.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#107.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#6.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#7.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#8.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_refused_new_execute_lets_the_previous_finish_homing_run
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis in Homing until the reference signal comes on and
   then ends at 100. Home's MC_FinishHoming by 3 (dynamics 3, 4, 5) waits behind it. A new Execute
   with a negative Jerk is refused with 16#0001 and reports only that error. After Blocker's end the
   first command finishes the homing at 103 with its dynamics, without Done; the error stays until
   Execute falls.
   Catches Busy beside Error from the previous command, Done for it, and a refusal that forgets it
   (the axis stays in Homing at 100). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Home : MC_FinishHoming;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#417;
Axis.InternalIndex := UINT#24;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := FALSE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#-1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0001, Home.ErrorID);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#-1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Home.Busy);
Reference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#1.0, SetPosition := REAL#100.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Home(Axis := Axis, Execute := TRUE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#-1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#103.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
ASSERT_TRUE(Home.Error);
ASSERT_FALSE(Home.Done);
Home(Axis := Axis, Execute := FALSE, Distance := REAL#3.0, Velocity := REAL#1.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#-1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Home.Error);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_an_aborting_new_execute_ends_the_previous_homing_step_without_feedback
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   With mcAborting the new command aborts the previous one, as it aborts any on-going command, and
   the block reports no CommandAborted for it (Part 1 Figure 21, Note 1). Step's first step (mcOn,
   SetPosition 10) waits for its switch; a new Execute (mcOff, SetPosition 20, mcAborting) aborts it
   and starts at once, and its abort record is freed in the same call. The second step meets mcOff
   at its next call and ends with Done at 20; the switch that comes on afterwards does not bring the
   first step back.
   Catches CommandAborted for the first step, and an abort record that the block leaves behind, as
   when it releases the step before the request that aborts it. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#418;
Axis.InternalIndex := UINT#25;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
ASSERT_TRUE(Step.Active);
ASSERT_FALSE(Step.CommandAborted);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Done);
ASSERT_FALSE(Step.CommandAborted);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_homing_step_keeps_the_inputs_of_its_execute
(* PLCopen Part 1 v2.0 §2.4.1: "With 'Execute' without 'ContinuousUpdate': The parameters are used
   with the rising edge of the 'Execute' input. To modify any parameter it is necessary to change the
   input parameter(s) and to trigger the 'Execute' input again." The homing step blocks have no
   ContinuousUpdate. Step's step starts with mcOn and SetPosition 10; with the switch still off, the
   program changes the inputs to mcOff, SetPosition 99 and a TimeLimit, without a new Execute. The
   step goes on waiting for its switch, and ends with Done at 10 when the switch comes on.
   Catches a step that reads its switch mode or its limits of the moment (Done at once under mcOff,
   or a limit error), and one that stamps the SetPosition of the moment (99). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#419;
Axis.InternalIndex := UINT#26;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#99.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#100ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
ASSERT_TRUE(Step.Active);
ASSERT_FALSE(Step.Done);
ASSERT_FALSE(Step.Error);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#99.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#100ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_released_homing_step_that_fails_stops_the_axis_and_ends_the_step_behind_it
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Coded, an MC_StepDistanceCoded, holds the axis until the distance-coded marks give 50. Step's
   first step (mcOn, SetPosition 10, TimeLimit 100 ms) waits behind it, and its second (mcOn,
   SetPosition 20, no limit) behind that. The first step starts at Step's call after Coded's end,
   with the switch off: the deterministic kernel has no time or travel, so a step with a limit fails
   when its condition is not met at its check (16#0600), the axis goes to ErrorStop and its buffer is
   cleared.
   Step reports the second step's end in the same call: Error 16#0600, not CommandAborted.
   Catches the stall (Step stays Busy, the axis in Homing), a released step that takes the block's
   TimeLimit of the moment (no limit: it waits instead), and an error that reaches the block one call
   late or not at all. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Coded : MC_StepDistanceCoded;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#420;
Axis.InternalIndex := UINT#27;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Coded(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Coded.Active);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#100ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#100ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := TRUE, DistanceCodedPosition := REAL#50.0);
Coded(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, Velocity := REAL#1.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Coded.Done);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0600, Step.ErrorID);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.CommandAborted);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.ErrorStop);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#50.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_the_previous_homing_step_runs_at_the_call_of_the_new_execute_after_its_request
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   At a new Execute the block sends the new command's request first; the previous command, released,
   then runs at the same call, as at each later call of the block (docs/PLCOPEN_DECISIONS.md,
   2026-12-07).
   Step's first step (mcOn, SetPosition 10) waits for its switch. The switch comes on at the call that
   brings a second Execute (mcOn, SetPosition 20, buffered): the request buffers the second step
   behind the first, which is still active, and the first step then runs, meets mcOn and ends at 10
   without feedback. Step is Busy, not Active and not Done: its second step waits in the buffer. At
   the next call the second step starts with the switch still on, meets mcOn and ends with Done at 20.
   Catches a released step that skips the call of the new Execute (the position stays 0), one that
   runs before the request, which then finds the axis free and starts the second step at once
   (Active), and Done reported for the first step. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#421;
Axis.InternalIndex := UINT#28;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Reference.Signal := TRUE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
ASSERT_FALSE(Step.Done);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_an_aborting_command_of_another_block_ends_the_released_and_the_reported_homing_steps
(* PLCopen Part 1 v2.0 §2.4.2: "A command in a non-buffered mode acts immediately, even if this
   interrupts another motion. The buffer is cleared." A released command ends there too, without
   feedback, and its block frees its abort record at its next call (docs/PLCOPEN_DECISIONS.md,
   2026-12-07).
   Step's first step (mcOn, SetPosition 10) waits for its switch, and its second (mcOn, SetPosition
   20, buffered) waits behind it, which releases the first. Other, a second MC_StepAbsoluteSwitch,
   then starts a step with mcAborting: it aborts the first step and clears the buffer, which ends the
   second, and the kernel records both aborts. At Step's next call the block reports CommandAborted
   for its second step, not Error and not Busy, and frees both records. Other's step (mcOff) then
   ends with Done at 30, and the axis holds no command and no record.
   Catches a released step whose abort record stays when no block reports it (the old block left it
   behind for good, having forgotten the step), and a second step that stays Busy. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
    Other : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#422;
Axis.InternalIndex := UINT#29;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Other(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#30.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Other.Active);
Queue(Axis := Axis);
ASSERT_TRUE(Queue.Aborted0CommandID <> UINT#0);
ASSERT_TRUE(Queue.Aborted1CommandID <> UINT#0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.CommandAborted);
ASSERT_FALSE(Step.Error);
ASSERT_FALSE(Step.Busy);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
Other(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOff, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#30.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Other.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_released_step_that_fails_at_the_new_execute_ends_the_new_command_at_the_next_call
(* PLCopen Part 1 v2.0 §2.4.1, whose rules Part 5's blocks take (their BufferMode: 'See Part 1,
   V 2.0 par. 2.4.2'): "If an instance of a FB receives a new execute before it finished (as a
   series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." The previous action still runs, at once at the call of
   the new Execute after the new command's request; a released step that fails stops the axis in
   ErrorStop and clears the buffer, and the command that the block reports ends with that error
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c).
   Blocker, another step block, holds the axis until its switch comes on and ends at 5. Step's first
   step (mcOn, TimeLimit 1 s) waits behind it. A second Execute on Step (buffered) comes at the call
   where the first step starts: the request buffers the second step behind the first, which is then
   released and runs at once. Its switch is off and it has a limit, so it fails: the axis goes to
   ErrorStop with 16#0600 and the buffer is cleared, which ends the second step. Step shows Busy at
   that call, for its request, and at its next call Error with 16#0600, neither Busy nor
   CommandAborted; the axis stays at 5 and holds no command and no record.
   Catches a released step that does not run at the call of the new Execute (the axis is not in
   ErrorStop at that call), a reported command left Busy after its predecessor failed, and one that
   reports CommandAborted or Done instead of the error. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Signals : TRUST_HOME_TestSignalSeed;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Probe : TRUST_HOME_TestStateProbe;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
    BlockerReference : MC_REF_SIGNAL_REF;
    Reference : MC_REF_SIGNAL_REF;
    Blocker : MC_StepAbsoluteSwitch;
    Step : MC_StepAbsoluteSwitch;
END_VAR

Axis.AxisId := UDINT#423;
Axis.InternalIndex := UINT#30;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
Signals(Axis := Axis, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
BlockerReference.Signal := FALSE;
Reference.Signal := FALSE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := BlockerReference, Velocity := REAL#2.0, SetPosition := REAL#5.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Active);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#1s, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
Step(Axis := Axis, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#1s, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
BlockerReference.Signal := TRUE;
Blocker(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := BlockerReference, Velocity := REAL#2.0, SetPosition := REAL#5.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Blocker.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
ASSERT_FALSE(Step.Error);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.ErrorStop);
Probe(Axis := Axis);
ASSERT_EQUAL(WORD#16#0600, Probe.AxisErrorID);
Step(Axis := Axis, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0600, Step.ErrorID);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.CommandAborted);
ASSERT_FALSE(Step.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.ActiveCommandID);
ASSERT_EQUAL(UINT#0, Queue.QueueDepth);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_new_execute_on_another_axis_is_refused_while_the_previous_command_runs_on_its_axis
(* A homing command keeps the axis of its Execute, and a homing block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while a command that it started still runs on its first
   axis; the refusal releases that command, which runs on there (docs/PLCOPEN_DECISIONS.md,
   2026-12-07, G476c). CODESYS SoftMotion reports SMC_AXIS_REF_CHANGED_DURING_OPERATION: "AXIS_REF
   variable has been exchanged while the module was active."
   Step's first step (mcOn, SetPosition 10) waits for its switch on AxisA. Step's Axis input then
   changes to AxisB, whose reference signal is on, and a new Execute (mcOn, SetPosition 20) comes:
   Step refuses it with Error 16#0106, neither Busy nor Active, and AxisB gets no command. The first
   step runs on without feedback and watches AxisA's reference signal, not AxisB's: AxisA stays in
   Homing at 0 until its own signal comes on, and the step then ends at 10 there. A new Execute on
   AxisB is then taken and ends with Done at 20 on AxisB.
   Catches a block that takes a command on a second axis while its first still runs (its commands
   could then outnumber the three that it keeps, and one would hold its axis for ever), a released
   step that watches the signal of the block's new axis (it would end at once at 10), a refusal that
   stops the first step, and a block that stays refused after that step has ended. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    SignalsA : TRUST_HOME_TestSignalSeed;
    SignalsB : TRUST_HOME_TestSignalSeed;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    StatusA : MC_ReadStatus;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

AxisA.AxisId := UDINT#424;
AxisA.InternalIndex := UINT#31;
AxisB.AxisId := UDINT#524;
AxisB.InternalIndex := UINT#20;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
SignalsA(Axis := AxisA, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
SignalsB(Axis := AxisB, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := AxisA, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := AxisA, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
SignalsB(Axis := AxisB, ApplyReferenceSignal := TRUE, ReferenceSignalActive := TRUE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := FALSE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := FALSE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := AxisB, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Error);
ASSERT_EQUAL(WORD#16#0106, Step.ErrorID);
ASSERT_FALSE(Step.Busy);
ASSERT_FALSE(Step.Active);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#0.0);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Homing);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
Step(Axis := AxisB, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Error);
ASSERT_FALSE(Step.Busy);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Homing);
SignalsA(Axis := AxisA, ApplyReferenceSignal := TRUE, ReferenceSignalActive := TRUE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := FALSE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := FALSE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := AxisB, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Step.Done);
ASSERT_FALSE(Step.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#10.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
ASSERT_EQUAL(UINT#0, QueueA.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, QueueA.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, QueueA.Aborted2CommandID);
Step(Axis := AxisB, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
ASSERT_FALSE(Step.Error);
Step(Axis := AxisB, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Done);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#20.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
ASSERT_EQUAL(UINT#0, QueueB.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, QueueB.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, QueueB.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_homing_a_command_runs_on_the_axis_of_its_execute_after_the_axis_input_changes
(* A homing command keeps the axis of its Execute (docs/PLCOPEN_DECISIONS.md, 2026-12-07, G476c): its
   block starts, runs and reports it there also when the block's Axis input changes while it runs.
   Step's first step (mcOn, SetPosition 10) waits for its switch on AxisA, and its second (mcOn,
   SetPosition 20, buffered) waits behind it, which releases the first. Step's Axis input then
   changes to AxisB while Execute stays TRUE, and AxisA's reference signal comes on: at that call the
   first step ends at 10 on AxisA without feedback, and the second waits in AxisA's buffer, Busy and
   not Active. At the next call the block starts it on AxisA, where it meets mcOn and ends with Done
   at 20. AxisB never moves.
   Catches a block that starts buffered commands only on the axis of its call (the second step would
   wait in AxisA's buffer for ever, Busy), and one that watches the reference signal of that axis
   (AxisB's is off, so the first step would never end). *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    SignalsA : TRUST_HOME_TestSignalSeed;
    SignalsB : TRUST_HOME_TestSignalSeed;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    Reference : MC_REF_SIGNAL_REF;
    Step : MC_StepAbsoluteSwitch;
END_VAR

AxisA.AxisId := UDINT#425;
AxisA.InternalIndex := UINT#21;
AxisB.AxisId := UDINT#525;
AxisB.InternalIndex := UINT#22;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyGrouped := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := FALSE, ApplyActuals := FALSE, ApplyAxisInfo := FALSE, ApplyMotionFlags := FALSE);
SignalsA(Axis := AxisA, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
SignalsB(Axis := AxisB, ApplyReferenceSignal := TRUE, ReferenceSignalActive := FALSE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := TRUE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := TRUE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Reference.Signal := FALSE;
Step(Axis := AxisA, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Active);
Step(Axis := AxisA, Execute := FALSE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#10.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Step.Busy);
Step(Axis := AxisA, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
SignalsA(Axis := AxisA, ApplyReferenceSignal := TRUE, ReferenceSignalActive := TRUE, ReferenceSignalPosition := REAL#0.0, ReferenceSignalCode := UINT#0, ApplyAbsoluteEncoder := FALSE, AbsoluteEncoderPosition := REAL#0.0, ApplyDistanceCoded := FALSE, DistanceCodedReady := FALSE, DistanceCodedPosition := REAL#0.0);
Step(Axis := AxisB, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#10.0);
ASSERT_TRUE(Step.Busy);
ASSERT_FALSE(Step.Active);
ASSERT_FALSE(Step.Done);
Step(Axis := AxisB, Execute := TRUE, Direction := MC_HOME_DIRECTION#mcPositiveDirection, SwitchMode := MC_SWITCH_MODE#mcOn, ReferenceSignal := Reference, Velocity := REAL#2.0, SetPosition := REAL#20.0, TorqueLimit := REAL#0.0, TimeLimit := TIME#0ms, DistanceLimit := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Step.Done);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#20.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
ASSERT_EQUAL(UINT#0, QueueA.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, QueueA.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, QueueA.Aborted2CommandID);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
END_TEST_PROGRAM
