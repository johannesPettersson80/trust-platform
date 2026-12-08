TEST_PROGRAM plcopen_motion_single_axis_axis_ref_fields_resolve
VAR
    Axis : AXIS_REF;
END_VAR

Axis.AxisId := UDINT#7;
Axis.InternalIndex := UINT#3;

ASSERT_EQUAL(UDINT#7, Axis.AxisId);
ASSERT_EQUAL(UINT#3, Axis.InternalIndex);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_buffer_mode_literals_resolve
VAR
    BufferModeAborting : MC_BUFFER_MODE;
    BufferModeBuffered : MC_BUFFER_MODE;
    BufferModeBlendingLow : MC_BUFFER_MODE;
    BufferModeBlendingPrevious : MC_BUFFER_MODE;
    BufferModeBlendingNext : MC_BUFFER_MODE;
    BufferModeBlendingHigh : MC_BUFFER_MODE;
END_VAR

BufferModeAborting := MC_BUFFER_MODE#mcAborting;
BufferModeBuffered := MC_BUFFER_MODE#mcBuffered;
BufferModeBlendingLow := MC_BUFFER_MODE#mcBlendingLow;
BufferModeBlendingPrevious := MC_BUFFER_MODE#mcBlendingPrevious;
BufferModeBlendingNext := MC_BUFFER_MODE#mcBlendingNext;
BufferModeBlendingHigh := MC_BUFFER_MODE#mcBlendingHigh;

ASSERT_TRUE(BufferModeAborting = MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(BufferModeBuffered = MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(BufferModeBlendingLow = MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(BufferModeBlendingPrevious = MC_BUFFER_MODE#mcBlendingPrevious);
ASSERT_TRUE(BufferModeBlendingNext = MC_BUFFER_MODE#mcBlendingNext);
ASSERT_TRUE(BufferModeBlendingHigh = MC_BUFFER_MODE#mcBlendingHigh);
ASSERT_TRUE(BufferModeAborting <> BufferModeBuffered);
ASSERT_TRUE(BufferModeBlendingLow <> BufferModeBlendingHigh);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_direction_literals_resolve
VAR
    DirectionPositive : MC_DIRECTION;
    DirectionShortest : MC_DIRECTION;
    DirectionNegative : MC_DIRECTION;
    DirectionCurrent : MC_DIRECTION;
END_VAR

DirectionPositive := MC_DIRECTION#mcPositiveDirection;
DirectionShortest := MC_DIRECTION#mcShortestWay;
DirectionNegative := MC_DIRECTION#mcNegativeDirection;
DirectionCurrent := MC_DIRECTION#mcCurrentDirection;

ASSERT_TRUE(DirectionPositive = MC_DIRECTION#mcPositiveDirection);
ASSERT_TRUE(DirectionShortest = MC_DIRECTION#mcShortestWay);
ASSERT_TRUE(DirectionNegative = MC_DIRECTION#mcNegativeDirection);
ASSERT_TRUE(DirectionCurrent = MC_DIRECTION#mcCurrentDirection);
ASSERT_TRUE(DirectionPositive <> DirectionNegative);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_execution_mode_literals_resolve
VAR
    ExecutionModeImmediate : MC_EXECUTION_MODE;
    ExecutionModeDelayed : MC_EXECUTION_MODE;
    ExecutionModeQueued : MC_EXECUTION_MODE;
END_VAR

ExecutionModeImmediate := MC_EXECUTION_MODE#mcImmediately;
ExecutionModeDelayed := MC_EXECUTION_MODE#mcDelayed;
ExecutionModeQueued := MC_EXECUTION_MODE#mcQueued;

ASSERT_TRUE(ExecutionModeImmediate = MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(ExecutionModeDelayed = MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(ExecutionModeQueued = MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(ExecutionModeImmediate <> ExecutionModeQueued);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_source_literals_resolve
VAR
    SourceCommanded : MC_SOURCE;
    SourceSet : MC_SOURCE;
    SourceActual : MC_SOURCE;
END_VAR

SourceCommanded := MC_SOURCE#mcCommandedValue;
SourceSet := MC_SOURCE#mcSetValue;
SourceActual := MC_SOURCE#mcActualValue;

ASSERT_TRUE(SourceCommanded = MC_SOURCE#mcCommandedValue);
ASSERT_TRUE(SourceSet = MC_SOURCE#mcSetValue);
ASSERT_TRUE(SourceActual = MC_SOURCE#mcActualValue);
ASSERT_TRUE(SourceCommanded <> SourceActual);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_axis_status_literals_resolve
VAR
    AxisStatusErrorStop : MC_AXIS_STATUS;
    AxisStatusDisabled : MC_AXIS_STATUS;
    AxisStatusStandstill : MC_AXIS_STATUS;
    AxisStatusHoming : MC_AXIS_STATUS;
    AxisStatusStopping : MC_AXIS_STATUS;
    AxisStatusDiscreteMotion : MC_AXIS_STATUS;
    AxisStatusContinuousMotion : MC_AXIS_STATUS;
    AxisStatusSynchronizedMotion : MC_AXIS_STATUS;
END_VAR

AxisStatusErrorStop := MC_AXIS_STATUS#mcErrorStop;
AxisStatusDisabled := MC_AXIS_STATUS#mcDisabled;
AxisStatusStandstill := MC_AXIS_STATUS#mcStandstill;
AxisStatusHoming := MC_AXIS_STATUS#mcHoming;
AxisStatusStopping := MC_AXIS_STATUS#mcStopping;
AxisStatusDiscreteMotion := MC_AXIS_STATUS#mcDiscreteMotion;
AxisStatusContinuousMotion := MC_AXIS_STATUS#mcContinuousMotion;
AxisStatusSynchronizedMotion := MC_AXIS_STATUS#mcSynchronizedMotion;

ASSERT_TRUE(AxisStatusErrorStop = MC_AXIS_STATUS#mcErrorStop);
ASSERT_TRUE(AxisStatusDisabled = MC_AXIS_STATUS#mcDisabled);
ASSERT_TRUE(AxisStatusStandstill = MC_AXIS_STATUS#mcStandstill);
ASSERT_TRUE(AxisStatusHoming = MC_AXIS_STATUS#mcHoming);
ASSERT_TRUE(AxisStatusStopping = MC_AXIS_STATUS#mcStopping);
ASSERT_TRUE(AxisStatusDiscreteMotion = MC_AXIS_STATUS#mcDiscreteMotion);
ASSERT_TRUE(AxisStatusContinuousMotion = MC_AXIS_STATUS#mcContinuousMotion);
ASSERT_TRUE(AxisStatusSynchronizedMotion = MC_AXIS_STATUS#mcSynchronizedMotion);
ASSERT_TRUE(AxisStatusStandstill <> AxisStatusHoming);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_core_command_fbs_resolve
VAR
    Axis : AXIS_REF;
    Power : MC_Power;
    Home : MC_Home;
    Stop : MC_Stop;
    Halt : MC_Halt;
    Reset : MC_Reset;
END_VAR

Axis.AxisId := UDINT#1;
Axis.InternalIndex := UINT#1;
Power(Axis := Axis, Enable := FALSE);
Home(Axis := Axis, Execute := FALSE, Position := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
Halt(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Reset(Axis := Axis, Execute := FALSE);

ASSERT_FALSE(Power.Status);
ASSERT_FALSE(Power.Valid);
ASSERT_FALSE(Home.Done);
ASSERT_FALSE(Home.Active);
ASSERT_FALSE(Stop.Done);
ASSERT_FALSE(Stop.CommandAborted);
ASSERT_FALSE(Halt.Done);
ASSERT_FALSE(Halt.Active);
ASSERT_FALSE(Reset.Done);
ASSERT_TRUE(Power.ErrorID = WORD#16#0000);
ASSERT_TRUE(Home.ErrorID = WORD#16#0000);
ASSERT_TRUE(Stop.ErrorID = WORD#16#0000);
ASSERT_TRUE(Halt.ErrorID = WORD#16#0000);
ASSERT_TRUE(Reset.ErrorID = WORD#16#0000);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_motion_fbs_resolve
VAR
    Axis : AXIS_REF;
    MoveAbsolute : MC_MoveAbsolute;
    MoveRelative : MC_MoveRelative;
    MoveAdditive : MC_MoveAdditive;
    MoveVelocity : MC_MoveVelocity;
    MoveContinuousAbsolute : MC_MoveContinuousAbsolute;
    MoveContinuousRelative : MC_MoveContinuousRelative;
END_VAR

Axis.AxisId := UDINT#2;
Axis.InternalIndex := UINT#2;
MoveAbsolute(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#100.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveRelative(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Distance := REAL#25.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
MoveAdditive(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Distance := REAL#10.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
MoveVelocity(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveContinuousAbsolute(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#100.0,
    EndVelocity := REAL#5.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveContinuousRelative(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Distance := REAL#20.0,
    EndVelocity := REAL#5.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);

ASSERT_FALSE(MoveAbsolute.Done);
ASSERT_FALSE(MoveRelative.Done);
ASSERT_FALSE(MoveAdditive.Done);
ASSERT_FALSE(MoveVelocity.InVelocity);
ASSERT_FALSE(MoveContinuousAbsolute.InEndVelocity);
ASSERT_FALSE(MoveContinuousRelative.InEndVelocity);
ASSERT_TRUE(MoveAbsolute.ErrorID = WORD#16#0000);
ASSERT_TRUE(MoveRelative.ErrorID = WORD#16#0000);
ASSERT_TRUE(MoveAdditive.ErrorID = WORD#16#0000);
ASSERT_TRUE(MoveVelocity.ErrorID = WORD#16#0000);
ASSERT_TRUE(MoveContinuousAbsolute.ErrorID = WORD#16#0000);
ASSERT_TRUE(MoveContinuousRelative.ErrorID = WORD#16#0000);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_administrative_readback_fbs_resolve
VAR
    Axis : AXIS_REF;
    SetPosition : MC_SetPosition;
    SetOverride : MC_SetOverride;
    ReadActualPosition : MC_ReadActualPosition;
    ReadActualVelocity : MC_ReadActualVelocity;
    ReadActualTorque : MC_ReadActualTorque;
    ReadStatus : MC_ReadStatus;
    ReadMotionState : MC_ReadMotionState;
    ReadAxisInfo : MC_ReadAxisInfo;
    ReadAxisError : MC_ReadAxisError;
END_VAR

Axis.AxisId := UDINT#3;
Axis.InternalIndex := UINT#3;
SetPosition(
    Axis := Axis,
    Execute := FALSE,
    Position := REAL#0.0,
    Relative := FALSE,
    ExecutionMode := MC_EXECUTION_MODE#mcImmediately
);
SetOverride(
    Axis := Axis,
    Enable := FALSE,
    VelFactor := REAL#1.0,
    AccFactor := REAL#1.0,
    JerkFactor := REAL#1.0
);
ReadActualPosition(Axis := Axis, Enable := FALSE);
ReadActualVelocity(Axis := Axis, Enable := FALSE);
ReadActualTorque(Axis := Axis, Enable := FALSE);
ReadStatus(Axis := Axis, Enable := FALSE);
ReadMotionState(Axis := Axis, Enable := FALSE, Source := MC_SOURCE#mcActualValue);
ReadAxisInfo(Axis := Axis, Enable := FALSE);
ReadAxisError(Axis := Axis, Enable := FALSE);

ASSERT_FALSE(SetPosition.Done);
ASSERT_FALSE(SetOverride.Enabled);
ASSERT_FALSE(ReadActualPosition.Valid);
ASSERT_FALSE(ReadActualVelocity.Valid);
ASSERT_FALSE(ReadActualTorque.Valid);
ASSERT_FALSE(ReadStatus.Valid);
ASSERT_FALSE(ReadMotionState.Valid);
ASSERT_FALSE(ReadAxisInfo.Valid);
ASSERT_FALSE(ReadAxisError.Valid);
ASSERT_TRUE(ReadActualPosition.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadActualVelocity.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadActualTorque.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadStatus.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadMotionState.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadAxisInfo.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadAxisError.AxisErrorID = WORD#16#0000);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_parameter_fbs_resolve
VAR
    Axis : AXIS_REF;
    Constants : MC_Constants;
    ReadParameter : MC_ReadParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
    WriteParameter : MC_WriteParameter;
    WriteBoolParameter : MC_WriteBoolParameter;
END_VAR

Axis.AxisId := UDINT#4;
Axis.InternalIndex := UINT#4;
Constants();
ReadParameter(Axis := Axis, Enable := FALSE, ParameterNumber := Constants.PN_CommandedPosition);
ReadBoolParameter(Axis := Axis, Enable := FALSE, ParameterNumber := Constants.PN_EnableLimitPos);
WriteParameter(
    Axis := Axis,
    Execute := FALSE,
    ParameterNumber := Constants.PN_MaxVelocityAppl,
    Value := REAL#12.5,
    ExecutionMode := MC_EXECUTION_MODE#mcQueued
);
WriteBoolParameter(
    Axis := Axis,
    Execute := FALSE,
    ParameterNumber := Constants.PN_EnableLimitPos,
    Value := FALSE,
    ExecutionMode := MC_EXECUTION_MODE#mcImmediately
);

ASSERT_FALSE(ReadParameter.Valid);
ASSERT_FALSE(ReadBoolParameter.Valid);
ASSERT_FALSE(WriteParameter.Done);
ASSERT_FALSE(WriteBoolParameter.Done);
ASSERT_TRUE(ReadParameter.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadBoolParameter.ErrorID = WORD#16#0000);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0000);
ASSERT_TRUE(WriteBoolParameter.ErrorID = WORD#16#0000);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_parameter_number_constants_resolve
VAR
    Constants : MC_Constants;
END_VAR

Constants();
ASSERT_EQUAL(INT#1, Constants.PN_CommandedPosition);
ASSERT_EQUAL(INT#2, Constants.PN_SWLimitPos);
ASSERT_EQUAL(INT#3, Constants.PN_SWLimitNeg);
ASSERT_EQUAL(INT#4, Constants.PN_EnableLimitPos);
ASSERT_EQUAL(INT#5, Constants.PN_EnableLimitNeg);
ASSERT_EQUAL(INT#6, Constants.PN_EnablePosLagMonitoring);
ASSERT_EQUAL(INT#7, Constants.PN_MaxPositionLag);
ASSERT_EQUAL(INT#8, Constants.PN_MaxVelocitySystem);
ASSERT_EQUAL(INT#9, Constants.PN_MaxVelocityAppl);
ASSERT_EQUAL(INT#10, Constants.PN_ActualVelocity);
ASSERT_EQUAL(INT#11, Constants.PN_CommandedVelocity);
ASSERT_EQUAL(INT#12, Constants.PN_MaxAccelerationSystem);
ASSERT_EQUAL(INT#13, Constants.PN_MaxAccelerationAppl);
ASSERT_EQUAL(INT#14, Constants.PN_MaxDecelerationSystem);
ASSERT_EQUAL(INT#15, Constants.PN_MaxDecelerationAppl);
ASSERT_EQUAL(INT#16, Constants.PN_MaxJerkSystem);
ASSERT_EQUAL(INT#17, Constants.PN_MaxJerkAppl);
ASSERT_EQUAL(INT#1000, Constants.PN_TRUST_VendorBool0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_error_constants_resolve
VAR
    Constants : MC_Constants;
    ErrorCodes : ARRAY[1..14] OF WORD;
    I : INT;
    J : INT;
END_VAR

Constants();
ASSERT_EQUAL(WORD#16#0000, Constants.mcERR_None);
ASSERT_EQUAL(WORD#16#0001, Constants.mcERR_InvalidParameter);
ASSERT_EQUAL(WORD#16#0100, Constants.mcERR_InvalidState);
ASSERT_EQUAL(WORD#16#0101, Constants.mcERR_AxisGrouped);
ASSERT_EQUAL(WORD#16#0102, Constants.mcERR_GroupDisabled);
ASSERT_EQUAL(WORD#16#0103, Constants.mcERR_GroupNotReady);
ASSERT_EQUAL(WORD#16#0104, Constants.mcERR_NotHomed);
ASSERT_EQUAL(WORD#16#0105, Constants.mcERR_NotPowered);
ASSERT_EQUAL(WORD#16#0106, Constants.mcERR_AxisChanged);
ASSERT_EQUAL(WORD#16#0200, Constants.mcERR_BackendFault);
ASSERT_EQUAL(WORD#16#0300, Constants.mcERR_KinematicNoSolution);
ASSERT_EQUAL(WORD#16#0301, Constants.mcERR_KinematicSingularity);
ASSERT_EQUAL(WORD#16#0400, Constants.mcERR_QueueFull);
ASSERT_EQUAL(WORD#16#0500, Constants.mcERR_NotSupported);

ErrorCodes[1] := Constants.mcERR_None;
ErrorCodes[2] := Constants.mcERR_InvalidParameter;
ErrorCodes[3] := Constants.mcERR_InvalidState;
ErrorCodes[4] := Constants.mcERR_AxisGrouped;
ErrorCodes[5] := Constants.mcERR_GroupDisabled;
ErrorCodes[6] := Constants.mcERR_GroupNotReady;
ErrorCodes[7] := Constants.mcERR_NotHomed;
ErrorCodes[8] := Constants.mcERR_NotPowered;
ErrorCodes[9] := Constants.mcERR_BackendFault;
ErrorCodes[10] := Constants.mcERR_KinematicNoSolution;
ErrorCodes[11] := Constants.mcERR_KinematicSingularity;
ErrorCodes[12] := Constants.mcERR_QueueFull;
ErrorCodes[13] := Constants.mcERR_NotSupported;
ErrorCodes[14] := Constants.mcERR_AxisChanged;

FOR I := 1 TO 14 DO
    FOR J := I + 1 TO 14 DO
        ASSERT_TRUE(ErrorCodes[I] <> ErrorCodes[J]);
    END_FOR
END_FOR
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_mc_power_status_tracks_stage_not_enable
(* PLCopen Part 1 §3.1: MC_Power controls the power stage (On or Off), and Status is the stage's
   effective state; §2.1: Enable FALSE takes the axis to Disabled. The virtual axis is its own drive,
   so its stage follows Enable at once, both ways, when the axis is ready for power; an axis that is
   not ready keeps its stage off with Enable TRUE. Catches a stage that never goes off, with Status
   TRUE and the axis kept out of Disabled after Enable FALSE (G348), and a Status that follows
   Enable rather than the stage. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#101;
Axis.InternalIndex := UINT#5;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Power.Valid);
ASSERT_TRUE(Power.Status);
ASSERT_FALSE(Power.Error);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
Power(Axis := Axis, Enable := FALSE);
ASSERT_FALSE(Power.Valid);
ASSERT_FALSE(Power.Status);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
Power(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Power.Status);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
Power(Axis := Axis, Enable := FALSE);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisInfo := TRUE, CommunicationReady := TRUE, ReadyForPowerOn := FALSE);
Power(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Power.Valid);
ASSERT_FALSE(Power.Status);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_power_off_aborts_the_moving_axis
(* PLCopen Part 1 §2.1: Enable FALSE in any state except ErrorStop takes the axis to Disabled, and
   any on-going motion command is aborted (CommandAborted). Catches an axis that keeps moving, or
   keeps its command, after its power went off. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Move : MC_MoveVelocity;
    ReadStatus : MC_ReadStatus;
    ReadVelocity : MC_ReadActualVelocity;
    ReadMotion : MC_ReadMotionState;
    ReadParameter : MC_ReadParameter;
    Constants : MC_Constants;
    Probe : TRUST_MOTION_TestAxisQueueProbe;
END_VAR

Constants();
Axis.AxisId := UDINT#1201;
Axis.InternalIndex := UINT#6;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ContinuousMotion);
ReadMotion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_TRUE(ReadMotion.ConstantVelocity);
ASSERT_TRUE(ReadMotion.DirectionPositive);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedVelocity);
ASSERT_TRUE(ReadParameter.Value = REAL#10.0);
Power(Axis := Axis, Enable := FALSE);
ASSERT_FALSE(Power.Status);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.CommandAborted);
ASSERT_FALSE(Move.Busy);
ASSERT_FALSE(Move.Active);
ASSERT_FALSE(Move.Error);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
ReadVelocity(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadVelocity.Velocity = REAL#0.0);
ReadMotion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_FALSE(ReadMotion.ConstantVelocity);
ASSERT_FALSE(ReadMotion.Accelerating);
ASSERT_FALSE(ReadMotion.Decelerating);
ASSERT_FALSE(ReadMotion.DirectionPositive);
ReadMotion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcCommandedValue);
ASSERT_FALSE(ReadMotion.DirectionPositive);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedVelocity);
ASSERT_TRUE(ReadParameter.Value = REAL#0.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ActiveCommandID = UINT#0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_power_off_aborts_the_queued_commands
(* PLCopen Part 1 §2.1: any on-going motion command is aborted when the power goes off, the active
   move and the move buffered behind it alike, and a later power on starts neither. Catches a queued
   move that stays Busy, or that the next power on would still start. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    MoveActive : MC_MoveAbsolute;
    MoveQueued : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
    Probe : TRUST_MOTION_TestAxisQueueProbe;
END_VAR

Axis.AxisId := UDINT#1202;
Axis.InternalIndex := UINT#7;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
MoveActive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveActive.Active);
ASSERT_TRUE(MoveQueued.Busy);
ASSERT_FALSE(MoveQueued.Active);
Power(Axis := Axis, Enable := FALSE);
MoveActive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveActive.CommandAborted);
ASSERT_FALSE(MoveActive.Busy);
ASSERT_TRUE(MoveQueued.CommandAborted);
ASSERT_FALSE(MoveQueued.Busy);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ActiveCommandID = UINT#0);
ASSERT_TRUE(Probe.QueueDepth = UINT#0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
Power(Axis := Axis, Enable := TRUE);
MoveActive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(MoveActive.Busy);
ASSERT_FALSE(MoveQueued.Busy);
ASSERT_FALSE(MoveQueued.Active);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ActiveCommandID = UINT#0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_power_off_in_errorstop_keeps_errorstop
(* PLCopen Part 1 §2.1: in ErrorStop the power can be changed with MC_Power, and the state remains
   ErrorStop while the error is pending; Figure 2 Note 3: MC_Reset with the power off then takes the
   axis to Disabled. Catches a power off that leaves ErrorStop, and a reset that brings a powered-off
   axis to Standstill. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Move : MC_MoveAbsolute;
    Reset : MC_Reset;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1203;
Axis.InternalIndex := UINT#8;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Error);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Power(Axis := Axis, Enable := FALSE);
ASSERT_FALSE(Power.Status);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
ASSERT_FALSE(ReadStatus.Disabled);
Reset(Axis := Axis, Execute := TRUE);
ASSERT_TRUE(Reset.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_power_off_with_a_pending_axis_error_enters_errorstop
(* PLCopen Part 1 Figure 2 Notes 1 and 2: Enable FALSE takes the axis to Disabled only when there is no
   error in the axis; an error in the axis takes it to ErrorStop from any state. An axis error that
   the active move has not reported yet, when the power goes off, takes the axis to ErrorStop, the
   move ends with Error and that error, and MC_Reset with the power off then takes the axis to
   Disabled. Catches a power off that hides a pending axis error behind Disabled and CommandAborted,
   where MC_Reset could not clear it. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Move : MC_MoveAbsolute;
    Reset : MC_Reset;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1207;
Axis.InternalIndex := UINT#12;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Power(Axis := Axis, Enable := FALSE);
ASSERT_FALSE(Power.Status);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Error);
ASSERT_EQUAL(WORD#16#0200, Move.ErrorID);
ASSERT_FALSE(Move.CommandAborted);
ASSERT_FALSE(Move.Busy);
Reset(Axis := Axis, Execute := TRUE);
ASSERT_TRUE(Reset.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_stop_on_an_unpowered_axis_leaves_it_disabled
(* PLCopen Part 1 §2.1: Disabled is the state of an axis with its power off, and MC_Power with Enable
   TRUE takes it from Disabled to Standstill. MC_Stop pressed and released on an axis whose power is
   off leaves it Disabled, so that a later power on brings it to Standstill. Catches an MC_Stop that
   strands an unpowered axis in Stopping, which no power on leaves. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Stop : MC_Stop;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1208;
Axis.InternalIndex := UINT#13;
Seed(Axis := Axis, ResetDefaults := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
Power(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Power.Status);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_stop_does_not_hold_a_powered_off_axis
(* PLCopen Part 1 §2.1: Enable FALSE takes the axis to Disabled from any state except ErrorStop,
   Stopping included, and §3.3 lets only a power off abort MC_Stop. MC_Stop held or released after
   that leaves the axis Disabled. Catches an MC_Stop that puts a powered-off axis back in Stopping
   while Execute is held, or in Standstill when it is released. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Stop : MC_Stop;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1204;
Axis.InternalIndex := UINT#9;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
Power(Axis := Axis, Enable := FALSE);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_motion_commands_are_refused_while_disabled
(* PLCopen Part 1 §2.1: in Disabled "the movement of the axis is not influenced by the FBs". Each of
   the nine motion blocks issued on a Disabled axis, before the power ever came on and again after
   it went off, ends in Error with mcERR_NotPowered (16#0105) and neither Busy, Active, Done nor
   CommandAborted, and leaves the axis where it is and Disabled; with the power on, a move is
   accepted (the fixture's other tests use every block on a powered axis). Catches a motion block
   that moves an unpowered axis or takes it out of Disabled (G348b). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Home : MC_Home;
    Stop : MC_Stop;
    Halt : MC_Halt;
    MoveAbsolute : MC_MoveAbsolute;
    MoveRelative : MC_MoveRelative;
    MoveAdditive : MC_MoveAdditive;
    MoveVelocity : MC_MoveVelocity;
    MoveContinuousAbsolute : MC_MoveContinuousAbsolute;
    MoveContinuousRelative : MC_MoveContinuousRelative;
    ReadStatus : MC_ReadStatus;
    ReadPosition : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1205;
Axis.InternalIndex := UINT#10;
Seed(Axis := Axis, ResetDefaults := TRUE);
Home(Axis := Axis, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0105, Home.ErrorID);
ASSERT_FALSE(Home.Busy);
ASSERT_FALSE(Home.Done);
ASSERT_FALSE(Home.Active);
ASSERT_FALSE(Home.CommandAborted);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Error);
ASSERT_EQUAL(WORD#16#0105, Stop.ErrorID);
ASSERT_FALSE(Stop.Busy);
ASSERT_FALSE(Stop.Done);
ASSERT_FALSE(Stop.CommandAborted);
Halt(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Halt.Error);
ASSERT_EQUAL(WORD#16#0105, Halt.ErrorID);
ASSERT_FALSE(Halt.Busy);
ASSERT_FALSE(Halt.Done);
ASSERT_FALSE(Halt.Active);
ASSERT_FALSE(Halt.CommandAborted);
MoveAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolute.Error);
ASSERT_EQUAL(WORD#16#0105, MoveAbsolute.ErrorID);
ASSERT_FALSE(MoveAbsolute.Busy);
ASSERT_FALSE(MoveAbsolute.Done);
ASSERT_FALSE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.CommandAborted);
MoveRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveRelative.Error);
ASSERT_EQUAL(WORD#16#0105, MoveRelative.ErrorID);
ASSERT_FALSE(MoveRelative.Busy);
ASSERT_FALSE(MoveRelative.Done);
ASSERT_FALSE(MoveRelative.Active);
ASSERT_FALSE(MoveRelative.CommandAborted);
MoveAdditive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAdditive.Error);
ASSERT_EQUAL(WORD#16#0105, MoveAdditive.ErrorID);
ASSERT_FALSE(MoveAdditive.Busy);
ASSERT_FALSE(MoveAdditive.Done);
ASSERT_FALSE(MoveAdditive.Active);
ASSERT_FALSE(MoveAdditive.CommandAborted);
MoveVelocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocity.Error);
ASSERT_EQUAL(WORD#16#0105, MoveVelocity.ErrorID);
ASSERT_FALSE(MoveVelocity.Busy);
ASSERT_FALSE(MoveVelocity.InVelocity);
ASSERT_FALSE(MoveVelocity.Active);
ASSERT_FALSE(MoveVelocity.CommandAborted);
MoveContinuousAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousAbsolute.Error);
ASSERT_EQUAL(WORD#16#0105, MoveContinuousAbsolute.ErrorID);
ASSERT_FALSE(MoveContinuousAbsolute.Busy);
ASSERT_FALSE(MoveContinuousAbsolute.InEndVelocity);
ASSERT_FALSE(MoveContinuousAbsolute.Active);
ASSERT_FALSE(MoveContinuousAbsolute.CommandAborted);
MoveContinuousRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousRelative.Error);
ASSERT_EQUAL(WORD#16#0105, MoveContinuousRelative.ErrorID);
ASSERT_FALSE(MoveContinuousRelative.Busy);
ASSERT_FALSE(MoveContinuousRelative.InEndVelocity);
ASSERT_FALSE(MoveContinuousRelative.Active);
ASSERT_FALSE(MoveContinuousRelative.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#0.0);
Home(Axis := Axis, Execute := FALSE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
Halt(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveAbsolute(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveRelative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveAdditive(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveVelocity(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveContinuousAbsolute(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveContinuousRelative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Power(Axis := Axis, Enable := TRUE);
MoveAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(MoveAbsolute.Error);
ASSERT_TRUE(MoveAbsolute.Busy);
MoveAbsolute(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Power(Axis := Axis, Enable := FALSE);
Home(Axis := Axis, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0105, Home.ErrorID);
ASSERT_FALSE(Home.Busy);
ASSERT_FALSE(Home.Done);
ASSERT_FALSE(Home.Active);
ASSERT_FALSE(Home.CommandAborted);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Error);
ASSERT_EQUAL(WORD#16#0105, Stop.ErrorID);
ASSERT_FALSE(Stop.Busy);
ASSERT_FALSE(Stop.Done);
ASSERT_FALSE(Stop.CommandAborted);
Halt(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Halt.Error);
ASSERT_EQUAL(WORD#16#0105, Halt.ErrorID);
ASSERT_FALSE(Halt.Busy);
ASSERT_FALSE(Halt.Done);
ASSERT_FALSE(Halt.Active);
ASSERT_FALSE(Halt.CommandAborted);
MoveAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolute.Error);
ASSERT_EQUAL(WORD#16#0105, MoveAbsolute.ErrorID);
ASSERT_FALSE(MoveAbsolute.Busy);
ASSERT_FALSE(MoveAbsolute.Done);
ASSERT_FALSE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.CommandAborted);
MoveRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveRelative.Error);
ASSERT_EQUAL(WORD#16#0105, MoveRelative.ErrorID);
ASSERT_FALSE(MoveRelative.Busy);
ASSERT_FALSE(MoveRelative.Done);
ASSERT_FALSE(MoveRelative.Active);
ASSERT_FALSE(MoveRelative.CommandAborted);
MoveAdditive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAdditive.Error);
ASSERT_EQUAL(WORD#16#0105, MoveAdditive.ErrorID);
ASSERT_FALSE(MoveAdditive.Busy);
ASSERT_FALSE(MoveAdditive.Done);
ASSERT_FALSE(MoveAdditive.Active);
ASSERT_FALSE(MoveAdditive.CommandAborted);
MoveVelocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocity.Error);
ASSERT_EQUAL(WORD#16#0105, MoveVelocity.ErrorID);
ASSERT_FALSE(MoveVelocity.Busy);
ASSERT_FALSE(MoveVelocity.InVelocity);
ASSERT_FALSE(MoveVelocity.Active);
ASSERT_FALSE(MoveVelocity.CommandAborted);
MoveContinuousAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousAbsolute.Error);
ASSERT_EQUAL(WORD#16#0105, MoveContinuousAbsolute.ErrorID);
ASSERT_FALSE(MoveContinuousAbsolute.Busy);
ASSERT_FALSE(MoveContinuousAbsolute.InEndVelocity);
ASSERT_FALSE(MoveContinuousAbsolute.Active);
ASSERT_FALSE(MoveContinuousAbsolute.CommandAborted);
MoveContinuousRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousRelative.Error);
ASSERT_EQUAL(WORD#16#0105, MoveContinuousRelative.ErrorID);
ASSERT_FALSE(MoveContinuousRelative.Busy);
ASSERT_FALSE(MoveContinuousRelative.InEndVelocity);
ASSERT_FALSE(MoveContinuousRelative.Active);
ASSERT_FALSE(MoveContinuousRelative.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_motion_commands_are_refused_in_errorstop
(* PLCopen Part 1 §2.1: in ErrorStop "There is no further motion command accepted until a reset has
   been done". Each motion block issued in ErrorStop ends in Error with mcERR_InvalidState
   (16#0100) and neither Busy, Active, Done nor CommandAborted, and leaves the axis in ErrorStop;
   after MC_Reset, with the power on, a move is accepted. Catches a motion block that moves a
   faulted axis or takes it out of ErrorStop without a reset (G348b). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Faulted : MC_MoveAbsolute;
    Home : MC_Home;
    Stop : MC_Stop;
    Halt : MC_Halt;
    MoveAbsolute : MC_MoveAbsolute;
    MoveRelative : MC_MoveRelative;
    MoveAdditive : MC_MoveAdditive;
    MoveVelocity : MC_MoveVelocity;
    MoveContinuousAbsolute : MC_MoveContinuousAbsolute;
    MoveContinuousRelative : MC_MoveContinuousRelative;
    Reset : MC_Reset;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1206;
Axis.InternalIndex := UINT#11;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Faulted(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Faulted(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Home(Axis := Axis, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Error);
ASSERT_EQUAL(WORD#16#0100, Home.ErrorID);
ASSERT_FALSE(Home.Busy);
ASSERT_FALSE(Home.Done);
ASSERT_FALSE(Home.Active);
ASSERT_FALSE(Home.CommandAborted);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Error);
ASSERT_EQUAL(WORD#16#0100, Stop.ErrorID);
ASSERT_FALSE(Stop.Busy);
ASSERT_FALSE(Stop.Done);
ASSERT_FALSE(Stop.CommandAborted);
Halt(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Halt.Error);
ASSERT_EQUAL(WORD#16#0100, Halt.ErrorID);
ASSERT_FALSE(Halt.Busy);
ASSERT_FALSE(Halt.Done);
ASSERT_FALSE(Halt.Active);
ASSERT_FALSE(Halt.CommandAborted);
MoveAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolute.Error);
ASSERT_EQUAL(WORD#16#0100, MoveAbsolute.ErrorID);
ASSERT_FALSE(MoveAbsolute.Busy);
ASSERT_FALSE(MoveAbsolute.Done);
ASSERT_FALSE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.CommandAborted);
MoveRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveRelative.Error);
ASSERT_EQUAL(WORD#16#0100, MoveRelative.ErrorID);
ASSERT_FALSE(MoveRelative.Busy);
ASSERT_FALSE(MoveRelative.Done);
ASSERT_FALSE(MoveRelative.Active);
ASSERT_FALSE(MoveRelative.CommandAborted);
MoveAdditive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAdditive.Error);
ASSERT_EQUAL(WORD#16#0100, MoveAdditive.ErrorID);
ASSERT_FALSE(MoveAdditive.Busy);
ASSERT_FALSE(MoveAdditive.Done);
ASSERT_FALSE(MoveAdditive.Active);
ASSERT_FALSE(MoveAdditive.CommandAborted);
MoveVelocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocity.Error);
ASSERT_EQUAL(WORD#16#0100, MoveVelocity.ErrorID);
ASSERT_FALSE(MoveVelocity.Busy);
ASSERT_FALSE(MoveVelocity.InVelocity);
ASSERT_FALSE(MoveVelocity.Active);
ASSERT_FALSE(MoveVelocity.CommandAborted);
MoveContinuousAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousAbsolute.Error);
ASSERT_EQUAL(WORD#16#0100, MoveContinuousAbsolute.ErrorID);
ASSERT_FALSE(MoveContinuousAbsolute.Busy);
ASSERT_FALSE(MoveContinuousAbsolute.InEndVelocity);
ASSERT_FALSE(MoveContinuousAbsolute.Active);
ASSERT_FALSE(MoveContinuousAbsolute.CommandAborted);
MoveContinuousRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousRelative.Error);
ASSERT_EQUAL(WORD#16#0100, MoveContinuousRelative.ErrorID);
ASSERT_FALSE(MoveContinuousRelative.Busy);
ASSERT_FALSE(MoveContinuousRelative.InEndVelocity);
ASSERT_FALSE(MoveContinuousRelative.Active);
ASSERT_FALSE(MoveContinuousRelative.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Home(Axis := Axis, Execute := FALSE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
Halt(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveAbsolute(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveRelative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveAdditive(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveVelocity(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveContinuousAbsolute(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveContinuousRelative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
Reset(Axis := Axis, Execute := TRUE);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
MoveAbsolute(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(MoveAbsolute.Error);
ASSERT_TRUE(MoveAbsolute.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_command_forgets_the_previous_one
(* PLCopen Part 1 §2.4.1: a new rising edge of Execute starts a new command, which reports nothing of
   the previous one. A buffered move whose command the power off aborted, and which is not called
   again until its Execute rises on the Disabled axis, is refused with mcERR_NotPowered and stays
   refused on the next scan. Catches a refusal that leaves the previous command's abort behind, so
   that the next scan shows CommandAborted in place of the refusal. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    MoveActive : MC_MoveAbsolute;
    MoveQueued : MC_MoveRelative;
END_VAR

Axis.AxisId := UDINT#1209;
Axis.InternalIndex := UINT#14;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
MoveActive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveQueued.Busy);
ASSERT_FALSE(MoveQueued.Active);
MoveQueued(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Power(Axis := Axis, Enable := FALSE);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveQueued.Error);
ASSERT_EQUAL(WORD#16#0105, MoveQueued.ErrorID);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveQueued.Error);
ASSERT_EQUAL(WORD#16#0105, MoveQueued.ErrorID);
ASSERT_FALSE(MoveQueued.CommandAborted);
ASSERT_FALSE(MoveQueued.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_stop_clears_when_execute_falls
(* PLCopen Part 1 §2.4.1: Done, Error and ErrorID reset with the falling edge of Execute once the block
   is not Busy. MC_Stop refused on a Disabled axis clears its error on the scan its Execute falls, as
   the other blocks do. Catches an MC_Stop whose refusal outlasts its Execute by a scan. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Stop : MC_Stop;
END_VAR

Axis.AxisId := UDINT#1210;
Axis.InternalIndex := UINT#15;
Seed(Axis := Axis, ResetDefaults := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Error);
ASSERT_EQUAL(WORD#16#0105, Stop.ErrorID);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_FALSE(Stop.Error);
ASSERT_EQUAL(WORD#16#0000, Stop.ErrorID);
ASSERT_FALSE(Stop.Done);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_override_zero_stops_the_axis_in_its_state
(* PLCopen Part 1 §3.18: 'The value 0.0 set to the VelFactor stops the axis without bringing it to the
   state Standstill' (Note 5), and 'The Function Block does not influence the state diagram of the
   axis' (Note 7). A factor of 0.0 stops a velocity move at once and leaves the axis in
   ContinuousMotion with its move active, and leaves a Disabled axis Disabled and one in ErrorStop in
   ErrorStop. Catches an override that writes Stopping into a moving, an unpowered or a faulted axis
   (G348e). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Move : MC_MoveVelocity;
    Faulted : MC_MoveAbsolute;
    SpeedOverride : MC_SetOverride;
    ReadStatus : MC_ReadStatus;
    ReadVelocity : MC_ReadActualVelocity;
    ReadMotion : MC_ReadMotionState;
END_VAR

Axis.AxisId := UDINT#1211;
Axis.InternalIndex := UINT#16;
Seed(Axis := Axis, ResetDefaults := TRUE);
SpeedOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#0.0, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ASSERT_TRUE(SpeedOverride.Enabled);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Disabled);
Power(Axis := Axis, Enable := TRUE);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
SpeedOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#0.0, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ContinuousMotion);
ASSERT_FALSE(ReadStatus.Stopping);
ReadVelocity(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadVelocity.Velocity = REAL#0.0);
ReadMotion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_FALSE(ReadMotion.Decelerating);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
ASSERT_FALSE(Move.CommandAborted);
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Faulted(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Faulted(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
SpeedOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#0.0, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_stop_aborts_the_move_and_blocks_motion_until_released
(* PLCopen Part 1 §3.3: MC_Stop 'aborts any ongoing Function Block execution' and takes the axis to
   Stopping; 'While the axis is in state Stopping, no other FB can perform any motion on the same
   axis'; with Done set and Execute FALSE the axis goes to Standstill. A velocity move ends with
   CommandAborted, a move and a halt issued while the stop is held are refused with
   mcERR_InvalidState, another MC_Stop is accepted, the axis stays in Stopping until the last of
   the two is released (Note 2: as long as Execute is high the axis remains in Stopping), and after
   the release a move is accepted again. Catches a stop that leaves the move running, lets another
   block move the axis while stopping, refuses a second stop, or lets the second stop's release end
   the first one's hold (G348c). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Velocity : MC_MoveVelocity;
    Move : MC_MoveAbsolute;
    Halt : MC_Halt;
    Stop : MC_Stop;
    SecondStop : MC_Stop;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1212;
Axis.InternalIndex := UINT#17;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Velocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Velocity.Active);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
Velocity(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Velocity.CommandAborted);
ASSERT_FALSE(Velocity.Busy);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Error);
ASSERT_EQUAL(WORD#16#0100, Move.ErrorID);
ASSERT_FALSE(Move.Busy);
Halt(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Halt.Error);
ASSERT_EQUAL(WORD#16#0100, Halt.ErrorID);
SecondStop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(SecondStop.Done);
ASSERT_FALSE(SecondStop.Error);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
SecondStop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
Move(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(Move.Error);
ASSERT_TRUE(Move.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_stop_leaves_errorstop_to_reset
(* PLCopen Part 1 §2.1: ErrorStop has the highest priority, and the state remains ErrorStop while the
   error is pending, until MC_Reset. An axis that enters ErrorStop while MC_Stop is held stays in
   ErrorStop on the next call of the held stop and when the stop is released; MC_Reset takes it to
   Standstill. Catches a held stop that puts a faulted axis back in Stopping, or a released stop that
   takes it to Standstill without a reset (G348c). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Stop : MC_Stop;
    Reset : MC_Reset;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1213;
Axis.InternalIndex := UINT#18;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcErrorStop, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
ASSERT_FALSE(ReadStatus.Standstill);
Reset(Axis := Axis, Execute := TRUE);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_lost_abort_record_still_ends_the_command
(* The kernel keeps three records of aborted commands for their blocks to read on their next call.
   Three moves, each aborted by the next and never called again, fill them; a power off then aborts
   the active move and the move buffered behind it with no record left (PLCopen Part 1 §2.1: on-going
   commands are aborted). Each of the two ends with CommandAborted when it is called, and neither
   stays Busy. Catches a block that takes a command it finds neither active, queued nor recorded for
   one still waiting in the queue, which would leave it Busy for ever (G348f). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    MoveA : MC_MoveAbsolute;
    MoveB : MC_MoveAbsolute;
    MoveC : MC_MoveAbsolute;
    MoveD : MC_MoveAbsolute;
    Queued : MC_MoveAbsolute;
END_VAR

Axis.AxisId := UDINT#1214;
Axis.InternalIndex := UINT#19;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
MoveA(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveB(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#11.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveC(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#12.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveD(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#13.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveD.Active);
Queued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#14.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Queued.Busy);
ASSERT_FALSE(Queued.Active);
Power(Axis := Axis, Enable := FALSE);
MoveD(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#13.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveD.CommandAborted);
ASSERT_FALSE(MoveD.Busy);
Queued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#14.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Queued.CommandAborted);
ASSERT_FALSE(Queued.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_read_status_and_reset_state_paths
VAR
    AxisStop : AXIS_REF;
    AxisResetOff : AXIS_REF;
    AxisResetOn : AXIS_REF;
    AxisResetNoop : AXIS_REF;
    SeedStop : TRUST_MOTION_TestAxisSeed;
    SeedResetOff : TRUST_MOTION_TestAxisSeed;
    SeedResetOn : TRUST_MOTION_TestAxisSeed;
    SeedResetNoop : TRUST_MOTION_TestAxisSeed;
    Stop : MC_Stop;
    ResetOff : MC_Reset;
    ResetOn : MC_Reset;
    ResetNoop : MC_Reset;
    ReadStatusStop : MC_ReadStatus;
    ReadStatusResetOff : MC_ReadStatus;
    ReadStatusResetOn : MC_ReadStatus;
    ReadStatusResetNoop : MC_ReadStatus;
END_VAR

AxisStop.AxisId := UDINT#102;
AxisStop.InternalIndex := UINT#6;
SeedStop(Axis := AxisStop, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcDiscreteMotion, ApplyPowerStage := TRUE, PowerStage := TRUE);
Stop(Axis := AxisStop, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ReadStatusStop(Axis := AxisStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusStop.Stopping);
Stop(Axis := AxisStop, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ReadStatusStop(Axis := AxisStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusStop.Stopping);
Stop(Axis := AxisStop, Execute := FALSE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
ReadStatusStop(Axis := AxisStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusStop.Standstill);

AxisResetOff.AxisId := UDINT#103;
AxisResetOff.InternalIndex := UINT#7;
SeedResetOff(Axis := AxisResetOff, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcErrorStop, ApplyPowerStage := TRUE, PowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
ResetOff(Axis := AxisResetOff, Execute := TRUE);
ResetOff(Axis := AxisResetOff, Execute := FALSE);
ReadStatusResetOff(Axis := AxisResetOff, Enable := TRUE);
ASSERT_TRUE(ReadStatusResetOff.Disabled);
ASSERT_TRUE(ResetOff.Done);

AxisResetOn.AxisId := UDINT#104;
AxisResetOn.InternalIndex := UINT#8;
SeedResetOn(Axis := AxisResetOn, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcErrorStop, ApplyPowerStage := TRUE, PowerStage := TRUE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
ResetOn(Axis := AxisResetOn, Execute := TRUE);
ResetOn(Axis := AxisResetOn, Execute := FALSE);
ReadStatusResetOn(Axis := AxisResetOn, Enable := TRUE);
ASSERT_TRUE(ReadStatusResetOn.Standstill);
ASSERT_TRUE(ResetOn.Done);

AxisResetNoop.AxisId := UDINT#105;
AxisResetNoop.InternalIndex := UINT#9;
SeedResetNoop(Axis := AxisResetNoop, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcHoming);
ResetNoop(Axis := AxisResetNoop, Execute := TRUE);
ResetNoop(Axis := AxisResetNoop, Execute := FALSE);
ReadStatusResetNoop(Axis := AxisResetNoop, Enable := TRUE);
ASSERT_TRUE(ReadStatusResetNoop.Homing);
ASSERT_TRUE(ResetNoop.Done);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_administrative_fbs_preserve_state
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    SetPosition : MC_SetPosition;
    SetOverride : MC_SetOverride;
    ReadActualPosition : MC_ReadActualPosition;
    ReadParameter : MC_ReadParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
    WriteParameter : MC_WriteParameter;
    WriteBoolParameter : MC_WriteBoolParameter;
    ReadStatus : MC_ReadStatus;
    Constants : MC_Constants;
END_VAR

Axis.AxisId := UDINT#106;
Axis.InternalIndex := UINT#10;
Constants();
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcSynchronizedMotion,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
SetPosition(Axis := Axis, Execute := TRUE, Position := REAL#25.0, Relative := FALSE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SetPosition(Axis := Axis, Execute := FALSE, Position := REAL#25.0, Relative := FALSE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SetOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#1.0, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ReadActualPosition(Axis := Axis, Enable := TRUE);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteBoolParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.SynchronizedMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_grouped_axis_motion_rejection_and_readonly_allowance
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveAbsolute : MC_MoveAbsolute;
    Home : MC_Home;
    ReadActualPosition : MC_ReadActualPosition;
    ReadParameter : MC_ReadParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
    ReadStatus : MC_ReadStatus;
    Constants : MC_Constants;
END_VAR

Axis.AxisId := UDINT#107;
Axis.InternalIndex := UINT#11;
Constants();
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyGrouped := TRUE,
    Grouped := TRUE,
    ApplyActuals := TRUE,
    ActualPosition := REAL#33.0,
    SetPosition := REAL#33.0,
    CommandedPosition := REAL#33.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveAbsolute(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#100.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveAbsolute.Error);
ASSERT_TRUE(MoveAbsolute.ErrorID = WORD#16#0101);
Home(Axis := Axis, Execute := TRUE, Position := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Error);
ASSERT_TRUE(Home.ErrorID = WORD#16#0101);
ReadActualPosition(Axis := Axis, Enable := TRUE);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_TRUE(ReadActualPosition.Valid);
ASSERT_TRUE(ReadParameter.Valid);
ASSERT_TRUE(ReadBoolParameter.Valid);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_home_backend_fault_enters_errorstop
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Home : MC_Home;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#108;
Axis.InternalIndex := UINT#12;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyPowerStage := TRUE, PowerStage := TRUE);
Home(Axis := Axis, Execute := TRUE, Position := REAL#12.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Homing);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Home(Axis := Axis, Execute := TRUE, Position := REAL#12.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Error);
ASSERT_TRUE(Home.ErrorID = WORD#16#0200);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_read_motion_state_source_and_flags
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    ReadMotionState : MC_ReadMotionState;
END_VAR

Axis.AxisId := UDINT#109;
Axis.InternalIndex := UINT#13;
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyActuals := TRUE,
    ActualPosition := REAL#0.0,
    SetPosition := REAL#0.0,
    CommandedPosition := REAL#0.0,
    ActualVelocity := REAL#0.0 - REAL#2.0,
    SetVelocity := REAL#1.5,
    CommandedVelocity := REAL#3.0,
    ActualTorque := REAL#0.0,
    ApplyMotionFlags := TRUE,
    ConstantVelocity := TRUE,
    Accelerating := FALSE,
    Decelerating := FALSE
);
ReadMotionState(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcActualValue);
ASSERT_TRUE(ReadMotionState.Valid);
ASSERT_TRUE(ReadMotionState.ConstantVelocity);
ASSERT_TRUE(ReadMotionState.DirectionNegative);
ASSERT_FALSE(ReadMotionState.DirectionPositive);
ReadMotionState(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_TRUE(ReadMotionState.DirectionPositive);
ReadMotionState(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcCommandedValue);
ASSERT_TRUE(ReadMotionState.DirectionPositive);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyActuals := FALSE, ApplyMotionFlags := TRUE, ConstantVelocity := FALSE, Accelerating := FALSE, Decelerating := TRUE);
ReadMotionState(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcActualValue);
ASSERT_TRUE(ReadMotionState.Decelerating);
ASSERT_FALSE(ReadMotionState.ConstantVelocity);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_read_axis_info_and_axis_error
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    ReadAxisInfo : MC_ReadAxisInfo;
    ReadAxisError : MC_ReadAxisError;
END_VAR

Axis.AxisId := UDINT#110;
Axis.InternalIndex := UINT#14;
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyPowerStage := TRUE,
    PowerStage := TRUE,
    ApplyAxisError := TRUE,
    AxisErrorID := WORD#16#0200,
    ApplyAxisInfo := TRUE,
    HomeAbsSwitch := TRUE,
    LimitSwitchPos := TRUE,
    LimitSwitchNeg := FALSE,
    Simulation := TRUE,
    CommunicationReady := TRUE,
    ReadyForPowerOn := TRUE,
    IsHomed := TRUE,
    AxisWarning := TRUE
);
ReadAxisInfo(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadAxisInfo.Valid);
ASSERT_TRUE(ReadAxisInfo.HomeAbsSwitch);
ASSERT_TRUE(ReadAxisInfo.LimitSwitchPos);
ASSERT_FALSE(ReadAxisInfo.LimitSwitchNeg);
ASSERT_TRUE(ReadAxisInfo.Simulation);
ASSERT_TRUE(ReadAxisInfo.CommunicationReady);
ASSERT_TRUE(ReadAxisInfo.ReadyForPowerOn);
ASSERT_TRUE(ReadAxisInfo.PowerOn);
ASSERT_TRUE(ReadAxisInfo.IsHomed);
ASSERT_TRUE(ReadAxisInfo.AxisWarning);
ReadAxisError(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadAxisError.Valid);
ASSERT_TRUE(ReadAxisError.ErrorID = WORD#16#0000);
ASSERT_TRUE(ReadAxisError.AxisErrorID = WORD#16#0200);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_set_position_updates_actual_and_commanded_values
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    SetPosition : MC_SetPosition;
    ReadActualPosition : MC_ReadActualPosition;
    ReadParameter : MC_ReadParameter;
    ReadStatus : MC_ReadStatus;
    Constants : MC_Constants;
END_VAR

Axis.AxisId := UDINT#111;
Axis.InternalIndex := UINT#15;
Constants();
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
SetPosition(Axis := Axis, Execute := TRUE, Position := REAL#25.0, Relative := FALSE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SetPosition(Axis := Axis, Execute := FALSE, Position := REAL#25.0, Relative := FALSE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ReadActualPosition(Axis := Axis, Enable := TRUE);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadActualPosition.Position = REAL#25.0);
ASSERT_TRUE(ReadParameter.Value = REAL#25.0);
SetPosition(Axis := Axis, Execute := TRUE, Position := REAL#5.0, Relative := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
SetPosition(Axis := Axis, Execute := FALSE, Position := REAL#5.0, Relative := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ReadActualPosition(Axis := Axis, Enable := TRUE);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadActualPosition.Position = REAL#30.0);
ASSERT_TRUE(ReadParameter.Value = REAL#30.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_set_override_validates_factors_and_vel_zero_behavior
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    SetOverride : MC_SetOverride;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#112;
Axis.InternalIndex := UINT#16;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcContinuousMotion);
SetOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#0.0, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ASSERT_TRUE(SetOverride.Enabled);
ReadStatus(Axis := Axis, Enable := TRUE);
(* PLCopen Part 1 §3.18 Notes 5 and 7: the axis stops without reaching Standstill, and its state stays. *)
ASSERT_TRUE(ReadStatus.ContinuousMotion);
ASSERT_FALSE(ReadStatus.Stopping);
ASSERT_FALSE(ReadStatus.Standstill);
SetOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#0.0 - REAL#1.0, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ASSERT_TRUE(SetOverride.Error);
ASSERT_TRUE(SetOverride.ErrorID = WORD#16#0001);
SetOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#1.0, AccFactor := REAL#0.0, JerkFactor := REAL#1.0);
ASSERT_TRUE(SetOverride.Error);
ASSERT_TRUE(SetOverride.ErrorID = WORD#16#0001);
SetOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#1.0, AccFactor := REAL#1.0, JerkFactor := REAL#0.0);
ASSERT_TRUE(SetOverride.Error);
ASSERT_TRUE(SetOverride.ErrorID = WORD#16#0001);
SetOverride(Axis := Axis, Enable := TRUE, VelFactor := REAL#1.5, AccFactor := REAL#1.0, JerkFactor := REAL#1.0);
ASSERT_TRUE(SetOverride.Error);
ASSERT_TRUE(SetOverride.ErrorID = WORD#16#0500);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_actual_value_readbacks_follow_seeded_values
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    ReadActualPosition : MC_ReadActualPosition;
    ReadActualVelocity : MC_ReadActualVelocity;
    ReadActualTorque : MC_ReadActualTorque;
END_VAR

Axis.AxisId := UDINT#113;
Axis.InternalIndex := UINT#17;
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyActuals := TRUE,
    ActualPosition := REAL#123.0,
    SetPosition := REAL#120.0,
    CommandedPosition := REAL#125.0,
    ActualVelocity := REAL#7.5,
    SetVelocity := REAL#8.0,
    CommandedVelocity := REAL#9.0,
    ActualTorque := REAL#2.5
);
ReadActualPosition(Axis := Axis, Enable := TRUE);
ReadActualVelocity(Axis := Axis, Enable := TRUE);
ReadActualTorque(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadActualPosition.Position = REAL#123.0);
ASSERT_TRUE(ReadActualVelocity.Velocity = REAL#7.5);
ASSERT_TRUE(ReadActualTorque.Torque = REAL#2.5);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_numeric_parameter_position_and_limit_roundtrip
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    WriteParameter : MC_WriteParameter;
    ReadParameter : MC_ReadParameter;
END_VAR

Axis.AxisId := UDINT#114;
Axis.InternalIndex := UINT#18;
Seed(Axis := Axis, ResetDefaults := TRUE);
Constants();
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#41.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#41.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#90.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#90.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitNeg, Value := REAL#0.0 - REAL#90.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitNeg, Value := REAL#0.0 - REAL#90.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxPositionLag, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxPositionLag, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#41.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParameter.Value = REAL#90.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitNeg);
ASSERT_TRUE(ReadParameter.Value = REAL#0.0 - REAL#90.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxPositionLag);
ASSERT_TRUE(ReadParameter.Value = REAL#12.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_numeric_parameter_dynamics_roundtrip
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    WriteParameter : MC_WriteParameter;
    ReadParameter : MC_ReadParameter;
END_VAR

Axis.AxisId := UDINT#115;
Axis.InternalIndex := UINT#19;
Seed(Axis := Axis, ResetDefaults := TRUE);
Constants();
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxVelocitySystem, Value := REAL#110.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxVelocitySystem, Value := REAL#110.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#55.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#55.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_ActualVelocity, Value := REAL#5.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_ActualVelocity, Value := REAL#5.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_CommandedVelocity, Value := REAL#6.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_CommandedVelocity, Value := REAL#6.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxAccelerationSystem, Value := REAL#21.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxAccelerationSystem, Value := REAL#21.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#22.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#22.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxDecelerationSystem, Value := REAL#23.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxDecelerationSystem, Value := REAL#23.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxDecelerationAppl, Value := REAL#24.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxDecelerationAppl, Value := REAL#24.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxJerkSystem, Value := REAL#25.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxJerkSystem, Value := REAL#25.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxJerkAppl, Value := REAL#26.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxJerkAppl, Value := REAL#26.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxVelocitySystem);
ASSERT_TRUE(ReadParameter.Value = REAL#110.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl);
ASSERT_TRUE(ReadParameter.Value = REAL#55.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_ActualVelocity);
ASSERT_TRUE(ReadParameter.Value = REAL#5.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedVelocity);
ASSERT_TRUE(ReadParameter.Value = REAL#6.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxAccelerationSystem);
ASSERT_TRUE(ReadParameter.Value = REAL#21.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxAccelerationAppl);
ASSERT_TRUE(ReadParameter.Value = REAL#22.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxDecelerationSystem);
ASSERT_TRUE(ReadParameter.Value = REAL#23.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxDecelerationAppl);
ASSERT_TRUE(ReadParameter.Value = REAL#24.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxJerkSystem);
ASSERT_TRUE(ReadParameter.Value = REAL#25.0);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxJerkAppl);
ASSERT_TRUE(ReadParameter.Value = REAL#26.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_bool_parameter_roundtrip
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    WriteBoolParameter : MC_WriteBoolParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
END_VAR

Axis.AxisId := UDINT#116;
Axis.InternalIndex := UINT#20;
Seed(Axis := Axis, ResetDefaults := TRUE);
Constants();
WriteBoolParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitNeg, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteBoolParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitNeg, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteBoolParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnablePosLagMonitoring, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_TRUST_VendorBool0, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
WriteBoolParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_TRUST_VendorBool0, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_TRUE(ReadBoolParameter.Value);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitNeg);
ASSERT_TRUE(ReadBoolParameter.Value);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_TRUE(ReadBoolParameter.Value);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_TRUST_VendorBool0);
ASSERT_TRUE(ReadBoolParameter.Value);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_parameter_plane_rejections_and_mcDelayed
VAR
    Axis : AXIS_REF;
    Constants : MC_Constants;
    WriteParameter : MC_WriteParameter;
    WriteBoolParameter : MC_WriteBoolParameter;
    ReadParameter : MC_ReadParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
    SetPosition : MC_SetPosition;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveActive : MC_MoveAbsolute;
    MoveQueued : MC_MoveAbsolute;
    QueueProbe : TRUST_MOTION_TestAxisQueueProbe;
END_VAR

Axis.AxisId := UDINT#115;
Axis.InternalIndex := UINT#19;
Constants();
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_TRUE(ReadParameter.Error);
ASSERT_TRUE(ReadParameter.ErrorID = WORD#16#0001);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadBoolParameter.Error);
ASSERT_TRUE(ReadBoolParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#0.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#0.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#0.0 - REAL#1.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#0.0 - REAL#1.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#10.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0100);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#10.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#10.0, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0500);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#10.0, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
WriteBoolParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(WriteBoolParameter.Error);
ASSERT_TRUE(WriteBoolParameter.ErrorID = WORD#16#0500);
WriteBoolParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
SetPosition(Axis := Axis, Execute := TRUE, Position := REAL#5.0, Relative := FALSE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(SetPosition.Error);
ASSERT_TRUE(SetPosition.ErrorID = WORD#16#0500);
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcDisabled);
QueueProbe(Axis := Axis);
ASSERT_TRUE(QueueProbe.ActiveCommandID <> UINT#0);
ASSERT_TRUE(QueueProbe.QueueDepth = UINT#0);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#11.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0100);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#10.0);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#11.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);

Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveQueued(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
MoveActive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveQueued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := Axis.InternalIndex);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcDisabled);
QueueProbe(Axis := Axis);
ASSERT_TRUE(QueueProbe.ActiveCommandID = UINT#0);
ASSERT_TRUE(QueueProbe.QueueDepth = UINT#1);
ASSERT_FALSE(TRUST_MOTION_CanInitializeReadOnlyParameter(AxisIndex := Axis.InternalIndex));
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_CommandedPosition, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0100);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#10.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_execute_edge_and_continuous_update_semantics
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveAbsolute : MC_MoveAbsolute;
    ReadParameter : MC_ReadParameter;
    Constants : MC_Constants;
END_VAR

Axis.AxisId := UDINT#116;
Axis.InternalIndex := UINT#20;
Constants();
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#0.0,
    SetPosition := REAL#0.0,
    CommandedPosition := REAL#0.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveAbsolute(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#50.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveAbsolute.Busy);
ASSERT_TRUE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.Done);
ASSERT_FALSE(MoveAbsolute.Error);
ASSERT_FALSE(MoveAbsolute.CommandAborted);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Valid);
ASSERT_TRUE(ReadParameter.Value = REAL#50.0);
MoveAbsolute(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#75.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#50.0);
MoveAbsolute(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := TRUE,
    Position := REAL#80.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#80.0);
MoveAbsolute(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := TRUE,
    Position := REAL#80.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveAbsolute.Done);
ASSERT_FALSE(MoveAbsolute.Busy);
ASSERT_FALSE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.Error);
ASSERT_FALSE(MoveAbsolute.CommandAborted);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#80.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_missing_inputs_reuse_previous_invocation_values
VAR
    AxisFresh : AXIS_REF;
    AxisReuse : AXIS_REF;
    SeedFresh : TRUST_MOTION_TestAxisSeed;
    SeedReuse : TRUST_MOTION_TestAxisSeed;
    MoveFresh : MC_MoveAbsolute;
    MoveReuse : MC_MoveAbsolute;
    ReadFresh : MC_ReadParameter;
    ReadReuse : MC_ReadParameter;
    Constants : MC_Constants;
END_VAR

Constants();

AxisFresh.AxisId := UDINT#1161;
AxisFresh.InternalIndex := UINT#20;
SeedFresh(
    Axis := AxisFresh,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill
);
MoveFresh(
    Axis := AxisFresh,
    Execute := TRUE,
    Position := REAL#25.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadFresh(Axis := AxisFresh, Enable := TRUE, ParameterNumber := Constants.PN_CommandedVelocity);
ASSERT_TRUE(ReadFresh.Valid);
ASSERT_TRUE(ReadFresh.Value = REAL#0.0);

AxisReuse.AxisId := UDINT#1162;
AxisReuse.InternalIndex := UINT#21;
SeedReuse(
    Axis := AxisReuse,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill
);
MoveReuse(
    Axis := AxisReuse,
    Execute := TRUE,
    Position := REAL#40.0,
    Velocity := REAL#7.5,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveReuse(
    Axis := AxisReuse,
    Execute := FALSE,
    Position := REAL#40.0,
    Velocity := REAL#7.5,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveReuse(
    Axis := AxisReuse,
    Execute := TRUE,
    Position := REAL#60.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadReuse(Axis := AxisReuse, Enable := TRUE, ParameterNumber := Constants.PN_CommandedVelocity);
ASSERT_TRUE(ReadReuse.Valid);
ASSERT_TRUE(ReadReuse.Value = REAL#7.5);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_enable_style_valid_error_exclusivity
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    ReadParameter : MC_ReadParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
    Constants : MC_Constants;
END_VAR

Axis.AxisId := UDINT#117;
Axis.InternalIndex := UINT#21;
Constants();
Seed(Axis := Axis, ResetDefaults := TRUE);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Valid);
ASSERT_FALSE(ReadParameter.Error);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_FALSE(ReadParameter.Valid);
ASSERT_TRUE(ReadParameter.Error);
ASSERT_TRUE(ReadParameter.ErrorID = WORD#16#0001);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_TRUE(ReadBoolParameter.Valid);
ASSERT_FALSE(ReadBoolParameter.Error);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_FALSE(ReadBoolParameter.Valid);
ASSERT_TRUE(ReadBoolParameter.Error);
ASSERT_TRUE(ReadBoolParameter.ErrorID = WORD#16#0001);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_relative_and_additive_distinction
VAR
    AxisRelative : AXIS_REF;
    AxisAdditive : AXIS_REF;
    SeedRelative : TRUST_MOTION_TestAxisSeed;
    SeedAdditive : TRUST_MOTION_TestAxisSeed;
    MoveRelative : MC_MoveRelative;
    MoveAdditive : MC_MoveAdditive;
    ReadActualPositionRelative : MC_ReadActualPosition;
    ReadActualPositionAdditive : MC_ReadActualPosition;
    ReadParameterRelative : MC_ReadParameter;
    ReadParameterAdditive : MC_ReadParameter;
    Constants : MC_Constants;
END_VAR

Constants();
AxisRelative.AxisId := UDINT#118;
AxisRelative.InternalIndex := UINT#22;
SeedRelative(
    Axis := AxisRelative,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#20.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveRelative(
    Axis := AxisRelative,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Distance := REAL#5.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveRelative(
    Axis := AxisRelative,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Distance := REAL#5.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadActualPositionRelative(Axis := AxisRelative, Enable := TRUE);
ReadParameterRelative(Axis := AxisRelative, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadActualPositionRelative.Position = REAL#15.0);
ASSERT_TRUE(ReadParameterRelative.Value = REAL#15.0);

AxisAdditive.AxisId := UDINT#119;
AxisAdditive.InternalIndex := UINT#23;
SeedAdditive(
    Axis := AxisAdditive,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#20.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveAdditive(
    Axis := AxisAdditive,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Distance := REAL#5.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveAdditive(
    Axis := AxisAdditive,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Distance := REAL#5.0,
    Velocity := REAL#10.0,
    Acceleration := REAL#5.0,
    Deceleration := REAL#5.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadActualPositionAdditive(Axis := AxisAdditive, Enable := TRUE);
ReadParameterAdditive(Axis := AxisAdditive, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadActualPositionAdditive.Position = REAL#25.0);
ASSERT_TRUE(ReadParameterAdditive.Value = REAL#25.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_move_velocity_direction_and_state
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveVelocity : MC_MoveVelocity;
    ReadStatus : MC_ReadStatus;
    ReadMotionState : MC_ReadMotionState;
END_VAR

Axis.AxisId := UDINT#120;
Axis.InternalIndex := UINT#24;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveVelocity(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Velocity := REAL#4.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcNegativeDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveVelocity.Busy);
ASSERT_TRUE(MoveVelocity.Active);
ASSERT_TRUE(MoveVelocity.InVelocity);
ASSERT_FALSE(MoveVelocity.Error);
ASSERT_FALSE(MoveVelocity.CommandAborted);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ContinuousMotion);
ReadMotionState(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcActualValue);
ASSERT_TRUE(ReadMotionState.DirectionNegative);
ASSERT_TRUE(ReadMotionState.ConstantVelocity);
MoveVelocity(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Velocity := REAL#4.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcNegativeDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_FALSE(MoveVelocity.Busy);
ASSERT_FALSE(MoveVelocity.Active);
ASSERT_FALSE(MoveVelocity.InVelocity);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_sign_rules_for_motion_inputs
VAR
    AxisPositionNegative : AXIS_REF;
    AxisDistanceNegative : AXIS_REF;
    AxisVelocityNegative : AXIS_REF;
    AxisNegativeAcceleration : AXIS_REF;
    AxisNegativeDeceleration : AXIS_REF;
    AxisNegativeJerk : AXIS_REF;
    SeedPositionNegative : TRUST_MOTION_TestAxisSeed;
    SeedDistanceNegative : TRUST_MOTION_TestAxisSeed;
    SeedVelocityNegative : TRUST_MOTION_TestAxisSeed;
    SeedNegativeAcceleration : TRUST_MOTION_TestAxisSeed;
    SeedNegativeDeceleration : TRUST_MOTION_TestAxisSeed;
    SeedNegativeJerk : TRUST_MOTION_TestAxisSeed;
    MoveAbsoluteNegativePosition : MC_MoveAbsolute;
    MoveRelativeNegativeDistance : MC_MoveRelative;
    MoveVelocityNegativeVelocity : MC_MoveVelocity;
    MoveAbsoluteNegativeAcceleration : MC_MoveAbsolute;
    HaltNegativeDeceleration : MC_Halt;
    MoveContinuousNegativeJerk : MC_MoveContinuousAbsolute;
    ReadPositionNegative : MC_ReadActualPosition;
    ReadDistanceNegative : MC_ReadActualPosition;
    ReadVelocityNegative : MC_ReadMotionState;
END_VAR

AxisPositionNegative.AxisId := UDINT#126;
AxisPositionNegative.InternalIndex := UINT#29;
SeedPositionNegative(Axis := AxisPositionNegative, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveAbsoluteNegativePosition(
    Axis := AxisPositionNegative,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#0.0 - REAL#12.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveAbsoluteNegativePosition(
    Axis := AxisPositionNegative,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#0.0 - REAL#12.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_FALSE(MoveAbsoluteNegativePosition.Error);
ReadPositionNegative(Axis := AxisPositionNegative, Enable := TRUE);
ASSERT_TRUE(ReadPositionNegative.Position = REAL#0.0 - REAL#12.0);

AxisDistanceNegative.AxisId := UDINT#127;
AxisDistanceNegative.InternalIndex := UINT#30;
SeedDistanceNegative(
    Axis := AxisDistanceNegative,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveRelativeNegativeDistance(
    Axis := AxisDistanceNegative,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Distance := REAL#0.0 - REAL#4.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveRelativeNegativeDistance(
    Axis := AxisDistanceNegative,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Distance := REAL#0.0 - REAL#4.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_FALSE(MoveRelativeNegativeDistance.Error);
ReadDistanceNegative(Axis := AxisDistanceNegative, Enable := TRUE);
ASSERT_TRUE(ReadDistanceNegative.Position = REAL#6.0);

AxisVelocityNegative.AxisId := UDINT#128;
AxisVelocityNegative.InternalIndex := UINT#31;
SeedVelocityNegative(Axis := AxisVelocityNegative, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveVelocityNegativeVelocity(
    Axis := AxisVelocityNegative,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Velocity := REAL#0.0 - REAL#3.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_FALSE(MoveVelocityNegativeVelocity.Error);
ReadVelocityNegative(Axis := AxisVelocityNegative, Enable := TRUE, Source := MC_SOURCE#mcActualValue);
ASSERT_TRUE(ReadVelocityNegative.DirectionNegative);

AxisNegativeAcceleration.AxisId := UDINT#129;
AxisNegativeAcceleration.InternalIndex := UINT#24;
SeedNegativeAcceleration(Axis := AxisNegativeAcceleration, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveAbsoluteNegativeAcceleration(
    Axis := AxisNegativeAcceleration,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#5.0,
    Velocity := REAL#4.0,
    Acceleration := REAL#0.0 - REAL#1.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveAbsoluteNegativeAcceleration.Error);
ASSERT_TRUE(MoveAbsoluteNegativeAcceleration.ErrorID = WORD#16#0001);

AxisNegativeDeceleration.AxisId := UDINT#130;
AxisNegativeDeceleration.InternalIndex := UINT#25;
SeedNegativeDeceleration(Axis := AxisNegativeDeceleration, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcContinuousMotion);
HaltNegativeDeceleration(
    Axis := AxisNegativeDeceleration,
    Execute := TRUE,
    Deceleration := REAL#0.0 - REAL#1.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(HaltNegativeDeceleration.Error);
ASSERT_TRUE(HaltNegativeDeceleration.ErrorID = WORD#16#0001);

AxisNegativeJerk.AxisId := UDINT#131;
AxisNegativeJerk.InternalIndex := UINT#26;
SeedNegativeJerk(Axis := AxisNegativeJerk, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveContinuousNegativeJerk(
    Axis := AxisNegativeJerk,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    EndVelocity := REAL#2.0,
    Velocity := REAL#6.0,
    Acceleration := REAL#3.0,
    Deceleration := REAL#3.0,
    Jerk := REAL#0.0 - REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveContinuousNegativeJerk.Error);
ASSERT_TRUE(MoveContinuousNegativeJerk.ErrorID = WORD#16#0001);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_zero_dynamics_use_configured_axis_maxima
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    WriteParameter : MC_WriteParameter;
    MoveAbsolute : MC_MoveAbsolute;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#132;
Axis.InternalIndex := UINT#27;
Constants();
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#12.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxDecelerationAppl, Value := REAL#13.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxDecelerationAppl, Value := REAL#13.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxJerkAppl, Value := REAL#14.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxJerkAppl, Value := REAL#14.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveAbsolute(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#0.0,
    Deceleration := REAL#0.0,
    Jerk := REAL#0.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_FALSE(MoveAbsolute.Error);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#12.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#13.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#14.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_buffered_activation_and_fifo_queue
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveActive : MC_MoveAbsolute;
    MoveBuffered1 : MC_MoveAbsolute;
    MoveBuffered2 : MC_MoveAbsolute;
    MoveQueueFull : MC_MoveAbsolute;
    MoveUnsupported : MC_MoveAbsolute;
    ReadParameter : MC_ReadParameter;
    Probe : TRUST_MOTION_TestAxisQueueProbe;
    Constants : MC_Constants;
END_VAR

Axis.AxisId := UDINT#133;
Axis.InternalIndex := UINT#28;
Constants();
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#10.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveActive.Busy);
ASSERT_TRUE(MoveActive.Active);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#0);
ASSERT_TRUE(Probe.ActiveCommandID <> UINT#0);

MoveBuffered1(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveBuffered1.Busy);
ASSERT_FALSE(MoveBuffered1.Active);
ASSERT_FALSE(MoveBuffered1.Error);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#1);
ASSERT_TRUE(Probe.Queue0CommandID <> UINT#0);
ASSERT_TRUE(Probe.Queue0BufferMode = MC_BUFFER_MODE#mcBuffered);

MoveBuffered2(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveBuffered2.Busy);
ASSERT_FALSE(MoveBuffered2.Active);
ASSERT_FALSE(MoveBuffered2.Error);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#2);
ASSERT_TRUE(Probe.Queue1CommandID <> UINT#0);
ASSERT_TRUE(Probe.Queue1BufferMode = MC_BUFFER_MODE#mcBuffered);

MoveQueueFull(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#40.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveQueueFull.Error);
ASSERT_TRUE(MoveQueueFull.ErrorID = WORD#16#0400);

MoveUnsupported(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#50.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBlendingLow
);
ASSERT_TRUE(MoveUnsupported.Error);
ASSERT_TRUE(MoveUnsupported.ErrorID = WORD#16#0500);

MoveActive(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#10.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveActive.Done);
MoveBuffered1(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveBuffered1.Active);
ASSERT_TRUE(MoveBuffered1.Busy);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#20.0);

MoveBuffered1(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveBuffered1.Done);
MoveBuffered2(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveBuffered2.Active);
ASSERT_TRUE(MoveBuffered2.Busy);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadParameter.Value = REAL#30.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_active_fault_drives_errorstop_and_clears_queue
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveActive : MC_MoveAbsolute;
    MoveBuffered1 : MC_MoveAbsolute;
    MoveBuffered2 : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
    Probe : TRUST_MOTION_TestAxisQueueProbe;
END_VAR

Axis.AxisId := UDINT#134;
Axis.InternalIndex := UINT#29;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#10.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveBuffered1(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
MoveBuffered2(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
MoveActive(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#10.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveActive.Error);
ASSERT_TRUE(MoveActive.ErrorID = WORD#16#0200);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#0);
ASSERT_TRUE(Probe.ActiveCommandID = UINT#0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_buffered_commands_report_error_after_active_fault
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveActive : MC_MoveAbsolute;
    MoveBuffered1 : MC_MoveAbsolute;
    MoveBuffered2 : MC_MoveAbsolute;
    Reset : MC_Reset;
    ReadAxisError : MC_ReadAxisError;
END_VAR

Axis.AxisId := UDINT#137;
Axis.InternalIndex := UINT#29;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#10.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveBuffered1(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
MoveBuffered2(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
MoveActive(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#10.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
Reset(Axis := Axis, Execute := TRUE);
ASSERT_TRUE(Reset.Done);
ASSERT_FALSE(Reset.Error);
Reset(Axis := Axis, Execute := FALSE);
ReadAxisError(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadAxisError.Valid);
ASSERT_TRUE(ReadAxisError.AxisErrorID = WORD#16#0000);
MoveBuffered1(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
MoveBuffered2(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveBuffered1.Error);
ASSERT_TRUE(MoveBuffered2.Error);
ASSERT_TRUE(MoveBuffered1.ErrorID = WORD#16#0200);
ASSERT_TRUE(MoveBuffered2.ErrorID = WORD#16#0200);
ASSERT_FALSE(MoveBuffered1.CommandAborted);
ASSERT_FALSE(MoveBuffered2.CommandAborted);
ASSERT_FALSE(MoveBuffered1.Busy);
ASSERT_FALSE(MoveBuffered2.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_move_relative_continuous_update_uses_command_start_reference
VAR
    AxisRelative : AXIS_REF;
    SeedRelative : TRUST_MOTION_TestAxisSeed;
    MoveRelative : MC_MoveRelative;
    ReadRelative : MC_ReadParameter;
    ReadActualRelative : MC_ReadActualPosition;
    Constants : MC_Constants;
END_VAR

Constants();
AxisRelative.AxisId := UDINT#135;
AxisRelative.InternalIndex := UINT#30;
SeedRelative(
    Axis := AxisRelative,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveRelative(
    Axis := AxisRelative,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Distance := REAL#5.0,
    Velocity := REAL#4.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveRelative(
    Axis := AxisRelative,
    Execute := TRUE,
    ContinuousUpdate := TRUE,
    Distance := REAL#8.0,
    Velocity := REAL#4.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadRelative(Axis := AxisRelative, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadRelative.Value = REAL#18.0);
MoveRelative(
    Axis := AxisRelative,
    Execute := FALSE,
    ContinuousUpdate := TRUE,
    Distance := REAL#8.0,
    Velocity := REAL#4.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ReadActualRelative(Axis := AxisRelative, Enable := TRUE);
ASSERT_TRUE(ReadActualRelative.Position = REAL#18.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_buffered_queued_updates_are_ignored_until_new_execute
VAR
    AxisQueued : AXIS_REF;
    SeedQueued : TRUST_MOTION_TestAxisSeed;
    MoveActive : MC_MoveAbsolute;
    MoveQueued : MC_MoveAbsolute;
    ReadQueued : MC_ReadParameter;
    Constants : MC_Constants;
END_VAR

Constants();
AxisQueued.AxisId := UDINT#136;
AxisQueued.InternalIndex := UINT#31;
SeedQueued(Axis := AxisQueued, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(
    Axis := AxisQueued,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveQueued(
    Axis := AxisQueued,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#30.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
MoveQueued(
    Axis := AxisQueued,
    Execute := TRUE,
    ContinuousUpdate := TRUE,
    Position := REAL#45.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_FALSE(MoveQueued.Active);
MoveActive(
    Axis := AxisQueued,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
MoveQueued(
    Axis := AxisQueued,
    Execute := TRUE,
    ContinuousUpdate := TRUE,
    Position := REAL#45.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcBuffered
);
ASSERT_TRUE(MoveQueued.Active);
ReadQueued(Axis := AxisQueued, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadQueued.Value = REAL#30.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_queued_parameter_writes_follow_motion_queue_order
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveActive : MC_MoveAbsolute;
    WriteQueuedReal : MC_WriteParameter;
    WriteQueuedBool : MC_WriteBoolParameter;
    ReadParameter : MC_ReadParameter;
    ReadBoolParameter : MC_ReadBoolParameter;
    Probe : TRUST_MOTION_TestAxisQueueProbe;
    Constants : MC_Constants;
END_VAR

Constants();
Axis.AxisId := UDINT#138;
Axis.InternalIndex := UINT#27;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActive(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
WriteQueuedReal(
    Axis := Axis,
    Execute := TRUE,
    ParameterNumber := Constants.PN_MaxVelocityAppl,
    Value := REAL#44.0,
    ExecutionMode := MC_EXECUTION_MODE#mcQueued
);
ASSERT_TRUE(WriteQueuedReal.Busy);
ASSERT_FALSE(WriteQueuedReal.Done);
ASSERT_FALSE(WriteQueuedReal.Error);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#1);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl);
ASSERT_TRUE(ReadParameter.Value = REAL#100.0);
WriteQueuedBool(
    Axis := Axis,
    Execute := TRUE,
    ParameterNumber := Constants.PN_EnableLimitPos,
    Value := TRUE,
    ExecutionMode := MC_EXECUTION_MODE#mcQueued
);
ASSERT_TRUE(WriteQueuedBool.Busy);
ASSERT_FALSE(WriteQueuedBool.Done);
ASSERT_FALSE(WriteQueuedBool.Error);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#2);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_FALSE(ReadBoolParameter.Value);
MoveActive(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#20.0,
    Velocity := REAL#5.0,
    Acceleration := REAL#2.0,
    Deceleration := REAL#2.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveActive.Done);
WriteQueuedReal(
    Axis := Axis,
    Execute := TRUE,
    ParameterNumber := Constants.PN_MaxVelocityAppl,
    Value := REAL#44.0,
    ExecutionMode := MC_EXECUTION_MODE#mcQueued
);
ASSERT_TRUE(WriteQueuedReal.Done);
ASSERT_FALSE(WriteQueuedReal.Busy);
ASSERT_FALSE(WriteQueuedReal.Error);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl);
ASSERT_TRUE(ReadParameter.Value = REAL#44.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#1);
WriteQueuedBool(
    Axis := Axis,
    Execute := TRUE,
    ParameterNumber := Constants.PN_EnableLimitPos,
    Value := TRUE,
    ExecutionMode := MC_EXECUTION_MODE#mcQueued
);
ASSERT_TRUE(WriteQueuedBool.Done);
ASSERT_FALSE(WriteQueuedBool.Busy);
ASSERT_FALSE(WriteQueuedBool.Error);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_TRUE(ReadBoolParameter.Value);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.QueueDepth = UINT#0);
ASSERT_TRUE(Probe.ActiveCommandID = UINT#0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_buffer_mode_support_rules_by_fb_family
VAR
    AxisHomeBuffered : AXIS_REF;
    AxisHomeUnsupported : AXIS_REF;
    AxisHaltUnsupported : AXIS_REF;
    AxisAdditiveUnsupported : AXIS_REF;
    AxisVelocityBuffered : AXIS_REF;
    AxisVelocityUnsupported : AXIS_REF;
    AxisContinuousBuffered : AXIS_REF;
    AxisContinuousUnsupported : AXIS_REF;
    SeedHomeBuffered : TRUST_MOTION_TestAxisSeed;
    SeedHomeUnsupported : TRUST_MOTION_TestAxisSeed;
    SeedHaltUnsupported : TRUST_MOTION_TestAxisSeed;
    SeedAdditiveUnsupported : TRUST_MOTION_TestAxisSeed;
    SeedVelocityBuffered : TRUST_MOTION_TestAxisSeed;
    SeedVelocityUnsupported : TRUST_MOTION_TestAxisSeed;
    SeedContinuousBuffered : TRUST_MOTION_TestAxisSeed;
    SeedContinuousUnsupported : TRUST_MOTION_TestAxisSeed;
    HomeBuffered : MC_Home;
    HomeUnsupported : MC_Home;
    HaltUnsupported : MC_Halt;
    MoveAdditiveUnsupported : MC_MoveAdditive;
    MoveVelocityBuffered : MC_MoveVelocity;
    MoveVelocityUnsupported : MC_MoveVelocity;
    MoveContinuousAbsoluteBuffered : MC_MoveContinuousAbsolute;
    MoveContinuousRelativeUnsupported : MC_MoveContinuousRelative;
END_VAR

AxisHomeBuffered.AxisId := UDINT#139;
AxisHomeBuffered.InternalIndex := UINT#18;
SeedHomeBuffered(Axis := AxisHomeBuffered, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
HomeBuffered(Axis := AxisHomeBuffered, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(HomeBuffered.Busy);
ASSERT_TRUE(HomeBuffered.Active);
ASSERT_FALSE(HomeBuffered.Error);

AxisHomeUnsupported.AxisId := UDINT#140;
AxisHomeUnsupported.InternalIndex := UINT#19;
SeedHomeUnsupported(Axis := AxisHomeUnsupported, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
HomeUnsupported(Axis := AxisHomeUnsupported, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(HomeUnsupported.Error);
ASSERT_TRUE(HomeUnsupported.ErrorID = WORD#16#0500);

AxisHaltUnsupported.AxisId := UDINT#141;
AxisHaltUnsupported.InternalIndex := UINT#20;
SeedHaltUnsupported(Axis := AxisHaltUnsupported, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcContinuousMotion);
HaltUnsupported(Axis := AxisHaltUnsupported, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(HaltUnsupported.Error);
ASSERT_TRUE(HaltUnsupported.ErrorID = WORD#16#0500);

AxisAdditiveUnsupported.AxisId := UDINT#142;
AxisAdditiveUnsupported.InternalIndex := UINT#21;
SeedAdditiveUnsupported(
    Axis := AxisAdditiveUnsupported,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveAdditiveUnsupported(Axis := AxisAdditiveUnsupported, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(MoveAdditiveUnsupported.Error);
ASSERT_TRUE(MoveAdditiveUnsupported.ErrorID = WORD#16#0500);

AxisVelocityBuffered.AxisId := UDINT#143;
AxisVelocityBuffered.InternalIndex := UINT#22;
SeedVelocityBuffered(Axis := AxisVelocityBuffered, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveVelocityBuffered(Axis := AxisVelocityBuffered, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveVelocityBuffered.Busy);
ASSERT_TRUE(MoveVelocityBuffered.Active);
ASSERT_TRUE(MoveVelocityBuffered.InVelocity);
ASSERT_FALSE(MoveVelocityBuffered.Error);

AxisVelocityUnsupported.AxisId := UDINT#144;
AxisVelocityUnsupported.InternalIndex := UINT#23;
SeedVelocityUnsupported(Axis := AxisVelocityUnsupported, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveVelocityUnsupported(Axis := AxisVelocityUnsupported, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(MoveVelocityUnsupported.Error);
ASSERT_TRUE(MoveVelocityUnsupported.ErrorID = WORD#16#0500);

AxisContinuousBuffered.AxisId := UDINT#145;
AxisContinuousBuffered.InternalIndex := UINT#24;
SeedContinuousBuffered(Axis := AxisContinuousBuffered, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveContinuousAbsoluteBuffered(Axis := AxisContinuousBuffered, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, EndVelocity := REAL#3.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveContinuousAbsoluteBuffered.Busy);
ASSERT_TRUE(MoveContinuousAbsoluteBuffered.Active);
ASSERT_TRUE(MoveContinuousAbsoluteBuffered.InEndVelocity);
ASSERT_FALSE(MoveContinuousAbsoluteBuffered.Error);

AxisContinuousUnsupported.AxisId := UDINT#146;
AxisContinuousUnsupported.InternalIndex := UINT#25;
SeedContinuousUnsupported(Axis := AxisContinuousUnsupported, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveContinuousRelativeUnsupported(Axis := AxisContinuousUnsupported, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, EndVelocity := REAL#3.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(MoveContinuousRelativeUnsupported.Error);
ASSERT_TRUE(MoveContinuousRelativeUnsupported.ErrorID = WORD#16#0500);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_home_halt_stop_and_continuous_end_velocity_behaviors
VAR
    AxisHome : AXIS_REF;
    AxisHalt : AXIS_REF;
    AxisStop : AXIS_REF;
    AxisContinuous : AXIS_REF;
    SeedHome : TRUST_MOTION_TestAxisSeed;
    SeedHalt : TRUST_MOTION_TestAxisSeed;
    SeedStop : TRUST_MOTION_TestAxisSeed;
    SeedContinuous : TRUST_MOTION_TestAxisSeed;
    Home : MC_Home;
    Halt : MC_Halt;
    Stop : MC_Stop;
    MoveContinuousAbsolute : MC_MoveContinuousAbsolute;
    ReadStatusHome : MC_ReadStatus;
    ReadStatusHalt : MC_ReadStatus;
    ReadStatusStop : MC_ReadStatus;
    ReadStatusContinuous : MC_ReadStatus;
    ReadAxisInfo : MC_ReadAxisInfo;
    ReadActualVelocity : MC_ReadActualVelocity;
END_VAR

AxisHome.AxisId := UDINT#121;
AxisHome.InternalIndex := UINT#25;
SeedHome(Axis := AxisHome, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyPowerStage := TRUE, PowerStage := TRUE);
Home(Axis := AxisHome, Execute := TRUE, Position := REAL#12.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Busy);
ASSERT_TRUE(Home.Active);
ReadStatusHome(Axis := AxisHome, Enable := TRUE);
ASSERT_TRUE(ReadStatusHome.Homing);
Home(Axis := AxisHome, Execute := FALSE, Position := REAL#12.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Done);
ReadStatusHome(Axis := AxisHome, Enable := TRUE);
ASSERT_TRUE(ReadStatusHome.Standstill);
ReadAxisInfo(Axis := AxisHome, Enable := TRUE);
ASSERT_TRUE(ReadAxisInfo.IsHomed);

AxisHalt.AxisId := UDINT#122;
AxisHalt.InternalIndex := UINT#26;
SeedHalt(Axis := AxisHalt, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcContinuousMotion, ApplyPowerStage := TRUE, PowerStage := TRUE);
Halt(Axis := AxisHalt, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Halt.Busy);
ASSERT_TRUE(Halt.Active);
ReadStatusHalt(Axis := AxisHalt, Enable := TRUE);
ASSERT_TRUE(ReadStatusHalt.DiscreteMotion);
ASSERT_FALSE(ReadStatusHalt.Stopping);
Halt(Axis := AxisHalt, Execute := FALSE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Halt.Done);
ReadStatusHalt(Axis := AxisHalt, Enable := TRUE);
ASSERT_TRUE(ReadStatusHalt.Standstill);

AxisStop.AxisId := UDINT#123;
AxisStop.InternalIndex := UINT#27;
SeedStop(Axis := AxisStop, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcContinuousMotion, ApplyPowerStage := TRUE, PowerStage := TRUE);
Stop(Axis := AxisStop, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ASSERT_FALSE(Stop.Busy);
ASSERT_TRUE(Stop.Done);
ReadStatusStop(Axis := AxisStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusStop.Stopping);
Stop(Axis := AxisStop, Execute := FALSE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
ReadStatusStop(Axis := AxisStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusStop.Standstill);

AxisContinuous.AxisId := UDINT#124;
AxisContinuous.InternalIndex := UINT#28;
SeedContinuous(Axis := AxisContinuous, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveContinuousAbsolute(
    Axis := AxisContinuous,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#40.0,
    EndVelocity := REAL#3.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveContinuousAbsolute.Busy);
ASSERT_TRUE(MoveContinuousAbsolute.Active);
ASSERT_TRUE(MoveContinuousAbsolute.InEndVelocity);
ReadStatusContinuous(Axis := AxisContinuous, Enable := TRUE);
ASSERT_TRUE(ReadStatusContinuous.ContinuousMotion);
ReadActualVelocity(Axis := AxisContinuous, Enable := TRUE);
ASSERT_TRUE(ReadActualVelocity.Velocity = REAL#3.0);
MoveContinuousAbsolute(
    Axis := AxisContinuous,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#40.0,
    EndVelocity := REAL#3.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_FALSE(MoveContinuousAbsolute.InEndVelocity);
ReadStatusContinuous(Axis := AxisContinuous, Enable := TRUE);
ASSERT_TRUE(ReadStatusContinuous.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_continuous_update_changes_target_and_end_velocity
VAR
    AxisAbsolute : AXIS_REF;
    AxisRelative : AXIS_REF;
    SeedAbsolute : TRUST_MOTION_TestAxisSeed;
    SeedRelative : TRUST_MOTION_TestAxisSeed;
    MoveContinuousAbsolute : MC_MoveContinuousAbsolute;
    MoveContinuousRelative : MC_MoveContinuousRelative;
    ReadAbsolute : MC_ReadParameter;
    ReadRelative : MC_ReadParameter;
    ReadVelocityAbsolute : MC_ReadActualVelocity;
    ReadVelocityRelative : MC_ReadActualVelocity;
    Constants : MC_Constants;
END_VAR

Constants();
AxisAbsolute.AxisId := UDINT#147;
AxisAbsolute.InternalIndex := UINT#26;
SeedAbsolute(
    Axis := AxisAbsolute,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveContinuousAbsolute(Axis := AxisAbsolute, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, EndVelocity := REAL#3.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveContinuousAbsolute(Axis := AxisAbsolute, Execute := TRUE, ContinuousUpdate := TRUE, Position := REAL#55.0, EndVelocity := REAL#4.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousAbsolute.InEndVelocity);
ReadAbsolute(Axis := AxisAbsolute, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadAbsolute.Value = REAL#55.0);
ReadVelocityAbsolute(Axis := AxisAbsolute, Enable := TRUE);
ASSERT_TRUE(ReadVelocityAbsolute.Velocity = REAL#4.0);

AxisRelative.AxisId := UDINT#148;
AxisRelative.InternalIndex := UINT#27;
SeedRelative(
    Axis := AxisRelative,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveContinuousRelative(Axis := AxisRelative, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, EndVelocity := REAL#2.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveContinuousRelative(Axis := AxisRelative, Execute := TRUE, ContinuousUpdate := TRUE, Distance := REAL#8.0, EndVelocity := REAL#4.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuousRelative.InEndVelocity);
ReadRelative(Axis := AxisRelative, Enable := TRUE, ParameterNumber := Constants.PN_CommandedPosition);
ASSERT_TRUE(ReadRelative.Value = REAL#18.0);
ReadVelocityRelative(Axis := AxisRelative, Enable := TRUE);
ASSERT_TRUE(ReadVelocityRelative.Velocity = REAL#4.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_continuous_commandaborted_resets_in_end_velocity
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveContinuous : MC_MoveContinuousAbsolute;
    MoveAbort : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#149;
Axis.InternalIndex := UINT#28;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveContinuous(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, EndVelocity := REAL#3.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuous.InEndVelocity);
MoveAbort(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#12.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbort.Active);
MoveContinuous(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, EndVelocity := REAL#3.0, Velocity := REAL#8.0, Acceleration := REAL#4.0, Deceleration := REAL#4.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveContinuous.CommandAborted);
ASSERT_FALSE(MoveContinuous.InEndVelocity);
ASSERT_FALSE(MoveContinuous.Busy);
ASSERT_FALSE(MoveContinuous.Active);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.DiscreteMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_buffered_home_halt_and_additive_take_ownership_after_active_motion
VAR
    AxisHome : AXIS_REF;
    AxisHalt : AXIS_REF;
    AxisAdditive : AXIS_REF;
    SeedHome : TRUST_MOTION_TestAxisSeed;
    SeedHalt : TRUST_MOTION_TestAxisSeed;
    SeedAdditive : TRUST_MOTION_TestAxisSeed;
    MoveActiveHome : MC_MoveAbsolute;
    MoveActiveHalt : MC_MoveAbsolute;
    MoveActiveAdditive : MC_MoveAbsolute;
    Home : MC_Home;
    Halt : MC_Halt;
    MoveAdditive : MC_MoveAdditive;
    ReadStatusHome : MC_ReadStatus;
    ReadStatusHalt : MC_ReadStatus;
    ReadAxisInfoHome : MC_ReadAxisInfo;
    ReadActualAdditive : MC_ReadActualPosition;
END_VAR

AxisHome.AxisId := UDINT#150;
AxisHome.InternalIndex := UINT#29;
SeedHome(Axis := AxisHome, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActiveHome(Axis := AxisHome, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := AxisHome, Execute := TRUE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Busy);
ASSERT_FALSE(Home.Active);
MoveActiveHome(Axis := AxisHome, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Home(Axis := AxisHome, Execute := TRUE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Active);
ReadStatusHome(Axis := AxisHome, Enable := TRUE);
ASSERT_TRUE(ReadStatusHome.Homing);
Home(Axis := AxisHome, Execute := FALSE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Home.Done);
ReadAxisInfoHome(Axis := AxisHome, Enable := TRUE);
ASSERT_TRUE(ReadAxisInfoHome.IsHomed);

AxisHalt.AxisId := UDINT#151;
AxisHalt.InternalIndex := UINT#30;
SeedHalt(Axis := AxisHalt, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActiveHalt(Axis := AxisHalt, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Halt(Axis := AxisHalt, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Halt.Busy);
ASSERT_FALSE(Halt.Active);
MoveActiveHalt(Axis := AxisHalt, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Halt(Axis := AxisHalt, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Halt.Active);
ReadStatusHalt(Axis := AxisHalt, Enable := TRUE);
ASSERT_TRUE(ReadStatusHalt.DiscreteMotion);
Halt(Axis := AxisHalt, Execute := FALSE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Halt.Done);
ReadStatusHalt(Axis := AxisHalt, Enable := TRUE);
ASSERT_TRUE(ReadStatusHalt.Standstill);

AxisAdditive.AxisId := UDINT#152;
AxisAdditive.InternalIndex := UINT#31;
SeedAdditive(
    Axis := AxisAdditive,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveActiveAdditive(Axis := AxisAdditive, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveAdditive(Axis := AxisAdditive, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveAdditive.Busy);
ASSERT_FALSE(MoveAdditive.Active);
MoveActiveAdditive(Axis := AxisAdditive, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveAdditive(Axis := AxisAdditive, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveAdditive.Active);
MoveAdditive(Axis := AxisAdditive, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveAdditive.Done);
ReadActualAdditive(Axis := AxisAdditive, Enable := TRUE);
ASSERT_TRUE(ReadActualAdditive.Position = REAL#20.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_move_velocity_participates_in_abort_and_buffer_queue
VAR
    AxisAbort : AXIS_REF;
    AxisBuffered : AXIS_REF;
    SeedAbort : TRUST_MOTION_TestAxisSeed;
    SeedBuffered : TRUST_MOTION_TestAxisSeed;
    MoveVelocityAbort : MC_MoveVelocity;
    MoveAbort : MC_MoveAbsolute;
    MoveActiveBuffered : MC_MoveAbsolute;
    MoveVelocityBuffered : MC_MoveVelocity;
    ReadStatusBuffered : MC_ReadStatus;
END_VAR

AxisAbort.AxisId := UDINT#153;
AxisAbort.InternalIndex := UINT#18;
SeedAbort(Axis := AxisAbort, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveVelocityAbort(Axis := AxisAbort, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocityAbort.Active);
ASSERT_TRUE(MoveVelocityAbort.InVelocity);
MoveAbort(Axis := AxisAbort, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#12.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbort.Active);
MoveVelocityAbort(Axis := AxisAbort, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocityAbort.CommandAborted);
ASSERT_FALSE(MoveVelocityAbort.InVelocity);
ASSERT_FALSE(MoveVelocityAbort.Active);

AxisBuffered.AxisId := UDINT#154;
AxisBuffered.InternalIndex := UINT#19;
SeedBuffered(Axis := AxisBuffered, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
MoveActiveBuffered(Axis := AxisBuffered, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#16.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveVelocityBuffered(Axis := AxisBuffered, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveVelocityBuffered.Busy);
ASSERT_FALSE(MoveVelocityBuffered.Active);
MoveActiveBuffered(Axis := AxisBuffered, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#16.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveVelocityBuffered(Axis := AxisBuffered, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveVelocityBuffered.Active);
ASSERT_TRUE(MoveVelocityBuffered.InVelocity);
ReadStatusBuffered(Axis := AxisBuffered, Enable := TRUE);
ASSERT_TRUE(ReadStatusBuffered.ContinuousMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_software_limits_clamp_position_target_commands
VAR
    AxisAbsoluteClamped : AXIS_REF;
    AxisRelativeClamped : AXIS_REF;
    AxisLimitDisabled : AXIS_REF;
    SeedAbsolute : TRUST_MOTION_TestAxisSeed;
    SeedRelative : TRUST_MOTION_TestAxisSeed;
    SeedDisabled : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    WriteParameterAbsolute : MC_WriteParameter;
    WriteBoolAbsolute : MC_WriteBoolParameter;
    MoveAbsolute : MC_MoveAbsolute;
    ReadActualAbsolute : MC_ReadActualPosition;
    WriteParameterRelative : MC_WriteParameter;
    WriteBoolRelative : MC_WriteBoolParameter;
    MoveRelative : MC_MoveRelative;
    ReadActualRelative : MC_ReadActualPosition;
    WriteParameterDisabled : MC_WriteParameter;
    MoveAbsoluteDisabled : MC_MoveAbsolute;
    ReadActualDisabled : MC_ReadActualPosition;
END_VAR

Constants();
AxisAbsoluteClamped.AxisId := UDINT#156;
AxisAbsoluteClamped.InternalIndex := UINT#14;
SeedAbsolute(
    Axis := AxisAbsoluteClamped,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
WriteParameterAbsolute(Axis := AxisAbsoluteClamped, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#25.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameterAbsolute(Axis := AxisAbsoluteClamped, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#25.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolAbsolute(Axis := AxisAbsoluteClamped, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolAbsolute(Axis := AxisAbsoluteClamped, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveAbsolute(Axis := AxisAbsoluteClamped, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.Error);
MoveAbsolute(Axis := AxisAbsoluteClamped, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolute.Done);
ReadActualAbsolute(Axis := AxisAbsoluteClamped, Enable := TRUE);
ASSERT_TRUE(ReadActualAbsolute.Position = REAL#25.0);

AxisRelativeClamped.AxisId := UDINT#157;
AxisRelativeClamped.InternalIndex := UINT#15;
SeedRelative(
    Axis := AxisRelativeClamped,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
WriteParameterRelative(Axis := AxisRelativeClamped, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitNeg, Value := REAL#0.0 - REAL#5.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameterRelative(Axis := AxisRelativeClamped, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitNeg, Value := REAL#0.0 - REAL#5.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolRelative(Axis := AxisRelativeClamped, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitNeg, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolRelative(Axis := AxisRelativeClamped, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitNeg, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveRelative(Axis := AxisRelativeClamped, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#0.0 - REAL#30.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveRelative.Active);
ASSERT_FALSE(MoveRelative.Error);
MoveRelative(Axis := AxisRelativeClamped, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#0.0 - REAL#30.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveRelative.Done);
ReadActualRelative(Axis := AxisRelativeClamped, Enable := TRUE);
ASSERT_TRUE(ReadActualRelative.Position = REAL#0.0 - REAL#5.0);

AxisLimitDisabled.AxisId := UDINT#158;
AxisLimitDisabled.InternalIndex := UINT#16;
SeedDisabled(
    Axis := AxisLimitDisabled,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
WriteParameterDisabled(Axis := AxisLimitDisabled, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#25.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameterDisabled(Axis := AxisLimitDisabled, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#25.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveAbsoluteDisabled(Axis := AxisLimitDisabled, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsoluteDisabled.Active);
ASSERT_FALSE(MoveAbsoluteDisabled.Error);
MoveAbsoluteDisabled(Axis := AxisLimitDisabled, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsoluteDisabled.Done);
ReadActualDisabled(Axis := AxisLimitDisabled, Enable := TRUE);
ASSERT_TRUE(ReadActualDisabled.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_move_absolute_final_position_semantics
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    MoveAbsolute : MC_MoveAbsolute;
    ReadActualPosition : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#125;
Axis.InternalIndex := UINT#29;
Seed(
    Axis := Axis,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcStandstill,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
MoveAbsolute(
    Axis := Axis,
    Execute := TRUE,
    ContinuousUpdate := FALSE,
    Position := REAL#42.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveAbsolute.Busy);
ASSERT_TRUE(MoveAbsolute.Active);
ASSERT_FALSE(MoveAbsolute.Done);
MoveAbsolute(
    Axis := Axis,
    Execute := FALSE,
    ContinuousUpdate := FALSE,
    Position := REAL#42.0,
    Velocity := REAL#8.0,
    Acceleration := REAL#4.0,
    Deceleration := REAL#4.0,
    Jerk := REAL#1.0,
    Direction := MC_DIRECTION#mcCurrentDirection,
    BufferMode := MC_BUFFER_MODE#mcAborting
);
ASSERT_TRUE(MoveAbsolute.Done);
ReadActualPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadActualPosition.Position = REAL#42.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_home_from_nonstandstill_entry_state
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Home : MC_Home;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#126;
Axis.InternalIndex := UINT#30;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcDiscreteMotion, ApplyPowerStage := TRUE, PowerStage := TRUE);
Home(Axis := Axis, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Busy);
ASSERT_TRUE(Home.Active);
ASSERT_FALSE(Home.Error);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Homing);
Home(Axis := Axis, Execute := FALSE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Home.Done);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_end_to_end_conformance_scenario
VAR
    AxisPowerMotion : AXIS_REF;
    AxisHaltStop : AXIS_REF;
    AxisFaultReset : AXIS_REF;
    SeedPowerMotion : TRUST_MOTION_TestAxisSeed;
    SeedHaltStop : TRUST_MOTION_TestAxisSeed;
    SeedFaultReset : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    PowerPowerMotion : MC_Power;
    WriteParameterPowerMotion : MC_WriteParameter;
    WriteBoolPowerMotion : MC_WriteBoolParameter;
    MoveAbsolutePowerMotion : MC_MoveAbsolute;
    ReadStatusPowerMotion : MC_ReadStatus;
    ReadActualPositionPowerMotion : MC_ReadActualPosition;
    MoveVelocityHalt : MC_MoveVelocity;
    MoveVelocityStop : MC_MoveVelocity;
    HaltHaltStop : MC_Halt;
    StopHaltStop : MC_Stop;
    ReadStatusHaltStop : MC_ReadStatus;
    MoveAbsoluteFaultReset : MC_MoveAbsolute;
    ReadStatusFaultReset : MC_ReadStatus;
    ReadAxisErrorFaultReset : MC_ReadAxisError;
    ResetFaultReset : MC_Reset;
END_VAR

Constants();

AxisPowerMotion.AxisId := UDINT#159;
AxisPowerMotion.InternalIndex := UINT#17;
SeedPowerMotion(
    Axis := AxisPowerMotion,
    ResetDefaults := TRUE,
    ApplyState := TRUE,
    State := MC_AXIS_STATUS#mcDisabled,
    ApplyPowerStage := TRUE,
    PowerStage := FALSE,
    ApplyActuals := TRUE,
    ActualPosition := REAL#10.0,
    SetPosition := REAL#10.0,
    CommandedPosition := REAL#10.0,
    ActualVelocity := REAL#0.0,
    SetVelocity := REAL#0.0,
    CommandedVelocity := REAL#0.0,
    ActualTorque := REAL#0.0
);
PowerPowerMotion(Axis := AxisPowerMotion, Enable := TRUE);
ASSERT_TRUE(PowerPowerMotion.Status);
ReadStatusPowerMotion(Axis := AxisPowerMotion, Enable := TRUE);
ASSERT_TRUE(ReadStatusPowerMotion.Standstill);
WriteParameterPowerMotion(Axis := AxisPowerMotion, Execute := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#8.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameterPowerMotion.Done);
WriteParameterPowerMotion(Axis := AxisPowerMotion, Execute := FALSE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#8.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameterPowerMotion(Axis := AxisPowerMotion, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#30.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameterPowerMotion.Done);
WriteParameterPowerMotion(Axis := AxisPowerMotion, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#30.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteBoolPowerMotion(Axis := AxisPowerMotion, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteBoolPowerMotion.Done);
WriteBoolPowerMotion(Axis := AxisPowerMotion, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveAbsolutePowerMotion(Axis := AxisPowerMotion, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#8.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolutePowerMotion.Active);
MoveAbsolutePowerMotion(Axis := AxisPowerMotion, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#8.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsolutePowerMotion.Done);
ReadActualPositionPowerMotion(Axis := AxisPowerMotion, Enable := TRUE);
ASSERT_TRUE(ReadActualPositionPowerMotion.Position = REAL#30.0);

AxisHaltStop.AxisId := UDINT#160;
AxisHaltStop.InternalIndex := UINT#18;
SeedHaltStop(Axis := AxisHaltStop, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyPowerStage := TRUE, PowerStage := TRUE);
MoveVelocityHalt(Axis := AxisHaltStop, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#4.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocityHalt.InVelocity);
HaltHaltStop(Axis := AxisHaltStop, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HaltHaltStop.Active);
HaltHaltStop(Axis := AxisHaltStop, Execute := FALSE, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HaltHaltStop.Done);
ReadStatusHaltStop(Axis := AxisHaltStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusHaltStop.Standstill);
MoveVelocityStop(Axis := AxisHaltStop, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#3.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveVelocityStop.InVelocity);
StopHaltStop(Axis := AxisHaltStop, Execute := TRUE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ASSERT_FALSE(StopHaltStop.Busy);
ASSERT_TRUE(StopHaltStop.Done);
ReadStatusHaltStop(Axis := AxisHaltStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusHaltStop.Stopping);
StopHaltStop(Axis := AxisHaltStop, Execute := FALSE, Deceleration := REAL#2.0, Jerk := REAL#1.0);
ReadStatusHaltStop(Axis := AxisHaltStop, Enable := TRUE);
ASSERT_TRUE(ReadStatusHaltStop.Standstill);

AxisFaultReset.AxisId := UDINT#161;
AxisFaultReset.InternalIndex := UINT#19;
SeedFaultReset(Axis := AxisFaultReset, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill, ApplyPowerStage := TRUE, PowerStage := TRUE);
MoveAbsoluteFaultReset(Axis := AxisFaultReset, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#22.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsoluteFaultReset.Active);
SeedFaultReset(Axis := AxisFaultReset, ResetDefaults := FALSE, ApplyState := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
MoveAbsoluteFaultReset(Axis := AxisFaultReset, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#22.0, Velocity := REAL#6.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveAbsoluteFaultReset.Error);
ASSERT_TRUE(MoveAbsoluteFaultReset.ErrorID = WORD#16#0200);
ReadStatusFaultReset(Axis := AxisFaultReset, Enable := TRUE);
ASSERT_TRUE(ReadStatusFaultReset.ErrorStop);
ReadAxisErrorFaultReset(Axis := AxisFaultReset, Enable := TRUE);
ASSERT_TRUE(ReadAxisErrorFaultReset.Valid);
ASSERT_TRUE(ReadAxisErrorFaultReset.AxisErrorID = WORD#16#0200);
ResetFaultReset(Axis := AxisFaultReset, Execute := TRUE);
ASSERT_TRUE(ResetFaultReset.Done);
ResetFaultReset(Axis := AxisFaultReset, Execute := FALSE);
ReadStatusFaultReset(Axis := AxisFaultReset, Enable := TRUE);
ASSERT_TRUE(ReadStatusFaultReset.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_dynamic_max_parameter_rejections
VAR
    Axis : AXIS_REF;
    Constants : MC_Constants;
    WriteParameter : MC_WriteParameter;
END_VAR

Axis.AxisId := UDINT#127;
Axis.InternalIndex := UINT#31;
Constants();
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#0.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxVelocityAppl, Value := REAL#0.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#0.0 - REAL#1.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxAccelerationAppl, Value := REAL#0.0 - REAL#1.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxDecelerationAppl, Value := REAL#0.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxDecelerationAppl, Value := REAL#0.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteParameter(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_MaxJerkAppl, Value := REAL#0.0 - REAL#1.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(WriteParameter.Error);
ASSERT_TRUE(WriteParameter.ErrorID = WORD#16#0001);
WriteParameter(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_MaxJerkAppl, Value := REAL#0.0 - REAL#1.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_stop_is_aborted_only_by_a_power_off
(* PLCopen Part 1 §3.3: MC_Stop's CommandAborted means 'Command is aborted by switching off power
   (only possibility to abort)'. The power goes off and on again while the stop is held, between
   two calls of the stop: the stop then reports CommandAborted with Done FALSE, the axis is in
   Standstill and not taken back to Stopping although Execute is still high, and a move is
   accepted. Catches a stop that keeps Done after a power off, and one that holds the axis again
   when the power returns (G348c review). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Stop : MC_Stop;
    Move : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1214;
Axis.InternalIndex := UINT#18;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
Power(Axis := Axis, Enable := FALSE);
Power(Axis := Axis, Enable := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.CommandAborted);
ASSERT_FALSE(Stop.Done);
ASSERT_FALSE(Stop.Busy);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_stop_holds_buffered_commands_until_released
(* PLCopen Part 1 §3.3 and Table 4. The stop aborts the active move and the move buffered behind it,
   and the axis stands at velocity zero. A move buffered while the stop is held is accepted and
   waits Busy, as the axis executes no other motion while stopping and MC_Stop 'can be followed by a
   buffered command' that starts at 'Done AND NOT Execute'; after the release it runs to its
   position, 30.0. A move issued with mcAborting meanwhile is refused with mcERR_InvalidState.
   Catches a stop that leaves a queued move to start, and a buffered command that is refused or
   started while the axis is stopping (G348c review). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    First : MC_MoveAbsolute;
    Queued : MC_MoveAbsolute;
    Later : MC_MoveAbsolute;
    Rejected : MC_MoveRelative;
    Stop : MC_Stop;
    ReadStatus : MC_ReadStatus;
    ReadVelocity : MC_ReadActualVelocity;
    ReadPosition : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1215;
Axis.InternalIndex := UINT#19;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Queued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Queued.Busy);
ASSERT_FALSE(Queued.Active);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.CommandAborted);
Queued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Queued.CommandAborted);
ASSERT_FALSE(Queued.Busy);
ReadVelocity(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadVelocity.Velocity = REAL#0.0);
Later(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Later.Busy);
ASSERT_FALSE(Later.Active);
ASSERT_FALSE(Later.Error);
Rejected(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Rejected.Error);
ASSERT_EQUAL(WORD#16#0100, Rejected.ErrorID);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
Later(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Later.Busy);
ASSERT_FALSE(Later.Active);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
Later(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Later.Active);
Queued(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Queued.Active);
ASSERT_FALSE(Queued.Busy);
Later(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Later.Done);
ReadPosition(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadPosition.Position = REAL#30.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_axis_error_while_stopping_enters_errorstop
(* PLCopen Part 1 §2.1: an axis error takes the axis to ErrorStop from any state, Stopping included.
   While a stop holds the axis, the error takes it to ErrorStop at the stop's next call; MC_Reset
   then returns it to Stopping, as the stop still holds it (§3.3 Note 2), where a move is refused;
   the stop's release takes it to Standstill, and a move is accepted. Catches an axis error that
   waits in Stopping until the next move, and a reset that frees an axis a stop still holds (G348c
   review). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Stop : MC_Stop;
    Reset : MC_Reset;
    Move : MC_MoveAbsolute;
    ReadStatus : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1216;
Axis.InternalIndex := UINT#20;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Stop(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.ErrorStop);
Reset(Axis := Axis, Execute := TRUE);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Stopping);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Error);
ASSERT_EQUAL(WORD#16#0100, Move.ErrorID);
Stop(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ReadStatus(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadStatus.Standstill);
Move(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_lost_abort_record_reports_the_axis_error
(* As the lost-record test before, with an axis error pending when the power goes off: the power off
   takes the axis to ErrorStop and ends the on-going commands with Error and that error (PLCopen
   Part 1 §2.1; 'The Error output of applicable aborted FBs are SET'). A relative move and a halt
   buffered behind it, whose records are lost, end with Error and 16#0600, as a recorded one would,
   and not with CommandAborted. Catches a lost record that reports an abort by an axis error as a
   plain abort (G348f review). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    MoveA : MC_MoveAbsolute;
    MoveB : MC_MoveAbsolute;
    MoveC : MC_MoveAbsolute;
    MoveD : MC_MoveRelative;
    Queued : MC_Halt;
END_VAR

Axis.AxisId := UDINT#1217;
Axis.InternalIndex := UINT#21;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
MoveA(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveB(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#11.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveC(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#12.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveD(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#3.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveD.Active);
Queued(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Queued.Busy);
ASSERT_FALSE(Queued.Active);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0600);
Power(Axis := Axis, Enable := FALSE);
MoveD(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#3.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveD.Error);
ASSERT_EQUAL(WORD#16#0600, MoveD.ErrorID);
ASSERT_FALSE(MoveD.CommandAborted);
ASSERT_FALSE(MoveD.Busy);
Queued(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Queued.Error);
ASSERT_EQUAL(WORD#16#0600, Queued.ErrorID);
ASSERT_FALSE(Queued.CommandAborted);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_retriggered_block_frees_its_previous_record
(* A block re-triggered with mcAborting while its previous command waits in the queue aborts that
   command and reports only its new one (PLCopen Part 1 §2.4.1: a rising edge of Execute starts a
   new command), so the kernel keeps no record of the previous one for it. Three such re-triggers,
   each followed by the aborted holder reading its own record, leave the kernel's three records
   free. Catches records that pile up with each re-trigger until a later abort loses its record
   (G348f review). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    Holder : MC_MoveAbsolute;
    Retriggered : MC_MoveAbsolute;
    Probe : TRUST_MOTION_TestAxisQueueProbe;
    Round : INT;
END_VAR

Axis.AxisId := UDINT#1218;
Axis.InternalIndex := UINT#22;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
FOR Round := 1 TO 3 DO
    Holder(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
    ASSERT_TRUE(Holder.Active);
    Retriggered(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
    ASSERT_TRUE(Retriggered.Busy);
    ASSERT_FALSE(Retriggered.Active);
    Retriggered(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
    Retriggered(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#21.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
    ASSERT_TRUE(Retriggered.Active);
    Holder(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
    ASSERT_TRUE(Holder.CommandAborted);
    Holder(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
    Retriggered(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#21.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
    ASSERT_TRUE(Retriggered.Done);
END_FOR;
Probe(Axis := Axis);
ASSERT_EQUAL(UINT#0, Probe.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Probe.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Probe.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_full_queue_error_does_not_stick_to_the_block
(* A buffered move refused because the queue is full ends in Error with 16#0400. When the queue has
   room again, the same block's next buffered move is accepted and waits Busy, without Error.
   Catches a request whose earlier error is reported again for a command the kernel accepted, which
   leaves that command running with no block to own it (G348f review). *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Power : MC_Power;
    First : MC_MoveAbsolute;
    Second : MC_MoveAbsolute;
    Third : MC_MoveAbsolute;
    Fourth : MC_MoveAbsolute;
END_VAR

Axis.AxisId := UDINT#1219;
Axis.InternalIndex := UINT#23;
Seed(Axis := Axis, ResetDefaults := TRUE);
Power(Axis := Axis, Enable := TRUE);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Second(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
Third(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
Fourth(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Fourth.Error);
ASSERT_EQUAL(WORD#16#0400, Fourth.ErrorID);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Second(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Second.Active);
Fourth(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
Fourth(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Fourth.Busy);
ASSERT_FALSE(Fourth.Error);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_buffered_additive_move_stays_inside_the_software_limits
(* docs/PLCOPEN_DECISIONS.md, 2026-04-11: enabled SWLimitPos and SWLimitNeg clamp the accepted
   position targets of MC_MoveAdditive as those of the other position commands. A buffered
   MC_MoveAdditive that starts after MoveFirst reaches 90 adds its 50 to 90 and stops at the
   positive limit, 100. Catches the additive target that skips the clamp when the move starts from
   the buffer: the axis reaches 140, past its software limit. *)
VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Constants : MC_Constants;
    WriteLimit : MC_WriteParameter;
    WriteEnable : MC_WriteBoolParameter;
    MoveFirst : MC_MoveAbsolute;
    MoveAdditive : MC_MoveAdditive;
    ReadActual : MC_ReadActualPosition;
END_VAR

Constants();
Axis.AxisId := UDINT#1479;
Axis.InternalIndex := UINT#23;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
WriteLimit(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#100.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteLimit(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#100.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteEnable(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteEnable(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveFirst(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#90.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveFirst.Active);
MoveAdditive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#50.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveAdditive.Busy);
ASSERT_FALSE(MoveAdditive.Active);
MoveFirst(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#90.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveFirst.Done);
MoveAdditive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#50.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveAdditive.Active);
MoveAdditive(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#50.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(MoveAdditive.Done);
ReadActual(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(ReadActual.Position = REAL#100.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_series_of_buffered_moves_on_one_instance_runs_every_move
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   The previous action still runs (docs/PLCOPEN_DECISIONS.md, 2026-12-06, G476): Series's move by
   20, buffered behind First's move to 10, and then its move by 30. A call with Execute FALSE ends a
   command that has started (docs/PLCOPEN_DEVIATIONS.md, 2026-07-26), so Series's call after First
   has ended runs the move by 20 without feedback and the move by 30 with Done: 10 + 20 + 30 = 60.
   Catches the stall, in which the block forgets its queued move by 20, which then holds the axis's
   active slot for ever (Series stays Busy, the axis at 10), and a dropped previous move (40). *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1480;
Axis.InternalIndex := UINT#24;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Error);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#60.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_full_buffer_refuses_the_new_execute_and_the_moves_before_it_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   With First's move active, Series's moves by 20 and by 30 fill the buffer, which holds two
   commands. Series's third Execute is refused with the full buffer's 16#0400 and reports only that
   error; the moves by 20 and by 30 run on without feedback after First's move: 10 + 20 + 30 = 60.
   Catches a refusal that forgets the queued previous move (the axis stalls at 10), and a block that
   reports a previous move beside the error (Busy, Active or Done with Error). *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1481;
Axis.InternalIndex := UINT#25;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#40.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0400, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#40.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#60.0);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#40.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.Done);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_new_execute_runs_the_previous_move_that_became_active_first
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   First's move ends while Series's move by 20 waits in the buffer. Series's new Execute promotes
   that move at the top of its call, before the block has started it; the new Execute releases it,
   and it runs at once, without feedback, from 10 to 30. The new move by 30, buffered behind it,
   starts at Series's next call and ends there: 60. Catches a release that runs only a queued
   command: the promoted move by 20 holds the axis's active slot for ever, Series stays Busy and the
   axis at 10. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Read : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1482;
Axis.InternalIndex := UINT#26;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#60.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_an_aborting_new_execute_ends_the_previous_move_without_feedback
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   §2.4.2: "A command in a non-buffered mode acts immediately, even if this interrupts another
   motion. The buffer is cleared." Figure 21, Note 1: "the 'CommandAborted' is not visible here,
   because the new command works on the same instance". Series's move by 20 has become active but
   has not started when Series's aborting move by 30 comes: the move by 20 never runs, and the move
   by 30 starts from 10 and ends at 40, with no CommandAborted for the previous move. Catches a
   release ahead of an aborting request, which runs the move by 20 first: 10 + 20 + 30 = 60. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Read : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1483;
Axis.InternalIndex := UINT#27;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.CommandAborted);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_absolute_move_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's move to 20, buffered behind First's move to 10, keeps its place when Series's new
   Execute is refused for a negative acceleration (16#0001): the block reports only that error, and
   the move to 20 runs without feedback when First's move has ended: it ends at 20, with its own
   acceleration 3, deceleration 4 and jerk 5 (First's zeros resolved to the maxima 50, 50 and 25).
   Catches a refused new Execute that forgets the previous command (the axis stays at 10) or keeps
   reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveAbsolute;
    Read : MC_ReadActualPosition;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#1484;
Axis.InternalIndex := UINT#28;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_relative_move_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's move by 20, buffered behind First's move to 10, keeps its place when Series's new
   Execute is refused for a negative acceleration (16#0001): the block reports only that error, and
   the move by 20 runs without feedback when First's move has ended: it ends at 10 + 20 = 30, with
   its own acceleration 3, deceleration 4 and jerk 5 (First's zeros resolved to the maxima 50, 50
   and 25). Catches a refused new Execute that forgets the previous command (the axis stays at 10)
   or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Read : MC_ReadActualPosition;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#1485;
Axis.InternalIndex := UINT#29;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_additive_move_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's move by 20, buffered behind First's move to 10, keeps its place when Series's new
   Execute is refused for a negative acceleration (16#0001): the block reports only that error, and
   the move by 20 runs without feedback when First's move has ended: it ends at 10 + 20 = 30, with
   its own acceleration 3, deceleration 4 and jerk 5 (First's zeros resolved to the maxima 50, 50
   and 25). Catches a refused new Execute that forgets the previous command (the axis stays at 10)
   or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveAdditive;
    Read : MC_ReadActualPosition;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#1486;
Axis.InternalIndex := UINT#30;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_velocity_move_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's velocity move at 7, buffered behind First's move to 10, keeps its place when Series's
   new Execute is refused for a negative acceleration (16#0001): the block reports only that error,
   and the velocity move at 7 runs without feedback when First's move has ended: it starts with its
   own acceleration 3, deceleration 4 and jerk 5 (First's zeros resolved to the maxima 50, 50 and
   25), and ends in Standstill. Catches a refused new Execute that forgets the previous command (the
   dynamics stay at 50, 50 and 25) or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveVelocity;
    Probe : TRUST_MOTION_TestAxisProbe;
    Status : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1487;
Axis.InternalIndex := UINT#31;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#7.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Velocity := REAL#7.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#7.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.InVelocity);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#7.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.InVelocity);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Velocity := REAL#7.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.InVelocity);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_continuous_absolute_move_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's continuous move to 20, buffered behind First's move to 10, keeps its place when Series's
   new Execute is refused for a negative acceleration (16#0001): the block reports only that error,
   and the continuous move to 20 runs without feedback when First's move has ended: it ends at 20 in
   Standstill, with its own acceleration 3, deceleration 4 and jerk 5 (First's zeros resolved to the
   maxima 50, 50 and 25). Catches a refused new Execute that forgets the previous command (the axis
   stays at 10) or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveContinuousAbsolute;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#1488;
Axis.InternalIndex := UINT#24;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.InEndVelocity);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.InEndVelocity);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#30.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.InEndVelocity);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#20.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_continuous_relative_move_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's continuous move by 20, buffered behind First's move to 10, keeps its place when Series's
   new Execute is refused for a negative acceleration (16#0001): the block reports only that error,
   and the continuous move by 20 runs without feedback when First's move has ended: it ends at 10 +
   20 = 30 in Standstill, with its own acceleration 3, deceleration 4 and jerk 5 (First's zeros
   resolved to the maxima 50, 50 and 25). Catches a refused new Execute that forgets the previous
   command (the axis stays at 10) or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveContinuousRelative;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
    Probe : TRUST_MOTION_TestAxisProbe;
END_VAR

Axis.AxisId := UDINT#1489;
Axis.InternalIndex := UINT#25;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.InEndVelocity);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.InEndVelocity);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#30.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.InEndVelocity);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#30.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#3.0);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#4.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#5.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_halt_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's halt with a deceleration of 6 and a jerk of 7, buffered behind First's move to 10, keeps
   its place when Series's new Execute is refused for a negative deceleration (16#0001): the block
   reports only that error, and the halt with a deceleration of 6 and a jerk of 7 runs without
   feedback when First's move has ended: it starts, which sets the acceleration to 0 and takes its
   deceleration of 6 and jerk of 7 (First's zeros resolved to the maxima 50 and 25), and ends in
   Standstill. Catches a refused new Execute that forgets the previous command (the deceleration and
   the jerk stay at 50 and 25) or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_Halt;
    Probe : TRUST_MOTION_TestAxisProbe;
    Status : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1490;
Axis.InternalIndex := UINT#26;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, Deceleration := REAL#6.0, Jerk := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, Deceleration := REAL#6.0, Jerk := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, Deceleration := REAL#-1.0, Jerk := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, Deceleration := REAL#-1.0, Jerk := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, Deceleration := REAL#-1.0, Jerk := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.Done);
Probe(Axis := Axis);
ASSERT_TRUE(Probe.ResolvedDeceleration = REAL#6.0);
ASSERT_TRUE(Probe.ResolvedJerk = REAL#7.0);
ASSERT_TRUE(Probe.ResolvedAcceleration = REAL#0.0);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_homing_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's homing to 5, buffered behind First's move to 10, keeps its place when Series's new
   Execute is refused for an unsupported buffer mode (16#0500): the block reports only that error,
   and the homing to 5 runs without feedback when First's move has ended: the axis is homed at 5.
   Catches a refused new Execute that forgets the previous command (the axis stays at 10 and not
   homed) or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_Home;
    Read : MC_ReadActualPosition;
    Info : MC_ReadAxisInfo;
END_VAR

Axis.AxisId := UDINT#1491;
Axis.InternalIndex := UINT#27;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0500, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_FALSE(Series.Error);
ASSERT_FALSE(Series.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Info(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Info.IsHomed);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_parameter_write_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's queued write of 50 to SWLimitPos, buffered behind First's move to 10, keeps its place
   when Series's new Execute is refused for the unsupported mcDelayed (16#0500): the block reports
   only that error, and the queued write of 50 to SWLimitPos runs without feedback when First's move
   has ended: SWLimitPos reads 50. Catches a refused new Execute that forgets the previous command
   (SWLimitPos keeps its default, 1000) or keeps reporting it beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_WriteParameter;
    Constants : MC_Constants;
    ReadParameter : MC_ReadParameter;
END_VAR

Axis.AxisId := UDINT#1492;
Axis.InternalIndex := UINT#28;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Constants();
Series(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#50.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#50.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#70.0, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0500, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#70.0, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#70.0, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
ReadParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParameter.Value = REAL#50.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_refused_new_execute_lets_the_previous_bool_parameter_write_run_on
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   Series's queued write of TRUE to EnableLimitPos, buffered behind First's move to 10, keeps its
   place when Series's new Execute is refused for the unsupported mcDelayed (16#0500): the block
   reports only that error, and the queued write of TRUE to EnableLimitPos runs without feedback
   when First's move has ended: EnableLimitPos reads TRUE. Catches a refused new Execute that
   forgets the previous command (EnableLimitPos keeps its default, FALSE) or keeps reporting it
   beside the error. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_WriteBoolParameter;
    Constants : MC_Constants;
    ReadBoolParameter : MC_ReadBoolParameter;
END_VAR

Axis.AxisId := UDINT#1493;
Axis.InternalIndex := UINT#29;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Constants();
Series(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(Series.Busy);
Series(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0500, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Series(Axis := Axis, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(Series.Error);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
Series(Axis := Axis, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
ReadBoolParameter(Axis := Axis, Enable := TRUE, ParameterNumber := Constants.PN_EnableLimitPos);
ASSERT_TRUE(ReadBoolParameter.Value);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_released_command_that_a_buffer_clear_ends_leaves_no_abort_record
(* §2.4.2: "A command in a non-buffered mode acts immediately, even if this interrupts another
   motion. The buffer is cleared." Series's move by 20, buffered behind First's move, is released
   by Series's refused new Execute; Other's aborting move then aborts First's move and clears the
   buffer. The kernel records First's abort, which First's next call reports and frees, and keeps
   no record for the released move, which no block reports (§2.4.1). So no record is left. Catches
   a released command that leaves a record no block frees: the kernel keeps three, and each one
   left takes the place of a later abort's. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Other : MC_MoveAbsolute;
    Queue : TRUST_MOTION_TestAxisQueueProbe;
END_VAR

Axis.AxisId := UDINT#1494;
Axis.InternalIndex := UINT#30;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
Other(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Other.Active);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.CommandAborted);
Queue(Axis := Axis);
ASSERT_EQUAL(UINT#0, Queue.Aborted0CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted1CommandID);
ASSERT_EQUAL(UINT#0, Queue.Aborted2CommandID);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_released_command_that_meets_an_axis_error_stops_the_axis_in_errorstop
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it
   finished (as a series of commands on the same instance), the FB won't return any feedback,
   like 'Done' or 'CommandAborted', for the previous action."
   A released command meets an axis error at its start as its block's own start would: the axis goes
   to ErrorStop where it is, and the command buffered behind it ends with Error and the axis error,
   as in plcopen_motion_single_axis_buffered_commands_report_error_after_active_fault. Series's move
   by 20, released by Series's refused new Execute, starts when First's move has ended at 10, after
   the axis error 16#0200 came: the axis stays at 10 in ErrorStop, Other's buffered move to 50 ends
   with Error and 16#0200, and Series reports only its own refusal (16#0001). Catches a kernel that
   ends a released command despite the axis error (the axis at 30), and a block that reports the
   error of the command it released. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    Other : MC_MoveAbsolute;
    Read : MC_ReadActualPosition;
    Status : MC_ReadStatus;
END_VAR

Axis.AxisId := UDINT#1495;
Axis.InternalIndex := UINT#31;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
Other(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Other.Busy);
ASSERT_FALSE(Other.Active);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Done);
Seed(Axis := Axis, ResetDefaults := FALSE, ApplyState := FALSE, ApplyPowerStage := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Other(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Other.Error);
ASSERT_EQUAL(WORD#16#0200, Other.ErrorID);
ASSERT_FALSE(Other.Busy);
ASSERT_FALSE(Other.CommandAborted);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.ErrorStop);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
Series(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#-1.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0001, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_an_absolute_move_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's move to 20 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_MoveAbsolute;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
END_VAR

AxisA.AxisId := UDINT#1601;
AxisA.InternalIndex := UINT#2;
AxisB.AxisId := UDINT#1602;
AxisB.InternalIndex := UINT#3;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#20.0);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Position := REAL#40.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Position := REAL#50.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#50.0);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_relative_move_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's move by 20 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_MoveRelative;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
END_VAR

AxisA.AxisId := UDINT#1603;
AxisA.InternalIndex := UINT#4;
AxisB.AxisId := UDINT#1604;
AxisB.InternalIndex := UINT#5;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#30.0);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#35.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Distance := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Distance := REAL#50.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#50.0);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_an_additive_move_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's additive move by 20 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_MoveAdditive;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
END_VAR

AxisA.AxisId := UDINT#1605;
AxisA.InternalIndex := UINT#6;
AxisB.AxisId := UDINT#1606;
AxisB.InternalIndex := UINT#7;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#30.0);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#35.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Distance := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Distance := REAL#50.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#50.0);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_velocity_move_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's velocity move at 7 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_MoveVelocity;
    VelA : MC_ReadActualVelocity;
    VelB : MC_ReadActualVelocity;
    ProbeA : TRUST_MOTION_TestAxisProbe;
    StatusA : MC_ReadStatus;
END_VAR

AxisA.AxisId := UDINT#1607;
AxisA.InternalIndex := UINT#8;
AxisB.AxisId := UDINT#1608;
AxisB.InternalIndex := UINT#9;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#7.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ASSERT_TRUE(Series.InVelocity);
VelA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(VelA.Velocity = REAL#7.0);
VelB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(VelB.Velocity = REAL#0.0);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.InVelocity);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Velocity := REAL#8.0, Acceleration := REAL#6.0, Deceleration := REAL#7.0, Jerk := REAL#8.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Velocity := REAL#9.0, Acceleration := REAL#3.0, Deceleration := REAL#4.0, Jerk := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ProbeA(Axis := AxisA);
ASSERT_TRUE(ProbeA.ResolvedAcceleration = REAL#6.0);
ASSERT_TRUE(ProbeA.ResolvedDeceleration = REAL#7.0);
ASSERT_TRUE(ProbeA.ResolvedJerk = REAL#8.0);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ASSERT_TRUE(Series.InVelocity);
VelB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(VelB.Velocity = REAL#9.0);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.InVelocity);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_continuous_absolute_move_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's continuous move to 20 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_MoveContinuousAbsolute;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    StatusA : MC_ReadStatus;
END_VAR

AxisA.AxisId := UDINT#1609;
AxisA.InternalIndex := UINT#10;
AxisB.AxisId := UDINT#1610;
AxisB.InternalIndex := UINT#11;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ASSERT_TRUE(Series.InEndVelocity);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#20.0);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Position := REAL#40.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Position := REAL#50.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ASSERT_TRUE(Series.InEndVelocity);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#50.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_continuous_relative_move_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's continuous move by 20 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_MoveContinuousRelative;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    StatusA : MC_ReadStatus;
END_VAR

AxisA.AxisId := UDINT#1611;
AxisA.InternalIndex := UINT#12;
AxisB.AxisId := UDINT#1612;
AxisB.InternalIndex := UINT#13;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#20.0, EndVelocity := REAL#4.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ASSERT_TRUE(Series.InEndVelocity);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#30.0);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#35.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Distance := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Distance := REAL#50.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#40.0);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ASSERT_TRUE(Series.InEndVelocity);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#50.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_halt_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's halt (deceleration 6) waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_Halt;
    ProbeA : TRUST_MOTION_TestAxisProbe;
    ProbeB : TRUST_MOTION_TestAxisProbe;
    StatusA : MC_ReadStatus;
END_VAR

AxisA.AxisId := UDINT#1613;
AxisA.InternalIndex := UINT#14;
AxisB.AxisId := UDINT#1614;
AxisB.InternalIndex := UINT#15;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Deceleration := REAL#6.0, Jerk := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ProbeA(Axis := AxisA);
ASSERT_TRUE(ProbeA.ResolvedDeceleration = REAL#6.0);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
ProbeB(Axis := AxisB);
ASSERT_TRUE(ProbeB.ResolvedDeceleration = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Deceleration := REAL#8.0, Jerk := REAL#9.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Deceleration := REAL#3.0, Jerk := REAL#4.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ProbeA(Axis := AxisA);
ASSERT_TRUE(ProbeA.ResolvedDeceleration = REAL#8.0);
ASSERT_TRUE(ProbeA.ResolvedJerk = REAL#9.0);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
ProbeB(Axis := AxisB);
ASSERT_TRUE(ProbeB.ResolvedDeceleration = REAL#3.0);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_homing_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's homing to 5 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_Home;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    InfoA : MC_ReadAxisInfo;
    InfoB : MC_ReadAxisInfo;
END_VAR

AxisA.AxisId := UDINT#1615;
AxisA.InternalIndex := UINT#16;
AxisB.AxisId := UDINT#1616;
AxisB.InternalIndex := UINT#17;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Position := REAL#5.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
ASSERT_FALSE(Series.CommandAborted);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#5.0);
InfoA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(InfoA.IsHomed);
InfoB(Axis := AxisB, Enable := TRUE);
ASSERT_FALSE(InfoB.IsHomed);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#0.0);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Position := REAL#7.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Active);
Series(Axis := AxisB, Execute := TRUE, Position := REAL#9.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Active);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#7.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Error);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Active);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#9.0);
InfoB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(InfoB.IsHomed);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_parameter_write_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's queued write of SWLimitPos 50 waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_WriteParameter;
    ReadParamA : MC_ReadParameter;
    ReadParamB : MC_ReadParameter;
    Constants : MC_Constants;
    LimitB : REAL;
END_VAR

AxisA.AxisId := UDINT#1617;
AxisA.InternalIndex := UINT#18;
AxisB.AxisId := UDINT#1618;
AxisB.InternalIndex := UINT#19;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
Constants();
ReadParamB(Axis := AxisB, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
LimitB := ReadParamB.Value;
ASSERT_TRUE(LimitB <> REAL#50.0);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#50.0, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Done);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadParamA(Axis := AxisA, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParamA.Value = REAL#50.0);
ReadParamB(Axis := AxisB, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParamB.Value = LimitB);
Series(Axis := AxisB, Execute := FALSE);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Value := REAL#60.0);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := TRUE, Value := REAL#70.0);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadParamA(Axis := AxisA, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParamA.Value = REAL#60.0);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Error);
ReadParamB(Axis := AxisB, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParamB.Value = REAL#70.0);
ReadParamA(Axis := AxisA, Enable := TRUE, ParameterNumber := Constants.PN_SWLimitPos);
ASSERT_TRUE(ReadParamA.Value = REAL#60.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_bool_parameter_write_keeps_the_axis_of_its_execute
(* A single-axis command keeps the axis of its Execute, and its block refuses a new Execute on another
   axis with mcERR_AxisChanged (16#0106) while that command still runs on its first axis; the refusal
   releases the command, which runs on there (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Series's queued write of EnablePosLagMonitoring TRUE waits on AxisA behind First's move to 10 when Series's Axis input changes to AxisB: the block follows it there, Busy, and starts and ends it on AxisA once First's
   move has ended, while AxisB never gets a command. A second command of Series waits on AxisA behind
   First's next move; a new Execute on AxisB is then refused with 16#0106, and the released command
   runs on AxisA when First's move has ended. A new Execute on AxisB is taken after that.
   Catches a block that follows its command on the axis of its call (it would report the command
   aborted, or take another block's command of the same number there, since numbers count per
   axis), one that starts buffered commands only on that axis (Series would wait for ever), one that
   takes the new Execute on AxisB, one that releases on AxisB (the command would hold AxisA for
   ever), and one that stays refused. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    QueueA : TRUST_MOTION_TestAxisQueueProbe;
    QueueB : TRUST_MOTION_TestAxisQueueProbe;
    First : MC_MoveAbsolute;
    Series : MC_WriteBoolParameter;
    ReadParamA : MC_ReadBoolParameter;
    ReadParamB : MC_ReadBoolParameter;
    Constants : MC_Constants;
END_VAR

AxisA.AxisId := UDINT#1619;
AxisA.InternalIndex := UINT#20;
AxisB.AxisId := UDINT#1620;
AxisB.InternalIndex := UINT#21;
SeedA(Axis := AxisA, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
SeedB(Axis := AxisB, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
Constants();
ReadParamB(Axis := AxisB, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_FALSE(ReadParamB.Value);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcQueued);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Busy);
ASSERT_FALSE(Series.Done);
ASSERT_FALSE(Series.Error);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Busy);
ReadParamA(Axis := AxisA, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_TRUE(ReadParamA.Value);
ReadParamB(Axis := AxisB, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_FALSE(ReadParamB.Value);
Series(Axis := AxisB, Execute := FALSE);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Series(Axis := AxisA, Execute := TRUE, Value := FALSE);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Series.Busy);
Series(Axis := AxisB, Execute := TRUE, Value := TRUE);
ASSERT_TRUE(Series.Error);
ASSERT_EQUAL(WORD#16#0106, Series.ErrorID);
ASSERT_FALSE(Series.Busy);
ASSERT_FALSE(Series.Done);
QueueB(Axis := AxisB);
ASSERT_EQUAL(UINT#0, QueueB.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueB.QueueDepth);
First(Axis := AxisA, Execute := FALSE);
ASSERT_TRUE(First.Done);
First(Axis := AxisA, Execute := FALSE);
ReadParamA(Axis := AxisA, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_FALSE(ReadParamA.Value);
QueueA(Axis := AxisA);
ASSERT_EQUAL(UINT#0, QueueA.ActiveCommandID);
ASSERT_EQUAL(UINT#0, QueueA.QueueDepth);
Series(Axis := AxisB, Execute := FALSE);
ASSERT_FALSE(Series.Busy);
Series(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Series.Done);
ASSERT_FALSE(Series.Error);
ReadParamB(Axis := AxisB, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_TRUE(ReadParamB.Value);
ReadParamA(Axis := AxisA, Enable := TRUE, ParameterNumber := Constants.PN_EnablePosLagMonitoring);
ASSERT_FALSE(ReadParamA.Value);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_stop_releases_the_axis_that_it_holds
(* MC_Stop holds the axis of its Execute in Stopping until Execute falls (PLCopen Part 1 v2.0 §3.3,
   Note 2), also when its Axis input changes meanwhile (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479).
   Stop holds AxisA, and Other holds AxisB. Stop's Axis input then changes to AxisB while its Execute
   stays TRUE, and its Execute then falls: that call ends Stop's hold of AxisA, which goes to
   Standstill, while AxisB stays in Stopping until Other's Execute falls.
   Catches a stop that releases the axis of its call: AxisB would leave Stopping while Other still
   holds it, and AxisA would stay in Stopping until a power off. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    PowerA : MC_Power;
    PowerB : MC_Power;
    Stop : MC_Stop;
    Other : MC_Stop;
    StatusA : MC_ReadStatus;
    StatusB : MC_ReadStatus;
END_VAR

AxisA.AxisId := UDINT#1640;
AxisA.InternalIndex := UINT#24;
AxisB.AxisId := UDINT#1641;
AxisB.InternalIndex := UINT#25;
SeedA(Axis := AxisA, ResetDefaults := TRUE);
SeedB(Axis := AxisB, ResetDefaults := TRUE);
PowerA(Axis := AxisA, Enable := TRUE);
PowerB(Axis := AxisB, Enable := TRUE);
Stop(Axis := AxisA, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
Other(Axis := AxisB, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Other.Done);
Stop(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Stop.Done);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Stopping);
Stop(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Stop.Done);
ASSERT_FALSE(Stop.CommandAborted);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.Standstill);
StatusB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(StatusB.Stopping);
Other(Axis := AxisB, Execute := FALSE);
ASSERT_TRUE(Other.Done);
StatusB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(StatusB.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_a_stop_follows_the_axis_that_it_holds
(* A stop's hold stays on the axis of its Execute (docs/PLCOPEN_DECISIONS.md, 2026-12-08, G479): an
   axis error there takes that axis from Stopping to ErrorStop (PLCopen Part 1 v2.0 §2.1), and a power
   off there, the only abort of a stop (§3.3), ends the stop with CommandAborted, also when the stop's
   Axis input has changed meanwhile. Stop holds AxisA; its Axis input changes to AxisB while its Execute
   stays TRUE; an axis error comes on AxisA, and AxisA goes to ErrorStop at Stop's next call while AxisB
   stays in Standstill; AxisA's power then goes off, and Stop reports CommandAborted.
   Catches a stop that checks the axis of its call for the axis error (AxisA would stay in Stopping
   with the error pending) or for the power off: then it reports an abort for a change of axis when
   the two axes' stop counts differ, and misses the power off of AxisA when they are equal. *)
VAR
    AxisA : AXIS_REF;
    AxisB : AXIS_REF;
    SeedA : TRUST_MOTION_TestAxisSeed;
    SeedB : TRUST_MOTION_TestAxisSeed;
    PowerA : MC_Power;
    PowerB : MC_Power;
    Stop : MC_Stop;
    StatusA : MC_ReadStatus;
    StatusB : MC_ReadStatus;
END_VAR

AxisA.AxisId := UDINT#1642;
AxisA.InternalIndex := UINT#26;
AxisB.AxisId := UDINT#1643;
AxisB.InternalIndex := UINT#27;
SeedA(Axis := AxisA, ResetDefaults := TRUE);
SeedB(Axis := AxisB, ResetDefaults := TRUE);
PowerA(Axis := AxisA, Enable := TRUE);
PowerB(Axis := AxisB, Enable := TRUE);
Stop(Axis := AxisA, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0);
ASSERT_TRUE(Stop.Done);
Stop(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Stop.Done);
ASSERT_FALSE(Stop.CommandAborted);
SeedA(Axis := AxisA, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#0200);
Stop(Axis := AxisB, Execute := TRUE);
StatusA(Axis := AxisA, Enable := TRUE);
ASSERT_TRUE(StatusA.ErrorStop);
StatusB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(StatusB.Standstill);
PowerA(Axis := AxisA, Enable := FALSE);
Stop(Axis := AxisB, Execute := TRUE);
ASSERT_TRUE(Stop.CommandAborted);
ASSERT_FALSE(Stop.Done);
StatusB(Axis := AxisB, Enable := TRUE);
ASSERT_TRUE(StatusB.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_relative_and_additive_moves_over_a_velocity_move_report_accelerating_only
(* PLCopen Part 1 v2.0, MC_ReadMotionState: ConstantVelocity "Velocity is constant", Accelerating
   "Increasing the absolute value of the velocity". A discrete move starts accelerating, as
   MC_MoveAbsolute's start sets. An aborting MC_MoveRelative and an aborting MC_MoveAdditive that
   take over a running MC_MoveVelocity, which runs at constant velocity, report Accelerating and no
   longer ConstantVelocity. Catches their old start, which left ConstantVelocity TRUE beside
   Accelerating. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Run : MC_MoveVelocity;
    Relative : MC_MoveRelative;
    Additive : MC_MoveAdditive;
    Motion : MC_ReadMotionState;
END_VAR

Axis.AxisId := UDINT#1496;
Axis.InternalIndex := UINT#24;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
Run(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Run.Active);
Motion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_TRUE(Motion.ConstantVelocity);
Relative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Relative.Active);
Motion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_TRUE(Motion.Accelerating);
ASSERT_FALSE(Motion.ConstantVelocity);
Relative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Relative.Done);
Run(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Run(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Run.Active);
Additive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Additive.Active);
Motion(Axis := Axis, Enable := TRUE, Source := MC_SOURCE#mcSetValue);
ASSERT_TRUE(Motion.Accelerating);
ASSERT_FALSE(Motion.ConstantVelocity);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_an_aborting_relative_move_counts_from_where_the_axis_stands
(* PLCopen Part 1 v2.0 §3.6: MC_MoveRelative moves "relative to the set position at the time of the
   execution", and in its example an aborting second move "adds on the actual position of 3250 the
   distance 4000": where the axis is, not the first move's target. The virtual axis moves at a move's
   end, so while First's move from 0 to 10 has not ended the axis and its set point stand at 0
   (docs/PLCOPEN_DECISIONS.md, 2026-12-07): the aborting move by 5 ends at 5. An aborting
   MC_MoveContinuousRelative by 5 over Second's move from 5 to 20, which has not ended, ends at 10.
   Catches a relative move counted from the set position that the kernel reports, which holds a
   move's target from its start: 15 and 25. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    First : MC_MoveAbsolute;
    Second : MC_MoveAbsolute;
    Relative : MC_MoveRelative;
    ContinuousRelative : MC_MoveContinuousRelative;
    Read : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1497;
Axis.InternalIndex := UINT#25;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
First(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.Active);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#0.0);
Relative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Relative.Active);
First(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(First.CommandAborted);
Relative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Relative.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Second(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Second.Active);
ContinuousRelative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(ContinuousRelative.Active);
ContinuousRelative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(ContinuousRelative.Busy);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_after_a_halt_a_relative_move_counts_from_the_axis_and_an_additive_one_from_the_halted_target
(* PLCopen Part 1 v2.0 §3.6: MC_MoveRelative counts from the set position at the time of the
   execution; §3.7: MC_MoveAdditive from "the most recent commanded position", which "may be the
   result of a previous MC_MoveAdditive motion which was aborted"; Beckhoff's MC_MoveAdditive counts
   from "the last target position instruction, irrespective of whether this was reached". Halt stops
   Move's move from 0 to 10 before its end, so the axis stands at 0, and the move by 5 ends at 5.
   HaltAgain stops Again's move from 5 to 30 before its end, the axis stands at 5, and the additive
   move by 5 ends at 35. Catches a relative move counted from the halted move's target (15) and an
   additive move counted from where the axis stands (10). *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Move : MC_MoveAbsolute;
    Again : MC_MoveAbsolute;
    Halt : MC_Halt;
    HaltAgain : MC_Halt;
    Relative : MC_MoveRelative;
    Additive : MC_MoveAdditive;
    Read : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1498;
Axis.InternalIndex := UINT#26;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
Halt(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Halt.Active);
Halt(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Halt.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#0.0);
Relative(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Relative.Active);
Relative(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Relative.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Again(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Again.Active);
HaltAgain(Axis := Axis, Execute := TRUE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HaltAgain.Active);
HaltAgain(Axis := Axis, Execute := FALSE, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(HaltAgain.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Additive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Additive.Active);
Additive(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Additive.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#35.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_single_axis_an_additive_move_in_continuous_motion_counts_from_where_the_axis_stands
(* PLCopen Part 1 v2.0 §3.7: "If the FB is activated in the axis state 'ContinuousMotion', the
   specified relative distance is added to the set position at the time of the execution", where the
   axis's set point stands (docs/PLCOPEN_DECISIONS.md, 2026-12-07); CODESYS adds it "to the current
   position". Continuous's move from 0 to 10 has not ended, so the axis stands at 0 in
   ContinuousMotion, and the aborting additive move by 5 ends at 5. Run's velocity move aborts Move's
   move from 5 to 20 before its end, and the additive move by 5 that aborts Run ends at 10. Catches
   the distance added to the commanded position, the target of the move that has not ended: 15 and
   25. *)

VAR
    Axis : AXIS_REF;
    Seed : TRUST_MOTION_TestAxisSeed;
    Continuous : MC_MoveContinuousAbsolute;
    Move : MC_MoveAbsolute;
    Run : MC_MoveVelocity;
    Additive : MC_MoveAdditive;
    AdditiveAgain : MC_MoveAdditive;
    Status : MC_ReadStatus;
    Read : MC_ReadActualPosition;
END_VAR

Axis.AxisId := UDINT#1499;
Axis.InternalIndex := UINT#27;
Seed(Axis := Axis, ResetDefaults := TRUE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcStandstill);
Continuous(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, EndVelocity := REAL#1.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Continuous.Active);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.ContinuousMotion);
Additive(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Additive.Active);
Additive(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Additive.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#5.0);
Move(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Move.Active);
Run(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(Run.Active);
Status(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Status.ContinuousMotion);
AdditiveAgain(Axis := Axis, Execute := TRUE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(AdditiveAgain.Active);
AdditiveAgain(Axis := Axis, Execute := FALSE, ContinuousUpdate := FALSE, Distance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(AdditiveAgain.Done);
Read(Axis := Axis, Enable := TRUE);
ASSERT_TRUE(Read.Position = REAL#10.0);
END_TEST_PROGRAM
