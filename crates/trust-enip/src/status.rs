//! The statuses in words (specification 50 §7 items 1 and 2): the encapsulation's (CIP Networks
//! Library, Volume 2, §2-3), the general statuses (Volume 1, Appendix B), the Connection Manager's
//! extended statuses (Volume 1, chapter 3) and Logix's (1756-PM020).

/// The general statuses the driver tells apart (Appendix B).
pub mod general {
    /// Success.
    pub const SUCCESS: u8 = 0x00;
    /// Connection failure: with `Unconnected_Send`, the request did not reach its slot.
    pub const CONNECTION_FAILURE: u8 = 0x01;
    /// Path segment error: the controller cannot decode the tag's path.
    pub const PATH_SEGMENT_ERROR: u8 = 0x04;
    /// Path destination unknown: no such tag.
    pub const PATH_DESTINATION_UNKNOWN: u8 = 0x05;
    /// Partial transfer: a part of the data, the rest to be asked for.
    pub const PARTIAL_TRANSFER: u8 = 0x06;
    /// Service not supported.
    pub const SERVICE_NOT_SUPPORTED: u8 = 0x08;
    /// Privilege violation.
    pub const PRIVILEGE_VIOLATION: u8 = 0x0F;
    /// Embedded service error: a request of a `Multiple_Service_Packet` failed.
    pub const EMBEDDED_SERVICE_ERROR: u8 = 0x1E;
    /// General error, which an extended status explains.
    pub const GENERAL_ERROR: u8 = 0xFF;
}

/// Logix's extended statuses with the general error (1756-PM020).
pub mod logix {
    /// The offset is beyond the end of the tag.
    pub const OFFSET_BEYOND_END: u16 = 0x2104;
    /// The number of elements reaches beyond the end of the tag.
    pub const ELEMENTS_BEYOND_END: u16 = 0x2105;
    /// The data type does not match the tag's.
    pub const TYPE_MISMATCH: u16 = 0x2107;
}

/// The encapsulation's `status` in words; none for a status it does not name.
#[must_use]
pub fn encapsulation(status: u32) -> Option<&'static str> {
    Some(match status {
        0x0000 => "success",
        0x0001 => "invalid or unsupported command",
        0x0002 => "insufficient memory",
        0x0003 => "poorly formed or incorrect data",
        0x0064 => "invalid session handle",
        0x0065 => "invalid length",
        0x0069 => "unsupported protocol revision",
        _ => return None,
    })
}

/// The general status `code` in words; none for a code it does not name.
#[must_use]
pub fn general(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00 => "success",
        0x01 => "connection failure",
        0x02 => "resource unavailable",
        0x03 => "invalid parameter value",
        0x04 => "path segment error",
        0x05 => "path destination unknown",
        0x06 => "partial transfer",
        0x07 => "connection lost",
        0x08 => "service not supported",
        0x09 => "invalid attribute value",
        0x0A => "attribute list error",
        0x0C => "object state conflict",
        0x0F => "privilege violation",
        0x10 => "device state conflict",
        0x11 => "reply data too large",
        0x13 => "not enough data",
        0x14 => "attribute not supported",
        0x15 => "too much data",
        0x16 => "object does not exist",
        0x1A => "routing failure, request too large",
        0x1B => "routing failure, reply too large",
        0x1E => "embedded service error",
        0x1F => "vendor specific error",
        0x20 => "invalid parameter",
        0x26 => "path size invalid",
        0xFF => "general error",
        _ => return None,
    })
}

/// The extended status `ext` of the general status `general` in words; none for one it does not
/// name.
#[must_use]
pub fn extended(general: u8, ext: u16) -> Option<&'static str> {
    Some(match (general, ext) {
        (0x01, 0x0204) => "unconnected request timed out",
        (0x01, 0x0205) => "parameter error in unconnected request",
        (0x01, 0x0206) => "message too large for unconnected send",
        (0x01, 0x0311) => "port not available",
        (0x01, 0x0312) => "link address not valid",
        (0x01, 0x0315) => "invalid segment in the path",
        (0x01, 0x0318) => "link address to self invalid",
        (0xFF, 0x2104) => "offset beyond the end of the tag",
        (0xFF, 0x2105) => "number of elements beyond the end of the tag",
        (0xFF, 0x2107) => "data type does not match the tag",
        _ => return None,
    })
}
