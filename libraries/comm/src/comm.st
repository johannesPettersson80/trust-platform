(* The truST communication library: the state of each link the runtime runs, for the program and
   the HMI (specification 42), and the TCP connections a program runs itself (specification 49).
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
   writes the outputs. A rising edge of Send sends the first TxLength bytes of TxBuffer, which must
   keep them while Busy. A connection idle for KeepAlive is probed, and one whose peer answers
   nothing for KeepAlive plus 15 s is lost with PeerSilent (§8 item 6). *)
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
   order, that has none, and a client that finds none is closed at once. A client's connection
   gives ClientHost and ClientPort; its end frees the block for the next client. Receiving,
   sending, KeepAlive and the outputs work as for TcpClient. *)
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

END_NAMESPACE
