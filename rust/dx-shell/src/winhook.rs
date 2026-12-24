//! Windows session / power hooks.
//!
//! The implementation moved to `dx_core::session` so the Engine process can
//! watch the same session messages (`WM_ENDSESSION`, suspend/resume). This
//! module keeps the historical `dx_shell::winhook` path working unchanged.

pub use dx_core::session::{
    session_event_from_message, SessionEvent, SessionHook, HOOK_WINDOW_CLASS, HOOK_WINDOW_TITLE,
    PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUERYENDSESSION,
};
