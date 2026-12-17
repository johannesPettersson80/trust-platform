(* Siemens S7 communication, PUT/GET over ISO-on-TCP (specification 51): the quality of a point of
   s7.toml and the cause of an error, which the runtime writes into the program's globals before
   each scan, and the blocks S7Get and S7Put, which read and write an address range on demand. *)
NAMESPACE Comm

(* The quality of a point of s7.toml, which the runtime writes to the program's global
   <var>_quality when the program declares one (specification 51, §5 item 5): Stale before the
   first answer, while the connection is down, after a request went unanswered, and for a read
   point whose last good answer is older than cycle_ms plus timeout_ms; Good when the CPU answered
   the read or took the latest write; Error when the CPU refused the point. *)
TYPE S7Quality :
(
    Stale := 0,
    Good := 1,
    Error := 2
);
END_TYPE

(* Why a connection, a point or a block's request failed (specification 51, §7). Causes 1 to 8 are
   those of SocketError, with the same values. *)
TYPE S7Error :
(
    None := 0,
    NotAllowed := 1,
    CannotResolve := 2,
    Refused := 3,
    NoAnswer := 4,
    Unreachable := 5,
    ClosedByPeer := 6,
    ConnectionLost := 7,
    PeerSilent := 8,
    ConnectionRejected := 9,
    NotPermitted := 10,
    AddressOutOfRange := 11,
    AccessDenied := 12,
    NoSuchObject := 13,
    TypeNotSupported := 14,
    TypeInconsistent := 15,
    HardwareFault := 16,
    Rejected := 17,
    BadAnswer := 18,
    UnknownConnection := 19,
    BadAddress := 20,
    BadLength := 21,
    NoBuffer := 22,
    NotConnected := 23,
    Other := 24
);
END_TYPE

(* Reads Length bytes from the CPU into Data, as Siemens's GET does (specification 51, §6). A
   rising edge of Req while Busy is FALSE starts a request for the bytes at Address of the
   connection Connection, a connection of s7.toml: a data block, flag, input or output address such
   as DB10.DBB4 or M10.0, whose first byte is the first byte read. The runtime runs it between the
   scans and answers before the first scan after it ended: Busy is FALSE, and Done is TRUE with the
   bytes in Data and their number in Received, or Error is TRUE with ErrorID and LastError. Done
   and Error stay TRUE until the program has called the block once with them. An address with a bit,
   such as M10.3, reads that one bit as one byte, 0 or 1, and needs Length 1. *)
FUNCTION_BLOCK S7Get
VAR_INPUT
    Req : BOOL;
    Connection : STRING[40];
    Address : STRING[40];
    Length : UDINT;
END_VAR
VAR_IN_OUT
    Data : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : S7Error := S7Error#None;
    LastError : STRING[120];
    Received : UDINT;
END_VAR
VAR
    (* What the runtime reads between the scans: how often the program called the block, and the
       requests its calls noted (§6). Each count goes back to 0 past its largest value. *)
    {attribute 'hide'}
    Calls : UDINT;
    {attribute 'hide'}
    ReqLast : BOOL;
    {attribute 'hide'}
    Requests : UDINT;
END_VAR
    IF Calls < UDINT#4294967295 THEN
        Calls := Calls + 1;
    ELSE
        Calls := 0;
    END_IF;
    IF Req AND NOT ReqLast AND NOT Busy THEN
        IF Requests < UDINT#4294967295 THEN
            Requests := Requests + 1;
        ELSE
            Requests := 0;
        END_IF;
        Busy := TRUE;
        Done := FALSE;
        Error := FALSE;
        ErrorID := S7Error#None;
    END_IF;
    ReqLast := Req;
END_FUNCTION_BLOCK

(* Writes the first Length bytes of Data to the CPU, as Siemens's PUT does (specification 51, §6).
   It is called, answers and keeps its answer as S7Get does, without Received: Done is TRUE when the
   CPU took the bytes. The runtime copies the bytes when it takes the request, so that the program
   may change Data while it runs. *)
FUNCTION_BLOCK S7Put
VAR_INPUT
    Req : BOOL;
    Connection : STRING[40];
    Address : STRING[40];
    Length : UDINT;
END_VAR
VAR_IN_OUT
    Data : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : S7Error := S7Error#None;
    LastError : STRING[120];
END_VAR
VAR
    {attribute 'hide'}
    Calls : UDINT;
    {attribute 'hide'}
    ReqLast : BOOL;
    {attribute 'hide'}
    Requests : UDINT;
END_VAR
    IF Calls < UDINT#4294967295 THEN
        Calls := Calls + 1;
    ELSE
        Calls := 0;
    END_IF;
    IF Req AND NOT ReqLast AND NOT Busy THEN
        IF Requests < UDINT#4294967295 THEN
            Requests := Requests + 1;
        ELSE
            Requests := 0;
        END_IF;
        Busy := TRUE;
        Done := FALSE;
        Error := FALSE;
        ErrorID := S7Error#None;
    END_IF;
    ReqLast := Req;
END_FUNCTION_BLOCK

END_NAMESPACE
