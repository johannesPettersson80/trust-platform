(* The cell's signals that a command reads. *)
TYPE CellInputs :
STRUCT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    PickVacuumOk : BOOL;
    RobotDone : BOOL;
END_STRUCT
END_TYPE

(* The robot's handshake: with Run, a start once the robot has dropped the done of its last job, done
   when the robot reports done again, and the start dropped then. Without Run, everything clears. *)
FUNCTION_BLOCK RobotHandshake
VAR_INPUT
    Run : BOOL;
    RobotDone : BOOL;
END_VAR
VAR_OUTPUT
    Start : BOOL;
    Done : BOOL;
END_VAR
VAR
    Started : BOOL;
END_VAR

IF NOT Run THEN
    Started := FALSE;
    Done := FALSE;
ELSIF NOT Started THEN
    Started := NOT RobotDone;
ELSIF RobotDone THEN
    Done := TRUE;
END_IF;
Start := Started AND NOT Done;
END_FUNCTION_BLOCK

(* A command of the cell: it works its outputs from the cell's signals until it is done, and it can
   fail. Reset prepares it for its next run. *)
INTERFACE IRobotCommand
    PROPERTY CommandId : INT
    GET
    END_GET
    END_PROPERTY

    PROPERTY Done : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY Failed : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY RobotJob : INT
    GET
    END_GET
    END_PROPERTY

    PROPERTY RobotStart : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY Reject : BOOL
    GET
    END_GET
    END_PROPERTY

    PROPERTY PalletIndex : BOOL
    GET
    END_GET
    END_PROPERTY

    METHOD Execute : BOOL
    VAR_INPUT
        Inputs : CellInputs;
    END_VAR
    END_METHOD

    METHOD Reset
    END_METHOD
END_INTERFACE

(* Pick, robot job 1: done when the robot reports it, failed when the gripper then has no vacuum. *)
FUNCTION_BLOCK PickCommand IMPLEMENTS IRobotCommand
VAR
    Handshake : RobotHandshake;
    DoneValue : BOOL;
    FailedValue : BOOL;
END_VAR

METHOD PUBLIC Execute : BOOL
VAR_INPUT
    Inputs : CellInputs;
END_VAR
Handshake(Run := TRUE, RobotDone := Inputs.RobotDone);
DoneValue := Handshake.Done;
FailedValue := Handshake.Done AND NOT Inputs.PickVacuumOk;
Execute := DoneValue;
END_METHOD

METHOD PUBLIC Reset
Handshake(Run := FALSE, RobotDone := FALSE);
DoneValue := FALSE;
FailedValue := FALSE;
END_METHOD

PUBLIC PROPERTY CommandId : INT
GET
    CommandId := INT#1;
END_GET
END_PROPERTY

PUBLIC PROPERTY Done : BOOL
GET
    Done := DoneValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Failed : BOOL
GET
    Failed := FailedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotJob : INT
GET
    RobotJob := INT#1;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotStart : BOOL
GET
    RobotStart := Handshake.Start;
END_GET
END_PROPERTY

PUBLIC PROPERTY Reject : BOOL
GET
    Reject := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY PalletIndex : BOOL
GET
    PalletIndex := FALSE;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Place, robot job 2: done when the robot reports it. *)
FUNCTION_BLOCK PlaceCommand IMPLEMENTS IRobotCommand
VAR
    Handshake : RobotHandshake;
    DoneValue : BOOL;
    FailedValue : BOOL;
END_VAR

METHOD PUBLIC Execute : BOOL
VAR_INPUT
    Inputs : CellInputs;
END_VAR
Handshake(Run := TRUE, RobotDone := Inputs.RobotDone);
DoneValue := Handshake.Done;
Execute := DoneValue;
END_METHOD

METHOD PUBLIC Reset
Handshake(Run := FALSE, RobotDone := FALSE);
DoneValue := FALSE;
FailedValue := FALSE;
END_METHOD

PUBLIC PROPERTY CommandId : INT
GET
    CommandId := INT#2;
END_GET
END_PROPERTY

PUBLIC PROPERTY Done : BOOL
GET
    Done := DoneValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Failed : BOOL
GET
    Failed := FailedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotJob : INT
GET
    RobotJob := INT#2;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotStart : BOOL
GET
    RobotStart := Handshake.Start;
END_GET
END_PROPERTY

PUBLIC PROPERTY Reject : BOOL
GET
    Reject := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY PalletIndex : BOOL
GET
    PalletIndex := FALSE;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Exchange the pallet: the pallet conveyor runs until the full pallet has left and an empty one is
   ready. *)
FUNCTION_BLOCK IndexPalletCommand IMPLEMENTS IRobotCommand
VAR
    PalletLeft : BOOL;
    DoneValue : BOOL;
    FailedValue : BOOL;
END_VAR

METHOD PUBLIC Execute : BOOL
VAR_INPUT
    Inputs : CellInputs;
END_VAR
IF NOT Inputs.PalletReady THEN
    PalletLeft := TRUE;
ELSIF PalletLeft THEN
    DoneValue := TRUE;
END_IF;
Execute := DoneValue;
END_METHOD

METHOD PUBLIC Reset
PalletLeft := FALSE;
DoneValue := FALSE;
FailedValue := FALSE;
END_METHOD

PUBLIC PROPERTY CommandId : INT
GET
    CommandId := INT#3;
END_GET
END_PROPERTY

PUBLIC PROPERTY Done : BOOL
GET
    Done := DoneValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Failed : BOOL
GET
    Failed := FailedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotJob : INT
GET
    RobotJob := INT#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotStart : BOOL
GET
    RobotStart := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY Reject : BOOL
GET
    Reject := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY PalletIndex : BOOL
GET
    PalletIndex := NOT DoneValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Reject the box: the pusher runs until the box has left the infeed. *)
FUNCTION_BLOCK RejectBoxCommand IMPLEMENTS IRobotCommand
VAR
    DoneValue : BOOL;
    FailedValue : BOOL;
END_VAR

METHOD PUBLIC Execute : BOOL
VAR_INPUT
    Inputs : CellInputs;
END_VAR
IF NOT Inputs.BoxPresent THEN
    DoneValue := TRUE;
END_IF;
Execute := DoneValue;
END_METHOD

METHOD PUBLIC Reset
DoneValue := FALSE;
FailedValue := FALSE;
END_METHOD

PUBLIC PROPERTY CommandId : INT
GET
    CommandId := INT#4;
END_GET
END_PROPERTY

PUBLIC PROPERTY Done : BOOL
GET
    Done := DoneValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Failed : BOOL
GET
    Failed := FailedValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotJob : INT
GET
    RobotJob := INT#0;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotStart : BOOL
GET
    RobotStart := FALSE;
END_GET
END_PROPERTY

PUBLIC PROPERTY Reject : BOOL
GET
    Reject := NOT DoneValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY PalletIndex : BOOL
GET
    PalletIndex := FALSE;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* A state of the cell: from its signals and its command's result it names the next state. *)
INTERFACE IPalletizerState
    PROPERTY StateId : INT
    GET
    END_GET
    END_PROPERTY

    METHOD OnExecute : INT
    VAR_INPUT
        BoxPresent : BOOL;
        PalletReady : BOOL;
        RobotHealthy : BOOL;
        FaultReset : BOOL;
        CommandDone : BOOL;
        CommandFailed : BOOL;
        PalletFull : BOOL;
    END_VAR
    END_METHOD
END_INTERFACE

(* Wait for a box, a pallet and a healthy robot. *)
FUNCTION_BLOCK WaitBoxState IMPLEMENTS IPalletizerState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    FaultReset : BOOL;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    PalletFull : BOOL;
END_VAR
IF BoxPresent AND PalletReady AND RobotHealthy THEN
    OnExecute := INT#10;
ELSE
    OnExecute := INT#0;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Pick: a box held goes to the pallet, a box missed is rejected. *)
FUNCTION_BLOCK PickState IMPLEMENTS IPalletizerState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    FaultReset : BOOL;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    PalletFull : BOOL;
END_VAR
IF NOT RobotHealthy THEN
    OnExecute := INT#90;
ELSIF CommandFailed THEN
    OnExecute := INT#40;
ELSIF CommandDone THEN
    OnExecute := INT#20;
ELSE
    OnExecute := INT#10;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#10;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Place: a full pallet is exchanged; otherwise the cell waits for the next box. *)
FUNCTION_BLOCK PlaceState IMPLEMENTS IPalletizerState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    FaultReset : BOOL;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    PalletFull : BOOL;
END_VAR
IF NOT RobotHealthy THEN
    OnExecute := INT#90;
ELSIF CommandDone AND PalletFull THEN
    OnExecute := INT#30;
ELSIF CommandDone THEN
    OnExecute := INT#0;
ELSE
    OnExecute := INT#20;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#20;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Exchange the pallet, then wait for the next box. *)
FUNCTION_BLOCK IndexState IMPLEMENTS IPalletizerState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    FaultReset : BOOL;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    PalletFull : BOOL;
END_VAR
IF CommandDone THEN
    OnExecute := INT#0;
ELSE
    OnExecute := INT#30;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#30;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Reject the box, then wait for the next one. *)
FUNCTION_BLOCK RejectState IMPLEMENTS IPalletizerState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    FaultReset : BOOL;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    PalletFull : BOOL;
END_VAR
IF CommandDone THEN
    OnExecute := INT#0;
ELSE
    OnExecute := INT#40;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#40;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* Fault: a reset with the robot healthy again returns to waiting. *)
FUNCTION_BLOCK FaultState IMPLEMENTS IPalletizerState
METHOD PUBLIC OnExecute : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    FaultReset : BOOL;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    PalletFull : BOOL;
END_VAR
IF FaultReset AND RobotHealthy THEN
    OnExecute := INT#0;
ELSE
    OnExecute := INT#90;
END_IF;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := INT#90;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The cell: it knows its states only as IPalletizerState and its commands only as IRobotCommand. In
   every scan it runs the command of its state, counts a placed box, and moves to the state the
   current one names, resetting that state's command; the outputs come from the command of the state
   it is in. Four boxes make a pallet. *)
FUNCTION_BLOCK PalletizerController
VAR
    WaitBox : WaitBoxState;
    Pick : PickState;
    Place : PlaceState;
    IndexPallet : IndexState;
    RejectBox : RejectState;
    Fault : FaultState;
    PickCmd : PickCommand;
    PlaceCmd : PlaceCommand;
    IndexCmd : IndexPalletCommand;
    RejectCmd : RejectBoxCommand;
    Current : IPalletizerState;
    CurrentCommand : IRobotCommand;
    BoxesPerPallet : INT := 4;
    StateIdValue : INT;
    BoxesOnPalletValue : INT;
    CompletedPalletsValue : DINT;
    RobotJobValue : INT;
    RobotStartValue : BOOL;
    RejectValue : BOOL;
    PalletIndexValue : BOOL;
END_VAR

METHOD PUBLIC Initialize
Current := WaitBox;
StateIdValue := INT#0;
BoxesOnPalletValue := INT#0;
CompletedPalletsValue := DINT#0;
END_METHOD

METHOD PUBLIC ResolveState : IPalletizerState
VAR_INPUT
    StateId : INT;
END_VAR
IF StateId = INT#10 THEN
    ResolveState := Pick;
ELSIF StateId = INT#20 THEN
    ResolveState := Place;
ELSIF StateId = INT#30 THEN
    ResolveState := IndexPallet;
ELSIF StateId = INT#40 THEN
    ResolveState := RejectBox;
ELSIF StateId = INT#90 THEN
    ResolveState := Fault;
ELSE
    ResolveState := WaitBox;
END_IF;
END_METHOD

(* The command of a state that has one: pick 10, place 20, exchange 30, reject 40. *)
METHOD PUBLIC CommandForState : IRobotCommand
VAR_INPUT
    StateId : INT;
END_VAR
IF StateId = INT#10 THEN
    CommandForState := PickCmd;
ELSIF StateId = INT#20 THEN
    CommandForState := PlaceCmd;
ELSIF StateId = INT#30 THEN
    CommandForState := IndexCmd;
ELSE
    CommandForState := RejectCmd;
END_IF;
END_METHOD

METHOD PRIVATE HasCommand : BOOL
VAR_INPUT
    StateId : INT;
END_VAR
HasCommand := (StateId = INT#10) OR (StateId = INT#20) OR (StateId = INT#30) OR (StateId = INT#40);
END_METHOD

METHOD PUBLIC Update : INT
VAR_INPUT
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    PickVacuumOk : BOOL;
    RobotDone : BOOL;
    FaultReset : BOOL;
END_VAR
VAR
    Inputs : CellInputs;
    CommandDone : BOOL;
    CommandFailed : BOOL;
    NextStateId : INT;
END_VAR
Inputs.BoxPresent := BoxPresent;
Inputs.PalletReady := PalletReady;
Inputs.RobotHealthy := RobotHealthy;
Inputs.PickVacuumOk := PickVacuumOk;
Inputs.RobotDone := RobotDone;
IF HasCommand(StateId := StateIdValue) THEN
    CurrentCommand := CommandForState(StateId := StateIdValue);
    CommandDone := CurrentCommand.Execute(Inputs := Inputs);
    CommandFailed := CurrentCommand.Failed;
END_IF;
IF (StateIdValue = INT#20) AND CommandDone AND RobotHealthy THEN
    BoxesOnPalletValue := BoxesOnPalletValue + INT#1;
END_IF;
NextStateId := Current.OnExecute(BoxPresent := BoxPresent, PalletReady := PalletReady, RobotHealthy := RobotHealthy, FaultReset := FaultReset,
                                 CommandDone := CommandDone, CommandFailed := CommandFailed, PalletFull := BoxesOnPalletValue >= BoxesPerPallet);
IF (StateIdValue = INT#30) AND CommandDone THEN
    CompletedPalletsValue := CompletedPalletsValue + DINT#1;
    BoxesOnPalletValue := INT#0;
END_IF;
IF NextStateId <> StateIdValue THEN
    Current := ResolveState(StateId := NextStateId);
    StateIdValue := NextStateId;
    IF HasCommand(StateId := StateIdValue) THEN
        CurrentCommand := CommandForState(StateId := StateIdValue);
        CurrentCommand.Reset();
    END_IF;
END_IF;
IF HasCommand(StateId := StateIdValue) THEN
    CurrentCommand := CommandForState(StateId := StateIdValue);
    RobotJobValue := CurrentCommand.RobotJob;
    RobotStartValue := CurrentCommand.RobotStart;
    RejectValue := CurrentCommand.Reject;
    PalletIndexValue := CurrentCommand.PalletIndex;
ELSE
    RobotJobValue := INT#0;
    RobotStartValue := FALSE;
    RejectValue := FALSE;
    PalletIndexValue := FALSE;
END_IF;
Update := StateIdValue;
END_METHOD

PUBLIC PROPERTY StateId : INT
GET
    StateId := StateIdValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotJob : INT
GET
    RobotJob := RobotJobValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY RobotStart : BOOL
GET
    RobotStart := RobotStartValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY Reject : BOOL
GET
    Reject := RejectValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY PalletIndex : BOOL
GET
    PalletIndex := PalletIndexValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY BoxesOnPallet : INT
GET
    BoxesOnPallet := BoxesOnPalletValue;
END_GET
END_PROPERTY

PUBLIC PROPERTY CompletedPallets : DINT
GET
    CompletedPallets := CompletedPalletsValue;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

(* The cell's program: it sets the cell up in its first scan; the infeed, pallet and robot signals come
   from the inputs, and the robot's job and start, the reject pusher and the pallet exchange go to the
   outputs. *)
PROGRAM Main
VAR
    Palletizer : PalletizerController;
    Initialized : BOOL;
    BoxPresent : BOOL;
    PalletReady : BOOL;
    RobotHealthy : BOOL;
    PickVacuumOk : BOOL;
    RobotDone : BOOL;
    FaultReset : BOOL;
    RobotMoveOut : BOOL;
    RejectOut : BOOL;
    PalletIndexOut : BOOL;
    RobotJobOut : INT;
END_VAR
VAR
    (* What the OPC UA server publishes (runtime.toml expose): copies of the objects' values,
       which are properties and not variables, taken at the end of each scan. *)
    StateId : INT;
    BoxesOnPallet : INT;
    CompletedPallets : DINT;
END_VAR

IF NOT Initialized THEN
    Palletizer.Initialize();
    Initialized := TRUE;
END_IF;
Palletizer.Update(BoxPresent := BoxPresent, PalletReady := PalletReady, RobotHealthy := RobotHealthy, PickVacuumOk := PickVacuumOk,
                  RobotDone := RobotDone, FaultReset := FaultReset);
RobotMoveOut := Palletizer.RobotStart;
RejectOut := Palletizer.Reject;
PalletIndexOut := Palletizer.PalletIndex;
RobotJobOut := Palletizer.RobotJob;
StateId := Palletizer.StateId;
BoxesOnPallet := Palletizer.BoxesOnPallet;
CompletedPallets := Palletizer.CompletedPallets;
END_PROGRAM
