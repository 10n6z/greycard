//! Camera tethering: a camera on a cable, its frames fetched as they
//! are shot, and its shutter released from here.
//!
//! A prototype: nothing in the editor uses it. The Canon part has run
//! on one body, an EOS R6 Mark II, over Linux. The rest has met no
//! camera.
//!
//! The layers, from the wire up:
//!
//! - [`transport`]: what a transport does, one PTP transaction at a
//!   time. Nothing above it knows of USB, so macOS's ImageCaptureCore
//!   and Windows's WPD can each stand in for it.
//! - [`usb`]: the transport on Linux, over `nusb`.
//! - [`session`]: a PTP session (ISO 15740) and its standard operations.
//! - [`canon`] and [`fuji`]: the makers' own operations.
//!
//! A camera, or something that says it is one, is untrusted input: each
//! length it sends is checked before it is used, no list reserves more
//! than the bytes that came, one answer has a limit, and so has all that
//! is kept from one answer to the next. A frame's limit is the caller's.
//!
//! The makers' operation codes, record layouts, and call order follow
//! libgphoto2's `camlibs/ptp2`, read 2026-12-23
//! (<https://github.com/gphoto/libgphoto2/tree/master/camlibs/ptp2>).
//! Each file that does names what it took and whose it is. The code is
//! our own.

pub mod canon;
pub mod codes;
pub mod data;
mod error;
pub mod fuji;
#[cfg(test)]
mod mock;
pub mod session;
pub mod transport;
pub mod usb;
pub mod wire;

pub use error::{Error, Result};
