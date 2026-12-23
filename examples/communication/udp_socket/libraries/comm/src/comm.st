(* The truST communication library: the state of each link the runtime runs, for the program and
   the HMI (specification 42), the TCP connections a program runs itself (specification 49), and its
   messages to a Logix controller (specification 50).
   The runtime fills a Link's outputs at the start of every scan from the link its Name names. *)
NAMESPACE Comm

USING Alarm;

TYPE LinkState :
(
    Unknown := 0,
    Connecting := 1,
    Connected := 2,
    Degraded := 3,
    Failed := 4,
    Disabled := 5
);
END_TYPE

FUNCTION_BLOCK Link
VAR_INPUT
    Name : STRING[80];
    AlarmDelay : TIME := T#10s;
    (* FALSE switches an io.toml driver's link off; a rising edge of Test tests it once; one of
       Reset starts the counters again (specification 42, §4 items 6-8). *)
    Enable : BOOL := TRUE;
    Test : BOOL;
    Reset : BOOL;
END_VAR
VAR_OUTPUT
    State : LinkState := LinkState#Unknown;
    Connected : BOOL;
    Disabled : BOOL;
    Known : BOOL;
    StateTime : TIME;
    LastGoodAge : TIME;
    LastError : STRING[120];
    Exchanges : UDINT;
    Failures : UDINT;
    ResponseTime : TIME;
    TestResult : STRING[120];
    Detail : STRING[120];
END_VAR
VAR
    LinkFailed : DigitalAlarm;
END_VAR
    (* The runtime wrote the outputs at the start of the scan (specification 42, §4). A link that
       delivers no data, failed, unknown or still connecting, raises the alarm after its delay;
       one switched off on purpose does not. *)
    LinkFailed(Condition := NOT Connected AND State <> LinkState#Disabled, OnDelay := AlarmDelay,
        Message := CONCAT(Name, ' failed'), Priority := AlarmPriority#Medium);
END_FUNCTION_BLOCK

(* Why the latest attempt of a socket block failed (specification 49, §7). *)
TYPE SocketError :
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
    PortInUse := 9,
    PortDenied := 10,
    SendBusy := 11,
    NotConnected := 12,
    TxLengthTooLarge := 13,
    DatagramTooLarge := 14,
    Aborted := 15,
    NoBuffer := 16,
    NoFreeSocket := 17,
    NoNetwork := 18,
    Other := 19
);
END_TYPE

(* A TCP connection to Host and Port, which the runtime runs between the scans (specification 49,
   §4). While Enable is TRUE it connects, and connects again RetryTime after a failure. Before each
   scan the program called the block in, the runtime puts the bytes that arrived into RxBuffer and
   writes the outputs; the next connection waits until the program has the last bytes of the one
   before. A rising edge of Send sends the first TxLength bytes of TxBuffer, which must keep them
   while Busy. A connection idle for KeepAlive is probed, and one whose peer answers nothing for
   KeepAlive plus 15 s is lost with PeerSilent (§8 item 6). *)
FUNCTION_BLOCK TcpClient
VAR_INPUT
    Enable : BOOL;
    Host : STRING[80];
    Port : UINT;
    Timeout : TIME := T#5s;
    RetryTime : TIME := T#5s;
    KeepAlive : TIME := T#30s;
    TxLength : UDINT;
    Send : BOOL;
END_VAR
VAR_IN_OUT
    RxBuffer : ARRAY[*] OF BYTE;
    TxBuffer : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Connected : BOOL;
    Received : UDINT;
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : SocketError := SocketError#None;
    LastError : STRING[120];
    State : LinkState := LinkState#Unknown;
END_VAR
VAR
    (* What the runtime reads between the scans: how often the program called the block, and the
       send requests its calls noted (§4 items 2 and 4). Each count goes back to 0 past its
       largest value. *)
    {attribute 'hide'}
    Calls : UDINT;
    {attribute 'hide'}
    SendLast : BOOL;
    {attribute 'hide'}
    SendRequests : UDINT;
    {attribute 'hide'}
    SendLength : UDINT;
END_VAR
    IF Calls < UDINT#4294967295 THEN
        Calls := Calls + 1;
    ELSE
        Calls := 0;
    END_IF;
    IF Send AND NOT SendLast THEN
        IF SendRequests < UDINT#4294967295 THEN
            SendRequests := SendRequests + 1;
        ELSE
            SendRequests := 0;
        END_IF;
        SendLength := TxLength;
        Busy := TRUE;
    END_IF;
    SendLast := Send;
END_FUNCTION_BLOCK

(* A TCP server on LocalHost and Port, which the runtime runs between the scans (specification 49,
   §5). While Enable is TRUE the runtime listens on LocalHost, empty for every interface, and Port,
   as [runtime.sockets] listen allows, and tries again RetryTime after it could not listen. Several
   blocks may give one address and port: a new client goes to the first of them, in the program's
   order, that is free, and is closed at once when the clients of all are connected. A client's
   connection gives ClientHost and ClientPort; its end frees the block for the next client, which
   waits until the program has the last bytes of the one before. Receiving, sending, KeepAlive and
   the outputs work as for TcpClient. *)
FUNCTION_BLOCK TcpServer
VAR_INPUT
    Enable : BOOL;
    LocalHost : STRING[80];
    Port : UINT;
    RetryTime : TIME := T#5s;
    KeepAlive : TIME := T#30s;
    TxLength : UDINT;
    Send : BOOL;
END_VAR
VAR_IN_OUT
    RxBuffer : ARRAY[*] OF BYTE;
    TxBuffer : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Connected : BOOL;
    ClientHost : STRING[80];
    ClientPort : UINT;
    Received : UDINT;
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : SocketError := SocketError#None;
    LastError : STRING[120];
    State : LinkState := LinkState#Unknown;
END_VAR
VAR
    (* What the runtime reads between the scans, as for TcpClient (§5 item 4). *)
    {attribute 'hide'}
    Calls : UDINT;
    {attribute 'hide'}
    SendLast : BOOL;
    {attribute 'hide'}
    SendRequests : UDINT;
    {attribute 'hide'}
    SendLength : UDINT;
END_VAR
    IF Calls < UDINT#4294967295 THEN
        Calls := Calls + 1;
    ELSE
        Calls := 0;
    END_IF;
    IF Send AND NOT SendLast THEN
        IF SendRequests < UDINT#4294967295 THEN
            SendRequests := SendRequests + 1;
        ELSE
            SendRequests := 0;
        END_IF;
        SendLength := TxLength;
        Busy := TRUE;
    END_IF;
    SendLast := Send;
END_FUNCTION_BLOCK

(* A UDP socket on LocalHost and LocalPort, which the runtime runs between the scans (specification
   49, §6). While Enable is TRUE the runtime opens the socket, on every interface when LocalHost is
   empty, and as [runtime.sockets] listen allows unless LocalPort is 0, which takes a port the
   network chooses; it opens it again RetryTime after it could not. Each write into RxBuffer puts
   the oldest datagram that arrived, cut to RxBuffer, and says where it came from in FromHost and
   FromPort; Truncated says it was cut. A rising edge of Send sends the first TxLength bytes of
   TxBuffer, which must keep them while Busy, as one datagram to RemoteHost and RemotePort as the
   runtime reads them when it takes the request, as [runtime.sockets] connect allows. A UDP socket
   with LocalPort 0 takes only datagrams from a host and port that connect allows. *)
FUNCTION_BLOCK UdpSocket
VAR_INPUT
    Enable : BOOL;
    LocalHost : STRING[80];
    LocalPort : UINT;
    RetryTime : TIME := T#5s;
    RemoteHost : STRING[80];
    RemotePort : UINT;
    TxLength : UDINT;
    Send : BOOL;
END_VAR
VAR_IN_OUT
    RxBuffer : ARRAY[*] OF BYTE;
    TxBuffer : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Ready : BOOL;
    Received : UDINT;
    Truncated : BOOL;
    FromHost : STRING[80];
    FromPort : UINT;
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : SocketError := SocketError#None;
    LastError : STRING[120];
    State : LinkState := LinkState#Unknown;
END_VAR
VAR
    (* What the runtime reads between the scans, as for TcpClient (§6 item 3). *)
    {attribute 'hide'}
    Calls : UDINT;
    {attribute 'hide'}
    SendLast : BOOL;
    {attribute 'hide'}
    SendRequests : UDINT;
    {attribute 'hide'}
    SendLength : UDINT;
END_VAR
    IF Calls < UDINT#4294967295 THEN
        Calls := Calls + 1;
    ELSE
        Calls := 0;
    END_IF;
    IF Send AND NOT SendLast THEN
        IF SendRequests < UDINT#4294967295 THEN
            SendRequests := SendRequests + 1;
        ELSE
            SendRequests := 0;
        END_IF;
        SendLength := TxLength;
        Busy := TRUE;
    END_IF;
    SendLast := Send;
END_FUNCTION_BLOCK

(* What a message of EnipMessage does (specification 50, §6). *)
TYPE EnipService :
(
    ReadTag := 0,
    WriteTag := 1
);
END_TYPE

(* Why the latest message of an EnipMessage failed, or a link of the EtherNet/IP driver (specification
   50, §7). *)
TYPE EnipError :
(
    None := 0,
    NotAllowed := 1,
    CannotResolve := 2,
    Refused := 3,
    NoAnswer := 4,
    Unreachable := 5,
    ConnectionLost := 6,
    NoReply := 7,
    SessionRefused := 8,
    RouteFailed := 9,
    TagNotFound := 10,
    TypeMismatch := 11,
    OutOfRange := 12,
    AccessDenied := 13,
    NoRoom := 14,
    BadTag := 15,
    BadInput := 16,
    CipError := 17,
    BadReply := 18,
    NoBuffer := 19,
    Other := 20
);
END_TYPE

(* The quality of a point of the cyclic exchange with a Logix controller, which a global
   <var>_quality of this type takes (specification 50, §5 item 5): Stale, no value yet or the
   connection is down or the value is old; Good, the latest read or write succeeded in time; Error,
   the point itself failed. *)
TYPE PointQuality :
(
    Stale := 0,
    Good := 1,
    Error := 2
);
END_TYPE

(* One tag of a Logix controller read or written with an explicit message, which the runtime runs
   between the scans (specification 50, §6). A rising edge of Execute while Busy is FALSE starts the
   message, whose Host the runtime's [runtime.sockets] connect list must allow. A read puts the
   tag's bytes into Data; a write sends the first Elements times the element's size bytes of Data,
   which must keep them while Busy. Before each scan the program called the block in, the runtime
   writes the outputs: Done is TRUE for one write after the message succeeded, and Error and
   ErrorID say why it failed. The block keeps its session for 60 s after the last message. *)
FUNCTION_BLOCK EnipMessage
VAR_INPUT
    Execute : BOOL;
    Host : STRING[80];
    Port : UINT := 44818;
    Slot : USINT;
    Service : EnipService := EnipService#ReadTag;
    Tag : STRING[120];
    Elements : UINT := 1;
    Timeout : TIME := T#5s;
END_VAR
VAR_IN_OUT
    Data : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Busy : BOOL;
    Done : BOOL;
    Error : BOOL;
    ErrorID : EnipError := EnipError#None;
    LastError : STRING[120];
    Status : USINT;
    ExtStatus : UINT;
    Received : UDINT;
    DataType : UINT;
    State : LinkState := LinkState#Unknown;
END_VAR
VAR
    (* What the runtime reads between the scans: how often the program called the block, and the
       starts its calls noted (specification 50, §6 items 1 and 2). Each count goes back to 0 past
       its largest value. *)
    {attribute 'hide'}
    Calls : UDINT;
    {attribute 'hide'}
    ExecuteLast : BOOL;
    {attribute 'hide'}
    Starts : UDINT;
END_VAR
    IF Calls < UDINT#4294967295 THEN
        Calls := Calls + 1;
    ELSE
        Calls := 0;
    END_IF;
    IF Execute AND NOT ExecuteLast AND NOT Busy THEN
        IF Starts < UDINT#4294967295 THEN
            Starts := Starts + 1;
        ELSE
            Starts := 0;
        END_IF;
        Busy := TRUE;
    END_IF;
    ExecuteLast := Execute;
END_FUNCTION_BLOCK

END_NAMESPACE
