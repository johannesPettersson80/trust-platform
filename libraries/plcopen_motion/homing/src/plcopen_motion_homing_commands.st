(* The commands of the homing blocks, in one copy (G476c). A block keeps each of its commands with the
   inputs of its Execute (PLCopen Part 1 v2.0 §2.4.1: "The parameters are used with the rising edge of
   the 'Execute' input"), and runs the axis's active command when it is one of them: the command that
   its outputs report, and each command that a new Execute released, which runs on without feedback. A
   homing step ends when its condition holds, which only its block's calls see, so the kernel cannot
   run a released one alone, as it runs a released single-axis command (G476). *)

TYPE TRUST_HOME_COMMAND :
STRUCT
    CommandID : UINT; (* the kernel's id of the command; 0 when the block holds none *)
    AxisIndex : UINT; (* the axis that holds the command *)
    Kind : TRUST_MOTION_COMMAND_KIND;
    Started : BOOL;
    DirectionPositive : BOOL;
    SwitchMode : MC_SWITCH_MODE;
    Velocity : REAL;
    SetPosition : REAL;
    TorqueLimit : REAL;
    TimeLimit : TIME;
    DistanceLimit : REAL;
    DetectionVelocityLimit : REAL;
    DetectionVelocityTime : TIME;
    DetectionWindowStable : BOOL;
    Distance : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
    LastSignal : BOOL; (* the signal that the command watches, at its block's previous call *)
END_STRUCT
END_TYPE

TYPE TRUST_HOME_COMMAND_STATE : (
    trustHomeCommandQueued,
    trustHomeCommandRunning,
    trustHomeCommandDone,
    trustHomeCommandFailed,
    trustHomeCommandAborted,
    trustHomeCommandGone
);
END_TYPE

FUNCTION TRUST_HOME_CommandSignal : BOOL
VAR_INPUT
    Command : TRUST_HOME_COMMAND;
    ReferenceInput : BOOL; (* the Signal of the block's ReferenceSignal input at this call, FALSE without one *)
END_VAR
(* The signal that the step Command watches: the reference signal, from the block's input or from the
   command's axis, or the limit switch on the side that the step searches. A command keeps the axis of
   its Execute, also when the block's Axis input changes. The reference signal is the condition that
   the step waits for, so it is read at each call and is not an input that the command keeps. *)
IF (Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionStepAbsoluteSwitch) OR (Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionStepReferencePulse) THEN
    TRUST_HOME_CommandSignal := TRUST_HOME_ReferenceSignalCurrent(AxisIndex := Command.AxisIndex, Signal := ReferenceInput);
ELSIF Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionStepLimitSwitch THEN
    IF Command.DirectionPositive THEN
        TRUST_HOME_CommandSignal := g_trust_motion_limit_switch_pos[Command.AxisIndex];
    ELSE
        TRUST_HOME_CommandSignal := g_trust_motion_limit_switch_neg[Command.AxisIndex];
    END_IF;
ELSE
    TRUST_HOME_CommandSignal := FALSE;
END_IF;
END_FUNCTION

FUNCTION TRUST_HOME_StartCommand : BOOL
VAR_IN_OUT
    Command : TRUST_HOME_COMMAND;
END_VAR
(* Starts Command when it becomes the axis's active command. A step drives the axis in Homing (PLCopen
   Part 5 §1.2). MC_HomeDirect, MC_HomeAbsolute and MC_FinishHoming end the motion that they abort,
   and MC_FinishHoming takes its dynamics. *)
CASE Command.Kind OF
    TRUST_MOTION_COMMAND_KIND#trustMotionHomeDirect:
        TRUST_HOME_EndAbortedMotion(AxisIndex := Command.AxisIndex);
    TRUST_MOTION_COMMAND_KIND#trustMotionHomeAbsolute:
        TRUST_HOME_EndAbortedMotion(AxisIndex := Command.AxisIndex);
    TRUST_MOTION_COMMAND_KIND#trustMotionFinishHoming:
        TRUST_HOME_EndAbortedMotion(AxisIndex := Command.AxisIndex);
        g_trust_motion_resolved_acceleration[Command.AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Command.Acceleration, MaximumValue := g_trust_motion_max_acceleration_appl[Command.AxisIndex]);
        g_trust_motion_resolved_deceleration[Command.AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Command.Deceleration, MaximumValue := g_trust_motion_max_deceleration_appl[Command.AxisIndex]);
        g_trust_motion_resolved_jerk[Command.AxisIndex] := TRUST_MOTION_ResolveDynamicInput(RequestedValue := Command.Jerk, MaximumValue := g_trust_motion_max_jerk_appl[Command.AxisIndex]);
ELSE
    TRUST_HOME_StartHoming(AxisIndex := Command.AxisIndex, DirectionPositive := Command.DirectionPositive, Velocity := Command.Velocity);
END_CASE;
Command.Started := TRUE;
TRUST_HOME_StartCommand := TRUE;
END_FUNCTION

FUNCTION TRUST_HOME_RunCommand : TRUST_HOME_COMMAND_STATE
VAR_IN_OUT
    Command : TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    Signal : BOOL; (* the signal that the command watches at this call, TRUST_HOME_CommandSignal *)
END_VAR
VAR
    ConditionMet : BOOL;
    Position : REAL;
END_VAR
(* Runs the axis's active command Command at a call of its block: starts it the first time, and ends
   it. MC_HomeDirect, MC_HomeAbsolute and MC_FinishHoming finish the homing at once: Homing becomes
   Standstill (PLCopen Part 5 §1.2). A step ends when its condition holds and stamps its position, and
   stays in Homing. The deterministic kernel has no time or travel, so a step with a TimeLimit or a
   DistanceLimit whose condition does not hold when it is checked fails with 16#0600 and takes the
   axis to ErrorStop. *)
IF NOT Command.Started THEN
    TRUST_HOME_StartCommand(Command := Command);
END_IF;
IF (Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionHomeDirect) OR (Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionHomeAbsolute) OR (Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionFinishHoming) THEN
    IF (Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionFinishHoming) AND (Command.Distance <> REAL#0.0) AND (g_trust_motion_axis_error[Command.AxisIndex] <> WORD#16#0000) THEN
        (* The relative move meets a pending axis error as every move does (PLCopen Part 1 §2.1). *)
        TRUST_MOTION_EnterErrorStopAndFlushQueue(AxisIndex := Command.AxisIndex);
        TRUST_HOME_RunCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed;
    ELSE
        IF Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionHomeDirect THEN
            Position := Command.SetPosition;
        ELSIF Command.Kind = TRUST_MOTION_COMMAND_KIND#trustMotionHomeAbsolute THEN
            Position := g_trust_motion_abs_encoder_position[Command.AxisIndex];
        ELSE
            Position := g_trust_motion_actual_position[Command.AxisIndex] + Command.Distance;
        END_IF;
        TRUST_HOME_FinalizeHoming(AxisIndex := Command.AxisIndex, Position := Position);
        TRUST_HOME_RunCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandDone;
    END_IF;
    TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := Command.AxisIndex);
ELSE
    Position := Command.SetPosition;
    CASE Command.Kind OF
        TRUST_MOTION_COMMAND_KIND#trustMotionStepBlock:
            ConditionMet := TRUST_HOME_BlockConditionMet(AxisIndex := Command.AxisIndex, DetectionVelocityLimit := Command.DetectionVelocityLimit, TorqueLimit := Command.TorqueLimit);
            IF Command.DetectionVelocityTime > TIME#0ms THEN
                (* The block condition holds on one more active call (PLCOPEN_DEVIATIONS 2026-04-12). *)
                IF NOT ConditionMet THEN
                    Command.DetectionWindowStable := FALSE;
                ELSIF NOT Command.DetectionWindowStable THEN
                    Command.DetectionWindowStable := TRUE;
                    ConditionMet := FALSE;
                END_IF;
            END_IF;
        TRUST_MOTION_COMMAND_KIND#trustMotionStepReferencePulse:
            ConditionMet := (NOT Command.LastSignal) AND Signal;
        TRUST_MOTION_COMMAND_KIND#trustMotionStepDistanceCoded:
            ConditionMet := g_trust_motion_distance_coded_ready[Command.AxisIndex];
            Position := g_trust_motion_distance_coded_position[Command.AxisIndex];
    ELSE
        (* MC_StepAbsoluteSwitch and MC_StepLimitSwitch. *)
        ConditionMet := TRUST_HOME_SwitchModeMet(SwitchMode := Command.SwitchMode, CurrentSignal := Signal, PreviousSignal := Command.LastSignal, DirectionPositive := Command.DirectionPositive);
    END_CASE;
    IF ConditionMet THEN
        TRUST_HOME_CompleteStep(AxisIndex := Command.AxisIndex, UpdatePosition := TRUE, Position := Position);
        TRUST_MOTION_ClearActiveCommandSlot(AxisIndex := Command.AxisIndex);
        TRUST_HOME_RunCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandDone;
    ELSIF TRUST_HOME_LimitError(ConditionMet := FALSE, TimeLimit := Command.TimeLimit, DistanceLimit := Command.DistanceLimit) THEN
        g_trust_motion_axis_error[Command.AxisIndex] := WORD#16#0600;
        TRUST_MOTION_EnterErrorStopAndFlushQueue(AxisIndex := Command.AxisIndex);
        TRUST_HOME_RunCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed;
    ELSE
        TRUST_HOME_RunCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning;
    END_IF;
END_IF;
END_FUNCTION

FUNCTION TRUST_HOME_FollowCommand : TRUST_HOME_COMMAND_STATE
VAR_IN_OUT
    Command : TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    ReferenceInput : BOOL; (* the Signal of the block's ReferenceSignal input at this call, FALSE without one *)
END_VAR
VAR
    Signal : BOOL;
END_VAR
(* Where a block's command Command stands at the block's call; it runs the command when it is the
   axis's active one (TRUST_HOME_RunCommand). An aborted command keeps its abort record for the block
   to read. A command that is neither active, queued nor recorded as aborted is gone: its abort's
   record was lost while the kernel's records were full. *)
Signal := TRUST_HOME_CommandSignal(Command := Command, ReferenceInput := ReferenceInput);
IF TRUST_MOTION_CommandWasAborted(AxisIndex := Command.AxisIndex, CommandID := Command.CommandID) THEN
    TRUST_HOME_FollowCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted;
ELSIF g_trust_motion_active_command_id[Command.AxisIndex] = Command.CommandID THEN
    TRUST_HOME_FollowCommand := TRUST_HOME_RunCommand(Command := Command, Signal := Signal);
ELSIF TRUST_MOTION_CommandIsQueued(AxisIndex := Command.AxisIndex, CommandID := Command.CommandID) THEN
    TRUST_HOME_FollowCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued;
ELSE
    TRUST_HOME_FollowCommand := TRUST_HOME_COMMAND_STATE#trustHomeCommandGone;
END_IF;
Command.LastSignal := Signal;
END_FUNCTION

FUNCTION TRUST_HOME_RunReleasedCommand : BOOL
VAR_IN_OUT
    Command : TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    ReferenceInput : BOOL; (* the Signal of the block's ReferenceSignal input at this call, FALSE without one *)
END_VAR
VAR
    State : TRUST_HOME_COMMAND_STATE;
END_VAR
(* Runs a command Command that its block has released, as the block runs the command that it reports,
   without feedback. A command that has ended leaves Command; an aborted one frees its abort record,
   which no block will read. Returns whether the command is on-going. *)
TRUST_HOME_RunReleasedCommand := FALSE;
IF Command.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Command, ReferenceInput := ReferenceInput);
    IF State = TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted THEN
        TRUST_MOTION_ClearAbortedCommand(AxisIndex := Command.AxisIndex, CommandID := Command.CommandID);
    END_IF;
    IF (State = TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued) OR (State = TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning) THEN
        TRUST_HOME_RunReleasedCommand := TRUE;
    ELSE
        Command.CommandID := UINT#0;
    END_IF;
END_IF;
END_FUNCTION

FUNCTION TRUST_HOME_RunReleasedCommands : BOOL
VAR_IN_OUT
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    ReferenceInput : BOOL; (* the Signal of the block's ReferenceSignal input at this call, FALSE without one *)
END_VAR
VAR
    Index : INT;
    OnGoing : BOOL;
END_VAR
(* Runs a block's released commands at the block's call, before the command that the block reports,
   which comes after them in the buffer: a failure of a released step that stops the axis reaches the
   reported command in the same call. They are all on one axis, where only one is active, so their
   order among themselves changes no motion. Returns whether one is on-going. *)
OnGoing := FALSE;
FOR Index := 0 TO 2 DO
    IF TRUST_HOME_RunReleasedCommand(Command := Released[Index], ReferenceInput := ReferenceInput) THEN
        OnGoing := TRUE;
    END_IF;
END_FOR;
TRUST_HOME_RunReleasedCommands := OnGoing;
END_FUNCTION

FUNCTION TRUST_HOME_CommandOnGoing : BOOL
VAR_INPUT
    Command : TRUST_HOME_COMMAND;
END_VAR
(* Whether the command Command is still active or buffered on its axis. *)
TRUST_HOME_CommandOnGoing := (Command.CommandID <> UINT#0) AND ((g_trust_motion_active_command_id[Command.AxisIndex] = Command.CommandID) OR TRUST_MOTION_CommandIsQueued(AxisIndex := Command.AxisIndex, CommandID := Command.CommandID));
END_FUNCTION

FUNCTION TRUST_HOME_PromoteCommands : BOOL
VAR_IN_OUT
    Accepted : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    AxisIndex : UINT;
END_VAR
VAR
    Index : INT;
END_VAR
(* Starts the buffered commands that are due, at the start of a block's call: on the block's axis
   AxisIndex and on the axis of each command that the block follows, which keeps the axis of its
   Execute also when the block's Axis input has changed since. A second start on one axis in the same
   call finds nothing to do. *)
TRUST_MOTION_PromoteQueuedCommand(AxisIndex := AxisIndex);
IF Accepted.CommandID <> UINT#0 THEN
    TRUST_MOTION_PromoteQueuedCommand(AxisIndex := Accepted.AxisIndex);
END_IF;
FOR Index := 0 TO 2 DO
    IF Released[Index].CommandID <> UINT#0 THEN
        TRUST_MOTION_PromoteQueuedCommand(AxisIndex := Released[Index].AxisIndex);
    END_IF;
END_FOR;
TRUST_HOME_PromoteCommands := TRUE;
END_FUNCTION

FUNCTION TRUST_HOME_FollowsOtherAxis : BOOL
VAR_IN_OUT
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    AxisIndex : UINT;
END_VAR
VAR
    Index : INT;
    Other : BOOL;
END_VAR
(* Whether a block that gets a new Execute on the axis AxisIndex still follows a command on another
   axis: its previous command Previous, or a released one, still active or buffered there. The block
   refuses that Execute with mcERR_AxisChanged (16#0106, docs/PLCOPEN_DECISIONS.md, 2026-12-07), as
   CODESYS SoftMotion refuses it with SMC_AXIS_REF_CHANGED_DURING_OPERATION ("AXIS_REF variable has
   been exchanged while the module was active") and Beckhoff with its diagnosis 44001. The commands
   that a block follows are then all on one axis, which holds three commands at most. *)
Other := (Previous.AxisIndex <> AxisIndex) AND TRUST_HOME_CommandOnGoing(Command := Previous);
FOR Index := 0 TO 2 DO
    IF (Released[Index].AxisIndex <> AxisIndex) AND TRUST_HOME_CommandOnGoing(Command := Released[Index]) THEN
        Other := TRUE;
    END_IF;
END_FOR;
TRUST_HOME_FollowsOtherAxis := Other;
END_FUNCTION

FUNCTION TRUST_HOME_ReleaseCommand : BOOL
VAR_IN_OUT
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND;
    Command : TRUST_HOME_COMMAND;
END_VAR
VAR_INPUT
    ReferenceInput : BOOL; (* the Signal of the block's ReferenceSignal input at this call, FALSE without one *)
END_VAR
VAR
    Index : INT;
    Placed : BOOL;
END_VAR
(* PLCopen Part 1 v2.0 §2.4.1: "If an instance of a FB receives a new execute before it finished (as
   a series of commands on the same instance), the FB won't return any feedback, like 'Done' or
   'CommandAborted', for the previous action." A homing block that gets a new Execute releases its
   previous command Command after the new command's request, as the kernel releases a single-axis
   command (G476c): a command that is still active or buffered joins Released and runs at once, as
   at each later call of the block; one that is gone, aborted by the request or before, only frees
   its abort record. An axis holds at most three commands, one active and two buffered, and the
   commands that the block follows are all on one axis (TRUST_HOME_FollowsOtherAxis). When Command is
   still on-going here, the request has ended none of them, every released command that ended before
   left Released at this call's run, and the on-going ones and Command are among those three, so a
   place is free. *)
Placed := FALSE;
IF Command.CommandID <> UINT#0 THEN
    IF TRUST_HOME_CommandOnGoing(Command := Command) THEN
        FOR Index := 0 TO 2 DO
            IF (NOT Placed) AND (Released[Index].CommandID = UINT#0) THEN
                Released[Index] := Command;
                TRUST_HOME_RunReleasedCommand(Command := Released[Index], ReferenceInput := ReferenceInput);
                Placed := TRUE;
            END_IF;
        END_FOR;
    ELSE
        TRUST_MOTION_ClearAbortedCommand(AxisIndex := Command.AxisIndex, CommandID := Command.CommandID);
    END_IF;
    Command.CommandID := UINT#0;
END_IF;
TRUST_HOME_ReleaseCommand := Placed;
END_FUNCTION
