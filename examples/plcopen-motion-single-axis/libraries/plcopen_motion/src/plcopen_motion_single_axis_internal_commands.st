(* The start and the finish of each kind of single-axis command, in one copy: the blocks call them
   for the commands they report, and the kernel for a command that its block has released (G476). *)

TYPE TRUST_MOTION_COMMAND_DATA :
STRUCT
    Position : REAL;
    Distance : REAL;
    Velocity : REAL;
    EndVelocity : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
    Direction : MC_DIRECTION;
    ParameterNumber : INT;
    Value : REAL;
    BoolValue : BOOL;
END_STRUCT
END_TYPE

FUNCTION TRUST_MOTION_StartDiscreteMove : REAL
VAR_INPUT
    AxisIndex : UINT;
    RequestedPosition : REAL;
    Velocity : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
VAR
    TargetPosition : REAL;
END_VAR
(* MC_MoveAbsolute, MC_MoveRelative and MC_MoveAdditive start: the axis takes the requested
   position, inside its enabled software limits (PLCOPEN_DECISIONS 2026-04-11), as its target and
   accelerates. The result is the target. *)
TargetPosition := TRUST_MOTION_ClampPositionToSoftwareLimits(AxisIndex := AxisIndex, RequestedPosition := RequestedPosition);
g_trust_motion_resolved_acceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Acceleration, MaximumValue := g_trust_motion_max_acceleration_appl[AxisIndex]);
g_trust_motion_resolved_deceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Deceleration, MaximumValue := g_trust_motion_max_deceleration_appl[AxisIndex]);
g_trust_motion_resolved_jerk[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Jerk, MaximumValue := g_trust_motion_max_jerk_appl[AxisIndex]);
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcDiscreteMotion;
g_trust_motion_commanded_position[AxisIndex] := TargetPosition;
g_trust_motion_set_position[AxisIndex] := TargetPosition;
g_trust_motion_commanded_velocity[AxisIndex] := Velocity;
g_trust_motion_set_velocity[AxisIndex] := Velocity;
g_trust_motion_actual_velocity[AxisIndex] := Velocity;
g_trust_motion_constant_velocity[AxisIndex] := FALSE;
g_trust_motion_accelerating[AxisIndex] := TRUE;
g_trust_motion_decelerating[AxisIndex] := FALSE;
TRUST_MOTION_StartDiscreteMove := TargetPosition;
END_FUNCTION

FUNCTION TRUST_MOTION_FinishDiscreteMove : BOOL
VAR_INPUT
    AxisIndex : UINT;
    Position : REAL;
END_VAR
(* The discrete move ends at its target, the axis in Standstill, and leaves the active slot. *)
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcStandstill;
g_trust_motion_actual_position[AxisIndex] := Position;
g_trust_motion_set_position[AxisIndex] := Position;
g_trust_motion_commanded_position[AxisIndex] := Position;
g_trust_motion_actual_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_set_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_commanded_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_accelerating[AxisIndex] := FALSE;
TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
TRUST_MOTION_FinishDiscreteMove := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_StartContinuousMove : REAL
VAR_INPUT
    AxisIndex : UINT;
    RequestedPosition : REAL;
    EndVelocity : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
VAR
    TargetPosition : REAL;
END_VAR
(* MC_MoveContinuousAbsolute and MC_MoveContinuousRelative start: the axis takes the requested
   position, inside its enabled software limits, as its target and runs at the end velocity. The
   result is the target. *)
TargetPosition := TRUST_MOTION_ClampPositionToSoftwareLimits(AxisIndex := AxisIndex, RequestedPosition := RequestedPosition);
g_trust_motion_resolved_acceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Acceleration, MaximumValue := g_trust_motion_max_acceleration_appl[AxisIndex]);
g_trust_motion_resolved_deceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Deceleration, MaximumValue := g_trust_motion_max_deceleration_appl[AxisIndex]);
g_trust_motion_resolved_jerk[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Jerk, MaximumValue := g_trust_motion_max_jerk_appl[AxisIndex]);
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcContinuousMotion;
g_trust_motion_commanded_position[AxisIndex] := TargetPosition;
g_trust_motion_set_position[AxisIndex] := TargetPosition;
g_trust_motion_actual_velocity[AxisIndex] := EndVelocity;
g_trust_motion_set_velocity[AxisIndex] := EndVelocity;
g_trust_motion_commanded_velocity[AxisIndex] := EndVelocity;
g_trust_motion_constant_velocity[AxisIndex] := TRUE;
g_trust_motion_accelerating[AxisIndex] := FALSE;
g_trust_motion_decelerating[AxisIndex] := FALSE;
TRUST_MOTION_StartContinuousMove := TargetPosition;
END_FUNCTION

FUNCTION TRUST_MOTION_FinishContinuousMove : BOOL
VAR_INPUT
    AxisIndex : UINT;
    Position : REAL;
END_VAR
(* The continuous move ends at its target, the axis in Standstill, and leaves the active slot. *)
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcStandstill;
g_trust_motion_actual_position[AxisIndex] := Position;
g_trust_motion_set_position[AxisIndex] := Position;
g_trust_motion_commanded_position[AxisIndex] := Position;
g_trust_motion_actual_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_set_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_commanded_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_constant_velocity[AxisIndex] := FALSE;
TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
TRUST_MOTION_FinishContinuousMove := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_StartVelocityMove : BOOL
VAR_INPUT
    AxisIndex : UINT;
    Velocity : REAL;
    Direction : MC_DIRECTION;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
VAR
    RequestedVelocity : REAL;
END_VAR
(* MC_MoveVelocity starts: the axis runs at the velocity, negative in mcNegativeDirection. *)
RequestedVelocity := Velocity;
IF Direction = MC_DIRECTION#mcNegativeDirection THEN
    RequestedVelocity := -Velocity;
END_IF;
g_trust_motion_resolved_acceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Acceleration, MaximumValue := g_trust_motion_max_acceleration_appl[AxisIndex]);
g_trust_motion_resolved_deceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Deceleration, MaximumValue := g_trust_motion_max_deceleration_appl[AxisIndex]);
g_trust_motion_resolved_jerk[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Jerk, MaximumValue := g_trust_motion_max_jerk_appl[AxisIndex]);
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcContinuousMotion;
g_trust_motion_actual_velocity[AxisIndex] := RequestedVelocity;
g_trust_motion_set_velocity[AxisIndex] := RequestedVelocity;
g_trust_motion_commanded_velocity[AxisIndex] := RequestedVelocity;
g_trust_motion_constant_velocity[AxisIndex] := TRUE;
g_trust_motion_accelerating[AxisIndex] := FALSE;
g_trust_motion_decelerating[AxisIndex] := FALSE;
TRUST_MOTION_StartVelocityMove := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_FinishVelocityMove : BOOL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
(* The velocity move ends where the axis is, in Standstill, and leaves the active slot. *)
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcStandstill;
g_trust_motion_actual_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_set_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_commanded_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_constant_velocity[AxisIndex] := FALSE;
TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
TRUST_MOTION_FinishVelocityMove := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_StartHalt : BOOL
VAR_INPUT
    AxisIndex : UINT;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
(* MC_Halt starts: the axis decelerates to zero velocity in DiscreteMotion. *)
g_trust_motion_resolved_acceleration[AxisIndex] := REAL#0.0;
g_trust_motion_resolved_deceleration[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Deceleration, MaximumValue := g_trust_motion_max_deceleration_appl[AxisIndex]);
g_trust_motion_resolved_jerk[AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Jerk, MaximumValue := g_trust_motion_max_jerk_appl[AxisIndex]);
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcDiscreteMotion;
g_trust_motion_actual_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_set_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_commanded_velocity[AxisIndex] := REAL#0.0;
g_trust_motion_constant_velocity[AxisIndex] := FALSE;
g_trust_motion_accelerating[AxisIndex] := FALSE;
g_trust_motion_decelerating[AxisIndex] := TRUE;
TRUST_MOTION_StartHalt := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_FinishHalt : BOOL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
(* The halt ends in Standstill and leaves the active slot. *)
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcStandstill;
g_trust_motion_decelerating[AxisIndex] := FALSE;
TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
TRUST_MOTION_FinishHalt := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_StartHome : REAL
VAR_INPUT
    AxisIndex : UINT;
    Position : REAL;
END_VAR
(* MC_Home starts: the axis is Homing towards the home position, inside its enabled software
   limits. The result is that position. *)
TRUST_MOTION_StartHome := TRUST_MOTION_ClampPositionToSoftwareLimits(AxisIndex := AxisIndex, RequestedPosition := Position);
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcHoming;
g_trust_motion_constant_velocity[AxisIndex] := FALSE;
g_trust_motion_accelerating[AxisIndex] := FALSE;
g_trust_motion_decelerating[AxisIndex] := FALSE;
END_FUNCTION

FUNCTION TRUST_MOTION_FinishHome : BOOL
VAR_INPUT
    AxisIndex : UINT;
    Position : REAL;
END_VAR
(* The homing ends with the axis homed at the home position, in Standstill, and leaves the active
   slot. *)
g_trust_motion_state[AxisIndex] := MC_AXIS_STATUS#mcStandstill;
g_trust_motion_is_homed[AxisIndex] := TRUE;
g_trust_motion_actual_position[AxisIndex] := Position;
g_trust_motion_set_position[AxisIndex] := Position;
g_trust_motion_commanded_position[AxisIndex] := Position;
g_trust_motion_constant_velocity[AxisIndex] := FALSE;
g_trust_motion_accelerating[AxisIndex] := FALSE;
g_trust_motion_decelerating[AxisIndex] := FALSE;
TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
TRUST_MOTION_FinishHome := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_RelativeMoveReference : REAL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
(* The position from which MC_MoveRelative and MC_MoveContinuousRelative count their distance, both
   when their block starts them and when the kernel runs them released: PLCopen's set position at the
   time of the execution (Part 1 v2.0 §3.6), which for the virtual axis is its actual position. The
   virtual axis has no following error and moves at a move's end, so while a move is under way it
   stands where that move began; the set position that the kernel reports holds the move's target
   from the move's start (docs/PLCOPEN_DECISIONS.md, 2026-12-07). *)
TRUST_MOTION_RelativeMoveReference := g_trust_motion_actual_position[AxisIndex];
END_FUNCTION

FUNCTION TRUST_MOTION_AdditiveMoveReference : REAL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
(* The position from which MC_MoveAdditive counts its distance, both when its block starts it and
   when the kernel runs it released: the most recent commanded position, the last target whether the
   axis reached it or not, and in ContinuousMotion the position from which MC_MoveRelative counts
   (PLCopen Part 1 v2.0 §3.7; docs/PLCOPEN_DECISIONS.md, 2026-12-07). *)
IF g_trust_motion_state[AxisIndex] = MC_AXIS_STATUS#mcContinuousMotion THEN
    TRUST_MOTION_AdditiveMoveReference := TRUST_MOTION_RelativeMoveReference(AxisIndex := AxisIndex);
ELSE
    TRUST_MOTION_AdditiveMoveReference := g_trust_motion_commanded_position[AxisIndex];
END_IF;
END_FUNCTION

FUNCTION TRUST_MOTION_RunReleasedCommand : BOOL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
VAR
    Data : TRUST_MOTION_COMMAND_DATA;
    Kind : TRUST_MOTION_COMMAND_KIND;
    TargetPosition : REAL;
END_VAR
(* The axis's active command, which its block has released, runs as its block runs a command that
   starts at the block's call with Execute FALSE (the deterministic completion, PLCOPEN_DEVIATIONS
   2026-07-26): it starts, and then an axis error stops the axis in ErrorStop, or the command
   finishes. A parameter write is applied. Without feedback: no block reports it. *)
Data := g_trust_motion_active_data[AxisIndex];
Kind := g_trust_motion_active_command_kind[AxisIndex];
IF Kind = TRUST_MOTION_COMMAND_KIND#trustMotionWriteParameter THEN
    TRUST_MOTION_ApplyNumericParameterWrite(AxisIndex := AxisIndex, ParameterNumber := Data.ParameterNumber, Value := Data.Value);
    TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
ELSIF Kind = TRUST_MOTION_COMMAND_KIND#trustMotionWriteBoolParameter THEN
    TRUST_MOTION_ApplyBoolParameterWrite(AxisIndex := AxisIndex, ParameterNumber := Data.ParameterNumber, Value := Data.BoolValue);
    TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
ELSE
    CASE Kind OF
        TRUST_MOTION_COMMAND_KIND#trustMotionHome:
            TargetPosition := TRUST_MOTION_StartHome(AxisIndex := AxisIndex, Position := Data.Position);
        TRUST_MOTION_COMMAND_KIND#trustMotionHalt:
            TRUST_MOTION_StartHalt(AxisIndex := AxisIndex, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
        TRUST_MOTION_COMMAND_KIND#trustMotionMoveAbsolute:
            TargetPosition := TRUST_MOTION_StartDiscreteMove(AxisIndex := AxisIndex, RequestedPosition := Data.Position, Velocity := Data.Velocity, Acceleration := Data.Acceleration, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
        TRUST_MOTION_COMMAND_KIND#trustMotionMoveRelative:
            TargetPosition := TRUST_MOTION_StartDiscreteMove(AxisIndex := AxisIndex, RequestedPosition := TRUST_MOTION_RelativeMoveReference(AxisIndex := AxisIndex) + Data.Distance, Velocity := Data.Velocity, Acceleration := Data.Acceleration, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
        TRUST_MOTION_COMMAND_KIND#trustMotionMoveAdditive:
            TargetPosition := TRUST_MOTION_StartDiscreteMove(AxisIndex := AxisIndex, RequestedPosition := TRUST_MOTION_AdditiveMoveReference(AxisIndex := AxisIndex) + Data.Distance, Velocity := Data.Velocity, Acceleration := Data.Acceleration, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
        TRUST_MOTION_COMMAND_KIND#trustMotionMoveVelocity:
            TRUST_MOTION_StartVelocityMove(AxisIndex := AxisIndex, Velocity := Data.Velocity, Direction := Data.Direction, Acceleration := Data.Acceleration, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
        TRUST_MOTION_COMMAND_KIND#trustMotionMoveContinuousAbsolute:
            TargetPosition := TRUST_MOTION_StartContinuousMove(AxisIndex := AxisIndex, RequestedPosition := Data.Position, EndVelocity := Data.EndVelocity, Acceleration := Data.Acceleration, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
        TRUST_MOTION_COMMAND_KIND#trustMotionMoveContinuousRelative:
            TargetPosition := TRUST_MOTION_StartContinuousMove(AxisIndex := AxisIndex, RequestedPosition := TRUST_MOTION_RelativeMoveReference(AxisIndex := AxisIndex) + Data.Distance, EndVelocity := Data.EndVelocity, Acceleration := Data.Acceleration, Deceleration := Data.Deceleration, Jerk := Data.Jerk);
    END_CASE;
    IF g_trust_motion_axis_error[AxisIndex] <> WORD#16#0000 THEN
        TRUST_MOTION_EnterErrorStopAndFlushQueue(AxisIndex := AxisIndex);
    ELSE
        CASE Kind OF
            TRUST_MOTION_COMMAND_KIND#trustMotionHome:
                TRUST_MOTION_FinishHome(AxisIndex := AxisIndex, Position := TargetPosition);
            TRUST_MOTION_COMMAND_KIND#trustMotionHalt:
                TRUST_MOTION_FinishHalt(AxisIndex := AxisIndex);
            TRUST_MOTION_COMMAND_KIND#trustMotionMoveAbsolute:
                TRUST_MOTION_FinishDiscreteMove(AxisIndex := AxisIndex, Position := TargetPosition);
            TRUST_MOTION_COMMAND_KIND#trustMotionMoveRelative:
                TRUST_MOTION_FinishDiscreteMove(AxisIndex := AxisIndex, Position := TargetPosition);
            TRUST_MOTION_COMMAND_KIND#trustMotionMoveAdditive:
                TRUST_MOTION_FinishDiscreteMove(AxisIndex := AxisIndex, Position := TargetPosition);
            TRUST_MOTION_COMMAND_KIND#trustMotionMoveVelocity:
                TRUST_MOTION_FinishVelocityMove(AxisIndex := AxisIndex);
            TRUST_MOTION_COMMAND_KIND#trustMotionMoveContinuousAbsolute:
                TRUST_MOTION_FinishContinuousMove(AxisIndex := AxisIndex, Position := TargetPosition);
            TRUST_MOTION_COMMAND_KIND#trustMotionMoveContinuousRelative:
                TRUST_MOTION_FinishContinuousMove(AxisIndex := AxisIndex, Position := TargetPosition);
        ELSE
            TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := AxisIndex);
        END_CASE;
    END_IF;
END_IF;
TRUST_MOTION_RunReleasedCommand := TRUE;
END_FUNCTION

FUNCTION TRUST_MOTION_ReleaseCommand : BOOL
VAR_INPUT
    AxisIndex : UINT;
    CommandID : UINT;
END_VAR
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it finished (as
   a series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." A block that gets a new Execute releases its previous
   command, which keeps its place and runs without feedback (G476): a queued command when it starts,
   an active one now. A block releases only a command it has not started, because a command that it
   has started ends at its call with Execute FALSE, which comes before a new Execute. A command that
   is gone, aborted by the new command's request or before, only frees its abort record. *)
TRUST_MOTION_ReleaseCommand := FALSE;
IF CommandID <> UINT#0 THEN
    TRUST_MOTION_ClearAbortedCommand(AxisIndex := AxisIndex, CommandID := CommandID);
    IF g_trust_motion_active_command_id[AxisIndex] = CommandID THEN
        TRUST_MOTION_RunReleasedCommand(AxisIndex := AxisIndex);
        TRUST_MOTION_PromoteQueuedCommand(AxisIndex := AxisIndex);
        TRUST_MOTION_ReleaseCommand := TRUE;
    ELSIF (g_trust_motion_queue_depth[AxisIndex] >= UINT#1) AND (g_trust_motion_queue0_command_id[AxisIndex] = CommandID) THEN
        g_trust_motion_queue0_released[AxisIndex] := TRUE;
        TRUST_MOTION_ReleaseCommand := TRUE;
    ELSIF (g_trust_motion_queue_depth[AxisIndex] >= UINT#2) AND (g_trust_motion_queue1_command_id[AxisIndex] = CommandID) THEN
        g_trust_motion_queue1_released[AxisIndex] := TRUE;
        TRUST_MOTION_ReleaseCommand := TRUE;
    END_IF;
END_IF;
END_FUNCTION

FUNCTION TRUST_MOTION_PromoteBlockAxes : BOOL
VAR_INPUT
    AxisIndex : UINT; (* the axis of the block's call *)
    CommandAxisIndex : UINT; (* the axis of the command that the block reports *)
    CommandID : UINT; (* that command, UINT#0 for none *)
END_VAR
(* A block starts the commands buffered on the axis of its call, and on the axis of the command that
   it reports: a command keeps the axis of its Execute, also when the block's Axis input changes while
   the command waits or runs (docs/PLCOPEN_DECISIONS.md, G479). *)
TRUST_MOTION_PromoteBlockAxes := TRUST_MOTION_PromoteQueuedCommand(AxisIndex := AxisIndex);
IF (CommandID <> UINT#0) AND (CommandAxisIndex <> AxisIndex) THEN
    TRUST_MOTION_PromoteQueuedCommand(AxisIndex := CommandAxisIndex);
END_IF;
END_FUNCTION

FUNCTION TRUST_MOTION_FollowsOtherAxis : BOOL
VAR_INPUT
    AxisIndex : UINT; (* the axis of the block's new Execute *)
    CommandAxisIndex : UINT; (* the axis of the block's previous command *)
    CommandID : UINT; (* the block's previous command, UINT#0 for none *)
END_VAR
(* Whether a block that gets a new Execute on the axis AxisIndex still follows a command on another
   axis: its previous command, active or buffered there. The block refuses that Execute with
   mcERR_AxisChanged (16#0106, docs/PLCOPEN_DECISIONS.md, G479), as CODESYS SoftMotion refuses it with
   SMC_AXIS_REF_CHANGED_DURING_OPERATION ("AXIS_REF variable has been exchanged while the module was
   active") and Beckhoff with its diagnosis 44001, and it releases that command, which runs on there,
   as at any refused Execute. A command that has ended, or that an abort has ended, holds no block. *)
TRUST_MOTION_FollowsOtherAxis := FALSE;
IF (CommandID <> UINT#0) AND (CommandAxisIndex <> AxisIndex) THEN
    TRUST_MOTION_FollowsOtherAxis := (g_trust_motion_active_command_id[CommandAxisIndex] = CommandID) OR
        TRUST_MOTION_CommandIsQueued(AxisIndex := CommandAxisIndex, CommandID := CommandID);
END_IF;
END_FUNCTION
