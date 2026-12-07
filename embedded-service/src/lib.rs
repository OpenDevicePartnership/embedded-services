//! Embedded Services Interface Exports

#![no_std]
#![warn(missing_docs)]
// The deprecated `hid` module has `#[test]` functions that we want to preserve, but it looks like
// because the tests are in the `hid` module, `allow(deprecated)` annotations on the test functions
// aren't sufficient to suppress the warnings - the tests themselves get hoisted to the crate root and
// fail the build.
// Therefore, we need to allow deprecated code in tests if we want to preserve those tests.  This only
// applies to test code, though, so shouldn't be a risk to our public API.
#![cfg_attr(test, allow(deprecated))]

pub mod intrusive_list;
pub use intrusive_list::*;

pub mod critical_section_cell;
#[cfg(all(not(test), target_os = "none", target_arch = "arm"))]
pub mod thread_mode_cell;

/// short-hand include all pre-baked services
pub mod activity;
pub mod broadcaster;
pub mod buffer;
pub mod comms;
pub mod event;
pub mod fmt;
pub mod hid;
pub mod init;
pub mod ipc;
pub mod keyboard;
pub mod named;
pub mod relay;
pub mod sync;

/// Hidden re-exports used by macros defined in this crate.
/// Not part of the public API — do not depend on these directly.
#[doc(hidden)]
pub mod _macro_internal {
    pub use bitfield;
    pub use embassy_futures;
    pub use mctp_rs;
    pub use paste;
    pub use typenum;
}

/// Global Mutex type, PanicRawMutex is used in a Cortex-M microcontroller context, whereas CriticalSectionRawMutex is
/// used elsewhere, including in a standard context for unit testing.
///
/// PanicRawMutex avoids the performance impact of CriticalSectionRawMutex, which disables interrupts, but panics in
/// reentrant scenarios, i.e. when locked while already held. It is safe to share between tasks on the same executor,
/// since the lock is never held across an `.await`, but not with interrupt handlers or other executors that can
/// preempt the holder.
///
/// Use `CriticalSectionRawMutex` for anything that's not Cortex-M.
#[cfg(any(test, not(target_os = "none"), all(target_os = "none", not(target_arch = "arm"))))]
pub type GlobalRawMutex = embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

/// Use `PanicRawMutex` for anything that's Cortex-M
#[cfg(all(not(test), target_os = "none", target_arch = "arm"))]
pub type GlobalRawMutex = embassy_sync::blocking_mutex::raw::PanicRawMutex;

/// AtomicUsize and Ordering re-exports. Uses core::sync::atomic if the target supports atomic operations,
/// otherwise falls back to portable-atomic crate.
#[cfg(target_has_atomic = "ptr")]
pub use core::sync::atomic::AtomicUsize;
#[cfg(target_has_atomic = "ptr")]
pub use core::sync::atomic::Ordering;
#[cfg(not(target_has_atomic = "ptr"))]
pub use portable_atomic::AtomicUsize;
#[cfg(not(target_has_atomic = "ptr"))]
pub use portable_atomic::Ordering;

/// A cell type that is Sync and Send. CriticalSectionCell is used in a standard context to support multiple cores and
/// executors.
#[cfg(any(test, not(target_os = "none"), all(target_os = "none", not(target_arch = "arm"))))]
pub type SyncCell<T> = critical_section_cell::CriticalSectionCell<T>;

/// ThreadModeCell is leaner and used in a microcontroller context for when there's a guarantee of a
/// single core and executor. Only supports ARM Cortex-M architecture.
#[cfg(all(not(test), target_os = "none", target_arch = "arm"))]
pub type SyncCell<T> = thread_mode_cell::ThreadModeCell<T>;

/// Until the Never type (`!`) is stable, the best we have is `Infallible`.
///
/// Although they mean the same thing for the most part from the type system pov,
/// `Never` typically reads better than `Infallible` in some cases.
///
/// For example, a result that should never return unless there is an error: `Result<Never, Error>`.
pub type Never = core::convert::Infallible;

/// initialize all service static interfaces as required. Ideally, this is done before subsystem initialization
#[allow(clippy::unused_async)]
pub async fn init() {
    comms::init();
    activity::init();
    keyboard::init();
}
