(* What every SysSock call does with its socket's slot (specification 49 §14 item 2): finds it,
   takes what the runtime wrote into its block since the last call, and calls the block again, so
   that the runtime writes it once more before the next scan. *)
NAMESPACE SysSocket

USING Comm;

(* Gives a call's result to the program; the pointer may be NULL. *)
FUNCTION Answer : BOOL
VAR_INPUT
    pResult : POINTER TO RTS_IEC_RESULT;
    code : UDINT;
END_VAR
    Answer := TRUE;
    IF pResult <> 0 THEN
        pResult^ := code;
    END_IF;
END_FUNCTION

(* The slot that a handle names: a pointer into Tags of a socket that is open. 0 for no socket. *)
FUNCTION Lookup : INT
VAR_INPUT
    h : RTS_IEC_HANDLE;
END_VAR
VAR
    i : INT;
END_VAR
    Lookup := 0;
    IF h = 0 THEN
        RETURN;
    END_IF;
    FOR i := 1 TO SlotCount DO
        IF h = ADR(Tags[i]) THEN
            IF Info[i].Kind <> SlotKind#Free AND Info[i].Kind <> SlotKind#Waiting AND NOT Info[i].Closing THEN
                Lookup := i;
            END_IF;
            RETURN;
        END_IF;
    END_FOR;
END_FUNCTION

FUNCTION HandleOf : RTS_IEC_HANDLE
VAR_INPUT
    n : INT;
END_VAR
    HandleOf := ADR(Tags[n]);
END_FUNCTION

(* Keeps the words of a refusal in the slot and counts it, so that the program can read why (§14
   item 5). *)
FUNCTION Note : BOOL
VAR_INPUT
    n : INT;
    words : STRING[120];
END_VAR
    Note := TRUE;
    Info[n].LastError := words;
    IF Info[n].Refusals < UDINT#4294967295 THEN
        Info[n].Refusals := Info[n].Refusals + 1;
    END_IF;
END_FUNCTION

(* Notes that a call was refused because its socket is blocking (§14 item 5). *)
FUNCTION Refuse : BOOL
VAR_INPUT
    n : INT;
    call : STRING[40];
END_VAR
VAR
    words : STRING[120];
END_VAR
    Refuse := TRUE;
    words := CONCAT(call, ' refused: the socket is blocking; make it non-blocking with SysSockIoctl and SOCKET_FIONBIO');
    Note(n, words);
END_FUNCTION

(* A function met a slot of a kind it has no rule for. No call of the program brings one: a call
   works on a slot that Lookup found open and Prepare checked, and the layer's own loops take the
   kinds they need. So the layer's own state is wrong, and the program sees it as it sees a
   refusal: the words in the slot's LastError, counted in Refusals (§14 item 3). *)
FUNCTION Impossible : BOOL
VAR_INPUT
    n : INT;
    where : STRING[40];
END_VAR
VAR
    words : STRING[120];
END_VAR
    Impossible := TRUE;
    words := CONCAT('internal error: ', where, ' met a slot of a kind it does not take');
    Note(n, words);
END_FUNCTION

(* Whether a socket's hold has room for what the block writes next: a stream's for the next batch,
   a datagram socket's for a datagram of any size and a place for its record in the queue. *)
FUNCTION Room : BOOL
VAR_INPUT
    n : INT;
END_VAR
    Room := Info[n].HoldLen - Info[n].HoldPos <= HoldSize - BatchSize;
    IF Info[n].Kind = SlotKind#Datagram AND Info[n].DgCount >= QueueDepth THEN
        Room := FALSE;
    END_IF;
END_FUNCTION

(* How many times the runtime has written the slot's block. *)
FUNCTION Writes : UDINT
VAR_INPUT
    n : INT;
END_VAR
    Writes := 0;
    CASE Info[n].Kind OF
        SlotKind#Stream, SlotKind#Waiting:
            IF Info[n].Server THEN
                Writes := Srv[n].SockWrites;
            ELSE
                Writes := Tcp[n].SockWrites;
            END_IF;
        SlotKind#Datagram:
            Writes := Udp[n].SockWrites;
        SlotKind#Listener:
            (* A listener has no block of its own: the slots that wait for its clients have theirs. *)
            Writes := 0;
    ELSE
        Impossible(n, 'Writes');
    END_CASE;
END_FUNCTION

(* One call of the slot's block with the slot's settings (§4 to §6). *)
FUNCTION Invoke : BOOL
VAR_INPUT
    n : INT;
    send : BOOL;
    length : UDINT;
END_VAR
    Invoke := TRUE;
    CASE Info[n].Kind OF
        SlotKind#Stream, SlotKind#Waiting:
            IF Info[n].Server THEN
                Srv[n](Enable := Info[n].Enabled, LocalHost := Info[n].BindHost, Port := Info[n].BindPort,
                       KeepAlive := Info[n].KeepAlive, TxLength := length, Send := send,
                       RxBuffer := Rx[n], TxBuffer := Tx[n]);
            ELSE
                Tcp[n](Enable := Info[n].Enabled, Host := Info[n].PeerHost, Port := Info[n].PeerPort,
                       Timeout := T#30s, RetryTime := T#24h, KeepAlive := Info[n].KeepAlive,
                       TxLength := length, Send := send, RxBuffer := Rx[n], TxBuffer := Tx[n]);
            END_IF;
        SlotKind#Datagram:
            Udp[n](Enable := Info[n].Enabled, LocalHost := Info[n].BindHost, LocalPort := Info[n].BindPort,
                   RetryTime := T#24h, RemoteHost := Info[n].PeerHost, RemotePort := Info[n].PeerPort,
                   TxLength := length, Send := send, RxBuffer := Rx[n], TxBuffer := Tx[n]);
        SlotKind#Listener:
            (* A listener has no block of its own: the slots that wait for its clients have theirs. *)
            Invoke := TRUE;
    ELSE
        Impossible(n, 'Invoke');
        Invoke := FALSE;
    END_CASE;
END_FUNCTION

(* Calls the slot's block, so that the runtime writes it before the next scan. A block that was never
   switched on is left alone, and so is a switched-on socket whose hold has no room for what the
   next write would bring: the runtime then keeps what comes (§4 item 2, §6 item 2), and the layer
   loses none of it. A send must call the block, and so must a datagram socket's send in
   progress, which only the next write shows to be over; a datagram that write brings to a full
   queue is dropped (Enqueue). A send is called after a call without Send, so that the block sees
   the rising edge. *)
FUNCTION Drive : BOOL
VAR_INPUT
    n : INT;
    send : BOOL;
    length : UDINT;
END_VAR
    Drive := FALSE;
    IF NOT Info[n].Enabled AND NOT Info[n].Used THEN
        RETURN;
    END_IF;
    IF Info[n].Enabled AND NOT send AND NOT Room(n) THEN
        IF Info[n].Kind <> SlotKind#Datagram OR NOT Info[n].SendPending THEN
            RETURN;
        END_IF;
    END_IF;
    Info[n].Used := TRUE;
    Drive := TRUE;
    IF send THEN
        Invoke(n, FALSE, 0);
    END_IF;
    Invoke(n, send, length);
END_FUNCTION

(* Moves the batch the block wrote into Rx to the end of the slot's hold. *)
FUNCTION Append : BOOL
VAR_INPUT
    n : INT;
    count : DINT;
END_VAR
VAR
    i : DINT;
    dest : DINT;
END_VAR
    Append := TRUE;
    IF count <= 0 THEN
        RETURN;
    END_IF;
    IF Info[n].HoldLen + count > HoldSize THEN
        (* The bytes the program has not taken move to the front. *)
        dest := 0;
        FOR i := Info[n].HoldPos TO Info[n].HoldLen - 1 DO
            Hold[n][dest] := Hold[n][i];
            dest := dest + 1;
        END_FOR;
        Info[n].HoldLen := Info[n].HoldLen - Info[n].HoldPos;
        Info[n].HoldPos := 0;
    END_IF;
    FOR i := 0 TO count - 1 DO
        Hold[n][Info[n].HoldLen + i] := Rx[n][i];
    END_FOR;
    Info[n].HoldLen := Info[n].HoldLen + count;
END_FUNCTION

(* Takes what a stream's block showed at a write: its bytes, whether its send is over, how it
   failed or ended. *)
FUNCTION TakeStream : BOOL
VAR_INPUT
    n : INT;
    connected : BOOL;
    received : UDINT;
    busy : BOOL;
    state : LinkState;
    result : UDINT;
END_VAR
    TakeStream := TRUE;
    IF received > 0 THEN
        Append(n, UDINT_TO_DINT(received));
    END_IF;
    Info[n].Connected := connected;
    Info[n].Busy := busy;
    Info[n].Failing := state = LinkState#Failed;
    Info[n].Result := result;
    IF connected THEN
        Info[n].WasConnected := TRUE;
    END_IF;
    (* A server's client that came and left between two writes was never shown connected: the block
       shows it listening again, with the error that ended the connection (§5 item 2). *)
    IF Info[n].Server AND NOT connected AND state = LinkState#Connecting AND result <> Errors.ERR_SOCK_WOULDBLOCK THEN
        Info[n].WasConnected := TRUE;
    END_IF;
    (* A send is over once the block is not busy: it failed when the connection stands and the
       block shows an error. *)
    IF Info[n].SendPending AND NOT busy THEN
        Info[n].SendPending := FALSE;
        IF connected AND result <> 0 THEN
            Info[n].SendFailed := TRUE;
            Info[n].SendFailCode := result;
            Info[n].PendingError := result;
        END_IF;
    END_IF;
    (* The connection ended, and no byte of it is left to write. *)
    IF Info[n].WasConnected AND NOT connected AND received = 0 AND NOT Info[n].Ended THEN
        Info[n].Ended := TRUE;
        IF result = 0 OR result = Errors.ERR_SOCK_WOULDBLOCK OR result = Errors.ERR_SOCK_NOTCONNECTED THEN
            Info[n].EndCode := Errors.ERR_SOCK_CLOSED;
        ELSE
            Info[n].EndCode := result;
        END_IF;
        Info[n].Enabled := FALSE;
    END_IF;
    (* The attempt to connect failed. *)
    IF NOT Info[n].WasConnected AND Info[n].Connecting AND Info[n].Failing AND NOT Info[n].Failed THEN
        Info[n].Failed := TRUE;
        Info[n].FailCode := result;
        Info[n].PendingError := result;
        Info[n].Enabled := FALSE;
    END_IF;
END_FUNCTION

(* Puts the datagram that the block wrote last, whose bytes are in Rx, at the end of the slot's
   queue: its bytes at the end of the hold, its record in the next place of the ring. A datagram that
   the queue has no place for is dropped, as an operating system drops one when a socket's receive
   buffer is full; the datagrams it holds stay as they are. *)
FUNCTION Enqueue : BOOL
VAR_INPUT
    n : INT;
END_VAR
VAR
    count : DINT;
    place : INT;
END_VAR
    Enqueue := FALSE;
    count := UDINT_TO_DINT(Udp[n].Received);
    IF Info[n].DgCount >= QueueDepth OR Info[n].HoldLen - Info[n].HoldPos + count > HoldSize THEN
        RETURN;
    END_IF;
    Append(n, count);
    place := (Info[n].DgHead + Info[n].DgCount) MOD QueueDepth;
    Queued[n][place].Length := count;
    Queued[n][place].Truncated := Udp[n].Truncated;
    Queued[n][place].Host := Udp[n].FromHost;
    Queued[n][place].Port := Udp[n].FromPort;
    Info[n].DgCount := Info[n].DgCount + 1;
    Enqueue := TRUE;
END_FUNCTION

(* Takes the oldest datagram, which the program took, out of the slot's queue: its bytes leave the
   hold and its record the ring. *)
FUNCTION Dequeue : BOOL
VAR_INPUT
    n : INT;
END_VAR
    Dequeue := FALSE;
    IF Info[n].DgCount < 1 THEN
        RETURN;
    END_IF;
    Info[n].HoldPos := Info[n].HoldPos + Queued[n][Info[n].DgHead].Length;
    Info[n].DgHead := (Info[n].DgHead + 1) MOD QueueDepth;
    Info[n].DgCount := Info[n].DgCount - 1;
    IF Info[n].DgCount = 0 THEN
        Info[n].HoldPos := 0;
        Info[n].HoldLen := 0;
    END_IF;
    Dequeue := TRUE;
END_FUNCTION

(* Takes what a datagram socket's block showed at a write: the datagram, whether its send is
   over, and whether it could be opened. *)
FUNCTION TakeDatagram : BOOL
VAR_INPUT
    n : INT;
END_VAR
    TakeDatagram := TRUE;
    IF Udp[n].FromPort <> 0 THEN
        Enqueue(n);
    END_IF;
    Info[n].Connected := Udp[n].Ready;
    Info[n].Busy := Udp[n].Busy;
    Info[n].Failing := Udp[n].State = LinkState#Failed;
    Info[n].Result := Udp[n].SockResult;
    IF Info[n].SendPending AND NOT Udp[n].Busy THEN
        Info[n].SendPending := FALSE;
        IF Udp[n].Ready AND Udp[n].SockResult <> 0 THEN
            Info[n].SendFailed := TRUE;
            Info[n].SendFailCode := Udp[n].SockResult;
            Info[n].PendingError := Udp[n].SockResult;
        END_IF;
    END_IF;
    IF Info[n].Failing AND NOT Udp[n].Ready AND NOT Info[n].Failed THEN
        Info[n].Failed := TRUE;
        Info[n].FailCode := Udp[n].SockResult;
        Info[n].PendingError := Udp[n].SockResult;
        Info[n].Enabled := FALSE;
    END_IF;
END_FUNCTION

(* Takes what the runtime wrote into the slot's block since the last call. TRUE when it wrote. *)
FUNCTION Intake : BOOL
VAR_INPUT
    n : INT;
END_VAR
VAR
    wrote : UDINT;
END_VAR
    Intake := FALSE;
    wrote := Writes(n);
    IF wrote = Info[n].Seen THEN
        RETURN;
    END_IF;
    Info[n].Seen := wrote;
    Intake := TRUE;
    CASE Info[n].Kind OF
        SlotKind#Stream, SlotKind#Waiting:
            IF Info[n].Server THEN
                (* The block shows no client once its client has left, so the address is kept. *)
                IF Srv[n].ClientPort <> 0 THEN
                    Info[n].ClientHost := Srv[n].ClientHost;
                    Info[n].ClientPort := Srv[n].ClientPort;
                END_IF;
                TakeStream(n, Srv[n].Connected, Srv[n].Received, Srv[n].Busy, Srv[n].State, Srv[n].SockResult);
            ELSE
                TakeStream(n, Tcp[n].Connected, Tcp[n].Received, Tcp[n].Busy, Tcp[n].State, Tcp[n].SockResult);
            END_IF;
        SlotKind#Datagram:
            TakeDatagram(n);
        SlotKind#Listener:
            (* A listener has no block of its own: PollWaiting takes the slots that wait for its
               clients. A slot that was a stream whose block had been written comes here once, with
               nothing to take. *)
            Intake := TRUE;
    ELSE
        Impossible(n, 'Intake');
        Intake := FALSE;
    END_CASE;
END_FUNCTION

(* Takes what the block wrote, and calls the block again. *)
FUNCTION Poll : BOOL
VAR_INPUT
    n : INT;
END_VAR
    Poll := Intake(n);
    Drive(n, FALSE, 0);
END_FUNCTION

(* Frees a slot. The words of the last refusal and their count stay until a new socket takes the
   slot, so that a program that closes a socket after a refusal can still read why (§14 item 5). *)
FUNCTION FreeSlot : BOOL
VAR_INPUT
    n : INT;
END_VAR
VAR
    words : STRING[120];
    refusals : UDINT;
END_VAR
    FreeSlot := TRUE;
    words := Info[n].LastError;
    refusals := Info[n].Refusals;
    Info[n] := Fresh;
    Info[n].LastError := words;
    Info[n].Refusals := refusals;
END_FUNCTION

(* A slot for a new socket: one that is free, or one closed whose block has been written since. *)
FUNCTION FindFree : INT
VAR
    i : INT;
END_VAR
    FindFree := 0;
    FOR i := 1 TO SlotCount DO
        IF Info[i].Closing AND Writes(i) <> Info[i].Seen THEN
            FreeSlot(i);
        END_IF;
        IF Info[i].Kind = SlotKind#Free THEN
            FindFree := i;
            RETURN;
        END_IF;
    END_FOR;
END_FUNCTION

(* Switches the slot's block off, and frees the slot at once, or when the block has been written
   (§14 item 4, SysSockClose). *)
FUNCTION Release : BOOL
VAR_INPUT
    n : INT;
END_VAR
    Release := TRUE;
    Info[n].Enabled := FALSE;
    IF Info[n].Used THEN
        Drive(n, FALSE, 0);
        Info[n].Closing := TRUE;
    ELSE
        FreeSlot(n);
    END_IF;
END_FUNCTION

(* Keeps up to the listener's backlog of slots waiting for clients on its address and port, and says
   how many there are. *)
FUNCTION Arm : INT
VAR_INPUT
    l : INT;
END_VAR
VAR
    w : INT;
    have : INT;
    want : INT;
END_VAR
    have := 0;
    FOR w := 1 TO SlotCount DO
        IF Info[w].Kind = SlotKind#Waiting AND Info[w].Owner = l AND NOT Info[w].Closing THEN
            have := have + 1;
        END_IF;
    END_FOR;
    want := Info[l].Backlog;
    WHILE have < want DO
        w := FindFree();
        IF w = 0 THEN
            EXIT;
        END_IF;
        Info[w] := Fresh;
        Info[w].Kind := SlotKind#Waiting;
        Info[w].Server := TRUE;
        Info[w].Enabled := TRUE;
        Info[w].NonBlocking := TRUE;
        Info[w].BindHost := Info[l].BindHost;
        Info[w].BindPort := Info[l].BindPort;
        Info[w].KeepAlive := Info[l].KeepAlive;
        Info[w].Owner := l;
        Info[w].Seen := Writes(w);
        Drive(w, FALSE, 0);
        have := have + 1;
    END_WHILE;
    Arm := have;
END_FUNCTION

(* The slot of a call that moves bytes of a socket of the kind given, after the checks they share: 0
   when the call is refused, with its answer given. *)
FUNCTION Prepare : INT
VAR_INPUT
    h : RTS_IEC_HANDLE;
    buffer : POINTER TO BYTE;
    size : __XINT;
    flags : DINT;
    pResult : POINTER TO RTS_IEC_RESULT;
    call : STRING[40];
    kind : SlotKind;
END_VAR
VAR
    n : INT;
END_VAR
    Prepare := 0;
    n := Lookup(h);
    IF n = 0 THEN
        Answer(pResult, Errors.ERR_SOCK_NOTSOCKET);
        RETURN;
    END_IF;
    IF Info[n].Kind <> kind THEN
        Answer(pResult, Errors.ERR_NOT_SUPPORTED);
        RETURN;
    END_IF;
    IF buffer = 0 OR size < 1 THEN
        Answer(pResult, Errors.ERR_PARAMETER);
        RETURN;
    END_IF;
    IF flags <> SOCKET_MSG_NONE AND flags <> SOCKET_MSG_DONTWAIT THEN
        Answer(pResult, Errors.ERR_NOT_SUPPORTED);
        RETURN;
    END_IF;
    IF NOT Info[n].NonBlocking AND flags <> SOCKET_MSG_DONTWAIT THEN
        Refuse(n, call);
        Answer(pResult, Errors.ERR_NOT_SUPPORTED);
        RETURN;
    END_IF;
    Prepare := n;
END_FUNCTION

END_NAMESPACE
