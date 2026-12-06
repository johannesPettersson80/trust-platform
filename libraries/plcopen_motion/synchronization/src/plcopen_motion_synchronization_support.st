TYPE TRUST_SYNC_COMMAND_KIND : (
    trustSyncNone,
    trustSyncCamIn,
    trustSyncGearIn,
    trustSyncGearInPos
);
END_TYPE

FUNCTION TRUST_SYNC_AxisIndex : UINT
VAR_INPUT
    Axis : AXIS_REF;
END_VAR
TRUST_SYNC_AxisIndex := Axis.InternalIndex;
END_FUNCTION

FUNCTION TRUST_SYNC_SupportsSyncBufferMode : BOOL
VAR_INPUT
    BufferMode : MC_BUFFER_MODE;
END_VAR
TRUST_SYNC_SupportsSyncBufferMode :=
    (BufferMode = MC_BUFFER_MODE#mcAborting) OR
    (BufferMode = MC_BUFFER_MODE#mcBuffered);
END_FUNCTION

FUNCTION TRUST_SYNC_ClearActiveCommandSlot : BOOL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
g_trust_sync_active_command_id[AxisIndex] := UINT#0;
g_trust_sync_active_owner[AxisIndex] := UINT#0;
g_trust_sync_active_command_kind[AxisIndex] := TRUST_SYNC_COMMAND_KIND#trustSyncNone;
g_trust_sync_active_buffer_mode[AxisIndex] := MC_BUFFER_MODE#mcAborting;
g_trust_sync_active_master_axis_index[AxisIndex] := UINT#0;
g_trust_sync_active_ratio_numerator[AxisIndex] := INT#0;
g_trust_sync_active_ratio_denominator[AxisIndex] := UINT#1;
g_trust_sync_active_master_offset[AxisIndex] := REAL#0.0;
g_trust_sync_active_slave_offset[AxisIndex] := REAL#0.0;
g_trust_sync_active_master_scaling[AxisIndex] := REAL#1.0;
g_trust_sync_active_slave_scaling[AxisIndex] := REAL#1.0;
g_trust_sync_active_master_start_distance[AxisIndex] := REAL#0.0;
g_trust_sync_active_master_sync_position[AxisIndex] := REAL#0.0;
g_trust_sync_active_slave_sync_position[AxisIndex] := REAL#0.0;
g_trust_sync_active_velocity[AxisIndex] := REAL#0.0;
g_trust_sync_active_acceleration[AxisIndex] := REAL#0.0;
g_trust_sync_active_deceleration[AxisIndex] := REAL#0.0;
g_trust_sync_active_jerk[AxisIndex] := REAL#0.0;
g_trust_sync_active_start_mode[AxisIndex] := MC_START_MODE#mcAbsolute;
g_trust_sync_active_sync_mode[AxisIndex] := MC_SYNC_MODE#mcShortest;
g_trust_sync_active_master_value_source[AxisIndex] := MC_SOURCE#mcSetValue;
g_trust_sync_active_cam_table_id[AxisIndex] := UINT#0;
g_trust_sync_active_command_start_master_position[AxisIndex] := REAL#0.0;
g_trust_sync_active_command_start_slave_position[AxisIndex] := REAL#0.0;
g_trust_sync_active_start_sync_seen[AxisIndex] := FALSE;
g_trust_sync_active_start_sync_pulse[AxisIndex] := FALSE;
g_trust_sync_active_end_of_profile_pulse[AxisIndex] := FALSE;
g_trust_sync_active_in_sync[AxisIndex] := FALSE;
g_trust_sync_active_in_gear[AxisIndex] := FALSE;
g_trust_sync_active_previous_source_position[AxisIndex] := REAL#0.0;
TRUST_SYNC_ClearActiveCommandSlot := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_ClearQueuedCommandSlot : BOOL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
g_trust_sync_queued_command_id[AxisIndex] := UINT#0;
g_trust_sync_queued_owner[AxisIndex] := UINT#0;
g_trust_sync_queued_buffer_clears[AxisIndex] := UINT#0;
g_trust_sync_queued_command_kind[AxisIndex] := TRUST_SYNC_COMMAND_KIND#trustSyncNone;
g_trust_sync_queued_buffer_mode[AxisIndex] := MC_BUFFER_MODE#mcAborting;
g_trust_sync_queued_master_axis_index[AxisIndex] := UINT#0;
g_trust_sync_queued_ratio_numerator[AxisIndex] := INT#0;
g_trust_sync_queued_ratio_denominator[AxisIndex] := UINT#1;
g_trust_sync_queued_master_offset[AxisIndex] := REAL#0.0;
g_trust_sync_queued_slave_offset[AxisIndex] := REAL#0.0;
g_trust_sync_queued_master_scaling[AxisIndex] := REAL#1.0;
g_trust_sync_queued_slave_scaling[AxisIndex] := REAL#1.0;
g_trust_sync_queued_master_start_distance[AxisIndex] := REAL#0.0;
g_trust_sync_queued_master_sync_position[AxisIndex] := REAL#0.0;
g_trust_sync_queued_slave_sync_position[AxisIndex] := REAL#0.0;
g_trust_sync_queued_velocity[AxisIndex] := REAL#0.0;
g_trust_sync_queued_acceleration[AxisIndex] := REAL#0.0;
g_trust_sync_queued_deceleration[AxisIndex] := REAL#0.0;
g_trust_sync_queued_jerk[AxisIndex] := REAL#0.0;
g_trust_sync_queued_start_mode[AxisIndex] := MC_START_MODE#mcAbsolute;
g_trust_sync_queued_sync_mode[AxisIndex] := MC_SYNC_MODE#mcShortest;
g_trust_sync_queued_master_value_source[AxisIndex] := MC_SOURCE#mcSetValue;
g_trust_sync_queued_cam_table_id[AxisIndex] := UINT#0;
TRUST_SYNC_ClearQueuedCommandSlot := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_ResetSelection : BOOL
VAR_INPUT
    AxisIndex : UINT;
END_VAR
VAR
    PointIndex : INT;
END_VAR
g_trust_sync_selected_cam_ready[AxisIndex] := FALSE;
g_trust_sync_selected_cam_id[AxisIndex] := UINT#0;
g_trust_sync_selected_cam_periodic[AxisIndex] := FALSE;
g_trust_sync_selected_cam_master_absolute[AxisIndex] := TRUE;
g_trust_sync_selected_cam_slave_absolute[AxisIndex] := TRUE;
g_trust_sync_selected_cam_point_count[AxisIndex] := UINT#0;
FOR PointIndex := INT#0 TO INT#7 DO
    g_trust_sync_selected_cam_master[AxisIndex, PointIndex] := REAL#0.0;
    g_trust_sync_selected_cam_slave[AxisIndex, PointIndex] := REAL#0.0;
END_FOR;
TRUST_SYNC_ResetSelection := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_NextCommandId : UINT
VAR_INPUT
    AxisIndex : UINT;
END_VAR
g_trust_sync_next_command_id[AxisIndex] := g_trust_sync_next_command_id[AxisIndex] + UINT#1;
IF g_trust_sync_next_command_id[AxisIndex] = UINT#0 THEN
    g_trust_sync_next_command_id[AxisIndex] := UINT#1;
END_IF;
TRUST_SYNC_NextCommandId := g_trust_sync_next_command_id[AxisIndex];
END_FUNCTION

FUNCTION TRUST_SYNC_NextOwnerToken : UINT
(* A token that tells one coupling block instance from the others; each block takes one on its
   first call and marks the couplings it starts with it. *)
IF g_trust_sync_last_owner_token = UINT#65535 THEN
    g_trust_sync_last_owner_token := UINT#1;
ELSE
    g_trust_sync_last_owner_token := g_trust_sync_last_owner_token + UINT#1;
END_IF;
TRUST_SYNC_NextOwnerToken := g_trust_sync_last_owner_token;
END_FUNCTION

FUNCTION TRUST_SYNC_CommandWasAborted : BOOL
VAR_INPUT
    AxisIndex : UINT;
    CommandID : UINT;
END_VAR
TRUST_SYNC_CommandWasAborted := (CommandID <> UINT#0) AND (
    (g_trust_sync_aborted0_command_id[AxisIndex] = CommandID) OR
    (g_trust_sync_aborted1_command_id[AxisIndex] = CommandID) OR
    (g_trust_sync_aborted2_command_id[AxisIndex] = CommandID));
END_FUNCTION

FUNCTION TRUST_SYNC_ClearAbortedCommand : BOOL
VAR_INPUT
    AxisIndex : UINT;
    CommandID : UINT;
END_VAR
TRUST_SYNC_ClearAbortedCommand := FALSE;
IF g_trust_sync_aborted0_command_id[AxisIndex] = CommandID THEN
    g_trust_sync_aborted0_command_id[AxisIndex] := UINT#0;
    g_trust_sync_aborted0_error_id[AxisIndex] := WORD#16#0000;
    TRUST_SYNC_ClearAbortedCommand := TRUE;
END_IF;
IF g_trust_sync_aborted1_command_id[AxisIndex] = CommandID THEN
    g_trust_sync_aborted1_command_id[AxisIndex] := UINT#0;
    g_trust_sync_aborted1_error_id[AxisIndex] := WORD#16#0000;
    TRUST_SYNC_ClearAbortedCommand := TRUE;
END_IF;
IF g_trust_sync_aborted2_command_id[AxisIndex] = CommandID THEN
    g_trust_sync_aborted2_command_id[AxisIndex] := UINT#0;
    g_trust_sync_aborted2_error_id[AxisIndex] := WORD#16#0000;
    TRUST_SYNC_ClearAbortedCommand := TRUE;
END_IF;
END_FUNCTION

FUNCTION TRUST_SYNC_RecordAbortedCommand : BOOL
VAR_INPUT
    AxisIndex : UINT;
    CommandID : UINT;
    ErrorID : WORD;
END_VAR
(* The command ended before its block saw it end: with CommandAborted when ErrorID is 16#0000, and
   with Error and ErrorID otherwise, as the single-axis kernel records its commands. *)
TRUST_SYNC_RecordAbortedCommand := FALSE;
IF CommandID <> UINT#0 THEN
    IF g_trust_sync_aborted0_command_id[AxisIndex] = CommandID THEN
        g_trust_sync_aborted0_error_id[AxisIndex] := ErrorID;
        TRUST_SYNC_RecordAbortedCommand := TRUE;
    ELSIF g_trust_sync_aborted1_command_id[AxisIndex] = CommandID THEN
        g_trust_sync_aborted1_error_id[AxisIndex] := ErrorID;
        TRUST_SYNC_RecordAbortedCommand := TRUE;
    ELSIF g_trust_sync_aborted2_command_id[AxisIndex] = CommandID THEN
        g_trust_sync_aborted2_error_id[AxisIndex] := ErrorID;
        TRUST_SYNC_RecordAbortedCommand := TRUE;
    ELSIF g_trust_sync_aborted0_command_id[AxisIndex] = UINT#0 THEN
        g_trust_sync_aborted0_command_id[AxisIndex] := CommandID;
        g_trust_sync_aborted0_error_id[AxisIndex] := ErrorID;
        TRUST_SYNC_RecordAbortedCommand := TRUE;
    ELSIF g_trust_sync_aborted1_command_id[AxisIndex] = UINT#0 THEN
        g_trust_sync_aborted1_command_id[AxisIndex] := CommandID;
        g_trust_sync_aborted1_error_id[AxisIndex] := ErrorID;
        TRUST_SYNC_RecordAbortedCommand := TRUE;
    ELSIF g_trust_sync_aborted2_command_id[AxisIndex] = UINT#0 THEN
        g_trust_sync_aborted2_command_id[AxisIndex] := CommandID;
        g_trust_sync_aborted2_error_id[AxisIndex] := ErrorID;
        TRUST_SYNC_RecordAbortedCommand := TRUE;
    END_IF;
END_IF;
END_FUNCTION

FUNCTION TRUST_SYNC_AbortedCommandErrorID : WORD
VAR_INPUT
    AxisIndex : UINT;
    CommandID : UINT;
END_VAR
(* The error recorded with the aborted command, 16#0000 for one that ended with CommandAborted. *)
TRUST_SYNC_AbortedCommandErrorID := WORD#16#0000;
IF g_trust_sync_aborted0_command_id[AxisIndex] = CommandID THEN
    TRUST_SYNC_AbortedCommandErrorID := g_trust_sync_aborted0_error_id[AxisIndex];
ELSIF g_trust_sync_aborted1_command_id[AxisIndex] = CommandID THEN
    TRUST_SYNC_AbortedCommandErrorID := g_trust_sync_aborted1_error_id[AxisIndex];
ELSIF g_trust_sync_aborted2_command_id[AxisIndex] = CommandID THEN
    TRUST_SYNC_AbortedCommandErrorID := g_trust_sync_aborted2_error_id[AxisIndex];
END_IF;
END_FUNCTION

FUNCTION TRUST_SYNC_SlaveTakesCoupling : BOOL
VAR_INPUT
    SlaveIndex : UINT;
END_VAR
(* Whether a buffered coupling may start on the slave now: the single-axis kernel has no command on
   it, active or queued, and the axis is neither stopping, disabled nor in ErrorStop (PLCopen Part 1
   v2.0 §3.3 and Table 4: a buffered command starts once the previous motion and a held stop have
   ended). *)
TRUST_SYNC_SlaveTakesCoupling :=
    (g_trust_motion_active_command_id[SlaveIndex] = UINT#0) AND
    (g_trust_motion_queue_depth[SlaveIndex] = UINT#0) AND
    (g_trust_motion_state[SlaveIndex] <> MC_AXIS_STATUS#mcStopping) AND
    (g_trust_motion_state[SlaveIndex] <> MC_AXIS_STATUS#mcDisabled) AND
    (g_trust_motion_state[SlaveIndex] <> MC_AXIS_STATUS#mcErrorStop);
END_FUNCTION

FUNCTION TRUST_SYNC_EndCouplingLeftBySlave : BOOL
VAR_INPUT
    SlaveIndex : UINT;
END_VAR
VAR
    ErrorID : WORD;
    Ended : BOOL;
END_VAR
(* A coupling holds its slave in SynchronizedMotion from its start (PLCopen Part 1 v2.0 §2.1). A
   slave that has left that state was taken by another block: MC_Power with Enable FALSE (Disabled),
   an axis error (ErrorStop), MC_Stop (Stopping) or a single-axis motion command. That ends the
   coupling and the coupling buffered behind it, as the single-axis kernel ends its own commands:
   with Error and the axis error in ErrorStop, and with CommandAborted otherwise. A buffered coupling
   also ends, before it starts, when the slave's buffer is cleared, as a buffered single-axis command
   does: by an aborting motion command, MC_Stop, a power off or an axis error (PLCopen Part 1 v2.0
   §2.4.2: 'The buffer is cleared'). An axis error
   of the coupled slave stops it as it stops a moving axis: ErrorStop, with the buffered commands
   flushed (PLCopen Part 1 v2.0 §2.2.2), and the coupling ends with Error and that error. *)
IF (g_trust_sync_active_command_id[SlaveIndex] <> UINT#0) AND (g_trust_motion_axis_error[SlaveIndex] <> WORD#16#0000) AND
   (g_trust_motion_state[SlaveIndex] = MC_AXIS_STATUS#mcSynchronizedMotion) THEN
    TRUST_MOTION_EnterErrorStopAndFlushQueue(AxisIndex := SlaveIndex);
END_IF;
ErrorID := WORD#16#0000;
IF g_trust_motion_state[SlaveIndex] = MC_AXIS_STATUS#mcErrorStop THEN
    ErrorID := g_trust_motion_axis_error[SlaveIndex];
END_IF;
Ended := FALSE;
IF (g_trust_sync_active_command_id[SlaveIndex] <> UINT#0) AND (g_trust_motion_state[SlaveIndex] <> MC_AXIS_STATUS#mcSynchronizedMotion) THEN
    TRUST_SYNC_RecordAbortedCommand(AxisIndex := SlaveIndex, CommandID := g_trust_sync_active_command_id[SlaveIndex], ErrorID := ErrorID);
    TRUST_SYNC_ClearActiveCommandSlot(AxisIndex := SlaveIndex);
    Ended := TRUE;
END_IF;
IF (g_trust_sync_queued_command_id[SlaveIndex] <> UINT#0) AND
   (Ended OR (g_trust_motion_state[SlaveIndex] = MC_AXIS_STATUS#mcDisabled) OR (g_trust_motion_state[SlaveIndex] = MC_AXIS_STATUS#mcErrorStop) OR
    (g_trust_motion_buffer_clears[SlaveIndex] <> g_trust_sync_queued_buffer_clears[SlaveIndex])) THEN
    TRUST_SYNC_RecordAbortedCommand(AxisIndex := SlaveIndex, CommandID := g_trust_sync_queued_command_id[SlaveIndex], ErrorID := ErrorID);
    TRUST_SYNC_ClearQueuedCommandSlot(AxisIndex := SlaveIndex);
    Ended := TRUE;
END_IF;
TRUST_SYNC_EndCouplingLeftBySlave := Ended;
END_FUNCTION

FUNCTION TRUST_SYNC_PromoteQueuedCommand : BOOL
VAR_INPUT
    SlaveIndex : UINT;
END_VAR
(* A buffered coupling starts once the coupling before it has ended and the slave takes it
   (TRUST_SYNC_SlaveTakesCoupling), from the positions of that moment. *)
TRUST_SYNC_PromoteQueuedCommand := FALSE;
IF (g_trust_sync_active_command_id[SlaveIndex] = UINT#0) AND (g_trust_sync_queued_command_id[SlaveIndex] <> UINT#0) AND
   TRUST_SYNC_SlaveTakesCoupling(SlaveIndex := SlaveIndex) THEN
    g_trust_sync_active_command_id[SlaveIndex] := g_trust_sync_queued_command_id[SlaveIndex];
    g_trust_sync_active_owner[SlaveIndex] := g_trust_sync_queued_owner[SlaveIndex];
    g_trust_sync_active_command_kind[SlaveIndex] := g_trust_sync_queued_command_kind[SlaveIndex];
    g_trust_sync_active_buffer_mode[SlaveIndex] := g_trust_sync_queued_buffer_mode[SlaveIndex];
    g_trust_sync_active_master_axis_index[SlaveIndex] := g_trust_sync_queued_master_axis_index[SlaveIndex];
    g_trust_sync_active_ratio_numerator[SlaveIndex] := g_trust_sync_queued_ratio_numerator[SlaveIndex];
    g_trust_sync_active_ratio_denominator[SlaveIndex] := g_trust_sync_queued_ratio_denominator[SlaveIndex];
    g_trust_sync_active_master_offset[SlaveIndex] := g_trust_sync_queued_master_offset[SlaveIndex];
    g_trust_sync_active_slave_offset[SlaveIndex] := g_trust_sync_queued_slave_offset[SlaveIndex];
    g_trust_sync_active_master_scaling[SlaveIndex] := g_trust_sync_queued_master_scaling[SlaveIndex];
    g_trust_sync_active_slave_scaling[SlaveIndex] := g_trust_sync_queued_slave_scaling[SlaveIndex];
    g_trust_sync_active_master_start_distance[SlaveIndex] := g_trust_sync_queued_master_start_distance[SlaveIndex];
    g_trust_sync_active_master_sync_position[SlaveIndex] := g_trust_sync_queued_master_sync_position[SlaveIndex];
    g_trust_sync_active_slave_sync_position[SlaveIndex] := g_trust_sync_queued_slave_sync_position[SlaveIndex];
    g_trust_sync_active_velocity[SlaveIndex] := g_trust_sync_queued_velocity[SlaveIndex];
    g_trust_sync_active_acceleration[SlaveIndex] := g_trust_sync_queued_acceleration[SlaveIndex];
    g_trust_sync_active_deceleration[SlaveIndex] := g_trust_sync_queued_deceleration[SlaveIndex];
    g_trust_sync_active_jerk[SlaveIndex] := g_trust_sync_queued_jerk[SlaveIndex];
    g_trust_sync_active_start_mode[SlaveIndex] := g_trust_sync_queued_start_mode[SlaveIndex];
    g_trust_sync_active_sync_mode[SlaveIndex] := g_trust_sync_queued_sync_mode[SlaveIndex];
    g_trust_sync_active_master_value_source[SlaveIndex] := g_trust_sync_queued_master_value_source[SlaveIndex];
    g_trust_sync_active_cam_table_id[SlaveIndex] := g_trust_sync_queued_cam_table_id[SlaveIndex];
    TRUST_SYNC_ClearQueuedCommandSlot(AxisIndex := SlaveIndex);
    TRUST_SYNC_BeginActiveCommand(SlaveIndex := SlaveIndex);
    TRUST_SYNC_PromoteQueuedCommand := TRUE;
END_IF;
END_FUNCTION

FUNCTION_BLOCK TRUST_SYNC_RequestBufferedCommand
VAR_INPUT
    AxisIndex : UINT;
    Kind : TRUST_SYNC_COMMAND_KIND;
    BufferMode : MC_BUFFER_MODE;
    Owner : UINT; (* the requesting block's token, TRUST_SYNC_NextOwnerToken *)
END_VAR
VAR_OUTPUT
    Accepted : BOOL;
    ActiveNow : BOOL;
    Error : BOOL;
    ErrorID : WORD;
    CommandID : UINT;
END_VAR
(* Each request answers for itself: an error of an earlier request of the same block must not be
   reported for a command this request has accepted. An aborting coupling also aborts the slave's
   single-axis commands, active and buffered (CommandAborted), as an aborting single-axis command
   does; a buffered one starts only when the slave takes it (TRUST_SYNC_SlaveTakesCoupling). *)
Accepted := FALSE;
ActiveNow := FALSE;
Error := FALSE;
ErrorID := WORD#16#0000;
CommandID := UINT#0;
IF NOT TRUST_SYNC_SupportsSyncBufferMode(BufferMode := BufferMode) THEN
    Error := TRUE;
    ErrorID := WORD#16#0500;
ELSIF BufferMode = MC_BUFFER_MODE#mcAborting THEN
    IF g_trust_sync_active_command_id[AxisIndex] <> UINT#0 THEN
        TRUST_SYNC_RecordAbortedCommand(AxisIndex := AxisIndex, CommandID := g_trust_sync_active_command_id[AxisIndex], ErrorID := WORD#16#0000);
    END_IF;
    IF g_trust_sync_queued_command_id[AxisIndex] <> UINT#0 THEN
        TRUST_SYNC_RecordAbortedCommand(AxisIndex := AxisIndex, CommandID := g_trust_sync_queued_command_id[AxisIndex], ErrorID := WORD#16#0000);
    END_IF;
    TRUST_MOTION_AbortAllCommands(AxisIndex := AxisIndex, ErrorID := WORD#16#0000);
    TRUST_SYNC_ClearActiveCommandSlot(AxisIndex := AxisIndex);
    TRUST_SYNC_ClearQueuedCommandSlot(AxisIndex := AxisIndex);
    CommandID := TRUST_SYNC_NextCommandId(AxisIndex := AxisIndex);
    g_trust_sync_active_command_id[AxisIndex] := CommandID;
    g_trust_sync_active_owner[AxisIndex] := Owner;
    g_trust_sync_active_command_kind[AxisIndex] := Kind;
    g_trust_sync_active_buffer_mode[AxisIndex] := BufferMode;
    Accepted := TRUE;
    ActiveNow := TRUE;
ELSIF (g_trust_sync_active_command_id[AxisIndex] = UINT#0) AND (g_trust_sync_queued_command_id[AxisIndex] = UINT#0) AND
      TRUST_SYNC_SlaveTakesCoupling(SlaveIndex := AxisIndex) THEN
    CommandID := TRUST_SYNC_NextCommandId(AxisIndex := AxisIndex);
    g_trust_sync_active_command_id[AxisIndex] := CommandID;
    g_trust_sync_active_owner[AxisIndex] := Owner;
    g_trust_sync_active_command_kind[AxisIndex] := Kind;
    g_trust_sync_active_buffer_mode[AxisIndex] := BufferMode;
    Accepted := TRUE;
    ActiveNow := TRUE;
ELSIF g_trust_sync_queued_command_id[AxisIndex] = UINT#0 THEN
    CommandID := TRUST_SYNC_NextCommandId(AxisIndex := AxisIndex);
    g_trust_sync_queued_command_id[AxisIndex] := CommandID;
    g_trust_sync_queued_owner[AxisIndex] := Owner;
    g_trust_sync_queued_buffer_clears[AxisIndex] := g_trust_motion_buffer_clears[AxisIndex];
    g_trust_sync_queued_command_kind[AxisIndex] := Kind;
    g_trust_sync_queued_buffer_mode[AxisIndex] := BufferMode;
    Accepted := TRUE;
    ActiveNow := FALSE;
ELSE
    Error := TRUE;
    ErrorID := WORD#16#0400;
END_IF;
END_FUNCTION_BLOCK

FUNCTION TRUST_SYNC_ReadMasterSourcePosition : REAL
VAR_INPUT
    MasterAxisIndex : UINT;
    Source : MC_SOURCE;
END_VAR
(* The master's position in the single-axis kernel, which the single-axis blocks move: its
   commanded, set or actual value, as MC_SOURCE names it. *)
IF Source = MC_SOURCE#mcActualValue THEN
    TRUST_SYNC_ReadMasterSourcePosition := g_trust_motion_actual_position[MasterAxisIndex];
ELSIF Source = MC_SOURCE#mcSetValue THEN
    TRUST_SYNC_ReadMasterSourcePosition := g_trust_motion_set_position[MasterAxisIndex];
ELSE
    TRUST_SYNC_ReadMasterSourcePosition := g_trust_motion_commanded_position[MasterAxisIndex];
END_IF;
END_FUNCTION

FUNCTION TRUST_SYNC_CamLastPointIndex : INT
VAR_INPUT
    SlaveIndex : UINT;
END_VAR
TRUST_SYNC_CamLastPointIndex := INT#0;
IF g_trust_sync_selected_cam_point_count[SlaveIndex] > UINT#0 THEN
    TRUST_SYNC_CamLastPointIndex := UINT_TO_INT(g_trust_sync_selected_cam_point_count[SlaveIndex]) - INT#1;
END_IF;
END_FUNCTION

FUNCTION TRUST_SYNC_CamSlavePositionAt : REAL
VAR_INPUT
    SlaveIndex : UINT;
    SampleMaster : REAL;
END_VAR
VAR
    Index : INT;
    LastPoint : INT;
END_VAR
TRUST_SYNC_CamSlavePositionAt := REAL#0.0;
LastPoint := TRUST_SYNC_CamLastPointIndex(SlaveIndex := SlaveIndex);
IF g_trust_sync_selected_cam_point_count[SlaveIndex] > UINT#0 THEN
    TRUST_SYNC_CamSlavePositionAt := g_trust_sync_selected_cam_slave[SlaveIndex, 0];
END_IF;
FOR Index := INT#1 TO LastPoint DO
    IF SampleMaster >= g_trust_sync_selected_cam_master[SlaveIndex, Index] THEN
        TRUST_SYNC_CamSlavePositionAt := g_trust_sync_selected_cam_slave[SlaveIndex, Index];
    END_IF;
END_FOR;
END_FUNCTION

FUNCTION TRUST_SYNC_ApplySlaveTarget : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    TargetPosition : REAL;
END_VAR
VAR
    Position : REAL;
END_VAR
(* The coupled slave is where the coupling puts it, in the single-axis kernel that every readback
   reads: the virtual axis has no following error, so its commanded, set and actual positions are
   the target. The target stays inside the slave's enabled software limits, as the target of a
   single-axis move does (docs/PLCOPEN_DECISIONS.md, 2026-04-11). *)
Position := TRUST_MOTION_ClampPositionToSoftwareLimits(AxisIndex := SlaveIndex, RequestedPosition := TargetPosition);
g_trust_motion_commanded_position[SlaveIndex] := Position;
g_trust_motion_set_position[SlaveIndex] := Position;
g_trust_motion_actual_position[SlaveIndex] := Position;
TRUST_SYNC_ApplySlaveTarget := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_BeginActiveCommand : BOOL
VAR_INPUT
    SlaveIndex : UINT;
END_VAR
VAR
    MasterAxisIndex : UINT;
END_VAR
MasterAxisIndex := g_trust_sync_active_master_axis_index[SlaveIndex];
g_trust_sync_active_command_start_master_position[SlaveIndex] := TRUST_SYNC_ReadMasterSourcePosition(
    MasterAxisIndex := MasterAxisIndex,
    Source := g_trust_sync_active_master_value_source[SlaveIndex]
);
g_trust_sync_active_command_start_slave_position[SlaveIndex] := g_trust_motion_commanded_position[SlaveIndex];
g_trust_sync_active_start_sync_seen[SlaveIndex] := FALSE;
g_trust_sync_active_start_sync_pulse[SlaveIndex] := FALSE;
g_trust_sync_active_end_of_profile_pulse[SlaveIndex] := FALSE;
g_trust_sync_active_in_sync[SlaveIndex] := FALSE;
g_trust_sync_active_in_gear[SlaveIndex] := FALSE;
g_trust_sync_active_previous_source_position[SlaveIndex] := g_trust_sync_active_command_start_master_position[SlaveIndex];
(* 'A change of state is reflected immediately when issuing the corresponding motion command'
   (PLCopen Part 1 v2.0 §2.1): the slave is in SynchronizedMotion from the coupling's start, also
   while a cam or MC_GearInPos waits for its sync position. *)
g_trust_motion_state[SlaveIndex] := MC_AXIS_STATUS#mcSynchronizedMotion;
TRUST_SYNC_BeginActiveCommand := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_CamRefMasterPoint : REAL
VAR_INPUT
    CamTable : MC_CAM_REF;
    PointIndex : INT;
END_VAR
CASE PointIndex OF
    INT#0: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition0;
    INT#1: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition1;
    INT#2: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition2;
    INT#3: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition3;
    INT#4: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition4;
    INT#5: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition5;
    INT#6: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition6;
    INT#7: TRUST_SYNC_CamRefMasterPoint := CamTable.MasterPosition7;
ELSE
    TRUST_SYNC_CamRefMasterPoint := REAL#0.0;
END_CASE;
END_FUNCTION

FUNCTION TRUST_SYNC_CamRefSlavePoint : REAL
VAR_INPUT
    CamTable : MC_CAM_REF;
    PointIndex : INT;
END_VAR
CASE PointIndex OF
    INT#0: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition0;
    INT#1: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition1;
    INT#2: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition2;
    INT#3: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition3;
    INT#4: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition4;
    INT#5: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition5;
    INT#6: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition6;
    INT#7: TRUST_SYNC_CamRefSlavePoint := CamTable.SlavePosition7;
ELSE
    TRUST_SYNC_CamRefSlavePoint := REAL#0.0;
END_CASE;
END_FUNCTION

FUNCTION TRUST_SYNC_LoadSelectedCamFromRef : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    CamTable : MC_CAM_REF;
    Periodic : BOOL;
    MasterAbsolute : BOOL;
    SlaveAbsolute : BOOL;
END_VAR
VAR
    PointIndex : INT;
    PointCount : INT;
END_VAR
TRUST_SYNC_ResetSelection(AxisIndex := SlaveIndex);
PointCount := UINT_TO_INT(CamTable.NumberOfPairs);
IF PointCount > INT#8 THEN
    PointCount := INT#8;
END_IF;
IF PointCount < INT#0 THEN
    PointCount := INT#0;
END_IF;
g_trust_sync_selected_cam_ready[SlaveIndex] := PointCount > INT#0;
g_trust_sync_selected_cam_id[SlaveIndex] := CamTable.CamId;
g_trust_sync_selected_cam_periodic[SlaveIndex] := Periodic;
g_trust_sync_selected_cam_master_absolute[SlaveIndex] := MasterAbsolute;
g_trust_sync_selected_cam_slave_absolute[SlaveIndex] := SlaveAbsolute;
g_trust_sync_selected_cam_point_count[SlaveIndex] := INT_TO_UINT(PointCount);
FOR PointIndex := INT#0 TO PointCount - INT#1 DO
    g_trust_sync_selected_cam_master[SlaveIndex, PointIndex] := TRUST_SYNC_CamRefMasterPoint(CamTable := CamTable, PointIndex := PointIndex);
    g_trust_sync_selected_cam_slave[SlaveIndex, PointIndex] := TRUST_SYNC_CamRefSlavePoint(CamTable := CamTable, PointIndex := PointIndex);
END_FOR;
TRUST_SYNC_LoadSelectedCamFromRef := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_StoreActiveCamParameters : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    MasterIndex : UINT;
    MasterOffset : REAL;
    SlaveOffset : REAL;
    MasterScaling : REAL;
    SlaveScaling : REAL;
    MasterStartDistance : REAL;
    MasterSyncPosition : REAL;
    StartMode : MC_START_MODE;
    MasterValueSource : MC_SOURCE;
    CamTableID : MC_CAM_ID;
END_VAR
g_trust_sync_active_master_axis_index[SlaveIndex] := MasterIndex;
g_trust_sync_active_master_offset[SlaveIndex] := MasterOffset;
g_trust_sync_active_slave_offset[SlaveIndex] := SlaveOffset;
g_trust_sync_active_master_scaling[SlaveIndex] := MasterScaling;
g_trust_sync_active_slave_scaling[SlaveIndex] := SlaveScaling;
g_trust_sync_active_master_start_distance[SlaveIndex] := MasterStartDistance;
g_trust_sync_active_master_sync_position[SlaveIndex] := MasterSyncPosition;
g_trust_sync_active_start_mode[SlaveIndex] := StartMode;
g_trust_sync_active_master_value_source[SlaveIndex] := MasterValueSource;
g_trust_sync_active_cam_table_id[SlaveIndex] := CamTableID;
TRUST_SYNC_StoreActiveCamParameters := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_StoreQueuedCamParameters : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    MasterIndex : UINT;
    MasterOffset : REAL;
    SlaveOffset : REAL;
    MasterScaling : REAL;
    SlaveScaling : REAL;
    MasterStartDistance : REAL;
    MasterSyncPosition : REAL;
    StartMode : MC_START_MODE;
    MasterValueSource : MC_SOURCE;
    CamTableID : MC_CAM_ID;
END_VAR
g_trust_sync_queued_master_axis_index[SlaveIndex] := MasterIndex;
g_trust_sync_queued_master_offset[SlaveIndex] := MasterOffset;
g_trust_sync_queued_slave_offset[SlaveIndex] := SlaveOffset;
g_trust_sync_queued_master_scaling[SlaveIndex] := MasterScaling;
g_trust_sync_queued_slave_scaling[SlaveIndex] := SlaveScaling;
g_trust_sync_queued_master_start_distance[SlaveIndex] := MasterStartDistance;
g_trust_sync_queued_master_sync_position[SlaveIndex] := MasterSyncPosition;
g_trust_sync_queued_start_mode[SlaveIndex] := StartMode;
g_trust_sync_queued_master_value_source[SlaveIndex] := MasterValueSource;
g_trust_sync_queued_cam_table_id[SlaveIndex] := CamTableID;
TRUST_SYNC_StoreQueuedCamParameters := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_StoreActiveGearParameters : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    MasterIndex : UINT;
    RatioNumerator : INT;
    RatioDenominator : UINT;
    MasterValueSource : MC_SOURCE;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
g_trust_sync_active_master_axis_index[SlaveIndex] := MasterIndex;
g_trust_sync_active_ratio_numerator[SlaveIndex] := RatioNumerator;
g_trust_sync_active_ratio_denominator[SlaveIndex] := RatioDenominator;
g_trust_sync_active_master_value_source[SlaveIndex] := MasterValueSource;
g_trust_sync_active_acceleration[SlaveIndex] := Acceleration;
g_trust_sync_active_deceleration[SlaveIndex] := Deceleration;
g_trust_sync_active_jerk[SlaveIndex] := Jerk;
TRUST_SYNC_StoreActiveGearParameters := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_StoreQueuedGearParameters : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    MasterIndex : UINT;
    RatioNumerator : INT;
    RatioDenominator : UINT;
    MasterValueSource : MC_SOURCE;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
g_trust_sync_queued_master_axis_index[SlaveIndex] := MasterIndex;
g_trust_sync_queued_ratio_numerator[SlaveIndex] := RatioNumerator;
g_trust_sync_queued_ratio_denominator[SlaveIndex] := RatioDenominator;
g_trust_sync_queued_master_value_source[SlaveIndex] := MasterValueSource;
g_trust_sync_queued_acceleration[SlaveIndex] := Acceleration;
g_trust_sync_queued_deceleration[SlaveIndex] := Deceleration;
g_trust_sync_queued_jerk[SlaveIndex] := Jerk;
TRUST_SYNC_StoreQueuedGearParameters := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_StoreActiveGearInPosParameters : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    MasterIndex : UINT;
    RatioNumerator : INT;
    RatioDenominator : UINT;
    MasterValueSource : MC_SOURCE;
    MasterSyncPosition : REAL;
    SlaveSyncPosition : REAL;
    SyncMode : MC_SYNC_MODE;
    MasterStartDistance : REAL;
    Velocity : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
g_trust_sync_active_master_axis_index[SlaveIndex] := MasterIndex;
g_trust_sync_active_ratio_numerator[SlaveIndex] := RatioNumerator;
g_trust_sync_active_ratio_denominator[SlaveIndex] := RatioDenominator;
g_trust_sync_active_master_value_source[SlaveIndex] := MasterValueSource;
g_trust_sync_active_master_sync_position[SlaveIndex] := MasterSyncPosition;
g_trust_sync_active_slave_sync_position[SlaveIndex] := SlaveSyncPosition;
g_trust_sync_active_sync_mode[SlaveIndex] := SyncMode;
g_trust_sync_active_master_start_distance[SlaveIndex] := MasterStartDistance;
g_trust_sync_active_velocity[SlaveIndex] := Velocity;
g_trust_sync_active_acceleration[SlaveIndex] := Acceleration;
g_trust_sync_active_deceleration[SlaveIndex] := Deceleration;
g_trust_sync_active_jerk[SlaveIndex] := Jerk;
TRUST_SYNC_StoreActiveGearInPosParameters := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_StoreQueuedGearInPosParameters : BOOL
VAR_INPUT
    SlaveIndex : UINT;
    MasterIndex : UINT;
    RatioNumerator : INT;
    RatioDenominator : UINT;
    MasterValueSource : MC_SOURCE;
    MasterSyncPosition : REAL;
    SlaveSyncPosition : REAL;
    SyncMode : MC_SYNC_MODE;
    MasterStartDistance : REAL;
    Velocity : REAL;
    Acceleration : REAL;
    Deceleration : REAL;
    Jerk : REAL;
END_VAR
g_trust_sync_queued_master_axis_index[SlaveIndex] := MasterIndex;
g_trust_sync_queued_ratio_numerator[SlaveIndex] := RatioNumerator;
g_trust_sync_queued_ratio_denominator[SlaveIndex] := RatioDenominator;
g_trust_sync_queued_master_value_source[SlaveIndex] := MasterValueSource;
g_trust_sync_queued_master_sync_position[SlaveIndex] := MasterSyncPosition;
g_trust_sync_queued_slave_sync_position[SlaveIndex] := SlaveSyncPosition;
g_trust_sync_queued_sync_mode[SlaveIndex] := SyncMode;
g_trust_sync_queued_master_start_distance[SlaveIndex] := MasterStartDistance;
g_trust_sync_queued_velocity[SlaveIndex] := Velocity;
g_trust_sync_queued_acceleration[SlaveIndex] := Acceleration;
g_trust_sync_queued_deceleration[SlaveIndex] := Deceleration;
g_trust_sync_queued_jerk[SlaveIndex] := Jerk;
TRUST_SYNC_StoreQueuedGearInPosParameters := TRUE;
END_FUNCTION

FUNCTION TRUST_SYNC_ProcessActiveCommand : BOOL
VAR_INPUT
    SlaveIndex : UINT;
END_VAR
VAR
    MasterIndex : UINT;
    SourcePosition : REAL;
    PreviousSource : REAL;
    StartThreshold : REAL;
    TargetPosition : REAL;
    Ratio : REAL;
    LastPoint : INT;
    EffectiveMaster : REAL;
    ProfileEnd : REAL;
END_VAR
TRUST_SYNC_ProcessActiveCommand := FALSE;
g_trust_sync_active_start_sync_pulse[SlaveIndex] := FALSE;
g_trust_sync_active_end_of_profile_pulse[SlaveIndex] := FALSE;
IF g_trust_sync_active_command_id[SlaveIndex] <> UINT#0 THEN
MasterIndex := g_trust_sync_active_master_axis_index[SlaveIndex];
SourcePosition := TRUST_SYNC_ReadMasterSourcePosition(
    MasterAxisIndex := MasterIndex,
    Source := g_trust_sync_active_master_value_source[SlaveIndex]
);
PreviousSource := g_trust_sync_active_previous_source_position[SlaveIndex];
CASE g_trust_sync_active_command_kind[SlaveIndex] OF
    TRUST_SYNC_COMMAND_KIND#trustSyncCamIn:
        StartThreshold := g_trust_sync_active_master_sync_position[SlaveIndex] - g_trust_sync_active_master_start_distance[SlaveIndex];
        IF (NOT g_trust_sync_active_start_sync_seen[SlaveIndex]) AND (SourcePosition >= StartThreshold) THEN
            g_trust_sync_active_start_sync_seen[SlaveIndex] := TRUE;
        END_IF;
        IF SourcePosition >= g_trust_sync_active_master_sync_position[SlaveIndex] THEN
            g_trust_sync_active_in_sync[SlaveIndex] := TRUE;
        END_IF;
        IF g_trust_sync_active_start_mode[SlaveIndex] = MC_START_MODE#mcAbsolute THEN
            EffectiveMaster := (SourcePosition * g_trust_sync_active_master_scaling[SlaveIndex]) + g_trust_sync_active_master_offset[SlaveIndex];
        ELSE
            EffectiveMaster := ((SourcePosition - g_trust_sync_active_command_start_master_position[SlaveIndex]) * g_trust_sync_active_master_scaling[SlaveIndex]) + g_trust_sync_active_master_offset[SlaveIndex];
        END_IF;
        LastPoint := TRUST_SYNC_CamLastPointIndex(SlaveIndex := SlaveIndex);
        ProfileEnd := REAL#0.0;
        IF LastPoint >= INT#0 THEN
            ProfileEnd := g_trust_sync_selected_cam_master[SlaveIndex, LastPoint];
        END_IF;
        IF g_trust_sync_selected_cam_periodic[SlaveIndex] AND (PreviousSource < ProfileEnd) AND (SourcePosition >= ProfileEnd) THEN
            g_trust_sync_active_end_of_profile_pulse[SlaveIndex] := TRUE;
            IF EffectiveMaster > ProfileEnd THEN
                EffectiveMaster := EffectiveMaster - ProfileEnd;
            END_IF;
        ELSIF (NOT g_trust_sync_selected_cam_periodic[SlaveIndex]) AND (PreviousSource < ProfileEnd) AND (SourcePosition >= ProfileEnd) THEN
            g_trust_sync_active_end_of_profile_pulse[SlaveIndex] := TRUE;
            EffectiveMaster := ProfileEnd;
        END_IF;
        TargetPosition := TRUST_SYNC_CamSlavePositionAt(SlaveIndex := SlaveIndex, SampleMaster := EffectiveMaster);
        TargetPosition := (TargetPosition * g_trust_sync_active_slave_scaling[SlaveIndex]) + g_trust_sync_active_slave_offset[SlaveIndex];
        IF g_trust_sync_active_in_sync[SlaveIndex] THEN
            TRUST_SYNC_ApplySlaveTarget(SlaveIndex := SlaveIndex, TargetPosition := TargetPosition);
        END_IF;
    TRUST_SYNC_COMMAND_KIND#trustSyncGearIn:
        Ratio := REAL#0.0;
        IF g_trust_sync_active_ratio_denominator[SlaveIndex] <> UINT#0 THEN
            Ratio := INT_TO_REAL(g_trust_sync_active_ratio_numerator[SlaveIndex]) / UINT_TO_REAL(g_trust_sync_active_ratio_denominator[SlaveIndex]);
        END_IF;
        TargetPosition := g_trust_sync_active_command_start_slave_position[SlaveIndex] +
            ((SourcePosition - g_trust_sync_active_command_start_master_position[SlaveIndex]) * Ratio);
        TRUST_SYNC_ApplySlaveTarget(SlaveIndex := SlaveIndex, TargetPosition := TargetPosition);
        (* PLCopen Part 1 v2.0 §2.4.1: InGear is set when the set value equals the commanded value,
           and the virtual slave takes its coupled position at once, also while the master stands. *)
        g_trust_sync_active_in_gear[SlaveIndex] := TRUE;
    TRUST_SYNC_COMMAND_KIND#trustSyncGearInPos:
        StartThreshold := g_trust_sync_active_master_sync_position[SlaveIndex] - g_trust_sync_active_master_start_distance[SlaveIndex];
        IF (NOT g_trust_sync_active_start_sync_seen[SlaveIndex]) AND (SourcePosition >= StartThreshold) THEN
            g_trust_sync_active_start_sync_seen[SlaveIndex] := TRUE;
            g_trust_sync_active_start_sync_pulse[SlaveIndex] := TRUE;
        END_IF;
        IF SourcePosition >= g_trust_sync_active_master_sync_position[SlaveIndex] THEN
            Ratio := REAL#0.0;
            IF g_trust_sync_active_ratio_denominator[SlaveIndex] <> UINT#0 THEN
                Ratio := INT_TO_REAL(g_trust_sync_active_ratio_numerator[SlaveIndex]) / UINT_TO_REAL(g_trust_sync_active_ratio_denominator[SlaveIndex]);
            END_IF;
            TargetPosition := g_trust_sync_active_slave_sync_position[SlaveIndex] +
                ((SourcePosition - g_trust_sync_active_master_sync_position[SlaveIndex]) * Ratio);
            TRUST_SYNC_ApplySlaveTarget(SlaveIndex := SlaveIndex, TargetPosition := TargetPosition);
            g_trust_sync_active_in_sync[SlaveIndex] := TRUE;
        END_IF;
END_CASE;
g_trust_sync_active_previous_source_position[SlaveIndex] := SourcePosition;
TRUST_SYNC_ProcessActiveCommand := TRUE;
END_IF;
END_FUNCTION

FUNCTION_BLOCK TRUST_SYNC_TestProbe
VAR_IN_OUT
    Axis : AXIS_REF;
END_VAR
VAR_OUTPUT
    SelectedCamReady : BOOL;
    SelectedCamID : MC_CAM_ID;
    HasActiveCommand : BOOL;
    HasQueuedCommand : BOOL;
    InSync : BOOL;
    InGear : BOOL;
    StartSync : BOOL;
    EndOfProfile : BOOL;
END_VAR
VAR
    AxisIndex : UINT;
END_VAR
(* The synchronization kernel's own state of the axis: its selected cam and its coupling commands.
   The axis's state and positions are read with MC_ReadStatus and MC_ReadActualPosition. *)
AxisIndex := TRUST_SYNC_AxisIndex(Axis := Axis);
SelectedCamReady := g_trust_sync_selected_cam_ready[AxisIndex];
SelectedCamID := g_trust_sync_selected_cam_id[AxisIndex];
HasActiveCommand := g_trust_sync_active_command_id[AxisIndex] <> UINT#0;
HasQueuedCommand := g_trust_sync_queued_command_id[AxisIndex] <> UINT#0;
InSync := g_trust_sync_active_in_sync[AxisIndex];
InGear := g_trust_sync_active_in_gear[AxisIndex];
StartSync := g_trust_sync_active_start_sync_pulse[AxisIndex];
EndOfProfile := g_trust_sync_active_end_of_profile_pulse[AxisIndex];
END_FUNCTION_BLOCK
