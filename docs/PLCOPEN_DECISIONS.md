# PLCopen Decisions Log

This file tracks implementation decisions made where PLCopen profiles or source documents leave room for interpretation.

## 2026-12-07 - The positions from which the relative moves count

- Area: PLCopen Motion Part 1 single-axis profile, `MC_MoveRelative`, `MC_MoveAdditive`, `MC_MoveContinuousRelative`
- PLCopen context: Part 1 v2.0 §3.6: `MC_MoveRelative` "commands a controlled motion of a specified distance
  relative to the set position at the time of the execution", and in its example an aborting second move "adds on
  the actual position of 3250 the distance 4000 and moves the axis to the resulting position of 7250". §3.7:
  `MC_MoveAdditive` "commands a controlled motion of a specified relative distance additional to the most recent
  commanded position in the axis state 'DiscreteMotion'. The most recent commanded position may be the result of a
  previous MC_MoveAdditive motion which was aborted. If the FB is activated in the axis state 'ContinuousMotion', the
  specified relative distance is added to the set position at the time of the execution"; in its example the
  aborting second move "adds on the previous commanded position of 6000 the distance 4000". §3.12 names no position
  for `MC_MoveContinuousRelative`. Beckhoff's Tc2_MC2 `MC_MoveRelative` counts "based on the current set position",
  and its `MC_MoveAdditive` "based on the last target position instruction, irrespective of whether this was
  reached", and from the current set position when the axis is moving continuously. CODESYS SoftMotion's
  `MC_MoveAdditive` adds "the specified distance to the last specified target position", and in continuous motion
  "to the current position".
- Decision:
  - The single-axis kernel's virtual axis has no following error and moves at a move's end: a move ends at its
    block's call with `Execute` FALSE (the 2026-07-26 entry in `docs/PLCOPEN_DEVIATIONS.md`), so while a move is
    under way the axis still stands where that move began. The set position that the kernel reports holds the
    move's target from the move's start, and a coupling to a master's set value (`mcSetValue`, the 2026-12-06
    entry) follows it there. PLCopen's set position at the time of the execution, where the axis's set point
    stands, is therefore the axis's actual position.
  - `MC_MoveRelative` and `MC_MoveContinuousRelative` count their distance from the actual position at the time of
    the execution. An aborting `MC_MoveRelative` by 5 over an `MC_MoveAbsolute` from 0 to 10 that has not ended
    takes the axis to 5, as §3.6's example adds the distance to where the axis is and not to the aborted target, and
    so does a move by 5 after an `MC_Halt` has stopped that move.
  - `MC_MoveAdditive` counts from the most recent commanded position, the last target whether the axis reached it
    or not, in `DiscreteMotion` and in `Standstill`, so after a halt too. In `ContinuousMotion` it counts from where
    `MC_MoveRelative` counts. An aborting `MC_MoveAdditive` by 5 over that `MC_MoveAbsolute` takes the axis to 15
    (§3.7's example), and over an `MC_MoveContinuousAbsolute` from 0 to 10 that has not ended, to 5.
  - The blocks and the kernel's released commands take both positions from one function each,
    `TRUST_MOTION_RelativeMoveReference` and `TRUST_MOTION_AdditiveMoveReference`. A motion profile, which the
    kernel does not have yet, puts the set position on the path between a move's start and its target, and the
    relative moves then count from that set position.
- Reason: counted from the set position that the kernel reports, an aborting `MC_MoveRelative` would add its
  distance to the aborted move's target, as `MC_MoveAdditive` does, and after a halted move the axis would travel
  the halted move's whole distance too. `MC_MoveAdditive` in `ContinuousMotion` counted from the commanded position,
  the target of the continuous move or of a discrete move that a velocity move had aborted.

## 2026-12-07 - The homing blocks release their previous command

- Area: PLCopen Motion Part 5 homing profile, `MC_StepAbsoluteSwitch`, `MC_StepLimitSwitch`, `MC_StepBlock`,
  `MC_StepReferencePulse`, `MC_StepDistanceCoded`, `MC_HomeDirect`, `MC_HomeAbsolute`, `MC_FinishHoming`
- PLCopen context: Part 5 v2.0 gives its blocks the buffer modes of Part 1 ("BufferMode: Defines the chronological
  sequence of the FB. See Part 1, V 2.0 par. 2.4.2 'Aborting versus Buffered modes'") and builds a homing from steps
  (§1.2: "By using one or more connected function blocks one can create complex homing sequences"). Part 1 v2.0
  §2.4.1: "If an instance of a FB receives a new execute before it finished (as a series of commands on the same
  instance), the FB won't return any feedback, like 'Done' or 'CommandAborted', for the previous action", and "With
  'Execute' without 'ContinuousUpdate': The parameters are used with the rising edge of the 'Execute' input. To
  modify any parameter it is necessary to change the input parameter(s) and to trigger the 'Execute' input again."
  Beckhoff's Tc3_MC2_AdvancedHoming gives the `BufferMode` of its step blocks as "Not implemented", so TwinCAT does
  not buffer homing steps, and none of its pages describes a new `Execute` on a busy step block.
- Decision:
  - A new `Execute` on a homing block whose command is still on-going releases that command, as the 2026-12-06 entry
    decides for the single-axis blocks: the block reports only its new command, and the previous command keeps its
    place, active or buffered, and runs on without feedback, whether the new `Execute` is accepted or refused. An
    aborting new `Execute` aborts it without `CommandAborted`.
  - A homing command ends only at a call of its block: a step when its condition holds, which only those calls
    see, and `MC_HomeDirect`, `MC_HomeAbsolute` and `MC_FinishHoming` at the first of those calls at which they
    are active. The kernel therefore cannot run a released homing command alone as it runs a released single-axis
    command. The block keeps each command that it has released and runs it at each of its calls: its released
    commands first, and then the command that it reports, which comes after them in the buffer. At a new `Execute`
    the new command's request comes first, and the previous command then runs at the same call. A released step
    that fails stops the axis in ErrorStop and clears the buffer as a reported step does, without feedback, and the
    command that the block reports ends with that error. A program calls a homing block at every scan until every
    command that it started has ended.
  - A released homing command that an abort or a cleared buffer ends keeps its abort record until its block's next
    call, which frees it: the block follows the command to its end. A released single-axis command leaves no
    record, because no block follows it.
  - Each homing command keeps the inputs of its `Execute` (§2.4.1): its axis, direction, switch mode, velocity, set
    position, torque, time and distance limits, detection velocity limit and time, distance and dynamics; a
    buffered `MC_FinishHoming` takes its dynamics when it starts. The reference signal is no such input: it is the
    condition that a step waits for, so the block reads its `ReferenceSignal` input at each call, with the
    reference signal of the command's axis.
  - A homing block refuses a new `Execute` on another axis with `mcERR_AxisChanged` (16#0106) while a command that
    it started, reported or released, still runs on its first axis, and releases its previous command as at any
    refused `Execute`: the commands on the first axis run on there, and the block takes a command on the new axis
    once they have ended. CODESYS SoftMotion reports such a change with `SMC_AXIS_REF_CHANGED_DURING_OPERATION`
    ("AXIS_REF variable has been exchanged while the module was active"), and Beckhoff's TwinCAT CNC (TF5200)
    diagnosis 44001 ("FB error: axis reference changed, but former order isn't acknowledged") discards the new job
    while the job of the first axis stays active. The commands that a block follows are therefore all on one axis,
    which holds three at most, and the block keeps three released commands.
- Reason: Part 1 takes away only the previous action's feedback, so a homing sequence goes on as the program asked.
  Before this decision a homing block that got a new `Execute` forgot its previous command, which then held the axis
  in Homing for ever while the block stayed `Busy`, and a step read its inputs of the moment while it ran.
  Refusing a changed axis, as CODESYS and Beckhoff do, keeps every command that a block follows on one axis, so the
  block never has to drop one.

## 2026-12-08 - A single-axis command keeps the axis of its Execute

- Area: PLCopen Motion Part 1 single-axis blocks `MC_Home`, `MC_Halt`, `MC_MoveAbsolute`, `MC_MoveRelative`,
  `MC_MoveAdditive`, `MC_MoveVelocity`, `MC_MoveContinuousAbsolute`, `MC_MoveContinuousRelative`,
  `MC_WriteParameter`, `MC_WriteBoolParameter` and `MC_Stop`
- PLCopen context: Part 1 v2.0 §2.4.1: "With 'Execute' without 'ContinuousUpdate': The parameters are used with the
  rising edge of the 'Execute' input." The axis is each block's `VAR_IN_OUT`, and Part 1 does not say what a block
  does when a call gives it another axis while its command is on-going. CODESYS SoftMotion reports that with
  `SMC_AXIS_REF_CHANGED_DURING_OPERATION` ("AXIS_REF variable has been exchanged while the module was active"), and
  Beckhoff's TwinCAT CNC (TF5200) diagnosis 44001 ("FB error: axis reference changed, but former order isn't
  acknowledged") discards the new job while the job of the first axis stays active.
- Decision:
  - A single-axis command keeps the axis of its `Execute`, as a homing command does (2026-12-07): its block follows
    it there, starts it there when it leaves the buffer and frees its abort record there, also when the block's
    `Axis` input changes while the command waits or runs. A block called with another axis starts the commands
    buffered on both axes.
  - A block refuses a new `Execute` on another axis with `mcERR_AxisChanged` (16#0106) while its previous command is
    still active or buffered on its first axis, and releases that command as at any refused `Execute`
    (2026-12-06): it runs on there without feedback, and the block takes a command on the new axis at its next
    `Execute`. A command that has ended, or that an abort has ended, holds no block.
  - `MC_Stop` holds the axis of its `Execute` in Stopping, and the call at which its `Execute` falls releases that
    axis, whatever its `Axis` input is then. A stop refuses no `Execute`: its `Execute` falls, and its hold ends,
    before it can rise again.
  - Command numbers count per axis, so a block that followed its command on the axis of its call could take another
    block's command of the same number there for its own.
- Reason: the commands of an instance stay where the program sent them, as in CODESYS and TwinCAT, and a changed axis
  reference is reported instead of being followed silently. A program gives each axis its own instances.

## 2026-12-06 - A new Execute releases the block's previous command

- Area: PLCopen Motion Part 1 single-axis profile, `MC_Home`, `MC_Halt`, `MC_MoveAbsolute`, `MC_MoveRelative`,
  `MC_MoveAdditive`, `MC_MoveVelocity`, `MC_MoveContinuousAbsolute`, `MC_MoveContinuousRelative`,
  `MC_WriteParameter`, `MC_WriteBoolParameter`
- PLCopen context: Part 1 v2.0 §2.4.1 ("If an instance of a FB receives a new execute before it finished (as a
  series of commands on the same instance), the FB won't return any feedback, like 'Done' or 'CommandAborted', for
  the previous action"), Figure 21, Note 1 ("the 'CommandAborted' is not visible here, because the new command
  works on the same instance (see general rules 2.4.1)") and §2.4.2 ("A command in a non-buffered mode acts
  immediately, even if this interrupts another motion. The buffer is cleared."). Part 1 takes away the feedback
  for the previous action, not the action. The buffer-mode pages of the ABB and CODESYS SoftMotion help do not
  describe the case.
- Decision:
  - A new `Execute` on a block whose command is still on-going releases that command: the block reports only its
    new command, and the previous command keeps its place, active or buffered, and runs on without feedback. This
    holds whether the new `Execute` is accepted or refused, for example for an invalid input or a full buffer
    (`mcERR_QueueFull`).
  - The deterministic kernel ends a started command at its block's next call with `Execute` FALSE (the
    2026-07-26 entry in `docs/PLCOPEN_DEVIATIONS.md`). No call of its block ends a released command, so the
    kernel runs it from its start to its end when it becomes active: at once when it is active already, and
    otherwise at the first call of a motion block on the axis after the commands ahead of it have ended. A
    series of buffered moves on one instance therefore ends where all its moves together take the axis. To run
    a released command as its block would have, the kernel keeps each command's data (position, distance,
    velocities, dynamics, direction, parameter number and value) with its place in the buffer.
  - An aborting new `Execute` aborts the previous command, as it aborts any other on-going command, and the
    block reports no `CommandAborted` for it (Figure 21, Note 1).
  - A released command that a cleared buffer ends leaves no abort record, because no block will report it.
  - The 2026-04-11 entry ignores `ContinuousUpdate` changes to a buffered block that is not yet `Active` "until a
    new `Execute` edge submits an updated command". That new `Execute` submits a second command, and the first
    runs on; with `mcAborting` the new command replaces the first.
  - The homing blocks of Part 5 release their previous command too (the 2026-12-07 entry).
- Reason: Part 1 takes away only the previous action's feedback, so the action goes on as the program asked.
  Forgetting it also kept its place in the buffer: before this decision a series of buffered moves on one
  instance stopped the axis, and the block stayed `Busy` for ever.

## 2026-12-06 - Synchronization couples the single-axis kernel's axes

- Area: PLCopen Motion Part 1 synchronization profile, `MC_CamIn`, `MC_CamOut`, `MC_GearIn`, `MC_GearOut`,
  `MC_GearInPos`
- PLCopen context: Part 1 v2.0 §2.1 ("The multiple axis Function Blocks, MC_CamIn, MC_GearIn and MC_Phasing,
  can be looked at, from a state diagram point of view, as multiple single-axes all in specific states. For
  instance, the CAM-master can be in the state ContinuousMotion. The corresponding slave is in the state
  SynchronizedMotion. Connecting a slave axis to a master axis has no influence on the master axis"; "A change of
  state is reflected immediately when issuing the corresponding motion command"; "MC_GearOut, MC_CamOut: Change the
  state of the slave axis from SynchronizedMotion to ContinuousMotion. Issuing one of these FBs in any other state
  generates an error"), §2.2.2 (an axis in ErrorStop ends its FB and its buffered commands with `Error`), §2.4.1
  (output status), §2.4.2 and Table 4 (aborting and buffered modes).
- Decision:
  - The synchronization blocks act on the single-axis kernel's axis, the `AXIS_REF` that the single-axis blocks
    move and the readbacks read, as TwinCAT and CODESYS SoftMotion couple the axes of their single-axis blocks:
    the master is read at its set or actual position (`MasterValueSource`), and the slave's state and positions
    are written there. The block instance that started a coupling moves the
    slave on each of its calls, also after a new `Execute` of that block has ended its feedback (§2.4.1: no
    feedback for the previous action, which a refused command does not end).
  - The slave is in SynchronizedMotion from the coupling's start, also while a cam or `MC_GearInPos` waits for
    its sync position. `MC_GearOut` and `MC_CamOut` take it to ContinuousMotion and end in `Error` (16#0200) when
    their kind of coupling does not hold the slave.
  - A coupling is refused on the slave as a single-axis motion command is (Disabled: `mcERR_NotPowered`;
    ErrorStop, and Stopping unless it is buffered: `mcERR_InvalidState`). The master's state is not checked.
  - A slave that leaves SynchronizedMotion was taken by another block (`MC_Power` off, `MC_Stop`, a single-axis
    motion command) or by an axis error, which takes a coupled slave to ErrorStop: its coupling and the coupling
    buffered behind it end, with `Error` and the axis error in ErrorStop and `CommandAborted` otherwise.
  - An aborting coupling also aborts the slave's single-axis commands (`CommandAborted`); a buffered one starts
    once the slave has no single-axis command and no stop holds it. A buffered coupling is in the slave's buffer:
    an aborting motion command, `MC_Stop` or a power off that clears the buffer before it starts ends it with
    `CommandAborted` (§2.4.2: 'The buffer is cleared'), as it ends a buffered single-axis command.
  - The coupled slave's position is clamped to its enabled software limits, as the 2026-04-11 entry clamps the
    targets of the single-axis moves, so no block takes the axis past them.
  - `MC_GearIn` sets `InGear` from its first call: the virtual slave takes its coupled position at once, so its
    set value equals its commanded value (§2.4.1, 'Inxxx'), also while the master stands.
- Reason: §2.1 describes a coupling as states of the same single axes, so it acts on the axis that the
  single-axis blocks and readbacks see, and a slave that another block took no longer belongs to its coupling.

## 2026-11-28 - MC_Stop: holding the axis, its only abort, and buffered commands while stopping

- Area: PLCopen Motion Part 1 single-axis profile, `MC_Stop`
- PLCopen context: Part 1 v2.0 §3.3 ("While the axis is in state 'Stopping', no other FB can perform
  any motion on the same axis"; Note 2: "As long as 'Execute' is high, the axis remains in the state
  'Stopping' and may not be executing any other motion command"; `CommandAborted`: "aborted by switching
  off power (only possibility to abort)"; the example's `MC_MoveVelocity`, issued while the stop is held,
  reports an error) and Table 4 (`MC_Stop` "can be followed by a buffered command", activated by
  "Done AND NOT Execute").
- Decision:
  - While the axis is in Stopping an aborting motion command is refused with `mcERR_InvalidState`, and a
    buffered one (`mcBuffered`) is accepted, waits `Busy` without moving the axis and starts once the stop
    is released.
  - Several `MC_Stop` instances may hold one axis: it stays in Stopping until the last of them is
    released. An instance that is no longer called keeps its hold.
  - Switching the power off ends every stop's hold: each held `MC_Stop` reports `CommandAborted`, and the
    axis is not taken back to Stopping when the power returns.
  - An axis error while a stop holds the axis takes it to ErrorStop (§2.1); `MC_Reset` then returns it to
    Stopping while a stop still holds it, and to Standstill otherwise.
- Reason: read together, §3.3 and Table 4 say that the axis executes no other motion while it stops and
  that a buffered command waits for the stop's release; the standard speaks of one stop, and one
  operator's release must not lift another's stop.

## 2026-04-11 - PLCopen motion profile choices

- Area: PLCopen Motion Parts 1 / 4 / 5 profile behavior
- PLCopen context: PLCopen Motion Control Part 1 v2.0 sections 2.4.1, 3.1, 3.3, 3.18, 3.28, 3.31; Part 4 v2.0 RFC sections 2.2, 3.1, 9.1, 9.9, 9.19.1, 11.3.1; and Part 5 v2.0 as the pinned homing-extension baseline
- Decision:
  - The pinned normative source revisions for this profile are Part 1 v2.0 published `2011-03-17`, Part 4 v2.0 RFC dated `2025-11-18`, and Part 5 v2.0 published `2011-11-16`. The Part 4 RFC is treated as normative for the selected coordinated-motion profile until truST intentionally updates to a later Part 4 revision.
  - Single-axis motion commands issued to grouped axes are rejected with the public constant `mcERR_AxisGrouped`.
  - Zero-valued `Acceleration`, `Deceleration`, and `Jerk` inputs use the configured axis/group maximum values.
  - Writes less than or equal to `0` for `MaxVelocityAppl`, `MaxAccelerationAppl`, `MaxDecelerationAppl`, and `MaxJerkAppl` are rejected with `mcERR_InvalidParameter`; this parameter-plane rule is distinct from the zero-valued FB-input fallback.
  - `MC_Reset` outside `ErrorStop` is accepted as a deterministic no-op command: no axis-state change, and completion without error if the backend accepts the request.
  - Vendor-specific BOOL parameter numbers greater than `999` may be accepted by `MC_ReadBoolParameter` / `MC_WriteBoolParameter` when truST declares them as BOOL in the parameter registry.
  - The initial Phase A profile does not target `MC_Power.EnablePositive` or `MC_Power.EnableNegative`, and these inputs are omitted from the initial public Phase A signature.
  - `MC_SetOverride` remains the classic enable-style FB in the initial Phase A profile, with `Enabled` as its status output; the initial truST profile also adopts the stricter documented choice of rejecting override factors greater than `1.0`.
  - Single-axis FBs in the initial Phase A profile reject `MC_EXECUTION_MODE = mcDelayed` with `mcERR_NotSupported`.
  - `MC_Stop` follows the Part 1 v2.0 FB tables in the selected truST profile and does not expose a public `Active` output; the conflicting Part 1 section 2.4.1 wording is treated as a source inconsistency rather than as a signature requirement.
  - The initial Phase C minimum coordinate-system subset is `ACS`, `MCS`, and `PCS`.
  - `IDENT_IN_GROUP_REF` is represented in the public truST profile as `STRING[63]`, carrying the stable member/kinematic name used inside the axes group.
  - The initial standardized `MC_GROUP_PARAMETER` surface includes `mcDynamicsMode` and `mcTransitionReferencePoint`.
  - `MC_GroupPower.Enable = FALSE` causing power loss during active group motion is treated as a power-failure path into `GroupErrorStop`.
  - `ContinuousUpdate` changes to a buffered FB that has been accepted but is not yet `Active` are ignored until a new `Execute` edge submits an updated command.
  - truST retains `mc`, `mcTM`, and `mcTV` prefixes consistently in public ST enum literals even where Part 4 allows omission when enum-qualified.
  - For `MC_COORD_SYSTEM`, truST publishes the public ST literals as `mcACS`, `mcMCS`, `mcWCS`, `mcPCS`, `mcFCS`, and `mcTCS` even though the Part 4 coordinate-system table writes these values in bare form.
  - The initial ST publication path for standardized Part 1 parameter IDs and the public `mcERR_*` namespace is `MC_Constants`, which exposes stable accessible members with those names.
  - The initial public `mcERR_*` mapping is pinned to the spec's stable namespace table: `mcERR_None=16#0000`, `mcERR_InvalidParameter=16#0001`, `mcERR_InvalidState=16#0100`, `mcERR_AxisGrouped=16#0101`, `mcERR_GroupDisabled=16#0102`, `mcERR_GroupNotReady=16#0103`, `mcERR_NotHomed=16#0104`, `mcERR_NotPowered=16#0105`, `mcERR_BackendFault=16#0200`, `mcERR_KinematicNoSolution=16#0300`, `mcERR_KinematicSingularity=16#0301`, `mcERR_QueueFull=16#0400`, `mcERR_NotSupported=16#0500`; `mcERR_AxisChanged=16#0106` joined them on 2026-12-07.
  - Phase C compliance-matrix rows track the pinned Part 4 RFC revision dated `2025-11-18`; deferred DH/joint-introspection names must be re-verified when that Part 4 source revision changes.
  - When single-axis motion FBs consume the Part 1 software-limit parameter plane, enabled `SWLimitPos` / `SWLimitNeg` values clamp accepted position targets for `MC_Home`, `MC_MoveAbsolute`, `MC_MoveRelative`, `MC_MoveAdditive`, `MC_MoveContinuousAbsolute`, and `MC_MoveContinuousRelative`; disabled limit flags leave the target unclamped.
  - The current Phase A deferred single-axis FB set uses the `absent` path only; none of those deferred names ship as runtime placeholders in the initial release.
  - The initial Phase B synchronization enum surface includes `MC_START_MODE = {mcAbsolute, mcRelative, mcRampIn}` and `MC_SYNC_MODE = {mcShortest, mcCatchUp, mcSlowDown}`.
  - The initial Phase B synchronization public types use `MC_CAM_ID = UINT` and publish `MC_CAM_REF` as a fixed 8-point ST struct with `MasterPosition0..7` / `SlavePosition0..7` fields.
  - In the current Phase B profile, `MC_CamTableSelect` rejects `MC_EXECUTION_MODE = mcDelayed` with `mcERR_NotSupported`.
  - The current Phase B deferred synchronization FB set (`MC_PhasingAbsolute`, `MC_PhasingRelative`, `MC_CombineAxes`) uses the `absent` path only; none of those names ship as runtime placeholders in the current profile.
  - The initial Phase C public kinematic reference type uses `MC_KIN_REF = UINT`.
- Reason:
  - These choices turn PLCopen implementation-defined, profile-scoped, or source-inconsistent areas into deterministic, testable truST behavior before implementation begins.

## 2026-04-12 - Coordinated-motion scope pin and homing guard decisions

- Area: PLCopen Motion Parts 4 / 5 shipped scope
- PLCopen context: PLCopen Motion Control Part 4 v2.0 RFC sections 19.3, 19.4 and Part 5 v2.0 section 19.5 as pinned by the truST motion spec
- Decision:
  - The current shipped coordinated-motion profile is the Phase C core subset only; the optional Phase C.1 tracking/synchronization FBs (`MC_SetDynCoordTransform`, `MC_TrackConveyorBelt`, `MC_SyncAxisToGroup`, `MC_SyncGroupToAxis`, `MC_TrackRotaryTable`) remain deferred on the absent path until a later scope expansion explicitly selects them.
  - The current shipped Phase D homing profile includes `MC_StepAbsoluteSwitch`, `MC_StepLimitSwitch`, `MC_StepBlock`, `MC_StepReferencePulse`, `MC_StepDistanceCoded`, `MC_HomeDirect`, `MC_HomeAbsolute`, and `MC_FinishHoming`.
  - The passive/flying Part 5 homing FBs (`MC_StepReferenceFlyingSwitch`, `MC_StepReferenceFlyingRefPulse`, `MC_AbortPassiveHoming`) remain deferred on the absent path in the current shipped profile.
- Reason:
  - These decisions keep the public PLCopen surface aligned with the ST fixtures that are actually implemented and tested, while preserving the reserved names explicitly in the compliance matrix.

## 2026-04-26 - PLCopen Motion OOP facade scope

- Area: PLCopen Motion OOP application example surface
- PLCopen context: PLCopen "Application Examples for Motion Control - Porting into OOP" v1.0 sections 2, 3, 5, 6, 7, and 8; PLCopen public download catalog entries for `OOP Motion Control Library` and `PLCopen OOP Motion Control Library`
- Decision:
  - truST ships `libraries/plcopen_motion/oop` as a second public motion package, while the classic PLCopen FB packages remain the primary compliance surface and behavior source of truth.
  - The shipped OOP subset includes the PLCopen command interfaces, `itfAxis`, concrete command objects, and `MC_OopAxis`.
  - `MC_OopAxis` adapts OOP method/property calls to the existing classic single-axis package instead of duplicating axis state, parameter storage, or queue logic.
  - The PLCopen OOP document intentionally omits `AXIS_REF`; truST therefore adds the vendor-specific `MC_OopAxis.Bind(AxisId, InternalIndex)` method to connect an OOP axis object to a simulated or configured axis slot.
  - The misspelled PLCopen example name `itfContinousAxisCommand` is published as a compatibility alias extending the corrected `itfContinuousAxisCommand`.
  - OOP profile, probe, digital-cam, torque/superimposed, and synchronization methods that are not implemented by the current OOP facade remain present and return deterministic command objects with `mcERR_NotSupported`.
- Reason:
  - This matches the PLCopen OOP guidance that a standardized interface defines the user-facing axis surface, while implementation remains vendor-specific and may coexist with procedural FBs.

## 2026-07-26 - Phase A deterministic single-axis profile choices

- Area: PLCopen Motion Part 1 Phase A single-axis behavior
- PLCopen context: Part 1 v2.0 sections 2.4.1, 2.4.2, 2.4.3, 3.3, 3.18,
  3.20, and Table 5
- Decision:
  - `AXIS_REF.AxisId` and `AXIS_REF.InternalIndex` are supported public handle
    fields that may be initialized before FB use but not mutated while work is
    active or queued. The Phase A kernel uses `InternalIndex` directly and
    requires a configured slot in `0..31`; it does not silently normalize an
    out-of-range value. PLCopen makes the fields' content implementation
    dependent and requires support for any exposed elements.
  - The current single-axis kernel provides one active slot and exactly two
    buffered FIFO slots. A third buffered request fails with
    `mcERR_QueueFull` without mutating accepted work.
  - `PN_TRUST_VendorBool0 = 1000` is registered by truST as a per-axis
    application metadata bit with default `FALSE`, no motion side effect, and
    immediate or queued read/write behavior.
  - Standard read-only parameter numbers may be initialized through
    `MC_WriteParameter` only while the axis is `Disabled` with no active or
    queued work, or through the internal test-seeding boundary. Public writes
    outside that phase fail with `mcERR_InvalidState`.
  - An aborting `MC_Home` accepted from `DiscreteMotion` enters `Homing` and
    completes in `Standstill` after aborting the current owner and clearing
    buffered work.
  - The deterministic verification helpers are not PLCopen public FBs and do
    not widen the compliance surface.
- Reason:
  - These implementation-dependent choices make the selected software-only
    Phase A profile deterministic without presenting truST-only behavior as
    normative PLCopen behavior.

## 2026-07-27 - ST-complete interchange profile choices

- Area: PLCopen TC6 ST interchange and vendor migration artifacts
- PLCopen context: TC6 namespace `http://www.plcopen.org/xml/tc6_0200`;
  graphical-network semantics and native vendor package formats are outside
  the selected profile
- Decision:
  - The public profile identity is `trust-st-complete-v1`, limited to the
    documented ST, data-type, project-model, and CODESYS metadata subset.
  - Within each configuration or resource, emit tasks in declaration order
    and program instances in declaration order. The importer keeps their XML
    order (specification 22). Sorting either list by name could change the
    first scan after a round trip (specification 18 §3).
  - Imported project sources are written under `src/`; a data-type-only import
    writes `src/plcopen_data_types.st`.
  - FBD, LD, SFC, and unknown executable bodies fail closed with the documented
    `PLCO215` through `PLCO218` diagnostics rather than being scraped as ST.
  - Opaque vendor `addData` is preserved for re-injection but is not
    semantically interpreted.
  - The reviewed Siemens, Rockwell, Schneider/CODESYS, Mitsubishi, and OpenPLC
    symbol shims are migration transforms whose applications are reported;
    they are not vendor-runtime equivalence claims.
  - The public compatibility guide owns the exact shim catalogue, token
    positions, ecosystem-detection precedence, deterministic migration-score
    formulas, `PLCO101` through `PLCO103` structural diagnostics, embedded
    source-map tolerance, opaque-extension wrapper, and migration-report JSON
    serialization. These are truST migration-product choices, not normative
    PLCopen scoring or vendor-runtime semantics.
  - Allen-Bradley, Siemens, and Schneider export adapters emit the documented
    XML, sidecar report, and optional Siemens SCL bundle. They do not emit
    native vendor project packages. The public target ID, suffix, label, and
    serialized-enum table is a stable truST adapter contract.
  - PLCopen POU-kind aliases and their XML/declaration/terminator projection,
    plus native-vendor-parity as the default global-variable import mode, are
    explicit truST interchange choices; strict IEC adapter reshaping requires
    an explicit option.
- Reason:
  - TC6 supplies the interchange container, but the supported subset, source
    layout, vendor aliases, reports, and adapter artifacts are product/profile
    choices that must remain explicit and testable without being presented as
    IEC deviations or full vendor compatibility.

## 2026-10-11 - Textual action POU import mapping

- Area: PLCopen XML import of CODESYS `pouType="action"` POUs
- Decision:
  - Actions are no longer skipped as unsupported `PLCO203` when their name
    carries parent linkage: `Parent.Action` names merge the action body into
    the parent POU's generated source as a textual `ACTION name: ... END_ACTION`
    block inserted before the parent's end keyword, and the migration entry is
    reported `imported` with resolved type `action` plus an informational
    `PLCO219` diagnostic.
  - Actions with body-less POU nodes are skipped fail-closed (`PLCO204`), and
    actions without parent linkage (plain names, or a parent that is missing
    or not importable) keep the `PLCO203` skip with a named reason.
  - Parent linkage is taken from the dotted name only; the XML does not carry
    a normative action-parent reference, so any other linkage would be
    invention.
- Reason:
  - e!COCKPIT/CODESYS exports model textual actions as separate `pouType="action"`
    POUs; the previous fail-closed projection silently lost every action body
    (the merged `truST` ACTION declaration is a documented vendor extension,
    see `docs/specs/04-pou-declarations.md` section 8). Keeping plain-name
    actions skipped preserves the fail-closed boundary where no parent can be
    derived.

## 2026-10-30 - Where merged actions and methods go

- Area: PLCopen XML import of textual actions and CODESYS methods
- Decision:
  - Merged actions and methods go before the parent POU's end keyword
    (`END_PROGRAM`, `END_FUNCTION_BLOCK` or `END_FUNCTION`), found as a token
    of the lexer: in any case, as IEC 61131-3 §6.1.3 reads keywords, and never
    inside a comment or a string.
  - When the parent's source has no end keyword, its actions are skipped with
    `PLCO203` and the reason "parent POU has no end keyword", and count as a
    loss; they are never reported imported.
- Reason:
  - A complete POU declaration in an ST body may close with `end_program`.
    The uppercase-only text search found no place for the actions, dropped
    them and still reported them imported, and it took an `END_PROGRAM` inside
    a comment for the end (Codex's review of 0.26.0).

## 2026-10-14 - Structural action containers (e!COCKPIT export shape)

- Area: PLCopen XML import of textual actions
- Decision:
  - Real e!COCKPIT exports do **not** emit standalone `pouType="action"` POUs:
    they nest `<action name="Plain">` elements under an `<actions>` container
    inside the parent POU itself (`<pou><actions><action>`), with structural
    containment as the parent linkage and no dotted names. The importer now
    collects that container and merges each action into its enclosing POU's
    generated source with the same `ACTION`-block mechanics, reporting,
    `PLCO219`, and migration entries as the dotted-name path.
  - The 2026-10-11 dotted-name mapping remains supported as the secondary
    form (other tools do emit standalone action POUs); its "parent linkage is
    taken from the dotted name only" statement above is superseded — the XML
    does carry a normative action-parent reference, as element containment.
  - Body-less structural actions keep the fail-closed `PLCO204` skip; actions
    whose parent POU is missing or not importable keep the `PLCO203` skip.
- Reason:
  - Measured against a real export (`PFC200_2ETH_RS/Application.
    fbMqttPayloadCreate.xml`): the dotted-name path never fires on live
    e!COCKPIT files and their action bodies were dropped silently, with no
    diagnostic at all. Structural containment is the format's parent
    reference, so reading it is faithful import rather than invention.

## 2026-10-11 - Global-variable duplicate identity tolerance

- Area: PLCopen XML import of `globalVars` lists
- Decision:
  - A `globalVars` list no longer fails `PLCO604` merely for repeating a
    declaration identity. Identical duplicates (same name case-insensitively,
    same type, same initializer) are dropped from the rendered list, keeping
    the first occurrence, and reported with an informational `PLCO605`
    diagnostic plus a warning.
  - Conflicting redefinitions (same identity with a different type or
    initializer) keep the fail-closed `PLCO604` list skip, and structural
    well-formedness checks (identifier validity, declaration shape) are
    unchanged.
- Reason:
  - e!COCKPIT exports repeat whole variable lists (`MixedAttrsVarList`
    addData) and pair them with constants lists; the previous atomic
    duplicate rejection silently dropped the ENTIRE main list (e.g.
    `GVLEntities` imported 21 of 70 variables). Tolerating byte-identical
    repeats preserves the fail-closed boundary where it matters: ambiguous
    conflicting redefinitions still reject the list.

## 2026-10-17 - GVL initializers in the canonical array form and namespace-wrapped plain lists

- Area: PLCopen XML import of `globalVars` lists
- Decision:
  - Variable initializers serialized in the canonical e!COCKPIT v3.9.2 form
    `<initialValue><arrayValue><value><simpleValue value="…"/></value>…`
    (nested `arrayValue` for further dimensions) are flattened to the
    equivalent ST bracket list `[v1, v2, …]`. Reading only `simpleValue`
    silently dropped array boot tables (s4 `GVLRetainPersist`).
  - Every imported `globalVars` list is now wrapped in `NAMESPACE
    <list-identifier>`, not only lists marked `qualified_only`. CODESYS
    allows qualified access to any GVL list; `qualified_only` only
    restricts the unqualified form — and qualified references to a bare
    plain list previously failed wholesale (s4: 1 335 false-E101 flood).
  - Caveat: with the list namespaced, *unqualified* access to its members
    requires a `USING <list>` directive, which the importer does not
    synthesize. Projects that use unqualified GVL access should keep the
    strict-IEC adapter mode or add the directive project-side.
- Reason:
  - Measured on the s4 v3.9.2 export (`GVLRetainPersist.xml`): the boot
    table vanished from the mirror because the initializer form was
    unread, and plain lists referenced qualified produced a four-digit
    false-error flood. Both behaviors are data-loss or noise classes the
    dialect mirror cannot tolerate; the strict-IEC adapter mode keeps the
    unqualified-friendly shape for consumers that need it.

## 2026-10-26 - Same-named constant mirrors keep constant-ness on merged GVL lists

- Context: e!COCKPIT exports a same-named `constant="true"` mirror list
  re-declaring members the primary list carries as plain variables
  (measured: `GVLMqtt` carries main + subset copy + constant mirror in one
  XML). The mirror drops as a subset duplicate (PLCO223-family
  tolerance), which flattened its members to plain `VAR_GLOBAL` entries —
  the mirror lost constant-ness relative to the vendor project.
- Decision: members a dropped constant mirror re-declares render in a
  separate `VAR_GLOBAL CONSTANT` section of the primary list's mirror
  file (stable order preserved; `PLCO226` info reports the carry). Lists
  that are entirely constant keep the whole-list header via PLCO224;
  non-subset constant lists still import as their own `_N` file with
  their own header. Per-name granularity is deliberate: a whole-list
  header would wrongly constant-qualify the primary list's plain members.
- Reason: assignment-to-constant diagnostics and `is_constant` pools on
  the mirror must match the vendor project's semantics; silent qualifier
  loss is a fidelity class the dialect mirror cannot tolerate.

## 2026-10-28 - Method VAR_IN_OUT sections import as by-reference method parameters

- Context: e!COCKPIT/CODESYS exports declare `VAR_IN_OUT` (by-reference)
  parameters in addData `<Method>` blocks exactly as at FUNCTION and
  FUNCTION_BLOCK interface level (measured on the s4 WAGO PFC200 project,
  whose methods take FB-typed in-out device handles). Retagging them to
  inputs for import misrepresents by-ref parameters as by-value and makes
  writes through them fire invalid-assignment-target diagnostics.
- Decision: `<inOutVars>` sections inside addData `<Method>` blocks import
  natively - the method attaches to its owner FUNCTION_BLOCK/PROGRAM and
  the section renders as a `VAR_IN_OUT` block in the emitted `.st` method
  declaration, through the same section renderer as FUNCTION- and
  FB-level interfaces. The semantic model treats them as in-out
  parameters, so writes through them are legal (no
  invalid-assignment-target diagnostic).
- Reason: keeps the native method model by-ref-faithful; the vendor
  dialect treats method `VAR_IN_OUT` identically to POU-level
  `VAR_IN_OUT`. The legacy sibling-POU serialization (`pouType="method"`)
  remains unsupported and is tracked as a separate import-path item.
