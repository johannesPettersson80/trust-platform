(* The sockets of the SysSocket layer (specification 49 §14 item 3): a table of slots, each of which
   is one of truST's socket blocks, and the Structured Text that runs between the program's calls
   and the runtime's work between the scans. A SysSock function never waits and never touches the
   network: it reads what the runtime wrote into the slot's block, moves bytes between the
   program's buffer and the slot's, and calls the block. *)
NAMESPACE SysSocket

VAR_GLOBAL CONSTANT
    (* How many sockets exist at once; a listener also holds up to MaxWaiting of them. *)
    SlotCount : INT := 16;
    (* The most bytes a stream sends in a scan, a write receives, or a datagram holds. *)
    BatchSize : DINT := 4096;
    (* What a stream holds that the program has not taken: two batches. A datagram socket holds its
       datagrams in the same place. *)
    HoldSize : DINT := 8192;
    (* The most datagrams a datagram socket holds that the program has not taken. *)
    QueueDepth : INT := 8;
    (* The most slots a listener keeps waiting for clients. *)
    MaxWaiting : INT := 4;
    (* SIZEOF(SOCKADDRESS): CODESYS's size of a socket address. *)
    AddressSize : DINT := 16;
    (* How many hosts' names the layer keeps, each with the address that stands for it. *)
    NameCount : INT := 16;
END_VAR

TYPE SlotKind :
(
    Free := 0,
    Stream := 1,
    Datagram := 2,
    Listener := 3,
    Waiting := 4
);
END_TYPE

(* A datagram that arrived and the program has not taken: how long it is, whether its end was cut
   (§6 item 2), and where it came from. Its bytes are in the slot's Hold. *)
TYPE QueuedDatagram :
STRUCT
    Length : DINT;
    Truncated : BOOL;
    Host : STRING[80];
    Port : UINT;
END_STRUCT
END_TYPE

(* What the layer keeps of a socket between calls. *)
TYPE SlotInfo :
STRUCT
    Kind : SlotKind;
    (* Closed by the program: the slot is free once its block was written disabled. *)
    Closing : BOOL;
    (* Its block has been called, so that a close must wait for the block's next write. *)
    Used : BOOL;
    NonBlocking : BOOL;
    (* A stream that a Comm.TcpServer serves: a client's connection, or one waiting for it. *)
    Server : BOOL;
    (* The block is switched on. *)
    Enabled : BOOL;
    Bound : BOOL;
    (* SysSockConnect has started the connection. *)
    Connecting : BOOL;
    WasConnected : BOOL;
    (* The connection or the open failed: FailCode says how. *)
    Failed : BOOL;
    FailCode : UDINT;
    (* The connection ended after it was open: EndCode says how. It has Ended for a read once every
       byte that arrived before is in the hold. *)
    Gone : BOOL;
    Ended : BOOL;
    EndCode : UDINT;
    (* The bytes of Tx that this scan's sends have filled: none again once the runtime has written the
       block, as it took them then. *)
    Placed : DINT;
    SendFailed : BOOL;
    SendFailCode : UDINT;
    (* The failure that no call has reported yet: SOCKET_SO_ERROR. *)
    PendingError : UDINT;
    KeepAlive : TIME;
    BindHost : STRING[80];
    BindPort : UINT;
    PeerHost : STRING[80];
    PeerPort : UINT;
    (* The address that the program gave for PeerHost, which may stand for a name (§14 item 4). *)
    PeerAddr : INADDR;
    (* For a slot waiting for a client, the listener's slot. *)
    Owner : INT;
    (* The number of the slot's connection, which the runtime counts in the order in which they open;
       0 before the slot has one (§14 item 2). *)
    Connection : ULINT;
    Backlog : INT;
    (* The block's SockWrites that the layer has taken. *)
    Seen : UDINT;
    (* What the block showed at its last write. *)
    Connected : BOOL;
    Busy : BOOL;
    Failing : BOOL;
    Result : UDINT;
    (* The block's SockHold: its next write brings no bytes and no datagram. *)
    Held : BOOL;
    (* A stream's bytes, or the bytes of a datagram socket's datagrams, that arrived and the program
       has not taken: Hold from HoldPos to HoldLen. *)
    HoldPos : DINT;
    HoldLen : DINT;
    (* A datagram socket's datagrams that arrived and the program has not taken, the oldest first:
       DgCount of them, whose records are in Queued from DgHead on, round the ring, and whose bytes
       follow one another in Hold. *)
    DgHead : INT;
    DgCount : INT;
    ClientHost : STRING[80];
    ClientPort : UINT;
    (* Why a call was refused, in words (§14 item 5), and how often. *)
    LastError : STRING[120];
    Refusals : UDINT;
END_STRUCT
END_TYPE

(* The three blocks of a slot: truST's own, each with the two outputs that the runtime writes with
   every write of the block, a TCP block also with the number of its connection, and the input that
   keeps received bytes in the runtime (§14 item 2). Their bodies are the Comm library's. *)
FUNCTION_BLOCK TcpBlock EXTENDS Comm.TcpClient
VAR_INPUT
    SockHold : BOOL;
END_VAR
VAR_OUTPUT
    SockResult : UDINT;
    SockWrites : UDINT;
    SockConnection : ULINT;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

FUNCTION_BLOCK ServerBlock EXTENDS Comm.TcpServer
VAR_INPUT
    SockHold : BOOL;
END_VAR
VAR_OUTPUT
    SockResult : UDINT;
    SockWrites : UDINT;
    SockConnection : ULINT;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

FUNCTION_BLOCK UdpBlock EXTENDS Comm.UdpSocket
VAR_INPUT
    SockHold : BOOL;
END_VAR
VAR_OUTPUT
    SockResult : UDINT;
    SockWrites : UDINT;
END_VAR
    SUPER(RxBuffer := RxBuffer, TxBuffer := TxBuffer);
END_FUNCTION_BLOCK

VAR_GLOBAL
    (* A handle points at one byte of this list, so that no pointer of the program's own names a
       socket. *)
    Tags : ARRAY[1..SlotCount] OF BYTE;
    Info : ARRAY[1..SlotCount] OF SlotInfo;
    Tcp : ARRAY[1..SlotCount] OF TcpBlock;
    Srv : ARRAY[1..SlotCount] OF ServerBlock;
    Udp : ARRAY[1..SlotCount] OF UdpBlock;
    (* What a block receives into and sends from, and the bytes of a stream or of datagrams not yet
       taken. *)
    Rx : ARRAY[1..SlotCount] OF ARRAY[0..BatchSize - 1] OF BYTE;
    Tx : ARRAY[1..SlotCount] OF ARRAY[0..BatchSize - 1] OF BYTE;
    Hold : ARRAY[1..SlotCount] OF ARRAY[0..HoldSize - 1] OF BYTE;
    (* The datagrams a datagram socket holds, a ring of records for each slot. *)
    Queued : ARRAY[1..SlotCount] OF ARRAY[0..QueueDepth - 1] OF QueuedDatagram;
    (* A slot as a new socket has it. *)
    Fresh : SlotInfo;
END_VAR

END_NAMESPACE
