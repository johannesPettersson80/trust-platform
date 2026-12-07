TYPE MC_HOME_DIRECTION : (
    mcPositiveDirection,
    mcNegativeDirection,
    mcSwitchPositive,
    mcSwitchNegative
);
END_TYPE

TYPE MC_SWITCH_MODE : (
    mcOn,
    mcOff,
    mcRisingEdge,
    mcFallingEdge,
    mcEdgeSwitchPositive,
    mcEdgeSwitchNegative
);
END_TYPE

TYPE MC_REF_SIGNAL_REF :
STRUCT
    Signal : BOOL;
    PositionStamp : REAL;
    MarkerCode : UINT;
END_STRUCT
END_TYPE

FUNCTION_BLOCK MC_StepAbsoluteSwitch
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    Direction : MC_HOME_DIRECTION;
    SwitchMode : MC_SWITCH_MODE;
    ReferenceSignal : MC_REF_SIGNAL_REF;
    Velocity : REAL;
    SetPosition : REAL;
    TorqueLimit : REAL;
    TimeLimit : TIME;
    DistanceLimit : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    ReferenceNow : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
ReferenceNow := TRUST_HOME_ReferenceSignalCurrent(AxisIndex := AxisIndex, Signal := ReferenceSignal.Signal);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := ReferenceSignal.Signal);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode) <> WORD#16#0000 THEN
        Error := TRUE;
        ErrorID := TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode);
    ELSIF (Velocity < REAL#0.0) OR (TorqueLimit < REAL#0.0) OR (DistanceLimit < REAL#0.0) THEN
        Error := TRUE;
        ErrorID := WORD#16#0001;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepAbsoluteSwitch, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepAbsoluteSwitch;
            Accepted.Started := FALSE;
            Accepted.DirectionPositive := TRUST_HOME_DirectionPositive(Direction := Direction, SignalActive := ReferenceNow);
            Accepted.SwitchMode := SwitchMode;
            Accepted.Velocity := Velocity;
            Accepted.SetPosition := SetPosition;
            Accepted.TimeLimit := TimeLimit;
            Accepted.DistanceLimit := DistanceLimit;
            Accepted.LastSignal := TRUST_HOME_CommandSignal(Command := Accepted, ReferenceInput := ReferenceSignal.Signal);
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := ReferenceSignal.Signal);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := ReferenceSignal.Signal);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_StepLimitSwitch
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    Direction : MC_HOME_DIRECTION;
    LimitSwitchMode : MC_SWITCH_MODE;
    Velocity : REAL;
    SetPosition : REAL;
    TorqueLimit : REAL;
    TimeLimit : TIME;
    DistanceLimit : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := FALSE);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode) <> WORD#16#0000 THEN
        Error := TRUE;
        ErrorID := TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode);
    ELSIF (Velocity < REAL#0.0) OR (TorqueLimit < REAL#0.0) OR (DistanceLimit < REAL#0.0) THEN
        Error := TRUE;
        ErrorID := WORD#16#0001;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepLimitSwitch, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepLimitSwitch;
            Accepted.Started := FALSE;
            Accepted.DirectionPositive := TRUST_HOME_DirectionPositive(Direction := Direction, SignalActive := FALSE);
            Accepted.SwitchMode := LimitSwitchMode;
            Accepted.Velocity := Velocity;
            Accepted.SetPosition := SetPosition;
            Accepted.TimeLimit := TimeLimit;
            Accepted.DistanceLimit := DistanceLimit;
            Accepted.LastSignal := TRUST_HOME_CommandSignal(Command := Accepted, ReferenceInput := FALSE);
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := FALSE);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := FALSE);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_StepBlock
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    Direction : MC_HOME_DIRECTION;
    Velocity : REAL;
    SetPosition : REAL;
    DetectionVelocityLimit : REAL;
    DetectionVelocityTime : TIME;
    TorqueLimit : REAL;
    TimeLimit : TIME;
    DistanceLimit : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := FALSE);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode) <> WORD#16#0000 THEN
        Error := TRUE;
        ErrorID := TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode);
    ELSIF (Velocity < REAL#0.0) OR (DetectionVelocityLimit < REAL#0.0) OR (TorqueLimit < REAL#0.0) OR (DistanceLimit < REAL#0.0) THEN
        Error := TRUE;
        ErrorID := WORD#16#0001;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepBlock, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepBlock;
            Accepted.Started := FALSE;
            Accepted.DirectionPositive := TRUST_HOME_DirectionPositive(Direction := Direction, SignalActive := FALSE);
            Accepted.Velocity := Velocity;
            Accepted.SetPosition := SetPosition;
            Accepted.DetectionVelocityLimit := DetectionVelocityLimit;
            Accepted.DetectionVelocityTime := DetectionVelocityTime;
            Accepted.DetectionWindowStable := FALSE;
            Accepted.TorqueLimit := TorqueLimit;
            Accepted.TimeLimit := TimeLimit;
            Accepted.DistanceLimit := DistanceLimit;
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := FALSE);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := FALSE);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_StepReferencePulse
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    Direction : MC_HOME_DIRECTION;
    ReferenceSignal : MC_REF_SIGNAL_REF;
    Velocity : REAL;
    SetPosition : REAL;
    TorqueLimit : REAL;
    TimeLimit : TIME;
    DistanceLimit : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    ReferenceNow : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
ReferenceNow := TRUST_HOME_ReferenceSignalCurrent(AxisIndex := AxisIndex, Signal := ReferenceSignal.Signal);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := ReferenceSignal.Signal);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode) <> WORD#16#0000 THEN
        Error := TRUE;
        ErrorID := TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode);
    ELSIF (Velocity < REAL#0.0) OR (TorqueLimit < REAL#0.0) OR (DistanceLimit < REAL#0.0) THEN
        Error := TRUE;
        ErrorID := WORD#16#0001;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepReferencePulse, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepReferencePulse;
            Accepted.Started := FALSE;
            Accepted.DirectionPositive := TRUST_HOME_DirectionPositive(Direction := Direction, SignalActive := ReferenceNow);
            Accepted.Velocity := Velocity;
            Accepted.SetPosition := SetPosition;
            Accepted.TimeLimit := TimeLimit;
            Accepted.DistanceLimit := DistanceLimit;
            Accepted.LastSignal := TRUST_HOME_CommandSignal(Command := Accepted, ReferenceInput := ReferenceSignal.Signal);
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := ReferenceSignal.Signal);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := ReferenceSignal.Signal);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_StepDistanceCoded
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    Direction : MC_HOME_DIRECTION;
    Velocity : REAL;
    TorqueLimit : REAL;
    TimeLimit : TIME;
    DistanceLimit : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := FALSE);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode) <> WORD#16#0000 THEN
        Error := TRUE;
        ErrorID := TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode);
    ELSIF (Velocity < REAL#0.0) OR (TorqueLimit < REAL#0.0) OR (DistanceLimit < REAL#0.0) THEN
        Error := TRUE;
        ErrorID := WORD#16#0001;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepDistanceCoded, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionStepDistanceCoded;
            Accepted.Started := FALSE;
            Accepted.DirectionPositive := TRUST_HOME_DirectionPositive(Direction := Direction, SignalActive := FALSE);
            Accepted.Velocity := Velocity;
            Accepted.TimeLimit := TimeLimit;
            Accepted.DistanceLimit := DistanceLimit;
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := FALSE);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := FALSE);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_HomeDirect
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    SetPosition : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := FALSE);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF g_trust_motion_state[AxisIndex] = MC_AXIS_STATUS#mcErrorStop THEN
        (* No command until MC_Reset (PLCopen Part 1 §2.1): homing a faulted axis, after a failed
           step for instance, would read as homed. *)
        Error := TRUE;
        ErrorID := WORD#16#0100;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionHomeDirect, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionHomeDirect;
            Accepted.Started := FALSE;
            Accepted.SetPosition := SetPosition;
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := FALSE);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := FALSE);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_HomeAbsolute
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := FALSE);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF g_trust_motion_state[AxisIndex] = MC_AXIS_STATUS#mcErrorStop THEN
        (* No command until MC_Reset (PLCopen Part 1 §2.1): homing a faulted axis, after a failed
           step for instance, would read as homed. *)
        Error := TRUE;
        ErrorID := WORD#16#0100;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionHomeAbsolute, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionHomeAbsolute;
            Accepted.Started := FALSE;
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := FALSE);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := FALSE);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK

FUNCTION_BLOCK MC_FinishHoming
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_INPUT
    Execute : BOOL;
    Distance : REAL;
    Velocity : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
    BufferMode : MC_BUFFER_MODE;
END_VAR
VAR_OUTPUT
    Done : BOOL;
    Busy : BOOL;
    Active : BOOL;
    CommandAborted : BOOL;
    Error : BOOL;
    ErrorID : WORD;
END_VAR
VAR
    AxisIndex : UINT;
    Context : TRUST_MOTION_AxisContext;
    LastExecute : BOOL;
    Accepted : TRUST_HOME_COMMAND; (* the command that the outputs report *)
    Previous : TRUST_HOME_COMMAND;
    Released : ARRAY[0..2] OF TRUST_HOME_COMMAND; (* earlier commands, which run on without feedback *)
    State : TRUST_HOME_COMMAND_STATE;
    Request : TRUST_MOTION_RequestBufferedCommand;
END_VAR
Context(Axis := Axis);
AxisIndex := Context.AxisIndex;
TRUST_HOME_PromoteCommands(Accepted := Accepted, Released := Released, AxisIndex := AxisIndex);
TRUST_HOME_RunReleasedCommands(Released := Released, ReferenceInput := FALSE);
IF Execute AND (NOT LastExecute) THEN
    Done := FALSE;
    Busy := FALSE;
    Active := FALSE;
    CommandAborted := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    Previous := Accepted;
    Accepted.CommandID := UINT#0;
    IF TRUST_HOME_FollowsOtherAxis(Previous := Previous, Released := Released, AxisIndex := AxisIndex) THEN
        Error := TRUE;
        ErrorID := WORD#16#0106;
    ELSIF g_trust_motion_grouped[AxisIndex] THEN
        Error := TRUE;
        ErrorID := WORD#16#0101;
    ELSIF g_trust_motion_state[AxisIndex] = MC_AXIS_STATUS#mcErrorStop THEN
        (* No command until MC_Reset (PLCopen Part 1 §2.1): homing a faulted axis, after a failed
           step for instance, would read as homed. *)
        Error := TRUE;
        ErrorID := WORD#16#0100;
    ELSIF (Distance <> REAL#0.0) AND (TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode) <> WORD#16#0000) THEN
        (* Its relative move needs power (Part 1 §2.1): without power it is refused; with a Distance
           of 0 the block only finishes the homing. *)
        Error := TRUE;
        ErrorID := TRUST_MOTION_RefusedByAxisState(AxisIndex := AxisIndex, BufferMode := BufferMode);
    ELSIF (Velocity < REAL#0.0) OR (Acceleration < REAL#0.0) OR (Deceleration < REAL#0.0) OR (Jerk < REAL#0.0) THEN
        Error := TRUE;
        ErrorID := WORD#16#0001;
    ELSIF NOT TRUST_MOTION_SupportsSingleAxisBufferMode(BufferMode := BufferMode) THEN
        Error := TRUE;
        ErrorID := WORD#16#0500;
    ELSE
        Request(AxisIndex := AxisIndex, Kind := TRUST_MOTION_COMMAND_KIND#trustMotionFinishHoming, BufferMode := BufferMode);
        IF Request.Error THEN
            Error := TRUE;
            ErrorID := Request.ErrorID;
        ELSE
            Accepted.CommandID := Request.CommandID;
            Accepted.AxisIndex := AxisIndex;
            Accepted.Kind := TRUST_MOTION_COMMAND_KIND#trustMotionFinishHoming;
            Accepted.Started := FALSE;
            Accepted.Distance := Distance;
            Accepted.Acceleration := Acceleration;
            Accepted.Deceleration := Deceleration;
            Accepted.Jerk := Jerk;
            Busy := TRUE;
            Active := Request.ActiveNow;
            IF Request.ActiveNow THEN
                TRUST_HOME_StartCommand(Command := Accepted);
            END_IF;
        END_IF;
    END_IF;
    (* The block reports only its new command. The previous one runs on without feedback, from this call
       on, or frees its abort record when this request has aborted it (PLCopen Part 1 §2.4.1, G476c). *)
    TRUST_HOME_ReleaseCommand(Released := Released, Command := Previous, ReferenceInput := FALSE);
ELSIF Accepted.CommandID <> UINT#0 THEN
    State := TRUST_HOME_FollowCommand(Command := Accepted, ReferenceInput := FALSE);
    CASE State OF
        TRUST_HOME_COMMAND_STATE#trustHomeCommandQueued:
            Busy := TRUE;
            Active := FALSE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandRunning:
            Busy := TRUE;
            Active := TRUE;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandDone:
            Busy := FALSE;
            Active := FALSE;
            Done := TRUE;
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandFailed:
            Busy := FALSE;
            Active := FALSE;
            Error := TRUE;
            ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
            Accepted.CommandID := UINT#0;
        TRUST_HOME_COMMAND_STATE#trustHomeCommandAborted:
            Busy := FALSE;
            Active := FALSE;
            ErrorID := TRUST_MOTION_AbortedCommandErrorID(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Error := ErrorID <> WORD#16#0000;
            CommandAborted := NOT Error;
            TRUST_MOTION_ClearAbortedCommand(AxisIndex := Accepted.AxisIndex, CommandID := Accepted.CommandID);
            Accepted.CommandID := UINT#0;
    ELSE
        (* Gone: its abort's record was lost while the kernel's records were full. The command ends as
           the recorded branch ends it, with the axis error that an abort by a power off or ErrorStop
           carries, and aborted otherwise. *)
        Busy := FALSE;
        Active := FALSE;
        ErrorID := g_trust_motion_axis_error[Accepted.AxisIndex];
        Error := ErrorID <> WORD#16#0000;
        CommandAborted := NOT Error;
        Accepted.CommandID := UINT#0;
    END_CASE;
ELSIF NOT Execute THEN
    Done := FALSE;
    Error := FALSE;
    ErrorID := WORD#16#0000;
    CommandAborted := FALSE;
END_IF;
LastExecute := Execute;
END_FUNCTION_BLOCK
