(* What SysSockSelect asks of a socket (specification 49 §14 item 9): whether a read, a send or a
   failure is ready, from what the runtime wrote into its block. *)
NAMESPACE SysSocket

(* Takes what the blocks of the slots that wait for a listener's clients showed, and calls them. *)
FUNCTION PollWaiting : BOOL
VAR_INPUT
    l : INT;
END_VAR
VAR
    w : INT;
END_VAR
    PollWaiting := TRUE;
    FOR w := 1 TO SlotCount DO
        IF Info[w].Kind = SlotKind#Waiting AND Info[w].Owner = l AND NOT Info[w].Closing THEN
            Poll(w);
        END_IF;
    END_FOR;
END_FUNCTION

(* The slot whose client SysSockAccept takes next: of a listener's clients that the program has not
   accepted, one that has left again included, the first that connected (§14 item 8); 0 without one. *)
FUNCTION NextClient : INT
VAR_INPUT
    l : INT;
END_VAR
VAR
    w : INT;
    first : ULINT;
END_VAR
    NextClient := 0;
    first := 0;
    FOR w := 1 TO SlotCount DO
        IF Info[w].Kind = SlotKind#Waiting AND Info[w].Owner = l AND NOT Info[w].Closing THEN
            IF Info[w].Client <> 0 AND (first = 0 OR Info[w].Client < first) THEN
                first := Info[w].Client;
                NextClient := w;
            END_IF;
        END_IF;
    END_FOR;
END_FUNCTION

(* A read would not answer ERR_SOCK_WOULDBLOCK: bytes are held, a datagram came, SysSockAccept has a
   client to take, or the connection ended or failed. *)
FUNCTION ReadReady : BOOL
VAR_INPUT
    n : INT;
END_VAR
    ReadReady := FALSE;
    CASE Info[n].Kind OF
        SlotKind#Stream:
            ReadReady := Info[n].HoldLen > Info[n].HoldPos OR Info[n].Ended OR Info[n].Failed;
        SlotKind#Datagram:
            ReadReady := Info[n].DgCount > 0 OR Info[n].Failed;
        SlotKind#Listener:
            ReadReady := NextClient(n) <> 0;
    ELSE
        (* Lookup gives a socket of one of these kinds, never a free slot or one that waits. *)
        Impossible(n, 'ReadReady');
    END_CASE;
END_FUNCTION

(* A send finds room, or a connect has ended whether it connected or not. *)
FUNCTION WriteReady : BOOL
VAR_INPUT
    n : INT;
END_VAR
    WriteReady := FALSE;
    CASE Info[n].Kind OF
        SlotKind#Stream:
            WriteReady := SendRoom(n) OR Info[n].Failed OR Info[n].Gone;
        SlotKind#Datagram:
            WriteReady := SendRoom(n);
        SlotKind#Listener:
            (* A listener takes no send: it is never ready for one. *)
            WriteReady := FALSE;
    ELSE
        (* Lookup gives a socket of one of these kinds, never a free slot or one that waits. *)
        Impossible(n, 'WriteReady');
    END_CASE;
END_FUNCTION

(* The connection failed. *)
FUNCTION ExceptReady : BOOL
VAR_INPUT
    n : INT;
END_VAR
    ExceptReady := Info[n].Failed;
END_FUNCTION

(* Leaves the ready handles of a set, in their order, and says how many that is. mode is 1 for reading,
   2 for sending and 3 for failures. *)
FUNCTION FilterSet : DINT
VAR_INPUT
    pfs : POINTER TO SOCKET_FD_SET;
    mode : INT;
END_VAR
VAR
    i : DINT;
    kept : DINT;
    count : DINT;
    n : INT;
    ready : BOOL;
END_VAR
    FilterSet := 0;
    IF pfs = 0 THEN
        RETURN;
    END_IF;
    count := UDINT_TO_DINT(pfs^.fd_count);
    IF count > SOCKET_FD_SETSIZE THEN
        count := SOCKET_FD_SETSIZE;
    END_IF;
    kept := 0;
    FOR i := 0 TO count - 1 DO
        n := Lookup(pfs^.fd_array[i]);
        IF n <> 0 THEN
            IF Info[n].Kind = SlotKind#Listener THEN
                PollWaiting(n);
            ELSE
                Poll(n);
            END_IF;
            IF mode = 1 THEN
                ready := ReadReady(n);
            ELSIF mode = 2 THEN
                ready := WriteReady(n);
            ELSE
                ready := ExceptReady(n);
            END_IF;
            IF ready THEN
                pfs^.fd_array[kept] := pfs^.fd_array[i];
                kept := kept + 1;
            END_IF;
        END_IF;
    END_FOR;
    FOR i := kept TO count - 1 DO
        pfs^.fd_array[i] := 0;
    END_FOR;
    pfs^.fd_count := DINT_TO_UDINT(kept);
    FilterSet := kept;
END_FUNCTION

(* Notes on the first socket of the sets that SysSockSelect would wait for the network (§14 item 5). *)
FUNCTION RefuseSelect : BOOL
VAR_INPUT
    pfdRead : POINTER TO SOCKET_FD_SET;
    pfdWrite : POINTER TO SOCKET_FD_SET;
    pfdExcept : POINTER TO SOCKET_FD_SET;
END_VAR
VAR
    n : INT;
END_VAR
    RefuseSelect := FALSE;
    n := 0;
    IF pfdRead <> 0 AND pfdRead^.fd_count > 0 THEN
        n := Lookup(pfdRead^.fd_array[0]);
    END_IF;
    IF n = 0 AND pfdWrite <> 0 AND pfdWrite^.fd_count > 0 THEN
        n := Lookup(pfdWrite^.fd_array[0]);
    END_IF;
    IF n = 0 AND pfdExcept <> 0 AND pfdExcept^.fd_count > 0 THEN
        n := Lookup(pfdExcept^.fd_array[0]);
    END_IF;
    IF n <> 0 THEN
        Note(n, 'SysSockSelect refused: it would wait for the network; give a timeout of 0 and call it once a scan');
        RefuseSelect := TRUE;
    END_IF;
END_FUNCTION

END_NAMESPACE
