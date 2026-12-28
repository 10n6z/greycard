//! The standard's numbers (ISO 15740), those we use.
//!
//! The numbers follow libgphoto2's `ptp.h`
//! (<https://github.com/gphoto/libgphoto2/tree/master/camlibs/ptp2>),
//! LGPL version 2 or later, copyright 2001 Mariusz Woloszyn,
//! 2003-2020 Marcus Meissner, and 2006-2008 Linus Walleij. The makers'
//! own are in [`crate::canon`] and [`crate::fuji`].

pub mod op {
    pub const GET_DEVICE_INFO: u16 = 0x1001;
    pub const OPEN_SESSION: u16 = 0x1002;
    pub const CLOSE_SESSION: u16 = 0x1003;
    pub const GET_STORAGE_IDS: u16 = 0x1004;
    pub const GET_OBJECT_HANDLES: u16 = 0x1007;
    pub const GET_OBJECT_INFO: u16 = 0x1008;
    pub const GET_OBJECT: u16 = 0x1009;
    pub const DELETE_OBJECT: u16 = 0x100B;
    pub const INITIATE_CAPTURE: u16 = 0x100E;
    pub const GET_DEVICE_PROP_VALUE: u16 = 0x1015;
    pub const SET_DEVICE_PROP_VALUE: u16 = 0x1016;
    pub const GET_PARTIAL_OBJECT: u16 = 0x101B;
}

pub mod response {
    pub const OK: u16 = 0x2001;
    pub const DEVICE_BUSY: u16 = 0x2019;
    pub const SESSION_ALREADY_OPEN: u16 = 0x201E;
}

pub mod event {
    pub const CANCEL_TRANSACTION: u16 = 0x4001;
    pub const OBJECT_ADDED: u16 = 0x4002;
}

pub mod format {
    /// A folder.
    pub const ASSOCIATION: u16 = 0x3001;
    pub const EXIF_JPEG: u16 = 0x3801;
}

/// All storages, or all formats' parents, by where it is used.
pub const ALL: u32 = 0xFFFF_FFFF;

/// A response code's name, for the log.
pub fn response_name(code: u16) -> &'static str {
    match code {
        0x2001 => "OK",
        0x2002 => "general error",
        0x2003 => "session not open",
        0x2004 => "invalid transaction",
        0x2005 => "operation not supported",
        0x2006 => "parameter not supported",
        0x2007 => "incomplete transfer",
        0x2008 => "invalid storage",
        0x2009 => "invalid object",
        0x200A => "property not supported",
        0x200C => "store full",
        0x200F => "access denied",
        0x2013 => "store not available",
        0x2019 => "device busy",
        0x201B => "invalid property format",
        0x201C => "invalid property value",
        0x201D => "invalid parameter",
        0x201E => "session already open",
        0x201F => "transaction canceled",
        // Canon's, on an EOS.
        0xA001 => "unknown command",
        0xA005 => "operation refused",
        0xA101 => "low battery",
        0xA102 => "object not ready",
        _ => "unnamed",
    }
}
